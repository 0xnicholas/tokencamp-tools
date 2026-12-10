use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::ColorChoice as ClapColorChoice;
use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand};
use serde::Serialize;

use crate::config;
use crate::credentials::{self, ConnectionContext, KeySource, LoginReport, LogoutReport, Warning};
use crate::errors::TcampError;
use crate::harness::{self, Harness, claude, dsh, kimi, pi};
use crate::models;
use crate::output;
use crate::status;
use crate::terminal;
use crate::uninstall;

const QUICKSTART: &str = "Quickstart:
  tcamp login
  tcamp <harness>

Harnesses: claude, pi, kimi, dsh (experimental)";

#[derive(Debug, Parser)]
#[command(
    name = "tcamp",
    version,
    about = "Configure and launch coding agent harnesses against tokencamp",
    after_help = QUICKSTART,
    color = ClapColorChoice::Never,
    arg_required_else_help = false,
    subcommand_required = false
)]
pub struct Cli {
    #[arg(short = 'v', long, global = true, help = "Show verbose diagnostics")]
    pub verbose: bool,

    #[arg(long, global = true, help = "Disable colored output")]
    pub no_color: bool,

    #[arg(long, global = true, help = "Emit one JSON object and no human output")]
    pub json: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Configure and launch Claude Code
    Claude(HarnessArgs),

    /// Configure and launch Pi
    Pi(HarnessArgs),

    /// Configure and launch Kimi Code
    Kimi(HarnessArgs),

    /// Configure and launch dsh (experimental)
    Dsh(HarnessArgs),

    /// Store and verify an existing tokencamp API key
    Login(LoginArgs),

    /// Remove a stored tokencamp credential
    Logout(LogoutArgs),

    /// Show the local connection and harness snapshot
    Status,

    /// Check the local setup and optional network connectivity
    Doctor(DoctorArgs),

    /// Remove the configuration entries managed by tcamp
    Uninstall(UninstallArgs),
}

#[derive(Debug, Args)]
pub struct HarnessArgs {
    /// Configure without launching the harness
    #[arg(long)]
    pub no_launch: bool,

    /// Show the pending configuration changes without writing
    #[arg(long)]
    pub dry_run: bool,

    /// Override the main model for this launch only
    #[arg(long, value_name = "ID")]
    pub model: Option<String>,

    /// Override the tokencamp base URL
    #[arg(long, value_name = "URL")]
    pub base_url: Option<String>,

    /// Adopt entries that tcamp does not own
    #[arg(long)]
    pub force: bool,

    /// Answer confirmation prompts with yes
    #[arg(long)]
    pub yes: bool,

    /// Arguments passed through to the harness
    #[arg(last = true, value_name = "ARGS", allow_hyphen_values = true)]
    pub harness_args: Vec<OsString>,
}

#[derive(Debug, Args)]
pub struct LoginArgs {
    /// Read the API key from stdin
    #[arg(long)]
    pub key_stdin: bool,

    /// Save the API key without any network check
    #[arg(long, conflicts_with = "verify")]
    pub no_verify: bool,

    /// Send one minimal chat request after the auth probe
    #[arg(long)]
    pub verify: bool,

    /// Replace an existing API key without prompting
    #[arg(long)]
    pub force: bool,

    /// Base URL to log in to
    #[arg(long, value_name = "URL")]
    pub base_url: Option<String>,
}

#[derive(Debug, Args)]
pub struct LogoutArgs {
    /// Remove credentials for every stored connection
    #[arg(long)]
    pub all: bool,

    /// Connection whose credential should be removed
    #[arg(long, value_name = "URL", conflicts_with = "all")]
    pub base_url: Option<String>,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Run the free network checks
    #[arg(long)]
    pub network: bool,

    /// Send at most one minimal real request
    #[arg(long)]
    pub verify: bool,

    /// Limit harness checks to one harness
    #[arg(long, value_name = "HARNESS")]
    pub harness: Option<String>,
}

#[derive(Debug, Args)]
pub struct UninstallArgs {
    /// Limit uninstall to this harness (repeatable)
    #[arg(long, value_name = "HARNESS")]
    pub harness: Vec<String>,

    /// Show the uninstall plan without writing
    #[arg(long)]
    pub dry_run: bool,

    /// Answer the confirmation prompt with yes
    #[arg(long)]
    pub yes: bool,

    /// Remove entries that were modified outside tcamp
    #[arg(long)]
    pub force: bool,
}

pub fn run() -> ExitCode {
    run_with_args(std::env::args_os().collect())
}

fn run_with_args(args: Vec<OsString>) -> ExitCode {
    let json_requested = has_flag(&args, "--json");
    let no_color = has_flag(&args, "--no-color");
    let parse_color = output::color_choice(no_color);

    match Cli::try_parse_from(&args) {
        Ok(cli) => {
            let json = cli.json;
            let verbose = cli.verbose;
            let color = output::color_choice(cli.no_color);
            match dispatch(cli) {
                Ok(code) => ExitCode::from(code),
                Err(error) => {
                    output::report(&error, json, color, verbose);
                    ExitCode::from(error.exit_code())
                }
            }
        }
        Err(error) => handle_parse_error(&args, error, json_requested, parse_color),
    }
}

fn dispatch(cli: Cli) -> Result<u8, TcampError> {
    let Some(command) = cli.command else {
        if cli.json {
            return Err(TcampError::usage(
                "`--json` requires a command",
                "run `tcamp help` to see available commands",
            ));
        }
        print_bare_help();
        return Ok(0);
    };

    if let Command::Claude(args) | Command::Pi(args) | Command::Kimi(args) | Command::Dsh(args) =
        &command
    {
        let name = command_name(&command);
        if cli.json && !args.no_launch && !args.dry_run {
            return Err(TcampError::usage(
                format!("`--json` cannot be combined with launching `{name}`"),
                format!("use `tcamp {name} --no-launch --json` or `tcamp {name} --dry-run --json`"),
            ));
        }
    }

    match command {
        Command::Login(args) => {
            match credentials::login(args, cli.json)? {
                Some(report) => print_login_report(report, cli.json)?,
                None => {
                    if !cli.json {
                        println!("No changes.");
                    }
                }
            }
            Ok(0)
        }
        Command::Logout(args) => {
            print_logout_report(credentials::logout(args)?, cli.json)?;
            Ok(0)
        }
        Command::Status => {
            print_status_report(status::snapshot()?, cli.json)?;
            Ok(0)
        }
        Command::Claude(args) => {
            configure(Harness::Claude, args, cli.json)?;
            Ok(0)
        }
        Command::Pi(args) => {
            configure(Harness::Pi, args, cli.json)?;
            Ok(0)
        }
        Command::Kimi(args) => {
            configure(Harness::Kimi, args, cli.json)?;
            Ok(0)
        }
        Command::Dsh(args) => {
            dsh::guard_passthrough(&args.harness_args)?;
            configure(Harness::Dsh, args, cli.json)?;
            Ok(0)
        }
        Command::Doctor(args) => crate::doctor::run(
            args,
            cli.json,
            cli.verbose,
            output::color_choice(cli.no_color),
        ),
        Command::Uninstall(args) => {
            uninstall::run(args, cli.json)?;
            Ok(0)
        }
    }
}

fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Claude(_) => Harness::Claude.id(),
        Command::Pi(_) => Harness::Pi.id(),
        Command::Kimi(_) => Harness::Kimi.id(),
        Command::Dsh(_) => Harness::Dsh.id(),
        Command::Login(_) => "login",
        Command::Logout(_) => "logout",
        Command::Status => "status",
        Command::Doctor(_) => "doctor",
        Command::Uninstall(_) => "uninstall",
    }
}

fn print_bare_help() {
    let mut command = Cli::command();
    let mut stdout = io::stdout().lock();
    let _ = command.write_help(&mut stdout);
    let _ = writeln!(stdout);

    let detected = harness::detect();
    if detected.is_empty() {
        let _ = writeln!(stdout, "Detected harnesses: none");
    } else {
        let names: Vec<String> = detected.iter().map(|harness| harness.label()).collect();
        let _ = writeln!(stdout, "Detected harnesses: {}", names.join(", "));
    }
}

fn handle_parse_error(
    args: &[OsString],
    error: clap::Error,
    json: bool,
    color: anstream::ColorChoice,
) -> ExitCode {
    match error.kind() {
        ErrorKind::DisplayHelp
        | ErrorKind::DisplayVersion
        | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            let _ = error.print();
            ExitCode::SUCCESS
        }
        _ => {
            let message = first_error_line(&error);
            let hint = parse_hint(args, &error);
            let error = TcampError::usage(message, hint);
            output::report(&error, json, color, false);
            ExitCode::from(error.exit_code())
        }
    }
}

fn first_error_line(error: &clap::Error) -> String {
    let rendered = error.to_string();
    let line = rendered
        .lines()
        .next()
        .unwrap_or("invalid command line")
        .trim();
    line.strip_prefix("error: ").unwrap_or(line).to_string()
}

fn parse_hint(args: &[OsString], error: &clap::Error) -> String {
    match error.kind() {
        ErrorKind::InvalidSubcommand => {
            let subcommand = first_subcommand(args).unwrap_or_default();
            if subcommand == "codex" {
                "Codex is not supported in v1; see README.md for the supported harnesses: claude, pi, kimi, and dsh (experimental)"
                    .to_string()
            } else {
                "run `tcamp help` to see available commands".to_string()
            }
        }
        ErrorKind::UnknownArgument if harness_subcommand(args).is_some() => {
            "unknown flags before `--` are rejected; pass harness arguments after `--`".to_string()
        }
        _ => "run `tcamp help` to see available commands and options".to_string(),
    }
}

fn first_subcommand(args: &[OsString]) -> Option<&str> {
    args.iter()
        .skip(1)
        .map(|arg| arg.to_str())
        .take_while(|arg| *arg != Some("--"))
        .flatten()
        .find(|arg| !arg.starts_with('-'))
}

fn harness_subcommand(args: &[OsString]) -> Option<Harness> {
    first_subcommand(args).and_then(Harness::from_id)
}

fn has_flag(args: &[OsString], flag: &str) -> bool {
    args.iter()
        .skip(1)
        .take_while(|arg| arg.to_str() != Some("--"))
        .any(|arg| arg.to_str() == Some(flag))
}

#[derive(Serialize)]
struct SuccessReport {
    ok: bool,
    base_url: Option<String>,
    key: Option<KeyReport>,
    harnesses: BTreeMap<String, HarnessReport>,
    warnings: Vec<WarningReport>,
}

#[derive(Serialize)]
struct HarnessReport {
    configured: bool,
    target: String,
    action: &'static str,
}

#[derive(Serialize)]
struct ConfigureReport {
    ok: bool,
    base_url: Option<String>,
    key: Option<KeyReport>,
    harnesses: BTreeMap<String, HarnessReport>,
    changes: Vec<ChangeReport>,
    warnings: Vec<WarningReport>,
}

#[derive(Serialize)]
struct ChangeReport {
    path: String,
    action: &'static str,
    diff: String,
}

#[derive(Serialize)]
struct KeyReport {
    masked: String,
    source: &'static str,
    verified: bool,
    verified_at: Option<String>,
}

#[derive(Serialize)]
struct WarningReport {
    code: String,
    message: String,
}

fn warning_reports(warnings: &[Warning]) -> Vec<WarningReport> {
    warnings
        .iter()
        .map(|warning| WarningReport {
            code: warning.code.clone(),
            message: warning.message.clone(),
        })
        .collect()
}

fn key_report(
    masked: Option<String>,
    source: Option<KeySource>,
    verified_at: Option<String>,
) -> Option<KeyReport> {
    match (masked, source) {
        (Some(masked), Some(source)) => Some(KeyReport {
            masked,
            source: source.as_str(),
            verified: verified_at.is_some(),
            verified_at,
        }),
        _ => None,
    }
}

fn harness_report(
    harness: &str,
    target: &std::path::Path,
    action: &'static str,
    configured: bool,
) -> BTreeMap<String, HarnessReport> {
    let mut harnesses = BTreeMap::new();
    harnesses.insert(
        harness.to_string(),
        HarnessReport {
            configured,
            target: target.display().to_string(),
            action,
        },
    );
    harnesses
}

fn print_dry_run(
    connection: ConnectionContext,
    harness: &str,
    target: std::path::PathBuf,
    action: &'static str,
    changes: Vec<ChangeReport>,
    warnings: Vec<Warning>,
    json: bool,
) -> Result<(), TcampError> {
    let harnesses = harness_report(harness, &target, action, action != "create");

    if json {
        return output::print_json(&ConfigureReport {
            ok: true,
            base_url: Some(connection.base_url),
            key: key_report(
                connection.masked_key,
                connection.source,
                connection.verified_at,
            ),
            harnesses,
            changes,
            warnings: warning_reports(&warnings),
        });
    }

    let diff = changes
        .iter()
        .map(|change| change.diff.as_str())
        .collect::<String>();
    if diff.is_empty() {
        println!("No changes.");
    } else {
        print!("{diff}");
    }
    eprintln!("no files written");
    print_warnings(&warnings);
    Ok(())
}

fn configure(harness: Harness, args: HarnessArgs, json: bool) -> Result<(), TcampError> {
    match harness {
        Harness::Claude => run_configure(ClaudeFlow::default(), args, json),
        Harness::Pi => run_configure(PiFlow::default(), args, json),
        Harness::Kimi => run_configure(KimiFlow::default(), args, json),
        Harness::Dsh => run_configure(DshFlow::default(), args, json),
    }
}

/// The Configure/Launch pipeline shared by every harness: resolve the active
/// connection, pick the model, take the key, resolve the target, check the
/// binary when launching, run the shadowing and pre-write checks, converge,
/// then print the declined / dry-run / JSON / `--no-launch` output tail and
/// launch. Harness-specific steps are the named [`ConfigureFlow`] methods.
fn run_configure<F: ConfigureFlow>(
    mut flow: F,
    args: HarnessArgs,
    json: bool,
) -> Result<(), TcampError> {
    let harness = flow.harness();
    let mut connection = credentials::resolve_connection(args.base_url.as_deref())?;
    flow.resolve_model(args.model.as_deref())?;
    if !args.no_launch && !args.dry_run {
        connection = credentials::ensure_launch_key(connection, terminal::is_interactive())?;
    }
    let connection = connection.require_key()?;
    flow.resolve_paths()?;

    let mut warnings = connection.warnings.clone();
    if !args.dry_run && flow.runs_launch_gates(&args) {
        flow.launch_gates(&mut warnings)?;
    }

    flow.check_shadowing(&args, &mut warnings)?;
    flow.prepare()?;

    if !args.dry_run {
        flow.precheck_write(&args)?;
        let api_key = credentials::require_launch_key(&connection.base_url)?;
        let model_check =
            harness::preflight::check_models(&connection.base_url, &api_key, &flow.model_ids());
        if !model_check.missing.is_empty() {
            return Err(TcampError::usage(
                format!(
                    "the model(s) {} were not found at {}",
                    model_check.missing.join(", "),
                    connection.base_url
                ),
                flow.model_check_hint(),
            ));
        }
        warnings.extend(model_check.warnings);
    }

    // Post-model-check, pre-converge flow step: dsh generates its harness
    // profile skeleton here when the directory is missing (dry-run only
    // reports it). Returned change reports prepend to the dry-run tail —
    // the skeleton happens before tcamp writes the patch.
    let flow_changes = flow.prepare_skeleton(&args, json, &mut warnings)?;

    let converge_lock = flow.take_converge_lock();
    // The desired/inspect closures borrow `flow` and `connection`; drop them
    // once converge is done so the later flow hooks can take `flow` mutably.
    let outcome = {
        let desired = flow.desired(&connection.base_url);
        let inspect = flow.inspect(args.force);
        let prompt = !json && !args.yes && terminal::is_tty();
        config::engine::converge(config::engine::Request {
            harness: harness.id(),
            target: flow.primary_target().to_path_buf(),
            desired: &desired,
            dry_run: args.dry_run,
            prompt,
            inspect: &inspect,
            lock: converge_lock,
        })?
    };
    warnings.extend(outcome.warnings.clone());

    if outcome.declined {
        if json {
            return output::print_json(&SuccessReport {
                ok: true,
                base_url: Some(connection.base_url),
                key: key_report(
                    connection.masked_key,
                    connection.source,
                    connection.verified_at,
                ),
                harnesses: harness_report(harness.id(), flow.primary_target(), "none", true),
                warnings: warning_reports(&warnings),
            });
        }
        print_warnings(&warnings);
        println!("No changes.");
        return Ok(());
    }

    let mut tail_changes = flow_changes;
    tail_changes.push(ChangeReport {
        path: flow.primary_target().display().to_string(),
        action: outcome.action.as_str(),
        diff: outcome.diff.clone().unwrap_or_default(),
    });
    let mut tail = ConvergeTail {
        primary_action: outcome.action,
        changed: outcome.action != config::engine::Action::None,
        changes: tail_changes,
    };
    flow.after_converge(&outcome, &mut tail, &mut warnings, &args)?;

    if args.dry_run {
        return print_dry_run(
            connection,
            harness.id(),
            flow.primary_target().to_path_buf(),
            tail.primary_action.as_str(),
            tail.changes,
            warnings,
            json,
        );
    }

    if json {
        return output::print_json(&SuccessReport {
            ok: true,
            base_url: Some(connection.base_url),
            key: key_report(
                connection.masked_key,
                connection.source,
                connection.verified_at,
            ),
            harnesses: harness_report(
                harness.id(),
                flow.primary_target(),
                tail.primary_action.as_str(),
                true,
            ),
            warnings: warning_reports(&warnings),
        });
    }

    if args.no_launch {
        print_warnings(&warnings);
        if tail.changed {
            println!(
                "Configured {}: {}",
                harness.id(),
                flow.primary_target().display()
            );
        } else {
            println!("No changes.");
        }
        return Ok(());
    }

    let launch_binary = flow.before_launch(&mut warnings)?;
    print_warnings(&warnings);
    if tail.changed {
        eprintln!(
            "Configured {}: {}",
            harness.id(),
            flow.primary_target().display()
        );
    }
    flow.launch(launch_binary.as_deref(), &args, &connection)
}

/// The converged result as rendered by the output tail. [`ConfigureFlow::
/// after_converge`] may amend all three fields; pi's settings converge does.
struct ConvergeTail {
    primary_action: config::engine::Action,
    changed: bool,
    changes: Vec<ChangeReport>,
}

/// One harness's share of the [`run_configure`] pipeline.
///
/// The pipeline owns the step order; each method is the single place a
/// harness may differ. Steps only some harnesses need default to a no-op.
trait ConfigureFlow {
    fn harness(&self) -> Harness;

    /// Resolve `--model` / `TOKENCAMP_MODEL` into the harness selection.
    fn resolve_model(&mut self, explicit: Option<&str>) -> Result<(), TcampError>;

    /// Resolve the write targets from the environment.
    fn resolve_paths(&mut self) -> Result<(), TcampError>;

    /// The target reported as the harness's primary config entry.
    fn primary_target(&self) -> &std::path::Path;

    /// Model ids verified against the tokencamp catalog before writing.
    fn model_ids(&self) -> Vec<String>;

    /// Hint on the "models not found" usage error.
    fn model_check_hint(&self) -> &'static str;

    /// Credential-shadowing preflight. Conflicts error on the launch path and
    /// downgrade to warnings for dry-run and `--no-launch`.
    fn check_shadowing(
        &self,
        _args: &HarnessArgs,
        _warnings: &mut Vec<Warning>,
    ) -> Result<(), TcampError> {
        Ok(())
    }

    /// Launch-only gates that must run before any subprocess or write:
    /// binary presence by default; dsh adds its Node floor and verified-
    /// version whitelist here.
    fn launch_gates(&mut self, _warnings: &mut Vec<Warning>) -> Result<(), TcampError> {
        harness::launch::require_binary(self.harness())?;
        Ok(())
    }

    /// Whether [`ConfigureFlow::launch_gates`] runs in this mode. For every
    /// harness but dsh, gates run for launches only; dsh also gates the
    /// skeleton generation it performs when its harness profile directory is
    /// missing, so `--no-launch` with a missing directory still requires the
    /// binary and the Node floor before any write.
    fn runs_launch_gates(&self, args: &HarnessArgs) -> bool {
        !args.no_launch
    }

    /// Eager precomputation that runs in every mode (even dry-run) because it
    /// can fail: pi parses settings.json here to decide whether its settings
    /// converge runs at all.
    fn prepare(&mut self) -> Result<(), TcampError> {
        Ok(())
    }

    /// The step between the model check and converge. dsh generates its
    /// harness profile skeleton here when the directory is missing; in
    /// dry-run mode it spawns nothing and instead reports the would-be
    /// skeleton (human stderr line, machine-readable change reports as the
    /// return value). Change reports are prepended to the dry-run `changes`.
    fn prepare_skeleton(
        &mut self,
        _args: &HarnessArgs,
        _json: bool,
        _warnings: &mut Vec<Warning>,
    ) -> Result<Vec<ChangeReport>, TcampError> {
        Ok(Vec::new())
    }

    /// A lock the flow already holds for [`Self::primary_target`]. dsh takes
    /// the patch lock before generating its skeleton and keeps it through
    /// converge so two fresh runs cannot race dsh's template command; every
    /// other flow returns `None` and converge takes the lock itself.
    fn take_converge_lock(&mut self) -> Option<config::lock::LockGuard> {
        None
    }

    /// Ownership/manifest preflight before writing; skipped on dry-run.
    fn precheck_write(&self, args: &HarnessArgs) -> Result<(), TcampError>;

    /// The desired target contents handed to the converge engine.
    fn desired<'a>(&'a self, base_url: &'a str) -> Box<config::engine::DesiredFn<'a>>;

    /// Ownership/drift inspection handed to the converge engine.
    fn inspect<'a>(&'a self, force: bool) -> Box<config::engine::InspectFn<'a>>;

    /// Post-converge hook, after a decline short-circuits and before the
    /// output tail: pi converges settings.json here and amends the tail.
    fn after_converge(
        &mut self,
        _outcome: &config::engine::Outcome,
        _tail: &mut ConvergeTail,
        _warnings: &mut Vec<Warning>,
        _args: &HarnessArgs,
    ) -> Result<(), TcampError> {
        Ok(())
    }

    /// Launch preflight: resolve the binary and push the version-floor
    /// warning. `None` skips the gate; the harness then resolves the binary
    /// itself inside `launch`.
    fn before_launch(
        &mut self,
        warnings: &mut Vec<Warning>,
    ) -> Result<Option<PathBuf>, TcampError> {
        let harness = self.harness();
        let binary = harness::launch::require_binary(harness)?;
        if let Some(warning) =
            harness::launch::version_warning(harness, &binary, harness.min_version())
        {
            warnings.push(warning);
        }
        Ok(Some(binary))
    }

    /// Execute the harness binary.
    fn launch(
        &self,
        launch_binary: Option<&std::path::Path>,
        args: &HarnessArgs,
        connection: &ConnectionContext,
    ) -> Result<(), TcampError>;
}

/// claude writes a fully tcamp-owned settings overlay; ownership is keyed on
/// the `_tcamp` marker rather than a manifest provider entry.
#[derive(Default)]
struct ClaudeFlow {
    target: Option<PathBuf>,
    selection: Option<models::ClaudeModelSelection>,
}

impl ConfigureFlow for ClaudeFlow {
    fn harness(&self) -> Harness {
        Harness::Claude
    }

    fn resolve_model(&mut self, explicit: Option<&str>) -> Result<(), TcampError> {
        self.selection = Some(models::resolve_claude_model(explicit)?);
        Ok(())
    }

    fn resolve_paths(&mut self) -> Result<(), TcampError> {
        self.target = Some(config::claude_overlay_path()?);
        Ok(())
    }

    fn primary_target(&self) -> &std::path::Path {
        self.target.as_ref().expect("paths resolved")
    }

    fn model_ids(&self) -> Vec<String> {
        models::claude_model_ids(&self.selection.as_ref().expect("model resolved").main)
    }

    fn model_check_hint(&self) -> &'static str {
        "pass a different main model with `--model`, or upgrade tcamp when the curated catalog changes"
    }

    fn check_shadowing(
        &self,
        args: &HarnessArgs,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), TcampError> {
        let shadowing = claude::inspect_shadowing();
        if args.dry_run || args.no_launch {
            for conflict in &shadowing.conflicts {
                warnings.push(Warning::new("shadowing_conflict", conflict.message()));
            }
            for problem in &shadowing.unreadable {
                warnings.push(Warning::new("shadowing_unreadable", problem.message()));
            }
            warnings.extend(shadowing.warnings);
        } else {
            if !shadowing.conflicts.is_empty() {
                let message = shadowing
                    .conflicts
                    .iter()
                    .map(|conflict| conflict.message())
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(TcampError::config_conflict(
                    message,
                    "remove the setting from the Claude settings file, or use a separate Claude profile; `--force` does not bypass shadowing",
                ));
            }
            if !shadowing.unreadable.is_empty() {
                let message = shadowing
                    .unreadable
                    .iter()
                    .map(|problem| problem.message())
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(TcampError::config_unreadable(
                    message,
                    "make the Claude settings readable or remove them and try again; tcamp cannot rule out credential shadowing",
                ));
            }
            warnings.extend(shadowing.warnings);
        }
        Ok(())
    }

    fn precheck_write(&self, args: &HarnessArgs) -> Result<(), TcampError> {
        let target = self.target.as_ref().expect("paths resolved");
        let existing = config::read_target(target)?;
        if let Some(contents) = existing.contents.as_deref() {
            let ownership = claude::overlay_ownership(contents, target)?;
            if ownership == claude::OverlayOwnership::Unowned && !args.force {
                return Err(claude::unowned_conflict(target));
            }
        }
        config::manifest::Manifest::load()?;
        Ok(())
    }

    fn desired<'a>(&'a self, base_url: &'a str) -> Box<config::engine::DesiredFn<'a>> {
        Box::new(move |_existing: &config::TargetContents| {
            Ok(claude::desired_overlay(base_url, models::DEFAULT_MAIN_MODEL).into_bytes())
        })
    }

    fn inspect<'a>(&'a self, force: bool) -> Box<config::engine::InspectFn<'a>> {
        let target = self.target.clone().expect("paths resolved");
        Box::new(
            move |existing: &config::TargetContents,
                  entry: Option<&config::manifest::ManifestEntry>|
                  -> Result<config::engine::Inspection, TcampError> {
                let ownership = existing
                    .contents
                    .as_deref()
                    .map(|contents| claude::overlay_ownership(contents, &target))
                    .transpose()?;

                if ownership == Some(claude::OverlayOwnership::Unowned) && !force {
                    return Err(claude::unowned_conflict(&target));
                }

                let drift = ownership == Some(claude::OverlayOwnership::Owned)
                    && entry
                        .and_then(|entry| entry.last_written_hash.as_deref())
                        .zip(existing.contents.as_deref())
                        .is_some_and(|(previous, contents)| {
                            previous != config::manifest::hash_bytes(contents)
                        });

                Ok(config::engine::Inspection {
                    drift,
                    adopted: ownership == Some(claude::OverlayOwnership::Unowned) && force,
                    model_ids: models::claude_model_ids(models::DEFAULT_MAIN_MODEL),
                    provider_entry: None,
                    defaults: std::collections::BTreeMap::new(),
                    warnings: Vec::new(),
                })
            },
        )
    }

    fn before_launch(
        &mut self,
        _warnings: &mut Vec<Warning>,
    ) -> Result<Option<PathBuf>, TcampError> {
        // The claude launch path runs no version warning; its binary check
        // happens inside `launch`, after the "Configured" line.
        Ok(None)
    }

    fn launch(
        &self,
        _launch_binary: Option<&std::path::Path>,
        args: &HarnessArgs,
        connection: &ConnectionContext,
    ) -> Result<(), TcampError> {
        let target = self.target.as_ref().expect("paths resolved");
        let selection = self.selection.as_ref().expect("model resolved");
        let binary = harness::launch::require_binary(Harness::Claude)?;
        let api_key = credentials::require_launch_key(&connection.base_url)?;
        let argv = claude::launch_args(target, &args.harness_args, selection);
        let environment = claude::launch_environment(&api_key, selection);

        eprintln!("{}", claude::MESSAGES_UNVERIFIED_HINT);
        eprintln!("Launching claude ...");
        harness::launch::exec(Harness::Claude, &binary, &argv, &environment)
    }
}

/// pi owns two targets: models.json (primary) and a settings.json that only
/// gains tcamp defaults when they are missing, converged separately.
#[derive(Default)]
struct PiFlow {
    paths: Option<pi::Paths>,
    selection: Option<pi::ModelSelection>,
    settings_written: bool,
}

impl ConfigureFlow for PiFlow {
    fn harness(&self) -> Harness {
        Harness::Pi
    }

    fn resolve_model(&mut self, explicit: Option<&str>) -> Result<(), TcampError> {
        self.selection = Some(pi::resolve_model(explicit)?);
        Ok(())
    }

    fn resolve_paths(&mut self) -> Result<(), TcampError> {
        self.paths = Some(pi::paths()?);
        Ok(())
    }

    fn primary_target(&self) -> &std::path::Path {
        &self.paths.as_ref().expect("paths resolved").models
    }

    fn model_ids(&self) -> Vec<String> {
        vec![
            self.selection
                .as_ref()
                .expect("model resolved")
                .model
                .clone(),
        ]
    }

    fn model_check_hint(&self) -> &'static str {
        "pass a different model with `--model`, or upgrade tcamp when the curated catalog changes"
    }

    fn check_shadowing(
        &self,
        args: &HarnessArgs,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), TcampError> {
        let shadowing = pi::inspect_shadowing()?;
        if args.dry_run || args.no_launch {
            warnings.extend(shadowing.warnings());
        } else if !shadowing.is_empty() {
            return Err(shadowing.error());
        }
        Ok(())
    }

    fn prepare(&mut self) -> Result<(), TcampError> {
        let settings = &self.paths.as_ref().expect("paths resolved").settings;
        let settings_existing = config::read_target(settings)?;
        let settings_merge = pi::merge_settings(settings_existing.contents.as_deref(), settings)?;
        self.settings_written = settings_merge.contents.is_some();
        Ok(())
    }

    fn precheck_write(&self, args: &HarnessArgs) -> Result<(), TcampError> {
        let paths = self.paths.as_ref().expect("paths resolved");
        let existing = config::read_target(&paths.models)?;
        let manifest = config::manifest::Manifest::load()?;
        let key = existing.resolved.path.display().to_string();
        pi::inspect_models(
            existing.contents.as_deref(),
            &paths.models,
            manifest.targets.get(&key),
            args.force,
        )?;
        Ok(())
    }

    fn desired<'a>(&'a self, base_url: &'a str) -> Box<config::engine::DesiredFn<'a>> {
        let models_target = self.primary_target().to_path_buf();
        Box::new(move |existing: &config::TargetContents| {
            pi::merge_models(existing.contents.as_deref(), &models_target, base_url)
        })
    }

    fn inspect<'a>(&'a self, force: bool) -> Box<config::engine::InspectFn<'a>> {
        let inspect_target = self.primary_target().to_path_buf();
        Box::new(
            move |existing: &config::TargetContents,
                  entry: Option<&config::manifest::ManifestEntry>|
                  -> Result<config::engine::Inspection, TcampError> {
                pi::inspect_models(existing.contents.as_deref(), &inspect_target, entry, force)
            },
        )
    }

    fn after_converge(
        &mut self,
        outcome: &config::engine::Outcome,
        tail: &mut ConvergeTail,
        warnings: &mut Vec<Warning>,
        args: &HarnessArgs,
    ) -> Result<(), TcampError> {
        if !self.settings_written {
            return Ok(());
        }
        let paths = self.paths.as_ref().expect("paths resolved");
        let settings_desired_target = paths.settings.clone();
        let desired = move |existing: &config::TargetContents| {
            let unchanged = existing.contents.clone().unwrap_or_default();
            let merge = pi::merge_settings(existing.contents.as_deref(), &settings_desired_target)?;
            Ok(merge.contents.unwrap_or(unchanged))
        };
        let settings_inspect_target = paths.settings.clone();
        let inspect = move |existing: &config::TargetContents,
                            _entry: Option<&config::manifest::ManifestEntry>|
              -> Result<config::engine::Inspection, TcampError> {
            pi::inspect_settings(existing.contents.as_deref(), &settings_inspect_target)
        };
        let settings_outcome = config::engine::converge(config::engine::Request {
            harness: pi::HARNESS_ID,
            target: paths.settings.clone(),
            desired: &desired,
            dry_run: args.dry_run,
            prompt: false,
            inspect: &inspect,
            lock: None,
        })?;
        warnings.extend(settings_outcome.warnings.clone());

        let settings_changed = settings_outcome.action != config::engine::Action::None;
        tail.changed = outcome.action != config::engine::Action::None || settings_changed;
        tail.primary_action = if outcome.action != config::engine::Action::None {
            outcome.action
        } else if settings_changed {
            settings_outcome.action
        } else {
            config::engine::Action::None
        };
        if settings_changed {
            tail.changes.push(ChangeReport {
                path: paths.settings.display().to_string(),
                action: settings_outcome.action.as_str(),
                diff: settings_outcome.diff.clone().unwrap_or_default(),
            });
        }
        Ok(())
    }

    fn launch(
        &self,
        launch_binary: Option<&std::path::Path>,
        args: &HarnessArgs,
        connection: &ConnectionContext,
    ) -> Result<(), TcampError> {
        let binary = launch_binary.expect("the launch binary was resolved");
        let selection = self.selection.as_ref().expect("model resolved");
        let api_key = credentials::require_launch_key(&connection.base_url)?;
        let argv = pi::launch_args(selection, &args.harness_args);
        let environment = pi::launch_environment(&api_key);
        eprintln!("Launching pi ...");
        harness::launch::exec(Harness::Pi, binary, &argv, &environment)
    }
}

/// kimi owns a single config.toml and has no shadowing or settings step.
#[derive(Default)]
struct KimiFlow {
    paths: Option<kimi::Paths>,
    selection: Option<kimi::ModelSelection>,
}

impl ConfigureFlow for KimiFlow {
    fn harness(&self) -> Harness {
        Harness::Kimi
    }

    fn resolve_model(&mut self, explicit: Option<&str>) -> Result<(), TcampError> {
        self.selection = Some(kimi::resolve_model(explicit)?);
        Ok(())
    }

    fn resolve_paths(&mut self) -> Result<(), TcampError> {
        self.paths = Some(kimi::paths()?);
        Ok(())
    }

    fn primary_target(&self) -> &std::path::Path {
        &self.paths.as_ref().expect("paths resolved").config
    }

    fn model_ids(&self) -> Vec<String> {
        vec![
            self.selection
                .as_ref()
                .expect("model resolved")
                .model
                .clone(),
        ]
    }

    fn model_check_hint(&self) -> &'static str {
        "pass a different model with `--model`, or upgrade tcamp when the curated catalog changes"
    }

    fn precheck_write(&self, args: &HarnessArgs) -> Result<(), TcampError> {
        let paths = self.paths.as_ref().expect("paths resolved");
        let existing = config::read_target(&paths.config)?;
        let manifest = config::manifest::Manifest::load()?;
        let key = existing.resolved.path.display().to_string();
        kimi::inspect_config(
            existing.contents.as_deref(),
            &paths.config,
            manifest.targets.get(&key),
            args.force,
        )?;
        Ok(())
    }

    fn desired<'a>(&'a self, base_url: &'a str) -> Box<config::engine::DesiredFn<'a>> {
        let target = self.primary_target().to_path_buf();
        Box::new(move |existing: &config::TargetContents| {
            kimi::merge_config(existing.contents.as_deref(), &target, base_url)
        })
    }

    fn inspect<'a>(&'a self, force: bool) -> Box<config::engine::InspectFn<'a>> {
        let inspect_target = self.primary_target().to_path_buf();
        Box::new(
            move |existing: &config::TargetContents,
                  entry: Option<&config::manifest::ManifestEntry>|
                  -> Result<config::engine::Inspection, TcampError> {
                kimi::inspect_config(existing.contents.as_deref(), &inspect_target, entry, force)
            },
        )
    }

    fn launch(
        &self,
        launch_binary: Option<&std::path::Path>,
        args: &HarnessArgs,
        connection: &ConnectionContext,
    ) -> Result<(), TcampError> {
        let binary = launch_binary.expect("the launch binary was resolved");
        let selection = self.selection.as_ref().expect("model resolved");
        let api_key = credentials::require_launch_key(&connection.base_url)?;
        let argv = kimi::launch_args(selection, &args.harness_args);
        let environment = kimi::launch_environment(&api_key);
        eprintln!("Launching kimi ...");
        harness::launch::exec(Harness::Kimi, binary, &argv, &environment)
    }
}

/// dsh owns a single cordis.patch.yml inside the harness profile dsh itself
/// generated; tcamp converges two managed entries into it and is experimental.
#[derive(Default)]
struct DshFlow {
    paths: Option<dsh::Paths>,
    selection: Option<dsh::ModelSelection>,
    binary: Option<PathBuf>,
    /// Set once tcamp had dsh generate the harness profile in this run: the
    /// converge-time ownership inspection must then skip the unowned-profile
    /// conflict, because the fresh skeleton looks exactly like one.
    skeleton_generated: bool,
    /// The patch lock held across the skeleton generation and the converge
    /// write, so a concurrent fresh run waits instead of invoking dsh's
    /// template command on the same still-missing directory.
    skeleton_lock: Option<config::lock::LockGuard>,
}

impl DshFlow {
    /// The dsh skeleton only ever runs against a missing profile directory.
    fn profile_missing(&self) -> bool {
        !self
            .paths
            .as_ref()
            .expect("paths resolved")
            .profile
            .is_dir()
    }
}

impl ConfigureFlow for DshFlow {
    fn harness(&self) -> Harness {
        Harness::Dsh
    }

    fn resolve_model(&mut self, explicit: Option<&str>) -> Result<(), TcampError> {
        self.selection = Some(dsh::resolve_model(explicit)?);
        Ok(())
    }

    fn resolve_paths(&mut self) -> Result<(), TcampError> {
        self.paths = Some(dsh::paths()?);
        Ok(())
    }

    fn primary_target(&self) -> &std::path::Path {
        &self.paths.as_ref().expect("paths resolved").patch
    }

    fn model_ids(&self) -> Vec<String> {
        vec![
            self.selection
                .as_ref()
                .expect("model resolved")
                .model
                .clone(),
        ]
    }

    fn model_check_hint(&self) -> &'static str {
        "pass a different model with `--model`, or upgrade tcamp when the curated catalog changes"
    }

    /// The dsh credential store wins over the launch environment, so it is
    /// probed before anything is written: a `TOKENCAMP_API_KEY` ref blocks
    /// the launch (`--force` does not bypass it) and downgrades to a warning
    /// for `--no-launch` / `--dry-run`, which still write and plan.
    fn check_shadowing(
        &self,
        args: &HarnessArgs,
        warnings: &mut Vec<Warning>,
    ) -> Result<(), TcampError> {
        let credentials = self
            .paths
            .as_ref()
            .expect("paths resolved")
            .credentials
            .clone();
        let shadowing = dsh::inspect_shadowing(&credentials);
        if args.dry_run || args.no_launch {
            if let Some(warning) = shadowing.warning(&credentials) {
                warnings.push(warning);
            }
        } else if let Some(error) = shadowing.error(&credentials) {
            return Err(error);
        }
        Ok(())
    }

    fn launch_gates(&mut self, warnings: &mut Vec<Warning>) -> Result<(), TcampError> {
        let paths = self.paths.as_ref().expect("paths resolved");
        let binary = dsh::require_binary(paths)?;
        dsh::check_node()?;
        if let Some(warning) = dsh::version_warning(&binary) {
            warnings.push(warning);
        }
        self.binary = Some(binary);
        Ok(())
    }

    fn runs_launch_gates(&self, args: &HarnessArgs) -> bool {
        // A launch, or a skeleton generation: both call dsh, so both need
        // the binary, the Node floor, and the version whitelist first.
        !args.no_launch || self.profile_missing()
    }

    fn prepare_skeleton(
        &mut self,
        args: &HarnessArgs,
        json: bool,
        warnings: &mut Vec<Warning>,
    ) -> Result<Vec<ChangeReport>, TcampError> {
        let paths = self.paths.as_ref().expect("paths resolved").clone();
        if !self.profile_missing() {
            return Ok(Vec::new());
        }
        if args.dry_run {
            if !json {
                eprintln!(
                    "Harness profile: {} (would be created by dsh)",
                    paths.profile.display()
                );
            }
            return Ok(vec![ChangeReport {
                path: paths.profile.display().to_string(),
                action: "skeleton",
                diff: String::new(),
            }]);
        }
        // Two fresh runs would both see the missing directory and invoke
        // dsh's template command, and dsh itself fails the loser. Take the
        // patch lock before the re-check and keep it through converge: the
        // loser waits here, then observes the winner's manifest entry
        // instead of an unowned profile.
        let lock_target = config::resolve_target(&paths.patch)?.path;
        let guard = config::lock::acquire(self.harness().id(), &lock_target)?;
        if !self.profile_missing() {
            self.skeleton_lock = Some(guard);
            return Ok(Vec::new());
        }
        // The launch gates are forced whenever the profile is missing, so
        // the binary they resolved is already in hand here; probing PATH a
        // second time would only repeat their answer.
        let binary = self
            .binary
            .clone()
            .expect("the launch gates resolved the dsh binary before the skeleton runs");
        dsh::generate_skeleton(&paths, &binary, warnings)?;
        self.skeleton_generated = true;
        self.skeleton_lock = Some(guard);
        Ok(Vec::new())
    }

    fn take_converge_lock(&mut self) -> Option<config::lock::LockGuard> {
        self.skeleton_lock.take()
    }

    fn precheck_write(&self, args: &HarnessArgs) -> Result<(), TcampError> {
        let paths = self.paths.as_ref().expect("paths resolved");
        let existing = config::read_target(&paths.patch)?;
        let manifest = config::manifest::Manifest::load()?;
        let key = existing.resolved.path.display().to_string();
        let model = &self.selection.as_ref().expect("model resolved").model;
        dsh::inspect_models(
            existing.contents.as_deref(),
            paths,
            manifest.targets.get(&key),
            args.force,
            model,
            self.skeleton_generated,
        )?;
        Ok(())
    }

    fn desired<'a>(&'a self, base_url: &'a str) -> Box<config::engine::DesiredFn<'a>> {
        let patch_target = self.primary_target().to_path_buf();
        let model = self
            .selection
            .as_ref()
            .expect("model resolved")
            .model
            .clone();
        Box::new(move |existing: &config::TargetContents| {
            dsh::merge_patch(
                existing.contents.as_deref(),
                &patch_target,
                base_url,
                &model,
            )
        })
    }

    fn inspect<'a>(&'a self, force: bool) -> Box<config::engine::InspectFn<'a>> {
        let paths = self.paths.as_ref().expect("paths resolved").clone();
        let model = self
            .selection
            .as_ref()
            .expect("model resolved")
            .model
            .clone();
        let fresh_skeleton = self.skeleton_generated;
        Box::new(
            move |existing: &config::TargetContents,
                  entry: Option<&config::manifest::ManifestEntry>|
                  -> Result<config::engine::Inspection, TcampError> {
                dsh::inspect_models(
                    existing.contents.as_deref(),
                    &paths,
                    entry,
                    force,
                    &model,
                    fresh_skeleton,
                )
            },
        )
    }

    fn before_launch(
        &mut self,
        _warnings: &mut Vec<Warning>,
    ) -> Result<Option<PathBuf>, TcampError> {
        // The launch gates already resolved the binary and ran the dsh /
        // Node / version checks.
        Ok(self.binary.clone())
    }

    fn launch(
        &self,
        launch_binary: Option<&std::path::Path>,
        args: &HarnessArgs,
        connection: &ConnectionContext,
    ) -> Result<(), TcampError> {
        let binary = launch_binary.expect("the launch binary was resolved");
        let api_key = credentials::require_launch_key(&connection.base_url)?;
        eprintln!("{}", dsh::experimental_note());
        eprintln!("Launching dsh ...");
        let argv = dsh::launch_args(&args.harness_args);
        let environment = dsh::launch_environment(&api_key);
        harness::launch::exec(Harness::Dsh, binary, &argv, &environment)
    }
}

fn print_login_report(report: LoginReport, json: bool) -> Result<(), TcampError> {
    if json {
        return output::print_json(&SuccessReport {
            ok: true,
            base_url: Some(report.base_url),
            key: Some(KeyReport {
                masked: report.masked_key,
                source: report.source.as_str(),
                verified: report.verified_at.is_some(),
                verified_at: report.verified_at,
            }),
            harnesses: BTreeMap::new(),
            warnings: warning_reports(&report.warnings),
        });
    }

    if report.source == KeySource::Env {
        eprintln!("Using API key from TOKENCAMP_API_KEY");
    }
    println!("Saved API key: {}", report.masked_key);
    println!("Base URL: {}", report.base_url);
    if let Some(verified_at) = &report.verified_at {
        println!("Verified at: {verified_at}");
    }
    print_warnings(&report.warnings);
    Ok(())
}

fn print_logout_report(report: LogoutReport, json: bool) -> Result<(), TcampError> {
    if json {
        return output::print_json(&SuccessReport {
            ok: true,
            base_url: report.base_url,
            key: None,
            harnesses: BTreeMap::new(),
            warnings: warning_reports(&report.warnings),
        });
    }

    if report.all {
        if report.removed.is_empty() {
            println!("No stored credentials.");
        } else {
            println!("Removed all stored credentials.");
        }
    } else if let Some(base_url) = &report.base_url {
        if report.removed.contains(base_url) {
            println!("Removed credential for {base_url}.");
        } else {
            println!("No credential found for {base_url}.");
        }
    } else {
        println!("No active connection.");
    }
    print_warnings(&report.warnings);
    Ok(())
}

#[derive(Serialize)]
struct StatusReport {
    ok: bool,
    base_url: String,
    key: Option<KeyReport>,
    credentials: String,
    harnesses: BTreeMap<String, HarnessStatusReport>,
    warnings: Vec<WarningReport>,
}

#[derive(Serialize)]
struct HarnessStatusReport {
    installed: bool,
    configured: bool,
    target: String,
    conflict: bool,
    experimental: bool,
}

fn print_status_report(report: status::Snapshot, json: bool) -> Result<(), TcampError> {
    let key = key_report(
        report.connection.masked_key.clone(),
        report.connection.source,
        report.connection.verified_at.clone(),
    );
    let harnesses: BTreeMap<String, HarnessStatusReport> = report
        .harnesses
        .iter()
        .map(|(name, status)| {
            (
                (*name).to_string(),
                HarnessStatusReport {
                    installed: status.installed,
                    configured: status.configured,
                    target: status.target.display().to_string(),
                    conflict: status.conflict,
                    experimental: status.experimental,
                },
            )
        })
        .collect();

    if json {
        return output::print_json(&StatusReport {
            ok: true,
            base_url: report.connection.base_url,
            key,
            credentials: report.connection.credentials_path.display().to_string(),
            harnesses,
            warnings: warning_reports(&report.warnings),
        });
    }

    println!("Base URL: {}", report.connection.base_url);
    match &key {
        Some(key) => println!("API key: {} (source: {})", key.masked, key.source),
        None => println!("API key: none"),
    }
    if let Some(verified_at) = &report.connection.verified_at {
        println!("Verified at: {verified_at}");
    }
    println!(
        "Credentials: {}",
        report.connection.credentials_path.display()
    );
    println!();
    println!("Harness  Installed  Configured  Conflict  Stability  Target");
    for (name, status) in &report.harnesses {
        println!(
            "{:<8} {:<10} {:<11} {:<9} {:<12} {}",
            name,
            yes_no(status.installed),
            yes_no(status.configured),
            yes_no(status.conflict),
            stability(status),
            status.target.display()
        );
    }
    print_warnings(&report.warnings);
    Ok(())
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn stability(status: &status::HarnessStatus) -> &'static str {
    if status.experimental {
        "experimental"
    } else {
        "stable"
    }
}

fn print_warnings(warnings: &[Warning]) {
    for warning in warnings {
        eprintln!("warning: {} [{}]", warning.message, warning.code);
    }
}
