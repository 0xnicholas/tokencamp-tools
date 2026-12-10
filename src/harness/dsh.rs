use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use yaml_rust2::Yaml;
use yaml_rust2::YamlEmitter;
use yaml_rust2::YamlLoader;

use crate::config::engine::Inspection;
use crate::config::manifest::ManifestEntry;
use crate::errors::TcampError;
use crate::harness::api_base;
use crate::harness::launch;
use crate::models;
use crate::warnings::Warning;

pub const HARNESS_ID: &str = "dsh";
pub const PROVIDER_ID: &str = "tokencamp";
pub const PROFILE_NAME: &str = "tokencamp";
/// dsh has no numeric version floor; gating compares `dsh --version` against
/// [`VERIFIED_VERSIONS`] as whole strings. This constant is display-only.
pub const MIN_VERSION: &str = "0.2.2-rc.1";
pub const VERIFIED_VERSIONS: &[&str] = &["0.2.2-rc.1"];
pub const NODE_FLOOR_LABEL: &str = "24.9.0";
pub const NODE_HINT: &str =
    "install Node.js 24.9 or newer (https://nodejs.org) and make sure it is first on PATH";
pub const LLM_ENTRY_ID: &str = "llm-pi-ai";
pub const DEFAULT_MODEL_ENTRY_ID: &str = "agent-default-model";
/// The two entries tcamp owns in every patch, in canonical order.
const OWNED_ENTRY_IDS: [&str; 2] = [LLM_ENTRY_ID, DEFAULT_MODEL_ENTRY_ID];
pub const DEFAULT_MODEL: &str = models::DEEPSEEK_FLASH_MODEL;
const API_KEY_ENV: &str = "TOKENCAMP_API_KEY";
const PROFILE_BUNDLES: [&str; 2] = ["@deepseek-ai/dsh-base", "@deepseek-ai/dsh-web-app"];

const MODEL_NAMES: [(&str, &str); 6] = [
    (models::DEFAULT_MAIN_MODEL, "GLM 5.3"),
    (models::OPUS_MODEL, "DeepSeek V4 Pro"),
    (models::HAIKU_MODEL, "GLM 5.3 Flash"),
    (models::KIMI_MODEL, "Kimi K2.7 Code"),
    ("tokencamp/auto", "Tokencamp Auto"),
    (models::DEEPSEEK_FLASH_MODEL, "DeepSeek V4.1 Flash"),
];

#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub profile: PathBuf,
    pub patch: PathBuf,
    pub package_json: PathBuf,
    pub credentials: PathBuf,
}

pub fn paths() -> Result<Paths, TcampError> {
    let home = env::var_os("DSH_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".dsh")))
        .ok_or_else(|| {
            TcampError::config_unreadable(
                "cannot determine the dsh home directory (checked DSH_HOME and HOME)",
                "set HOME or DSH_HOME and try again",
            )
        })?;
    let profile = home.join("profiles").join(PROFILE_NAME);
    Ok(Paths {
        credentials: home.join(".credentials.yaml"),
        home,
        profile: profile.clone(),
        patch: profile.join("cordis.patch.yml"),
        package_json: profile.join("package.json"),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSelection {
    pub model: String,
}

pub fn resolve_model(explicit: Option<&str>) -> Result<ModelSelection, TcampError> {
    let explicit = explicit.map(str::trim).map(str::to_string);
    let from_env = env::var("TOKENCAMP_MODEL")
        .ok()
        .map(|model| model.trim().to_string())
        .filter(|model| !model.is_empty());

    match explicit.or(from_env) {
        None => Ok(ModelSelection {
            model: DEFAULT_MODEL.to_string(),
        }),
        Some(input) => {
            // dsh has no alias concept: only the 6 canonical catalog ids pass.
            if models::catalog_model(&input).is_none() {
                return Err(TcampError::usage(
                    format!("{input:?} is not a model exposed by the dsh adapter"),
                    format!("use one of: {}", exposed_ids().join(", ")),
                ));
            }
            Ok(ModelSelection { model: input })
        }
    }
}

pub fn exposed_ids() -> Vec<&'static str> {
    models::EXPOSED_MODELS
        .iter()
        .map(|model| model.id)
        .collect()
}

pub fn verified_list() -> String {
    VERIFIED_VERSIONS.join(", ")
}

pub fn experimental_note() -> String {
    format!(
        "note: dsh support is experimental and verified with dsh {} only",
        verified_list()
    )
}

/// A launcher flag that reselects or resets the harness profile. Both the
/// space-separated and `--flag=value` spellings must be caught: dsh parses
/// the latter as the same option and `--from-default-profile=web` rewrites
/// the profile just like the spaced form.
fn is_reserved_profile_flag(argument: &str) -> bool {
    argument == "--profile"
        || argument == "--from-default-profile"
        || argument.starts_with("--profile=")
        || argument.starts_with("--from-default-profile=")
}

pub fn guard_passthrough(args: &[OsString]) -> Result<(), TcampError> {
    let reserved = args
        .iter()
        .filter_map(|argument| argument.to_str())
        .any(is_reserved_profile_flag);
    if reserved {
        return Err(TcampError::usage(
            "--profile and --from-default-profile cannot be passed through to dsh",
            "tcamp always selects the tokencamp harness profile; pass app arguments such as --no-open after --",
        ));
    }
    Ok(())
}

pub fn launch_args(passthrough: &[OsString]) -> Vec<OsString> {
    let mut args = vec![OsString::from("--profile"), OsString::from(PROFILE_NAME)];
    args.extend(passthrough.iter().cloned());
    args
}

pub fn launch_environment(api_key: &str) -> Vec<(String, String)> {
    vec![(API_KEY_ENV.to_string(), api_key.to_string())]
}

/// The argv that makes dsh materialize the harness profile skeleton from its
/// web template: exit 0, no Web UI, no network, no dependency installs, and
/// the four generated files under the profile directory.
pub const SKELETON_ARGS: [&str; 5] = [
    "--profile",
    PROFILE_NAME,
    "--from-default-profile",
    "web",
    "--dump-config",
];

/// The same command as a user-runnable string, quoted verbatim in the hint
/// when the skeleton command fails.
pub fn skeleton_command() -> String {
    format!("dsh {}", SKELETON_ARGS.join(" "))
}

/// Generate the harness profile skeleton by running dsh's web template dump.
/// Only ever called when the profile directory is missing: the command
/// silently wipes an existing directory. dsh's output is captured, so its
/// stderr never reaches the user; a failure becomes tcamp's own `io` error
/// with the exit code and the manually runnable command.
pub fn generate_skeleton(
    paths: &Paths,
    binary: &Path,
    warnings: &mut Vec<Warning>,
) -> Result<(), TcampError> {
    let hint = format!("run '{}' manually to see the error", skeleton_command(),);
    let output = Command::new(binary)
        .args(SKELETON_ARGS)
        .output()
        .map_err(|error| {
            TcampError::io(
                format!(
                    "dsh failed to create the harness profile {}: {error}",
                    paths.profile.display()
                ),
                hint.clone(),
            )
        })?;
    if !output.status.success() {
        let status = match output.status.code() {
            Some(code) => format!("exit status {code}"),
            None => "exit status unknown (terminated by a signal)".to_string(),
        };
        return Err(TcampError::io(
            format!(
                "dsh failed to create the harness profile {} ({status})",
                paths.profile.display()
            ),
            hint,
        ));
    }

    // A manifest entry for a vanished profile means the user deleted it
    // behind tcamp's back; the skeleton run just recreated it.
    if crate::config::manifest::is_managed(&paths.patch)? {
        warnings.push(Warning::new(
            "profile_recreated",
            format!(
                "the dsh harness profile {} was missing; it was recreated from the web template",
                paths.profile.display()
            ),
        ));
    }
    Ok(())
}

pub fn require_binary(paths: &Paths) -> Result<PathBuf, TcampError> {
    launch::binary_on_path(HARNESS_ID).ok_or_else(|| {
        let mut hint = format!(
            "install dsh (npm install -g @deepseek-ai/dsh@{}; requires Node.js {NODE_FLOOR_LABEL} or newer; see https://github.com/deepseek-ai/deepseek-harness)",
            latest_verified()
        );
        if paths.profile.is_dir() {
            hint.push_str(", or re-run with --no-launch to update cordis.patch.yml only");
        }
        TcampError::harness_not_found("dsh is not installed or not on PATH", hint)
    })
}

fn latest_verified() -> &'static str {
    VERIFIED_VERSIONS.last().copied().unwrap_or(MIN_VERSION)
}

/// The outcome of probing `node --version` on PATH; the launch gate and the
/// doctor check render it with their own severities.
pub enum NodeProbe {
    Missing,
    /// `node --version` failed, exited non-zero, or printed no version.
    Unusable(String),
    Below(String),
    Ok(String),
}

pub fn probe_node() -> NodeProbe {
    let Some(binary) = launch::binary_on_path("node") else {
        return NodeProbe::Missing;
    };
    let floor = launch::parse_version(NODE_FLOOR_LABEL).expect("the Node floor is valid semver");
    let output = match Command::new(&binary).arg("--version").output() {
        Ok(output) if output.status.success() => output,
        _ => return NodeProbe::Unusable(String::new()),
    };
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    match launch::parse_version(&raw) {
        Some(version) if version >= floor => NodeProbe::Ok(launch::render_version(version)),
        Some(version) => NodeProbe::Below(launch::render_version(version)),
        None => NodeProbe::Unusable(raw),
    }
}

/// The honest diagnosis for [`NodeProbe::Unusable`]: `node --version` broke
/// or its output is not a version — a different failure mode from an old
/// Node, so it must not be phrased as "below the floor". Shared by the
/// launch gate and the doctor check, which apply their own severities.
pub fn unusable_node_detail(raw: &str) -> String {
    if raw.is_empty() {
        "`node --version` failed or printed no usable version".to_string()
    } else {
        format!("`node --version` printed {raw:?}, which is not a usable version")
    }
}

/// The first `node` on PATH must exist and be at or above the floor; dsh
/// itself does not check Node and silently no-ops below it.
pub fn check_node() -> Result<(), TcampError> {
    let below = |found: &str| {
        TcampError::harness_not_found(
            format!("node {NODE_FLOOR_LABEL} or newer is required to run dsh (found {found})"),
            NODE_HINT,
        )
    };
    match probe_node() {
        NodeProbe::Ok(_) => Ok(()),
        NodeProbe::Missing => Err(TcampError::harness_not_found(
            "node is required to run dsh but was not found on PATH",
            NODE_HINT,
        )),
        NodeProbe::Below(found) => Err(below(&found)),
        NodeProbe::Unusable(found) => Err(TcampError::harness_not_found(
            format!(
                "{}; node {NODE_FLOOR_LABEL} or newer is required to run dsh",
                unusable_node_detail(&found)
            ),
            NODE_HINT,
        )),
    }
}

/// The outcome of probing `dsh --version`; the whitelist comparison is the
/// whole trimmed stdout string, so any non-empty output is judged against it.
pub enum VersionProbe {
    /// The probe could not run, exited non-zero, or printed nothing.
    Unavailable,
    Verified(String),
    Unverified(String),
}

pub fn probe_version(binary: &Path) -> VersionProbe {
    let output = match Command::new(binary).arg("--version").output() {
        Ok(output) if output.status.success() => output,
        _ => return VersionProbe::Unavailable,
    };
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        return VersionProbe::Unavailable;
    }
    if VERIFIED_VERSIONS.contains(&version.as_str()) {
        VersionProbe::Verified(version)
    } else {
        VersionProbe::Unverified(version)
    }
}

/// Whole-string whitelist warning; an unavailable version continues silently.
pub fn version_warning(binary: &Path) -> Option<Warning> {
    match probe_version(binary) {
        VersionProbe::Verified(_) | VersionProbe::Unavailable => None,
        VersionProbe::Unverified(version) => Some(Warning::new(
            "harness_version",
            format!(
                "dsh {version} is not a verified version ({}); the launch will continue",
                verified_list()
            ),
        )),
    }
}

/// The outcome of reading the dsh credential store
/// (`$DSH_HOME/.credentials.yaml`) for a ref that would shadow the tcamp
/// launch credential. dsh resolves this store ahead of the launch
/// environment, so a stored `TOKENCAMP_API_KEY` ref silently overrides the
/// key tcamp injects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shadowing {
    /// The store is absent or carries no shadowing ref.
    Clear,
    /// The store defines a `TOKENCAMP_API_KEY` ref — a key of the `refs:`
    /// mapping or a top-level key of the old flat layout. Only key names are
    /// read, compared exactly against `apiKeyEnv`; values are never used.
    Conflict,
    /// The store exists but tcamp cannot rule out a shadowing ref: the file
    /// is unreadable, not valid YAML, or not the expected mapping shape. The
    /// detail never quotes file contents.
    Unreadable(String),
}

impl Shadowing {
    /// The launch-path error per the §16 message table; `None` when nothing
    /// shadows and `--force` is accepted by the caller but never bypasses
    /// this error.
    pub fn error(&self, credentials: &Path) -> Option<TcampError> {
        match self {
            Self::Clear => None,
            Self::Conflict => Some(TcampError::config_conflict(
                format!(
                    "the dsh credential store {} defines {API_KEY_ENV}, which would shadow the tcamp launch credential",
                    credentials.display()
                ),
                "remove the stored ref from the dsh credential store, or launch dsh directly; --force does not bypass shadowing",
            )),
            Self::Unreadable(detail) => Some(TcampError::config_unreadable(
                format!(
                    "cannot read the dsh credential store {}: {detail}",
                    credentials.display()
                ),
                "fix the file (chmod 600, valid YAML) or remove it, then re-run",
            )),
        }
    }

    /// The `--no-launch` / `--dry-run` warning; `None` when nothing shadows.
    pub fn warning(&self, credentials: &Path) -> Option<Warning> {
        match self {
            Self::Clear => None,
            Self::Conflict => Some(Warning::new(
                "shadowing_conflict",
                format!(
                    "the dsh credential store {} defines {API_KEY_ENV}, which would shadow a tcamp launch credential; the configuration was written anyway",
                    credentials.display()
                ),
            )),
            Self::Unreadable(detail) => Some(Warning::new(
                "shadowing_unreadable",
                format!(
                    "cannot read the dsh credential store {}: {detail}",
                    credentials.display()
                ),
            )),
        }
    }
}

/// Read the credential store's key names only. Values are never extracted
/// into any message; a store tcamp cannot interpret as its expected mapping
/// shape counts as unreadable rather than clear, so shadowing can never be
/// silently ruled out.
pub fn inspect_shadowing(credentials: &Path) -> Shadowing {
    let contents = match fs::read(credentials) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Shadowing::Clear,
        Err(error) => return Shadowing::Unreadable(error.to_string()),
    };
    let text = match std::str::from_utf8(&contents) {
        Ok(text) => text,
        Err(error) => {
            return Shadowing::Unreadable(format!("the file is not valid UTF-8 ({error})"));
        }
    };
    let documents = match YamlLoader::load_from_str(text) {
        Ok(documents) => documents,
        Err(error) => {
            return Shadowing::Unreadable(format!("the file is not valid YAML ({error})"));
        }
    };
    let Some(document) = documents.first() else {
        // An empty (or blank) store carries no refs.
        return Shadowing::Clear;
    };
    if documents.len() > 1 {
        return Shadowing::Unreadable(format!(
            "the file contains {} YAML documents",
            documents.len()
        ));
    }
    let Some(store) = document.as_hash() else {
        if document == &Yaml::Null {
            return Shadowing::Clear;
        }
        return Shadowing::Unreadable("the file is not a YAML mapping".to_string());
    };

    // Current layout: ref names live under `refs:`.
    if let Some(refs) = store.get(&Yaml::String("refs".to_string())) {
        let Some(refs) = refs.as_hash() else {
            return Shadowing::Unreadable("the refs section is not a mapping".to_string());
        };
        if refs.keys().any(is_shadowing_ref) {
            return Shadowing::Conflict;
        }
    }
    // Old flat layout: every top-level key is a ref name. The structural
    // keys (`version` / `records` / `refs`) can never spell the apiKeyEnv
    // name, so the plain scan needs no exclusions.
    if store.keys().any(is_shadowing_ref) {
        return Shadowing::Conflict;
    }
    Shadowing::Clear
}

/// The exact `apiKeyEnv` name; tcamp invents no private ref name and never
/// reads the value stored under it.
fn is_shadowing_ref(key: &Yaml) -> bool {
    key.as_str() == Some(API_KEY_ENV)
}

#[derive(Debug, Clone, Copy)]
pub struct Ownership {
    pub adopted: bool,
}

/// Whether tcamp owns the patch through the manifest's provider entry.
fn owned_entry(entry: Option<&ManifestEntry>) -> bool {
    entry
        .and_then(|entry| entry.provider_entry.as_deref())
        .is_some_and(|provider| provider == PROVIDER_ID)
}

/// Decode non-blank patch bytes; blank or missing files read as `None`.
fn decode_patch<'a>(
    contents: Option<&'a [u8]>,
    path: &Path,
) -> Result<Option<&'a str>, TcampError> {
    let Some(contents) = contents else {
        return Ok(None);
    };
    if contents.iter().all(u8::is_ascii_whitespace) {
        return Ok(None);
    }
    let text = std::str::from_utf8(contents).map_err(|error| {
        crate::config::fs::unreadable(path, format!("the file is not valid UTF-8 ({error})"))
    })?;
    Ok(Some(text))
}

/// Ownership preflight for an existing harness profile: the patch must parse,
/// unowned profiles conflict unless `--force` adopts them, and adoption
/// requires the web harness profile bundles.
pub fn check_ownership(
    paths: &Paths,
    patch_contents: Option<&[u8]>,
    entry: Option<&ManifestEntry>,
    force: bool,
) -> Result<Ownership, TcampError> {
    if !paths.profile.is_dir() {
        return Ok(Ownership { adopted: false });
    }
    if let Some(text) = decode_patch(patch_contents, &paths.patch)? {
        load_patch(text, &paths.patch)?;
    }

    if owned_entry(entry) {
        return Ok(Ownership { adopted: false });
    }
    if !force {
        return Err(unowned_conflict(&paths.profile));
    }
    check_web_profile(paths)?;
    Ok(Ownership { adopted: true })
}

pub fn unowned_conflict(profile: &Path) -> TcampError {
    TcampError::config_conflict(
        format!(
            "the dsh harness profile {} exists but is not managed by tcamp",
            profile.display()
        ),
        "re-run with --force to back up cordis.patch.yml and add the tokencamp entries; tcamp never edits an unowned harness profile without confirmation",
    )
}

fn check_web_profile(paths: &Paths) -> Result<(), TcampError> {
    let bundles = read_bundles(&paths.package_json);
    let satisfied = bundles.as_ref().is_some_and(|list| {
        PROFILE_BUNDLES
            .iter()
            .all(|bundle| list.iter().any(|item| item.as_str() == *bundle))
    });
    if satisfied {
        return Ok(());
    }
    Err(TcampError::config_conflict(
        format!(
            "the dsh harness profile {} is not a web harness profile (bundles: {}); tcamp dsh supports the web harness profile only",
            paths.profile.display(),
            bundles.unwrap_or_default().join(", ")
        ),
        "remove or rename the harness profile and re-run, or manage it manually",
    ))
}

fn read_bundles(path: &Path) -> Option<Vec<String>> {
    let contents = fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&contents).ok()?;
    let bundles = value
        .get("dsh")?
        .get("profile")?
        .get("bundles")?
        .as_array()?;
    Some(
        bundles
            .iter()
            .filter_map(|bundle| bundle.as_str().map(str::to_string))
            .collect(),
    )
}

fn patch_error(path: &Path) -> TcampError {
    TcampError::config_unreadable(
        format!(
            "cordis.patch.yml at {} is not valid YAML or not a patch list",
            path.display()
        ),
        "fix or remove the file, then re-run",
    )
}

/// Parse a patch document and require a single top-level sequence.
fn load_patch(text: &str, path: &Path) -> Result<Vec<Yaml>, TcampError> {
    let documents = YamlLoader::load_from_str(text).map_err(|_| patch_error(path))?;
    if documents.len() != 1 {
        return Err(patch_error(path));
    }
    match &documents[0] {
        Yaml::Array(entries) => Ok(entries.clone()),
        _ => Err(patch_error(path)),
    }
}

pub fn inspect_models(
    existing: Option<&[u8]>,
    paths: &Paths,
    entry: Option<&ManifestEntry>,
    force: bool,
    model: &str,
    fresh_skeleton: bool,
) -> Result<Inspection, TcampError> {
    let ownership = if fresh_skeleton {
        // tcamp had dsh generate this profile moments ago; the ownership
        // preflight would misread it as an unowned user profile.
        Ownership { adopted: false }
    } else {
        check_ownership(paths, existing, entry, force)?
    };

    let mut warnings = Vec::new();
    if let Some(text) = decode_patch(existing, &paths.patch)? {
        let parsed = load_patch(text, &paths.patch)?;
        if !parsed.is_empty() {
            // The regeneration fallback runs for any parseable patch, owned
            // or being adopted: it re-emits the whole file and drops
            // comments, so the warning must fire wherever it will run.
            if !layout_locates_entries(text, &parsed) {
                warnings.push(Warning::new(
                    "patch_reformatted",
                    "cordis.patch.yml is not in the expected layout; tcamp regenerated the whole file (backup kept)",
                ));
            }
            if owned_entry(entry) {
                // The file has drifted when it matches neither the state tcamp
                // last wrote (the recorded selection) nor the desired state of
                // this run: a connection switch or an explicit --model rewrites
                // silently, while an external edit warns.
                let baseline = entry
                    .and_then(|entry| entry.model_ids.first())
                    .cloned()
                    .unwrap_or_else(|| model.to_string());
                let drifted = semantic_drift(existing, &paths.patch, &baseline)?
                    && semantic_drift(existing, &paths.patch, model)?;
                if drifted {
                    warnings.push(Warning::new(
                        "config_drift",
                        "cordis.patch.yml was changed outside tcamp; the tokencamp entries were rewritten (backup kept)",
                    ));
                }
            }
        }
    }

    Ok(Inspection {
        // dsh carries its own spec wording for drift via `warnings`; the
        // engine's generic drift message stays reserved for the other
        // harnesses.
        drift: false,
        adopted: ownership.adopted,
        model_ids: vec![model.to_string()],
        provider_entry: Some(PROVIDER_ID.to_string()),
        defaults: BTreeMap::new(),
        warnings,
    })
}

pub fn inspect_status(
    existing: Option<&[u8]>,
    path: &Path,
    entry: Option<&ManifestEntry>,
) -> Result<crate::harness::StatusSnapshot, TcampError> {
    let Some(text) = decode_patch(existing, path)? else {
        return Ok(crate::harness::StatusSnapshot::default());
    };
    let parsed = load_patch(text, path)?;

    // configured requires the manifest entry and both managed entries
    // actually present in the (parseable) patch — the llm entry must still
    // carry the tokencamp provider config. An existing patch without that
    // combination is a conflict.
    let owned = owned_entry(entry);
    let llm_present = entry_by_id(&parsed, LLM_ENTRY_ID).is_some_and(carries_tokencamp_provider);
    let default_present = entry_by_id(&parsed, DEFAULT_MODEL_ENTRY_ID).is_some();
    let configured = owned && llm_present && default_present;
    Ok(crate::harness::StatusSnapshot {
        configured,
        conflict: !configured,
    })
}

/// Whether the parsed `llm-pi-ai` entry still carries the tokencamp provider
/// config that status counts as the configuration.
fn carries_tokencamp_provider(entry: &Yaml) -> bool {
    let Some(config) = entry
        .as_hash()
        .and_then(|hash| hash.get(&Yaml::String("config".to_string())))
    else {
        return false;
    };
    let Some(providers) = config
        .as_hash()
        .and_then(|hash| hash.get(&Yaml::String("providers".to_string())))
    else {
        return false;
    };
    providers
        .as_hash()
        .and_then(|hash| hash.get(&Yaml::String(PROVIDER_ID.to_string())))
        .is_some()
}

/// The uninstall plan for the dsh target: by default only the two managed
/// entries are stripped from `cordis.patch.yml` (the patch file, the
/// generated files and all user content stay); a drifted or unmanaged patch
/// is kept until `--force`, which deletes the whole harness profile directory
/// once [`check_force_delete`] passed.
pub fn plan_removal(
    path: &Path,
    existing: &crate::config::TargetContents,
    entry: Option<&ManifestEntry>,
    force: bool,
) -> Result<crate::uninstall::Removal, TcampError> {
    use crate::uninstall::{Action, Removal};

    let detail = "the tokencamp entries";
    let profile = path
        .parent()
        .map(Path::to_path_buf)
        .expect("the patch lives inside the harness profile");

    // `--force` deletes the whole harness profile directory; its contents
    // guard ran in the uninstall planner, so nothing here parses the patch.
    // The patch itself may already be gone while the directory survives.
    if force {
        if !profile.is_dir() {
            return Ok(Removal::nothing(
                detail,
                "the harness profile directory does not exist",
            ));
        }
        return Ok(Removal {
            action: Action::Delete,
            detail: "the harness profile directory".to_string(),
            reason: None,
            warning_code: None,
            contents: None,
            remove_entry: true,
            delete_path: Some(profile),
        });
    }

    let Some(contents) = existing.contents.as_deref() else {
        return Ok(Removal::nothing(detail, "cordis.patch.yml does not exist"));
    };

    // A blank patch carries none of tcamp's entries; blank bytes read as
    // `None` just like a missing file.
    let Some(text) = decode_patch(Some(contents), path)? else {
        return Ok(Removal::nothing(detail, "cordis.patch.yml is empty"));
    };
    let parsed = load_patch(text, path)?;
    let managed_present = OWNED_ENTRY_IDS
        .iter()
        .any(|id| entry_by_id(&parsed, id).is_some());
    if !managed_present {
        return Ok(Removal::nothing(
            detail,
            "cordis.patch.yml has no tokencamp entries",
        ));
    }

    // Without the manifest entry tcamp cannot tell its bytes from the user's:
    // the entries stay until --force deletes the directory they live in.
    let Some(entry) = entry.filter(|entry| owned_entry(Some(entry))) else {
        return Ok(Removal::keep(
            detail,
            "config_conflict",
            "cordis.patch.yml carries the tokencamp entries but is not recorded as managed by tcamp; re-run with --force to delete the harness profile directory",
        ));
    };

    // Drift is judged against the selection tcamp last wrote; uninstall has
    // no --model of its own, so only the recorded baseline counts.
    let baseline = entry
        .model_ids
        .first()
        .map(String::as_str)
        .unwrap_or(DEFAULT_MODEL);
    if semantic_drift(Some(contents), path, baseline)? {
        return Ok(Removal::keep(
            detail,
            "config_drift",
            "cordis.patch.yml was changed outside tcamp; re-run with --force to delete the harness profile directory",
        ));
    }

    let (desired, regenerated) = strip_managed_entries(contents, path)?;
    let mut removal = Removal::rewrite(detail, desired);
    if regenerated {
        removal.warning_code = Some("patch_reformatted");
        removal.reason = Some(
            "cordis.patch.yml is not in the expected layout; tcamp regenerated the whole file without the tokencamp entries (backup kept)"
                .to_string(),
        );
    }
    Ok(removal)
}

/// The four files dsh's web template generates inside a harness profile. A
/// `--force` uninstall may delete the directory only when these are the only
/// entries in it; every other entry (user files, `node_modules`,
/// `pnpm-lock.yaml`, ...) refuses the delete unchanged.
const GENERATED_FILES: [&str; 4] = [
    "package.json",
    "cordis.yml",
    "pnpm-workspace.yaml",
    "cordis.patch.yml",
];

/// The `--force` deletion guard: refuse with the foreign entry names when the
/// harness profile directory holds anything tcamp did not generate. A missing
/// directory has nothing to guard. Called before any planning so a refusal
/// leaves the harness profile completely untouched.
pub fn check_force_delete(profile: &Path) -> Result<(), TcampError> {
    let read_dir = match fs::read_dir(profile) {
        Ok(read_dir) => read_dir,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(TcampError::io(
                format!(
                    "failed to inspect the dsh harness profile {}: {error}",
                    profile.display()
                ),
                "check the directory permissions and try again",
            ));
        }
    };
    let mut foreign: Vec<String> = read_dir
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (!GENERATED_FILES.contains(&name.as_str())).then_some(name)
        })
        .collect();
    foreign.sort();
    if foreign.is_empty() {
        return Ok(());
    }
    Err(TcampError::config_conflict(
        format!(
            "the dsh harness profile {} contains files tcamp did not generate: {}; refusing to delete it",
            profile.display(),
            foreign.join(", ")
        ),
        "remove them yourself, or re-run without --force to remove only the tokencamp entries",
    ))
}

/// The patch with both managed entries removed and every other byte kept: the
/// inverse of [`merge_patch`]'s in-place replacement. Top-level items are
/// located line-wise in document order and spliced out from the bottom up;
/// the result is re-validated (still a patch list, managed ids gone, every
/// user entry semantically intact). A layout the splice cannot trust falls
/// back to regenerating the document without the managed entries; the boolean
/// says whether that happened so the caller can raise `patch_reformatted`.
fn strip_managed_entries(contents: &[u8], path: &Path) -> Result<(Vec<u8>, bool), TcampError> {
    let text = std::str::from_utf8(contents).map_err(|error| {
        crate::config::fs::unreadable(path, format!("the file is not valid UTF-8 ({error})"))
    })?;
    let parsed = load_patch(text, path)?;
    if let Some(spliced) = splice_out_managed_entries(text, &parsed, path)? {
        return Ok((spliced, false));
    }
    let regenerated = regenerate_without_managed_entries(&parsed, path)?;
    Ok((regenerated, true))
}

/// Remove the managed entries' byte ranges, keeping every other byte in
/// place. Returns `None` when the layout defeats the splice (line items and
/// parsed entries don't correspond, or verification fails); the caller then
/// regenerates instead.
fn splice_out_managed_entries(
    text: &str,
    parsed: &[Yaml],
    path: &Path,
) -> Result<Option<Vec<u8>>, TcampError> {
    let lines = document_lines(text);
    let items = locate_entries(&lines);
    if items.len() != parsed.len() {
        return Ok(None);
    }
    let ranges: Vec<(usize, usize)> = items
        .iter()
        .zip(parsed)
        .filter(|(_, entry)| entry_id_of(entry).is_some_and(|id| OWNED_ENTRY_IDS.contains(&id)))
        .map(|((start, _), _)| (*start, entry_range_end(&items, &lines, *start)))
        .collect();
    if ranges.is_empty() {
        return Ok(Some(text.as_bytes().to_vec()));
    }

    let mut output: Vec<String> = lines.iter().map(|line| (*line).to_string()).collect();
    for (start, end) in ranges.into_iter().rev() {
        output.splice(start..end, std::iter::empty());
    }
    let mut result = output.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    // A document left with only comments and blank lines is not a patch list
    // any more; dsh's own template shape (comments above `[]`) keeps it one.
    if output
        .iter()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with('#'))
    {
        let trimmed = result.trim();
        result = if trimmed.is_empty() {
            "[]\n".to_string()
        } else {
            format!("{trimmed}\n[]\n")
        };
    }

    let finished = finish_patch(&result, path)?;
    let survivors = load_patch(&result, path)?;
    let kept: Vec<&Yaml> = survivors
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .collect();
    let originals: Vec<&Yaml> = parsed
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .collect();
    if kept.len() != originals.len()
        || !kept
            .iter()
            .zip(&originals)
            .all(|(entry, original)| semantic_eq(entry, original))
    {
        // The splice touched something it should not have; regenerate from
        // the parsed document instead of trusting the byte ranges.
        return Ok(None);
    }
    Ok(Some(finished))
}

/// The whole-file regeneration fallback for the removal: every user entry is
/// re-emitted from the parsed document without the managed ones. Comments and
/// the original layout do not survive, which the `patch_reformatted` warning
/// and the pre-write backup cover.
fn regenerate_without_managed_entries(parsed: &[Yaml], path: &Path) -> Result<Vec<u8>, TcampError> {
    let others: Vec<Yaml> = parsed
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .cloned()
        .collect();
    let text = if others.is_empty() {
        "[]\n".to_string()
    } else {
        let mut text = emit_patch_fragment(&Yaml::Array(others.clone()), path)?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text
    };
    let bytes = finish_patch(&text, path)?;

    // The regenerated document must carry every user entry with its original
    // semantic content; a mismatch means the emitter corrupted something, so
    // tcamp refuses loudly instead of writing broken content.
    let surviving = load_patch(&text, path)?;
    let kept: Vec<&Yaml> = surviving
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .collect();
    if kept.len() != others.len()
        || !kept
            .iter()
            .zip(&others)
            .all(|(entry, original)| semantic_eq(entry, original))
    {
        return Err(TcampError::io(
            format!(
                "tcamp could not re-serialize the user entries of {}; this is a tcamp bug, please report it",
                path.display()
            ),
            "the file was not modified; the current entries are still in place",
        ));
    }
    Ok(bytes)
}

fn model_name(id: &str) -> String {
    MODEL_NAMES
        .iter()
        .find(|(model_id, _)| *model_id == id)
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| id.to_string())
}

fn is_vision_model(id: &str) -> bool {
    id == models::HAIKU_MODEL || id == models::DEEPSEEK_FLASH_MODEL
}

fn is_deepseek_model(id: &str) -> bool {
    id == models::OPUS_MODEL || id == models::DEEPSEEK_FLASH_MODEL
}

/// Converge the two managed entries into an existing patch by replacing the
/// bytes from each `- id: <entry>` to the next top-level item, keeping every
/// other byte (user entries, comments, layout) in place.
pub fn merge_patch(
    existing: Option<&[u8]>,
    path: &Path,
    base_url: &str,
    model: &str,
) -> Result<Vec<u8>, TcampError> {
    let Some(text) = decode_patch(existing, path)? else {
        return Ok(new_patch(base_url, model).into_bytes());
    };
    let parsed = load_patch(text, path)?;
    // An empty patch list (`[]`, dsh's template output) has nothing to
    // preserve: the entries become the whole document.
    if parsed.is_empty() {
        return Ok(new_patch(base_url, model).into_bytes());
    }
    // A layout the byte-range writer cannot trust (flow style, `id` not the
    // first key, duplicate managed entries) is regenerated whole.
    if !layout_locates_entries(text, &parsed) {
        return regenerate_patch(&parsed, path, base_url, model);
    }
    // Already converged (the config-editor's decorative `name:` keys and any
    // user entries elsewhere are not desired-state changes): not a single
    // byte of the file is rewritten.
    if entries_equal_desired(&parsed, base_url, model) {
        return Ok(existing.expect("decoded contents").to_vec());
    }

    let ends_with_newline = text.ends_with('\n');
    let lines = document_lines(text);

    let items = locate_entries(&lines);
    let ranges: Vec<(usize, usize)> = items
        .iter()
        .map(|(start, _)| (*start, entry_range_end(&items, &lines, *start)))
        .collect();

    let mut output: Vec<String> = lines.iter().map(|line| (*line).to_string()).collect();
    let mut missing = vec![LLM_ENTRY_ID, DEFAULT_MODEL_ENTRY_ID];
    // Replace located entries from the bottom up so earlier ranges stay valid.
    for (index, (_, entry_id)) in items.iter().enumerate().rev() {
        let Some(id) = entry_id else { continue };
        let desired = match *id {
            LLM_ENTRY_ID => llm_entry_lines(base_url),
            DEFAULT_MODEL_ENTRY_ID => default_model_entry_lines(model),
            _ => continue,
        };
        missing.retain(|candidate| *candidate != *id);
        let (range_start, range_end) = ranges[index];
        output.splice(range_start..range_end, desired);
    }
    for id in &missing {
        match *id {
            LLM_ENTRY_ID => output.extend(llm_entry_lines(base_url)),
            _ => output.extend(default_model_entry_lines(model)),
        }
    }

    let mut text = output.join("\n");
    if ends_with_newline || !missing.is_empty() {
        text.push('\n');
    }
    finish_patch(&text, path)
}

/// The document split into content lines: a trailing empty line from a final
/// newline is dropped so line indices address real content.
fn document_lines(text: &str) -> Vec<&str> {
    let ends_with_newline = text.ends_with('\n');
    let mut lines: Vec<&str> = text.split('\n').collect();
    if ends_with_newline && lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
}

/// Whether the two owned entries sit where the byte-range writer can find
/// them: block-style top-level items with `id` as the first key, at most one
/// each. Flow style, `id` not the first key, duplicate managed entries, or an
/// id line tcamp cannot cleanly read all force whole-file regeneration.
fn layout_locates_entries(text: &str, parsed: &[Yaml]) -> bool {
    let located = locate_entries(&document_lines(text));
    OWNED_ENTRY_IDS.into_iter().all(|id| {
        let parsed_count = parsed
            .iter()
            .filter(|entry| entry_id_of(entry) == Some(id))
            .count();
        let located_count = located
            .iter()
            .filter(|(_, found)| *found == Some(id))
            .count();
        parsed_count == located_count && parsed_count <= 1
    })
}

/// The whole-file regeneration fallback for patches tcamp cannot edit in
/// place: the two canonical entries first, then every other entry re-emitted
/// from the parsed document. User entries keep their semantic content;
/// comments and the original layout do not survive, which the
/// `patch_reformatted` warning and the backup cover.
fn regenerate_patch(
    parsed: &[Yaml],
    path: &Path,
    base_url: &str,
    model: &str,
) -> Result<Vec<u8>, TcampError> {
    let others: Vec<Yaml> = parsed
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .cloned()
        .collect();

    let mut text = new_patch(base_url, model);
    if !others.is_empty() {
        text.push_str(&emit_patch_fragment(&Yaml::Array(others.clone()), path)?);
        if !text.ends_with('\n') {
            text.push('\n');
        }
    }
    let bytes = finish_patch(&text, path)?;

    // The regenerated document must carry every user entry with its original
    // semantic content; a mismatch means the emitter corrupted something, so
    // tcamp refuses loudly instead of writing broken content.
    let surviving = load_patch(&text, path)?;
    let kept: Vec<&Yaml> = surviving
        .iter()
        .filter(|entry| entry_id_of(entry).is_none_or(|id| !OWNED_ENTRY_IDS.contains(&id)))
        .collect();
    if kept.len() != others.len()
        || !kept
            .iter()
            .zip(&others)
            .all(|(entry, original)| semantic_eq(entry, original))
    {
        return Err(TcampError::io(
            format!(
                "tcamp could not re-serialize the user entries of {}; this is a tcamp bug, please report it",
                path.display()
            ),
            "the file was not modified; the current entries are still in place",
        ));
    }
    Ok(bytes)
}

/// Re-serialize parsed YAML as block-style YAML; the emitter's `---` prolog
/// is dropped so the fragment concatenates cleanly.
fn emit_patch_fragment(value: &Yaml, path: &Path) -> Result<String, TcampError> {
    let mut output = String::new();
    let mut emitter = YamlEmitter::new(&mut output);
    emitter.dump(value).map_err(|error| {
        TcampError::io(
            format!(
                "tcamp could not re-serialize cordis.patch.yml at {}; this is a tcamp bug, please report it ({error})",
                path.display()
            ),
            "the file was not modified; the current entries are still in place",
        )
    })?;
    Ok(output
        .strip_prefix("---\n")
        .map(str::to_string)
        .unwrap_or(output))
}

/// The produced document must itself be a valid patch list; failure here
/// means a tcamp bug, so refuse loudly instead of writing a broken patch.
fn finish_patch(text: &str, path: &Path) -> Result<Vec<u8>, TcampError> {
    if load_patch(text, path).is_err() {
        return Err(TcampError::io(
            format!(
                "tcamp produced an invalid cordis.patch.yml for {}; this is a tcamp bug, please report it",
                path.display()
            ),
            "the file was not modified; the current entries are still in place",
        ));
    }
    Ok(text.as_bytes().to_vec())
}

/// Top-level list items: a line starting with `-` at column 0. Returns each
/// item's line index and, when `- id: <x>` is the item's first key, its id.
fn locate_entries<'a>(lines: &[&'a str]) -> Vec<(usize, Option<&'a str>)> {
    let mut items = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if is_top_level_item(line) {
            items.push((index, first_key_id(line)));
        }
    }
    items
}

fn is_top_level_item(line: &str) -> bool {
    match line.strip_prefix('-') {
        Some(rest) => rest.is_empty() || rest.starts_with([' ', '\t']),
        None => false,
    }
}

/// `- id: <x>` with `id` as the item's first key; quotes on the value are
/// tolerated. Entries whose first key is not `id`, or flow-style items, are
/// not located here; the whole-file regeneration fallback handles such
/// layouts.
fn first_key_id(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('-')?.trim_start();
    let value = rest.strip_prefix("id:")?;
    let value = value.trim();
    let unquoted = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
        });
    Some(unquoted.unwrap_or(value))
}

fn is_gap_line(line: &str) -> bool {
    line.trim().is_empty() || line.starts_with('#')
}

/// End of an entry's byte range: everything up to the gap of blank and
/// top-level comment lines that attaches to the next entry (or to EOF for
/// the last entry). Comments between entries belong to the following entry
/// and survive rewrites.
fn entry_range_end(items: &[(usize, Option<&str>)], lines: &[&str], start: usize) -> usize {
    let limit = items
        .iter()
        .map(|(index, _)| *index)
        .find(|index| *index > start)
        .unwrap_or(lines.len());
    let mut end = limit;
    while end > start + 1 && is_gap_line(lines[end - 1]) {
        end -= 1;
    }
    end
}

fn llm_entry_lines(base_url: &str) -> Vec<String> {
    let mut lines = vec![
        format!("- id: {LLM_ENTRY_ID}"),
        "  config:".to_string(),
        "    providers:".to_string(),
        "      tokencamp:".to_string(),
        "        displayName: Tokencamp".to_string(),
        "        api: openai-completions".to_string(),
        format!("        baseURL: {}", api_base(base_url)),
        format!("        apiKeyEnv: {API_KEY_ENV}"),
        "        reasoning: off".to_string(),
        "        compat:".to_string(),
        "          supportsStore: false".to_string(),
        "          supportsDeveloperRole: false".to_string(),
        "          maxTokensField: max_tokens".to_string(),
        "        models:".to_string(),
    ];
    for id in exposed_ids() {
        lines.extend(model_entry_lines(id));
    }
    lines
}

fn model_entry_lines(id: &str) -> Vec<String> {
    let catalog = models::catalog_model(id).expect("every exposed model is in the catalog");
    let mut lines = vec![
        format!("          - id: {id}"),
        format!("            name: {}", model_name(id)),
        format!("            contextWindow: {}", catalog.context_window),
        format!("            maxTokens: {}", catalog.max_output),
        format!(
            "            input: [{}]",
            if is_vision_model(id) {
                "text, image"
            } else {
                "text"
            }
        ),
    ];
    if is_deepseek_model(id) {
        lines.push("            reasoningEfforts:".to_string());
        lines.push("              off:".to_string());
        lines.push("              high: high".to_string());
        lines.push("              max: max".to_string());
        lines.push("            compat:".to_string());
        lines.push("              thinkingFormat: deepseek".to_string());
        lines.push("              requiresReasoningContentOnAssistantMessages: true".to_string());
    }
    lines
}

fn default_model_entry_lines(model: &str) -> Vec<String> {
    vec![
        format!("- id: {DEFAULT_MODEL_ENTRY_ID}"),
        "  config:".to_string(),
        "    provider: tokencamp".to_string(),
        format!("    model: {model}"),
    ]
}

fn new_patch(base_url: &str, model: &str) -> String {
    let mut lines = llm_entry_lines(base_url);
    lines.extend(default_model_entry_lines(model));
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// Parses the canonical lines of one owned entry into its YAML form.
fn parse_owned_entry(text: &str) -> Yaml {
    let parsed = YamlLoader::load_from_str(text).expect("canonical entry text is valid YAML");
    match parsed.into_iter().next() {
        Some(Yaml::Array(entries)) => entries
            .into_iter()
            .next()
            .expect("the entry is the one item"),
        _ => unreachable!("canonical entry text is a one-item list"),
    }
}

/// The desired state of both owned entries as parsed YAML, built from the
/// same canonical lines the writer emits.
fn desired_owned_entries(base_url: &str, model: &str) -> [(&'static str, Yaml); 2] {
    [
        (
            LLM_ENTRY_ID,
            parse_owned_entry(&llm_entry_lines(base_url).join("\n")),
        ),
        (
            DEFAULT_MODEL_ENTRY_ID,
            parse_owned_entry(&default_model_entry_lines(model).join("\n")),
        ),
    ]
}

/// The entry's `id` value when the entry is a mapping.
fn entry_id_of(entry: &Yaml) -> Option<&str> {
    entry
        .as_hash()?
        .get(&Yaml::String("id".to_string()))?
        .as_str()
}

/// The parsed entry with the given `id`, if any.
fn entry_by_id<'a>(parsed: &'a [Yaml], id: &str) -> Option<&'a Yaml> {
    parsed.iter().find(|entry| entry_id_of(entry) == Some(id))
}

/// The decorative `name:` key dsh's config-editor adds next to `id:`. Only
/// the entry-level key is ignored; the models' display names inside the
/// provider config stay part of the desired state.
fn without_name(entry: &Yaml) -> Yaml {
    let mut clone = entry.clone();
    if let Yaml::Hash(hash) = &mut clone {
        hash.remove(&Yaml::String("name".to_string()));
    }
    clone
}

/// The provider's `baseURL` is connection-scoped: desired state tracks the
/// active connection, so it never participates in drift judgments (status and
/// doctor do not compare it either).
fn without_base_url(entry: &Yaml) -> Yaml {
    let mut clone = entry.clone();
    if let Yaml::Hash(entry_map) = &mut clone {
        if let Some(Yaml::Hash(config)) = entry_map.get_mut(&Yaml::String("config".to_string())) {
            if let Some(Yaml::Hash(providers)) =
                config.get_mut(&Yaml::String("providers".to_string()))
            {
                if let Some(Yaml::Hash(provider)) =
                    providers.get_mut(&Yaml::String(PROVIDER_ID.to_string()))
                {
                    provider.remove(&Yaml::String("baseURL".to_string()));
                }
            }
        }
    }
    clone
}

/// Structural YAML equality: mappings compare order-insensitively by key,
/// sequences compare in order, scalars compare by parsed value.
fn semantic_eq(left: &Yaml, right: &Yaml) -> bool {
    match (left, right) {
        (Yaml::Array(xs), Yaml::Array(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| semantic_eq(x, y))
        }
        (Yaml::Hash(xs), Yaml::Hash(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .all(|(key, value)| ys.get(key).is_some_and(|other| semantic_eq(value, other)))
        }
        _ => left == right,
    }
}

/// Whether the parsed document already carries both owned entries exactly in
/// the desired state (modulo the decorative `name:` keys), including the
/// connection's Base URL. Such a file is converged: nothing is rewritten.
fn entries_equal_desired(parsed: &[Yaml], base_url: &str, model: &str) -> bool {
    desired_owned_entries(base_url, model)
        .into_iter()
        .all(|(id, desired)| {
            entry_by_id(parsed, id)
                .is_some_and(|actual| semantic_eq(&without_name(actual), &desired))
        })
}

/// The semantic-drift judgment shared by configure, doctor, and uninstall:
/// configure compares the file against both the state tcamp last wrote (the
/// manifest's recorded selection) and the desired state of the current run,
/// while doctor and uninstall call the same function for the recorded state.
/// The two owned entries have drifted when their content deviates from the
/// desired state written for `model`. The decorative `name:` keys and the
/// connection-scoped `baseURL` are ignored; entries and comments elsewhere
/// in the file never count.
pub fn semantic_drift(
    existing: Option<&[u8]>,
    path: &Path,
    model: &str,
) -> Result<bool, TcampError> {
    let Some(text) = decode_patch(existing, path)? else {
        return Ok(false);
    };
    let parsed = load_patch(text, path)?;
    if parsed.is_empty() {
        return Ok(false);
    }
    Ok(drifted_entries(&parsed, model))
}

/// Whether either owned entry deviates from the desired state for `model`.
/// An entry tcamp wrote that has gone missing counts as drifted too. The
/// connection-scoped `baseURL` is stripped from both sides, so switching
/// connections never reads as an external edit.
fn drifted_entries(parsed: &[Yaml], model: &str) -> bool {
    desired_owned_entries("", model)
        .into_iter()
        .any(|(id, desired)| {
            let desired = without_base_url(&desired);
            match entry_by_id(parsed, id) {
                None => true,
                Some(actual) => !semantic_eq(&without_base_url(&without_name(actual)), &desired),
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://api.tokencamp.com";

    #[test]
    fn an_empty_patch_becomes_the_whole_document() {
        let merged = merge_patch(
            Some(b"[]\n"),
            Path::new("cordis.patch.yml"),
            BASE,
            DEFAULT_MODEL,
        )
        .expect("merge succeeds");
        let text = String::from_utf8(merged).expect("UTF-8");
        assert!(text.starts_with("- id: llm-pi-ai\n"), "text: {text}");
        assert!(text.ends_with("    model: deepseek/deepseek-v4.1-flash\n"));
    }

    #[test]
    fn the_web_template_patch_becomes_the_whole_document() {
        // Byte-for-byte the file dsh 0.2.2-rc.1's web template writes: a
        // three-line comment header followed by the empty patch list. Entries
        // cannot follow `[]`, so the document is replaced; the header is dsh
        // boilerplate about the file, not user content to preserve.
        let template = concat!(
            "# Your patch layer for this dsh profile, applied after every bundle layer:\n",
            "# a top-level YAML array of loader patch entries (id-targeted config\n",
            "# overrides, disables, and insert lists; `!!js` expressions allowed).\n",
            "[]\n",
        );
        assert_eq!(template.len(), 217, "the template captured from dsh");

        let merged = merge_patch(
            Some(template.as_bytes()),
            Path::new("cordis.patch.yml"),
            BASE,
            DEFAULT_MODEL,
        )
        .expect("merge succeeds");
        let text = String::from_utf8(merged).expect("UTF-8");
        assert!(text.starts_with("- id: llm-pi-ai\n"), "text: {text}");
        assert!(
            !text.contains("# Your patch layer"),
            "the template header is replaced: {text}"
        );

        let parsed = load_patch(&text, Path::new("cordis.patch.yml"))
            .expect("the result is a patch list dsh accepts");
        assert_eq!(parsed.len(), 2, "exactly the two managed entries");
    }

    #[test]
    fn a_patch_without_a_trailing_newline_stays_well_formed() {
        let merged = merge_patch(
            Some(b"- id: other\n  config:\n    keep: true"),
            Path::new("cordis.patch.yml"),
            BASE,
            DEFAULT_MODEL,
        )
        .expect("merge succeeds");
        let text = String::from_utf8(merged).expect("UTF-8");
        assert!(
            text.contains("- id: other\n  config:\n    keep: true\n- id: llm-pi-ai\n"),
            "the appended entry starts on its own line: {text}"
        );
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn replacing_entries_keeps_inter_entry_comments_and_is_idempotent() {
        let original = "- id: llm-pi-ai\n  config:\n    stale: true\n# user comment\n- id: mine\n  config: {}\n- id: agent-default-model\n  config:\n    provider: tokencamp\n    model: zhipu/glm-5.3";
        let merged = merge_patch(
            Some(original.as_bytes()),
            Path::new("p"),
            BASE,
            DEFAULT_MODEL,
        )
        .expect("merge succeeds");
        let text = String::from_utf8(merged).expect("UTF-8");
        assert!(text.contains("# user comment\n"), "text: {text}");
        assert!(text.contains("- id: mine\n"), "text: {text}");
        assert!(
            text.ends_with("    model: deepseek/deepseek-v4.1-flash"),
            "a missing trailing newline is preserved: {text:?}"
        );

        let rerun = merge_patch(Some(text.as_bytes()), Path::new("p"), BASE, DEFAULT_MODEL)
            .expect("second merge succeeds");
        assert_eq!(
            String::from_utf8(rerun).expect("UTF-8"),
            text,
            "the second run is byte-identical"
        );
    }

    #[test]
    fn a_decorative_name_key_is_not_drift_and_converges_to_a_noop() {
        let canonical = new_patch(BASE, DEFAULT_MODEL);
        let decorated = canonical
            .replacen(
                "- id: llm-pi-ai\n",
                "- id: llm-pi-ai\n  name: Tokencamp provider\n",
                1,
            )
            .replacen(
                "- id: agent-default-model\n",
                "- id: agent-default-model\n  name: Default model\n",
                1,
            );
        let parsed = load_patch(&decorated, Path::new("p")).expect("parses");

        assert!(
            !semantic_drift(Some(decorated.as_bytes()), Path::new("p"), DEFAULT_MODEL)
                .expect("drift judgment"),
            "the decorative name keys are not drift"
        );
        assert!(
            entries_equal_desired(&parsed, BASE, DEFAULT_MODEL),
            "the decorated file is converged"
        );
        let merged = merge_patch(
            Some(decorated.as_bytes()),
            Path::new("p"),
            BASE,
            DEFAULT_MODEL,
        )
        .expect("merge succeeds");
        assert_eq!(
            String::from_utf8(merged).expect("UTF-8"),
            decorated,
            "the decorated file is returned byte-for-byte"
        );
    }

    #[test]
    fn drift_judgments_match_the_desired_state_semantically() {
        let path = Path::new("p");
        let make = |text: &str| load_patch(text, path).expect("fixture parses");

        // A changed default model drifts against that model's desired state.
        let changed = make(&new_patch(BASE, "zhipu/glm-5.3"));
        assert!(drifted_entries(&changed, DEFAULT_MODEL));
        assert!(!drifted_entries(&changed, "zhipu/glm-5.3"));

        // A user provider or literal apiKey inside the owned entry drifts.
        let polluted = make(&new_patch(BASE, DEFAULT_MODEL).replacen(
            "        apiKeyEnv: TOKENCAMP_API_KEY\n",
            "        apiKeyEnv: TOKENCAMP_API_KEY\n        apiKey: sk-handwrote0123456789\n",
            1,
        ));
        assert!(drifted_entries(&polluted, DEFAULT_MODEL));

        // A missing owned entry drifts; entries and comments elsewhere do not.
        let without_default = make(
            "- id: llm-pi-ai\n  config:\n    providers:\n      tokencamp:\n        api: openai-completions\n# user comment\n- id: mine\n  config:\n    custom: true\n",
        );
        assert!(drifted_entries(&without_default, DEFAULT_MODEL));

        let with_user_entry = make(&format!(
            "# user comment\n- id: mine\n  config:\n    custom: true\n{}",
            new_patch(BASE, DEFAULT_MODEL)
        ));
        assert!(!drifted_entries(&with_user_entry, DEFAULT_MODEL));

        // The connection-scoped baseURL never participates in the judgment.
        let other_url = make(&new_patch("https://selfhosted.example.com", DEFAULT_MODEL));
        assert!(!drifted_entries(&other_url, DEFAULT_MODEL));

        // Key order and entry order are semantic-equal.
        let llm_part = new_patch(BASE, DEFAULT_MODEL)
            .split_once("- id: agent-default-model")
            .expect("canonical layout")
            .0
            .to_string();
        let reordered = make(&format!(
            "- config:\n    provider: tokencamp\n    model: deepseek/deepseek-v4.1-flash\n  id: agent-default-model\n{llm_part}"
        ));
        assert!(!drifted_entries(&reordered, DEFAULT_MODEL));
    }

    #[test]
    fn unexpected_layouts_are_regenerated_with_user_entries_kept() {
        let path = Path::new("cordis.patch.yml");
        let cases = [
            // `id` not the first key.
            "- config:\n    providers:\n      tokencamp:\n        api: openai-completions\n  id: llm-pi-ai\n- id: mine\n  config:\n    custom: true\n",
            // Flow-style entries.
            "- {id: llm-pi-ai, config: {providers: {tokencamp: {api: openai-completions}}}}\n- id: mine\n  config:\n    custom: true\n",
            // A whole flow-style document (no line-located items at all).
            "[{id: mine, config: {custom: true}}, {id: llm-pi-ai, config: {providers: {tokencamp: {api: openai-completions}}}}]\n",
            // Duplicate managed entries.
            "- id: llm-pi-ai\n  config:\n    stale: true\n- id: llm-pi-ai\n  config:\n    stale: true\n- id: mine\n  config:\n    custom: true\n",
        ];
        for layout in cases {
            let parsed = load_patch(layout, path).expect("fixture parses");
            assert!(
                !layout_locates_entries(layout, &parsed),
                "the layout is not surgically locatable: {layout}"
            );

            let regenerated =
                regenerate_patch(&parsed, path, BASE, DEFAULT_MODEL).expect("regenerates");
            let text = String::from_utf8(regenerated).expect("UTF-8");
            let result = load_patch(&text, path).expect("the result is a valid patch list");
            let ids: Vec<&str> = result.iter().filter_map(entry_id_of).collect();
            assert_eq!(
                ids,
                vec!["llm-pi-ai", "agent-default-model", "mine"],
                "owned entries dedup onto the canonical pair and the user entry survives: {text}"
            );
            let mine = result
                .iter()
                .find(|entry| entry_id_of(entry) == Some("mine"))
                .expect("the user entry");
            assert_eq!(
                mine["config"]["custom"].as_bool(),
                Some(true),
                "user content survives semantically: {text}"
            );
        }
    }

    #[test]
    fn regeneration_preserves_tricky_user_values() {
        let path = Path::new("cordis.patch.yml");
        let layout = "- id: llm-pi-ai\n  config:\n    stale: true\n- id: mine\n  config:\n    flag: \"true\"\n    count: \"123\"\n    empty: \"\"\n    flag_real: true\n    count_real: 123\n    note: 'a: b'\n    list: [1, two, {deep: real}]\n";
        let parsed = load_patch(layout, path).expect("fixture parses");
        let regenerated =
            regenerate_patch(&parsed, path, BASE, DEFAULT_MODEL).expect("regenerates");
        let text = String::from_utf8(regenerated).expect("UTF-8");
        let result = load_patch(&text, path).expect("valid patch list");

        let original_mine = parsed
            .iter()
            .find(|entry| entry_id_of(entry) == Some("mine"))
            .expect("original user entry");
        let regenerated_mine = result
            .iter()
            .find(|entry| entry_id_of(entry) == Some("mine"))
            .expect("regenerated user entry");
        assert!(
            semantic_eq(regenerated_mine, original_mine),
            "every value round-trips with its original type: {text}"
        );
    }

    #[test]
    fn an_expected_layout_passes_the_locator() {
        let path = Path::new("cordis.patch.yml");
        let canonical = new_patch(BASE, DEFAULT_MODEL);
        let parsed = load_patch(&canonical, path).expect("parses");
        assert!(layout_locates_entries(&canonical, &parsed));

        // An owned entry that went missing is not a layout problem: the
        // surgical path re-appends it.
        let missing = "- id: llm-pi-ai\n  config:\n    providers:\n      tokencamp:\n        api: openai-completions\n";
        let parsed = load_patch(missing, path).expect("parses");
        assert!(layout_locates_entries(missing, &parsed));
    }

    fn removal_fixture(contents: &str) -> crate::config::TargetContents {
        crate::config::TargetContents {
            resolved: crate::config::ResolvedTarget {
                path: PathBuf::from("cordis.patch.yml"),
                symlink: false,
            },
            contents: Some(contents.as_bytes().to_vec()),
            mode: None,
        }
    }

    fn entry() -> ManifestEntry {
        ManifestEntry {
            harness: HARNESS_ID.to_string(),
            created_file: false,
            adopted: false,
            provider_entry: Some(PROVIDER_ID.to_string()),
            model_ids: vec![DEFAULT_MODEL.to_string()],
            ..Default::default()
        }
    }

    #[test]
    fn removal_splices_the_managed_entries_and_keeps_every_other_byte() {
        let path = Path::new("cordis.patch.yml");
        let text = format!(
            "# user comment\n- id: mine\n  config:\n    custom: true\n{}\n# middle\n{}\n- id: tail\n  config: {{}}\n",
            llm_entry_lines(BASE).join("\n"),
            default_model_entry_lines(DEFAULT_MODEL).join("\n"),
        );

        let (desired, regenerated) =
            strip_managed_entries(text.as_bytes(), path).expect("strip succeeds");
        assert!(!regenerated, "the layout splices in place");
        assert_eq!(
            String::from_utf8(desired).expect("UTF-8"),
            "# user comment\n- id: mine\n  config:\n    custom: true\n# middle\n- id: tail\n  config: {}\n",
        );

        // A file without the final newline stays without one.
        let (desired, _) = strip_managed_entries(
            format!(
                "- id: mine\n  config: {{}}\n{}",
                new_patch(BASE, DEFAULT_MODEL)
            )
            .trim_end()
            .as_bytes(),
            path,
        )
        .expect("strip succeeds");
        assert_eq!(
            String::from_utf8(desired).expect("UTF-8"),
            "- id: mine\n  config: {}"
        );
    }

    #[test]
    fn removal_normalizes_a_comments_only_document_to_the_template_shape() {
        let path = Path::new("cordis.patch.yml");

        // The dsh template header survives above an empty patch list.
        let template = format!(
            "# Your patch layer for this dsh profile:\n{}",
            new_patch(BASE, DEFAULT_MODEL)
        );
        let (desired, regenerated) =
            strip_managed_entries(template.as_bytes(), path).expect("strip succeeds");
        assert!(!regenerated);
        assert_eq!(
            String::from_utf8(desired).expect("UTF-8"),
            "# Your patch layer for this dsh profile:\n[]\n"
        );

        // Nothing but the two managed entries: the empty patch list remains.
        let (desired, _) = strip_managed_entries(new_patch(BASE, DEFAULT_MODEL).as_bytes(), path)
            .expect("strip succeeds");
        assert_eq!(String::from_utf8(desired).expect("UTF-8"), "[]\n");
    }

    #[test]
    fn removal_falls_back_to_regeneration_without_the_managed_entries() {
        let path = Path::new("cordis.patch.yml");
        let layout = "[{id: mine, config: {custom: true}}, {id: llm-pi-ai, config: {providers: {tokencamp: {api: openai-completions}}}}]\n";
        let (desired, regenerated) =
            strip_managed_entries(layout.as_bytes(), path).expect("strip succeeds");
        assert!(regenerated, "the flow document cannot splice");
        let text = String::from_utf8(desired).expect("UTF-8");
        let parsed = load_patch(&text, path).expect("valid patch list");
        assert_eq!(parsed.len(), 1, "only the user entry remains: {text}");
        assert_eq!(entry_id_of(&parsed[0]), Some("mine"));

        // Duplicates and reordered keys splice away by document order.
        let duplicated = format!(
            "- id: llm-pi-ai\n  config:\n    stale: true\n- id: llm-pi-ai\n  config:\n    stale: true\n{}",
            new_patch(BASE, DEFAULT_MODEL)
        );
        let (desired, regenerated) =
            strip_managed_entries(duplicated.as_bytes(), path).expect("strip succeeds");
        assert!(!regenerated);
        let parsed = load_patch(&String::from_utf8(desired).expect("UTF-8"), path)
            .expect("valid patch list");
        assert!(parsed.is_empty(), "every managed copy is gone");
    }

    #[test]
    fn removal_plans_decide_by_ownership_drift_and_force() {
        let path = Path::new("cordis.patch.yml");
        let patch = removal_fixture(&new_patch(BASE, DEFAULT_MODEL));

        // Owned and unmodified: strip the entries, keep the file.
        let removal = plan_removal(path, &patch, Some(&entry()), false).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Rewrite);
        assert!(removal.remove_entry);
        assert!(removal.delete_path.is_none());

        // Adopted profiles are not exempt.
        let mut adopted = entry();
        adopted.adopted = true;
        let removal = plan_removal(path, &patch, Some(&adopted), false).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Rewrite);

        // Drift keeps the file until --force.
        let drifted = removal_fixture(&new_patch(BASE, DEFAULT_MODEL).replacen(
            "    model: deepseek/deepseek-v4.1-flash\n",
            "    model: zhipu/glm-5.3\n",
            1,
        ));
        let removal = plan_removal(path, &drifted, Some(&entry()), false).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Keep);
        assert_eq!(removal.warning_code, Some("config_drift"));
        assert!(!removal.remove_entry);

        // Unmanaged entries stay with a conflict warning.
        let removal = plan_removal(path, &patch, None, false).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Keep);
        assert_eq!(removal.warning_code, Some("config_conflict"));

        // Nothing of tcamp's in the file: only the manifest entry is cleaned.
        let empty = removal_fixture("[]\n");
        let removal = plan_removal(path, &empty, Some(&entry()), false).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::None);

        // --force deletes the whole harness profile directory; the patch may
        // be missing while the directory still exists.
        let directory = std::env::temp_dir().join(format!("tcamp-dsh-plan-{}", std::process::id()));
        fs::create_dir_all(&directory).expect("create profile");
        let patch_path = directory.join("cordis.patch.yml");
        let present = crate::config::TargetContents {
            resolved: crate::config::ResolvedTarget {
                path: patch_path.clone(),
                symlink: false,
            },
            contents: Some(new_patch(BASE, DEFAULT_MODEL).into_bytes()),
            mode: None,
        };
        let removal = plan_removal(&patch_path, &present, Some(&entry()), true).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Delete);
        assert_eq!(removal.delete_path.as_deref(), Some(directory.as_path()));

        let missing_patch = crate::config::TargetContents {
            contents: None,
            ..present.clone()
        };
        let removal =
            plan_removal(&patch_path, &missing_patch, Some(&entry()), true).expect("plans");
        assert_eq!(removal.action, crate::uninstall::Action::Delete);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn the_force_delete_guard_lists_every_foreign_entry() {
        let directory =
            std::env::temp_dir().join(format!("tcamp-dsh-guard-{}", std::process::id()));
        fs::create_dir_all(&directory).expect("create profile");
        for name in GENERATED_FILES {
            fs::write(directory.join(name), "").expect("write generated file");
        }
        assert!(
            check_force_delete(&directory).is_ok(),
            "only generated files pass the guard"
        );

        fs::write(directory.join("pnpm-lock.yaml"), "").expect("write lockfile");
        fs::create_dir_all(directory.join("node_modules")).expect("write node_modules");
        let error = check_force_delete(&directory).expect_err("foreign entries refuse");
        assert!(
            error
                .to_string()
                .contains("contains files tcamp did not generate")
        );
        assert!(error.to_string().contains("node_modules"));
        assert!(error.to_string().contains("pnpm-lock.yaml"));

        assert!(
            check_force_delete(&directory.join("missing")).is_ok(),
            "a missing directory has nothing to guard"
        );
        let _ = fs::remove_dir_all(&directory);
    }

    // The credential-store shadowing probe reads key names only; the fixture
    // stores a fake secret and the assertions pin that values stay unread.
    const STORE_SECRET: &str = "sk-shadowed0123456789abcdef012345";

    fn store_with(body: &str) -> (PathBuf, String) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "tcamp-dsh-store-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, body).expect("write credential store fixture");
        (path, body.to_string())
    }

    fn cleanup(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_refs_map_and_the_flat_layout_are_both_detected() {
        let refs = format!("version: 1\nrecords: []\nrefs:\n  TOKENCAMP_API_KEY: {STORE_SECRET}\n");
        let (path, _) = store_with(&refs);
        assert_eq!(inspect_shadowing(&path), Shadowing::Conflict);

        let flat = format!("version: 1\nTOKENCAMP_API_KEY: {STORE_SECRET}\n");
        let (path, _) = store_with(&flat);
        assert_eq!(inspect_shadowing(&path), Shadowing::Conflict);
        cleanup(&path);
    }

    #[test]
    fn stores_without_the_apikeyenv_ref_are_clear() {
        let cases = [
            // The structural keys are not ref names.
            "version: 1\nrecords: []\nrefs:\n  OTHER_REF: x\n",
            // A store without a refs section.
            "version: 1\nrecords: []\n",
            // Empty and comment-only files carry no refs.
            "",
            "# nothing here yet\n",
            // dsh's built-in provider ref is not tcamp's concern.
            "version: 1\nrecords: []\nrefs:\n  DEEPSEEK_API_KEY: sk-official\n",
        ];
        for body in cases {
            let (path, _) = store_with(body);
            assert_eq!(inspect_shadowing(&path), Shadowing::Clear, "body: {body}");
            cleanup(&path);
        }

        // A missing store is not a shadowing source either.
        assert_eq!(
            inspect_shadowing(Path::new("/nonexistent/.credentials.yaml")),
            Shadowing::Clear
        );
    }

    #[test]
    fn unreadable_and_unparsable_stores_report_a_detail_without_values() {
        // Not valid UTF-8.
        let path = std::env::temp_dir().join(format!("tcamp-dsh-store-{}-bin", std::process::id()));
        std::fs::write(&path, b"\xff\xfe\x00bad").expect("write binary store");
        let Shadowing::Unreadable(detail) = inspect_shadowing(&path) else {
            panic!("binary bytes are unreadable");
        };
        assert!(!detail.contains(STORE_SECRET), "detail: {detail}");
        cleanup(&path);

        // Not a mapping (a list or a scalar top).
        for body in ["- a\n- b\n", "just a scalar\n"] {
            let (path, _) = store_with(body);
            assert!(
                matches!(inspect_shadowing(&path), Shadowing::Unreadable(_)),
                "body: {body}"
            );
            cleanup(&path);
        }

        // Broken YAML.
        let (path, _) = store_with("refs: [ TOKENCAMP_API_KEY\n");
        assert!(matches!(inspect_shadowing(&path), Shadowing::Unreadable(_)));
        cleanup(&path);

        // A malformed refs section cannot rule out the ref either.
        let (path, _) = store_with("version: 1\nrefs: 12\n");
        assert!(matches!(inspect_shadowing(&path), Shadowing::Unreadable(_)));
        cleanup(&path);

        // Multiple documents are not a well-formed single store.
        let (path, _) = store_with("version: 1\n---\nrefs:\n  TOKENCAMP_API_KEY: x\n");
        assert!(matches!(inspect_shadowing(&path), Shadowing::Unreadable(_)));
        cleanup(&path);
    }

    #[test]
    fn only_the_exact_apikeyenv_ref_name_conflicts() {
        let cases = [
            "refs:\n  TOKENCAMP_API_KEYS: x\n",
            "refs:\n  tokencamp_api_key: x\n",
            "refs:\n  TOKENCAMP_API_KEY_EXTRA: x\n",
            "TOKENCAMP_API_KEYS: x\n",
        ];
        for body in cases {
            let (path, _) = store_with(body);
            assert_eq!(inspect_shadowing(&path), Shadowing::Clear, "body: {body}");
            cleanup(&path);
        }
    }

    #[test]
    fn the_whitelist_compares_the_whole_version_string() {
        let verified = VERIFIED_VERSIONS[0];
        let script = format!("#!/bin/sh\nprintf '%s\\n' '{verified}'\n");
        let path = std::env::temp_dir().join(format!("tcamp-dsh-test-{}", std::process::id()));
        std::fs::write(&path, script).expect("write fake dsh");
        make_executable(&path);
        assert!(version_warning(&path).is_none(), "verified versions pass");

        std::fs::write(&path, "#!/bin/sh\nprintf '%s\\n' 0.2.2-rc.9\n").expect("rewrite fake dsh");
        let warning = version_warning(&path).expect("unverified versions warn");
        assert_eq!(warning.code, "harness_version");
        assert!(warning.message.contains("0.2.2-rc.9"));

        std::fs::write(&path, "#!/bin/sh\nprintf '%s\\n' nonsense\n").expect("rewrite fake dsh");
        let warning = version_warning(&path).expect("garbage is outside the whitelist");
        assert!(warning.message.contains("dsh nonsense"));

        std::fs::write(&path, "#!/bin/sh\nprintf ''\n").expect("rewrite fake dsh");
        assert!(
            version_warning(&path).is_none(),
            "empty output stays silent"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(unix)]
    fn make_executable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;

        let mut permissions = std::fs::metadata(path).expect("metadata").permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions).expect("make executable");
    }
}
