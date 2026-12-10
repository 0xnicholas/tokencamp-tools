mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use serde_json::Value;
use support::{MockServer, TestEnv, model_server};

const KEY: &str = "sk-0123456789abcdef0123456789abcdef";

fn run(env: &TestEnv, args: &[&str]) -> Output {
    env.command().args(args).output().expect("run tcamp")
}

fn run_with_env(env: &TestEnv, args: &[&str], variables: &[(&str, &str)]) -> Output {
    let mut command = env.command();
    command.args(args);
    for (key, value) in variables {
        command.env(key, value);
    }
    command.output().expect("run tcamp")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn json(output: &Output) -> Value {
    serde_json::from_str(&stdout(output)).expect("stdout is one JSON object")
}

fn assert_success(output: &Output) {
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(output));
}

fn setup(env: &TestEnv, harnesses: &[&str]) -> MockServer {
    let server = model_server();
    env.login(&server.url(""), KEY);
    for harness in harnesses {
        let output = run(env, &[harness, "--no-launch"]);
        assert_success(&output);
    }
    server
}

fn configure_all(env: &TestEnv) -> MockServer {
    env.fake_harness("claude", "2.1.316");
    env.fake_harness("pi", "1.4.0");
    env.fake_harness("kimi", "2.1.1");
    setup(env, &["claude", "pi", "kimi"])
}

fn backup_files(env: &TestEnv) -> Vec<PathBuf> {
    let directory = env.xdg_state.join("tokencamp/backups");
    let mut files = Vec::new();
    collect_files(&directory, &mut files);
    files
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn models_value(env: &TestEnv) -> Value {
    serde_json::from_str(&fs::read_to_string(env.pi_models_path()).expect("read pi models.json"))
        .expect("models.json is JSON")
}

fn kimi_document(env: &TestEnv) -> toml_edit::DocumentMut {
    fs::read_to_string(env.kimi_config_path())
        .expect("read kimi config")
        .parse()
        .expect("config.toml is TOML")
}

fn settings_value(env: &TestEnv) -> Value {
    serde_json::from_str(
        &fs::read_to_string(env.pi_settings_path()).expect("read pi settings.json"),
    )
    .expect("settings.json is JSON")
}

#[test]
fn uninstall_removes_unmodified_tcamp_configuration_and_keeps_credentials_and_backups() {
    let env = TestEnv::new();
    configure_all(&env);

    let overlay = env.claude_overlay_path();
    let mut edited = fs::read_to_string(&overlay).expect("read overlay");
    edited.push('\n');
    fs::write(&overlay, &edited).expect("edit overlay");
    assert_success(&run(&env, &["claude", "--no-launch"]));
    let backups = backup_files(&env);
    assert!(!backups.is_empty(), "expected a backup from the rewrite");

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);

    assert!(!overlay.exists(), "the owned overlay should be removed");
    assert!(
        !env.pi_models_path().exists(),
        "the created models.json should be removed"
    );
    assert!(
        !env.pi_settings_path().exists(),
        "the created settings.json should be removed"
    );
    assert!(
        !env.kimi_config_path().exists(),
        "the created config.toml should be removed"
    );
    assert!(
        env.credentials_path().exists(),
        "credentials must be retained"
    );
    for backup in &backups {
        assert!(
            backup.exists(),
            "backup {} must be retained",
            backup.display()
        );
    }

    let text = stdout(&output);
    assert!(text.contains("delete"), "plan/summary: {text}");
    assert!(text.contains(&env.credentials_path().display().to_string()));
    assert!(text.contains("tcamp logout --all"));
    assert!(text.contains("rm \"$(command -v tcamp)\""));
    for backup in &backups {
        assert!(
            text.contains(&backup.display().to_string()),
            "backup path missing from output: {text}"
        );
    }
    assert!(!text.contains(KEY), "full API key leaked");
}

#[test]
fn uninstall_keeps_modified_entries_with_a_warning_until_forced() {
    let env = TestEnv::new();
    let server = configure_all(&env);

    let overlay = env.claude_overlay_path();
    let overlay_text = fs::read_to_string(&overlay).expect("read overlay");
    fs::write(
        &overlay,
        overlay_text.replace(
            "\"MAX_THINKING_TOKENS\": \"0\"",
            "\"MAX_THINKING_TOKENS\": \"7\"",
        ),
    )
    .expect("edit overlay");
    let models_text = fs::read_to_string(env.pi_models_path()).expect("read models");
    fs::write(
        env.pi_models_path(),
        models_text.replace(
            &format!("{}/v1", server.url("")),
            "https://edited.example/v1",
        ),
    )
    .expect("edit models");
    let kimi_text = fs::read_to_string(env.kimi_config_path()).expect("read kimi config");
    fs::write(
        env.kimi_config_path(),
        kimi_text.replace(
            &format!("{}/v1", server.url("")),
            "https://edited.example/v1",
        ),
    )
    .expect("edit kimi config");

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    assert!(overlay.exists(), "a modified overlay must be kept");
    assert!(
        env.pi_models_path().exists(),
        "a modified models.json must be kept"
    );
    assert!(
        env.kimi_config_path().exists(),
        "a modified config.toml must be kept"
    );
    assert!(
        stderr(&output).contains("config_drift"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(!overlay.exists(), "force removes the modified overlay");
    assert!(
        !env.pi_models_path().exists(),
        "force removes the modified models"
    );
    assert!(
        !env.kimi_config_path().exists(),
        "force removes the modified config"
    );
}

#[test]
fn uninstall_keeps_adopted_entries_until_forced() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    fs::write(
        env.pi_models_path(),
        r#"{
  "providers": {
    "tokencamp": {
      "name": "mine",
      "baseUrl": "https://mine.example/v1",
      "api": "openai-completions",
      "apiKey": "$TOKENCAMP_API_KEY",
      "custom": "keep-me"
    }
  }
}
"#,
    )
    .expect("write models");

    let output = run(&env, &["pi", "--no-launch", "--force"]);
    assert_success(&output);
    assert_eq!(
        models_value(&env)["providers"]["tokencamp"]["custom"],
        "keep-me"
    );

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    assert!(env.pi_models_path().exists());
    assert!(models_value(&env)["providers"]["tokencamp"].is_object());
    assert!(
        stderr(&output).contains("adopt"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(env.pi_models_path().exists(), "the user-created file stays");
    assert!(
        models_value(&env)["providers"]["tokencamp"].is_null(),
        "force removes the adopted provider entry"
    );
}

#[test]
fn uninstall_without_yes_on_a_non_tty_exits_2_and_writes_nothing() {
    let env = TestEnv::new();
    configure_all(&env);

    let output = run(&env, &["uninstall"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(env.claude_overlay_path().exists());
    assert!(
        stderr(&output).contains("--yes"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("delete"),
        "the plan is printed first"
    );

    let output = run(&env, &["uninstall", "--json"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(output.stderr.is_empty());
    assert_eq!(stdout(&output).lines().count(), 1);
    let value = json(&output);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "config_conflict");
    assert!(value["error"]["hint"].as_str().unwrap().contains("--yes"));
    assert!(env.claude_overlay_path().exists());
}

#[test]
fn uninstall_dry_run_prints_the_plan_and_writes_nothing() {
    let env = TestEnv::new();
    configure_all(&env);
    let overlay_before = fs::read(env.claude_overlay_path()).expect("read overlay");
    let models_before = fs::read(env.pi_models_path()).expect("read models");
    let manifest = env.xdg_config.join("tokencamp/managed.toml");
    let manifest_before = fs::read(&manifest).expect("read manifest");

    let output = run(&env, &["uninstall", "--dry-run"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("claude"));
    assert!(text.contains("delete"));
    assert!(text.contains(&env.claude_overlay_path().display().to_string()));
    assert!(text.contains(&env.pi_models_path().display().to_string()));
    assert!(text.contains(&env.kimi_config_path().display().to_string()));
    assert!(stderr(&output).contains("no files written"));

    assert_eq!(fs::read(env.claude_overlay_path()).unwrap(), overlay_before);
    assert_eq!(fs::read(env.pi_models_path()).unwrap(), models_before);
    assert_eq!(fs::read(&manifest).unwrap(), manifest_before);
    assert!(backup_files(&env).is_empty());

    let output = run(&env, &["uninstall", "--dry-run", "--json"]);
    assert_success(&output);
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["dry_run"], true);
    assert_eq!(
        value["harnesses"]["claude"]["targets"][0]["action"],
        "delete"
    );
    assert_eq!(
        value["harnesses"]["claude"]["targets"][0]["path"],
        env.claude_overlay_path().display().to_string()
    );
    assert_eq!(value["credentials"]["retained"], true);
    assert_eq!(value["credentials"]["command"], "tcamp logout --all");
    assert_eq!(value["binary"]["command"], "rm \"$(command -v tcamp)\"");
    assert_eq!(fs::read(&manifest).unwrap(), manifest_before);
}

#[test]
fn uninstall_harness_filters_and_rejects_unknown_names() {
    let env = TestEnv::new();
    configure_all(&env);

    let output = run(&env, &["uninstall", "--yes", "--harness", "pi"]);
    assert_success(&output);
    assert!(env.claude_overlay_path().exists());
    assert!(!env.pi_models_path().exists());
    assert!(env.kimi_config_path().exists());

    let output = run(&env, &["uninstall", "--yes", "--harness", "nope"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("claude"),
        "the hint lists valid harnesses: {}",
        stderr(&output)
    );
    assert!(env.claude_overlay_path().exists());

    let output = run(
        &env,
        &[
            "uninstall",
            "--yes",
            "--harness",
            "claude",
            "--harness",
            "kimi",
        ],
    );
    assert_success(&output);
    assert!(!env.claude_overlay_path().exists());
    assert!(!env.kimi_config_path().exists());
}

#[test]
fn uninstall_with_a_missing_manifest_cleans_claude_by_marker_and_requires_force_elsewhere() {
    let env = TestEnv::new();
    configure_all(&env);
    let overlay = env.claude_overlay_path();
    let mut edited = fs::read_to_string(&overlay).expect("read overlay");
    edited.push('\n');
    fs::write(&overlay, edited).expect("edit overlay");
    assert_success(&run(&env, &["claude", "--no-launch"]));
    let backups = backup_files(&env);
    assert!(!backups.is_empty());
    fs::remove_file(env.xdg_config.join("tokencamp/managed.toml")).expect("delete manifest");

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    for backup in &backups {
        assert!(
            stdout(&output).contains(&backup.display().to_string()),
            "existing backups are printed even without a manifest: {}",
            stdout(&output)
        );
    }
    assert!(
        !env.claude_overlay_path().exists(),
        "the _tcamp marker is enough to clean the overlay"
    );
    assert!(
        env.pi_models_path().exists(),
        "Pi is not touched without a manifest"
    );
    assert!(
        env.kimi_config_path().exists(),
        "Kimi is not touched without a manifest"
    );
    assert!(
        stderr(&output).contains("--force"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(
        models_value(&env)["providers"]["tokencamp"].is_null(),
        "force removes the Pi provider entry"
    );
    let settings = settings_value(&env);
    assert!(
        settings.get("defaultProvider").is_none(),
        "force removes the Pi default provider: {settings}"
    );
    assert!(
        settings.get("defaultModel").is_none(),
        "force removes the Pi default model: {settings}"
    );
    let document = kimi_document(&env);
    assert!(document.get("providers").is_none(), "kimi: {document}");
    assert!(document.get("models").is_none(), "kimi: {document}");
    assert!(
        document.get("default_model").is_none(),
        "force removes the Kimi default model: {document}"
    );
}

#[test]
fn uninstall_keeps_an_adopted_claude_overlay_until_forced() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let overlay = env.claude_overlay_path();
    fs::create_dir_all(overlay.parent().expect("overlay directory"))
        .expect("create overlay directory");
    fs::write(&overlay, "{\"env\":{\"CUSTOM\":\"1\"}}\n").expect("write overlay");

    assert_success(&run(&env, &["claude", "--no-launch", "--force"]));

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    assert!(overlay.exists(), "an adopted overlay is kept by default");
    assert!(
        stderr(&output).contains("adopt"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(!overlay.exists(), "force removes the adopted overlay");
}

#[test]
fn uninstall_keeps_adopted_kimi_entries_until_forced() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    fs::write(
        env.kimi_config_path(),
        "# mine\n[providers.tokencamp]\ntype = \"openai\"\ncustom = \"keep-me\"\n",
    )
    .expect("write kimi config");

    assert_success(&run(&env, &["kimi", "--no-launch", "--force"]));

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    let document = kimi_document(&env);
    assert!(
        document.get("providers").is_some(),
        "adopted Kimi entries are kept by default: {document}"
    );
    assert!(
        stderr(&output).contains("adopt"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(
        env.kimi_config_path().exists(),
        "the user-created file stays"
    );
    let document = kimi_document(&env);
    assert!(
        document.get("providers").is_none(),
        "force removes the adopted provider: {document}"
    );
}

#[test]
fn uninstall_continues_past_an_unreadable_target_and_summarizes() {
    let env = TestEnv::new();
    fs::write(env.kimi_config_path(), "not = [valid").expect("write corrupt config");
    setup(&env, &["claude", "pi"]);

    let output = run(&env, &["uninstall", "--yes"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    assert!(!env.claude_overlay_path().exists());
    assert!(!env.pi_models_path().exists());
    assert!(
        env.kimi_config_path().exists(),
        "the unreadable target must be left untouched"
    );
    assert!(
        stderr(&output).contains(&env.kimi_config_path().display().to_string()),
        "the summary names the failed target: {}",
        stderr(&output)
    );
}

#[test]
fn uninstall_dry_run_with_an_unreadable_target_exits_2() {
    let env = TestEnv::new();
    fs::write(env.kimi_config_path(), "not = [valid").expect("write corrupt config");
    setup(&env, &["pi"]);

    let output = run(&env, &["uninstall", "--dry-run"]);

    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stdout(&output).contains("delete"),
        "stdout: {}",
        stdout(&output)
    );
    assert!(
        env.pi_models_path().exists(),
        "a dry run must not remove anything"
    );
    assert!(env.kimi_config_path().exists());
}

#[test]
fn uninstall_requires_force_when_the_last_written_hash_is_missing() {
    let env = TestEnv::new();
    setup(&env, &["pi"]);
    let manifest_path = env.xdg_config.join("tokencamp/managed.toml");
    let manifest = fs::read_to_string(&manifest_path).expect("read manifest");
    let edited: String = manifest
        .lines()
        .filter(|line| !line.trim_start().starts_with("last_written_hash"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_ne!(edited, manifest);
    fs::write(&manifest_path, edited).expect("edit manifest");

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    assert!(
        env.pi_models_path().exists(),
        "a missing last-written hash must not count as unmodified"
    );
    assert!(
        stderr(&output).contains("config_drift"),
        "stderr: {}",
        stderr(&output)
    );

    let output = run(&env, &["uninstall", "--yes", "--force"]);
    assert_success(&output);
    assert!(!env.pi_models_path().exists());
    assert!(!env.pi_settings_path().exists());
}

#[test]
fn uninstall_reports_partial_failures_and_exits_1() {
    let env = TestEnv::new();
    fs::write(env.kimi_config_path(), "# user config\n").expect("write user config");
    configure_all(&env);

    let output = run_with_env(
        &env,
        &["uninstall", "--yes"],
        &[
            ("TCAMP_TEST_FAIL_CONFIG_RENAME", "1"),
            ("TCAMP_TEST_FAIL_CONFIG_RENAME_NAME", "config.toml"),
        ],
    );

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    assert!(!env.claude_overlay_path().exists());
    assert!(!env.pi_models_path().exists());
    assert!(
        env.kimi_config_path().exists(),
        "the failed target must not be half-removed"
    );
    assert!(
        stderr(&output).contains("config.toml"),
        "the summary names the failed target: {}",
        stderr(&output)
    );
}

#[test]
fn uninstall_json_reports_the_applied_plan() {
    let env = TestEnv::new();
    configure_all(&env);

    let output = run(&env, &["uninstall", "--json", "--yes"]);
    assert_success(&output);
    assert!(output.stderr.is_empty(), "stderr: {}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["dry_run"], false);
    assert_eq!(value["harnesses"]["pi"]["targets"][0]["action"], "delete");
    assert_eq!(
        value["credentials"]["path"],
        env.credentials_path().display().to_string()
    );
    assert_eq!(value["credentials"]["retained"], true);
    assert_eq!(value["binary"]["removed"], false);
    assert!(value["backups"].is_array());
    assert!(value["warnings"].is_array());
    assert!(!stdout(&output).contains(KEY));
}

#[test]
fn a_second_uninstall_is_a_quiet_no_op() {
    let env = TestEnv::new();
    configure_all(&env);
    assert_success(&run(&env, &["uninstall", "--yes"]));

    let output = run(&env, &["uninstall", "--yes"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("No managed configuration"),
        "stdout: {}",
        stdout(&output)
    );
    assert!(env.credentials_path().exists());
}

// --- dsh ----------------------------------------------------------------

fn dsh_manifest_path(env: &TestEnv) -> PathBuf {
    env.xdg_config.join("tokencamp/managed.toml")
}

/// An owned dsh profile with the two managed entries and user content around
/// them: the state every default-uninstall scenario starts from.
fn configure_dsh(env: &TestEnv) -> MockServer {
    env.create_web_profile();
    adopt_dsh(env)
}

/// Adopt an existing harness profile: the `--force` configure that makes the
/// unowned dsh profile tcamp-managed.
fn adopt_dsh(env: &TestEnv) -> MockServer {
    let server = model_server();
    env.login(&server.url(""), KEY);
    let output = run(env, &["dsh", "--no-launch", "--force"]);
    assert_success(&output);
    server
}

fn dsh_patch(env: &TestEnv) -> String {
    fs::read_to_string(env.dsh_patch_path()).expect("read cordis.patch.yml")
}

fn dsh_manifest(env: &TestEnv) -> String {
    fs::read_to_string(dsh_manifest_path(env)).expect("read manifest")
}

fn assert_no_dsh_manifest_entry(env: &TestEnv) {
    let manifest = dsh_manifest(env);
    assert!(
        !manifest.contains("harness = \"dsh\""),
        "the manifest must not keep a dsh entry: {manifest}"
    );
}

fn write_user_content(env: &TestEnv) {
    let patch = dsh_patch(env);
    fs::write(
        env.dsh_patch_path(),
        patch
            .replacen(
                "- id: llm-pi-ai\n",
                "# user comment\n- id: mine\n  config:\n    custom: true\n- id: llm-pi-ai\n",
                1,
            )
            .replacen(
                "    model: deepseek/deepseek-v4.1-flash\n",
                "    model: deepseek/deepseek-v4.1-flash\n# middle comment\n",
                1,
            ),
    )
    .expect("write user content");
}

fn snapshot(paths: &[PathBuf]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    paths
        .iter()
        .map(|path| (path.clone(), fs::read(path).ok()))
        .collect()
}

fn assert_unchanged(before: &[(PathBuf, Option<Vec<u8>>)]) {
    for (path, contents) in before {
        assert_eq!(
            fs::read(path).ok(),
            *contents,
            "{} must stay byte-for-byte identical",
            path.display()
        );
    }
}

fn dsh_home_fixture(env: &TestEnv) -> Vec<PathBuf> {
    let home = &env.dsh_home;
    let mut paths = Vec::new();
    for (name, contents) in [
        ("sessions/agent.log", "session history\n"),
        ("storages/blob.bin", "\x00\x01"),
        ("logs/startup-1.log", "dsh secrets stay here\n"),
        ("attachments/a.png", "png"),
        (".credentials.yaml", "refs:\n  TOKENCAMP_API_KEY: ref-1\n"),
        (".env", "DEEPSEEK_API_KEY=sk-other\n"),
        (".anonymous-user-id", "id-1\n"),
        ("profiles/other/settings.yaml", "mine: true\n"),
        ("profiles/node_modules/pkg/index.js", "js"),
    ] {
        let path = home.join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("create parent");
        fs::write(&path, contents).expect("write dsh home fixture");
        paths.push(path);
    }
    paths
}

#[test]
fn uninstall_strips_only_the_dsh_entries_and_keeps_the_harness_profile_intact() {
    let env = TestEnv::new();
    configure_dsh(&env);
    write_user_content(&env);

    let generated = [
        env.dsh_profile_dir().join("package.json"),
        env.dsh_profile_dir().join("cordis.yml"),
        env.dsh_profile_dir().join("pnpm-workspace.yaml"),
    ];
    let home_files = dsh_home_fixture(&env);
    let mut frozen = snapshot(&generated);
    frozen.extend(snapshot(&home_files));
    let patch_before = dsh_patch(&env);
    let backups_before = backup_files(&env);

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes"]);
    assert_success(&output);

    // The managed entries are gone; every user byte survives in place.
    let expected = "# user comment\n- id: mine\n  config:\n    custom: true\n# middle comment\n";
    assert_eq!(dsh_patch(&env), expected);

    // The manifest entry is removed; a pre-rewrite backup is kept.
    assert_no_dsh_manifest_entry(&env);
    let new_backups: Vec<_> = backup_files(&env)
        .into_iter()
        .filter(|path| !backups_before.contains(path))
        .collect();
    assert_eq!(
        new_backups.len(),
        1,
        "one pre-rewrite backup: {new_backups:?}"
    );
    assert_eq!(
        fs::read(&new_backups[0]).expect("read backup"),
        patch_before.as_bytes(),
        "the backup holds the pre-uninstall bytes"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&new_backups[0])
            .expect("backup metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the backup is private");
    }

    // The patch file itself, the generated files and all of $DSH_HOME's root
    // content stay byte-for-byte identical.
    assert!(env.dsh_patch_path().exists(), "the patch file is kept");
    assert_unchanged(&frozen);

    let text = stdout(&output);
    assert!(
        text.contains(&format!(
            "Sessions: {} (kept)",
            env.dsh_home.join("sessions").display()
        )),
        "sessions hint: {text}"
    );
    assert!(
        text.contains(&format!(
            "Harness profile: {} (kept; re-run with --force to delete it)",
            env.dsh_profile_dir().display()
        )),
        "profile hint: {text}"
    );
    assert!(text.contains("tcamp logout --all"));
    assert!(text.contains("rm \"$(command -v tcamp)\""));
}

#[test]
fn uninstalling_an_adopted_dsh_profile_also_strips_only_the_entries() {
    let env = TestEnv::new();
    // The user content exists before tcamp ever touches the profile; adopt
    // merges the managed entries around it.
    env.create_web_profile();
    let user_patch = concat!(
        "# user comment\n",
        "- id: mine\n  config:\n    custom: true\n",
    );
    fs::write(env.dsh_patch_path(), user_patch).expect("write user patch");
    adopt_dsh(&env);

    let manifest = dsh_manifest(&env);
    assert!(manifest.contains("adopted = true"), "adopted: {manifest}");

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes"]);
    assert_success(&output);

    // Adopted profiles are not exempt: only the entries go, the user patch
    // bytes survive in place, the file itself stays.
    assert_eq!(dsh_patch(&env), user_patch);
    assert_no_dsh_manifest_entry(&env);
    assert!(env.dsh_patch_path().exists());
}

#[test]
fn uninstall_keeps_drifted_dsh_entries_with_a_warning_until_force() {
    let env = TestEnv::new();
    configure_dsh(&env);
    let drifted = dsh_patch(&env).replacen(
        "    model: deepseek/deepseek-v4.1-flash\n",
        "    model: zhipu/glm-5.3\n",
        1,
    );
    fs::write(env.dsh_patch_path(), &drifted).expect("drift the default model");

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes"]);
    assert_success(&output);
    assert!(
        stderr(&output).contains("config_drift"),
        "stderr: {}",
        stderr(&output)
    );
    assert_eq!(dsh_patch(&env), drifted, "drifted bytes are untouched");
    assert!(
        dsh_manifest(&env).contains("harness = \"dsh\""),
        "the manifest entry stays until the entries can be removed safely"
    );
    let text = stdout(&output);
    assert!(
        text.contains(&format!("keep {}", env.dsh_patch_path().display())),
        "plan keeps the drifted patch: {text}"
    );

    // --force goes through the directory deletion, taking the drifted
    // entries with it.
    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes", "--force"]);
    assert_success(&output);
    assert!(
        !env.dsh_profile_dir().exists(),
        "force deletes the whole harness profile directory"
    );
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn force_deletes_a_clean_dsh_profile_directory() {
    let env = TestEnv::new();
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");
    let server = model_server();
    env.login(&server.url(""), KEY);
    // Fresh machine: dsh generates the four files, tcamp adds the entries.
    assert_success(&run(&env, &["dsh", "--no-launch", "--yes"]));
    assert_eq!(dsh.invocations().len(), 1, "configure ran dsh once");

    let sessions = env.dsh_home.join("sessions");
    fs::create_dir_all(&sessions).expect("create sessions");
    fs::write(sessions.join("agent.log"), "history\n").expect("write session");

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes", "--force"]);
    assert_success(&output);

    assert!(
        !env.dsh_profile_dir().exists(),
        "the harness profile directory is gone"
    );
    assert!(
        env.dsh_home.join("profiles").is_dir(),
        "the profiles root stays"
    );
    assert!(sessions.join("agent.log").exists(), "sessions stay");
    assert_no_dsh_manifest_entry(&env);
    assert_eq!(
        dsh.invocations().len(),
        1,
        "uninstall must never run dsh again"
    );

    let text = stdout(&output);
    assert!(
        text.contains(&format!("Sessions: {} (kept)", sessions.display())),
        "sessions hint: {text}"
    );
    assert!(
        !text.contains("re-run with --force to delete it"),
        "no kept hint after --force: {text}"
    );
}

#[test]
fn force_deletes_the_profile_even_when_the_patch_was_deleted_first() {
    let env = TestEnv::new();
    configure_dsh(&env);
    fs::remove_file(env.dsh_patch_path()).expect("delete the patch");

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes", "--force"]);
    assert_success(&output);
    assert!(
        !env.dsh_profile_dir().exists(),
        "the directory holds only generated files, so --force deletes it whole"
    );
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn force_refuses_to_delete_a_dsh_profile_with_foreign_files() {
    let env = TestEnv::new();
    configure_dsh(&env);
    let profile = env.dsh_profile_dir();
    fs::write(profile.join("notes.md"), "mine\n").expect("write user file");
    fs::create_dir_all(profile.join("node_modules/lib")).expect("create node_modules");
    fs::write(profile.join("node_modules/lib/index.js"), "js").expect("write module");
    fs::write(profile.join("pnpm-lock.yaml"), "lockfileVersion: 9\n").expect("write lockfile");

    let patch_before = dsh_patch(&env);
    let manifest_before = dsh_manifest(&env);

    for args in [
        vec!["uninstall", "--harness", "dsh", "--force", "--yes"],
        vec!["uninstall", "--harness", "dsh", "--force", "--dry-run"],
    ] {
        let output = run(&env, &args);
        assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
        let message = if args.contains(&"--json") {
            stdout(&output)
        } else {
            stderr(&output)
        };
        assert!(
            message.contains("contains files tcamp did not generate:"),
            "refusal message: {message}"
        );
        for name in ["notes.md", "node_modules", "pnpm-lock.yaml"] {
            assert!(message.contains(name), "{name} must be listed: {message}");
        }
        assert!(
            message.contains("re-run without --force to remove only the tokencamp entries"),
            "hint: {message}"
        );
    }

    // Not even the entries were removed, and no backup was taken.
    assert_eq!(dsh_patch(&env), patch_before);
    assert_eq!(dsh_manifest(&env), manifest_before);
    assert_eq!(
        backup_files(&env).len(),
        1,
        "only the adopt backup exists; the refusal backs up nothing"
    );
    assert!(profile.join("notes.md").exists(), "the profile is intact");

    let output = run(
        &env,
        &["uninstall", "--harness", "dsh", "--force", "--json"],
    );
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "config_conflict");
    assert!(value["error"]["hint"].as_str().unwrap().contains("--force"));
}

#[test]
fn force_refuses_a_drifted_profile_with_foreign_files_without_touching_anything() {
    let env = TestEnv::new();
    configure_dsh(&env);
    let drifted = dsh_patch(&env).replacen(
        "    model: deepseek/deepseek-v4.1-flash\n",
        "    model: zhipu/glm-5.3\n",
        1,
    );
    fs::write(env.dsh_patch_path(), &drifted).expect("drift the default model");
    fs::write(env.dsh_profile_dir().join("notes.md"), "mine\n").expect("write user file");

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes", "--force"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("contains files tcamp did not generate"),
        "the refusal wins over the drift: {}",
        stderr(&output)
    );
    assert_eq!(
        dsh_patch(&env),
        drifted,
        "the known dead corner: the user must fix the patch by hand"
    );
    assert!(
        dsh_manifest(&env).contains("harness = \"dsh\""),
        "the manifest entry stays"
    );
}

#[test]
fn uninstall_dry_run_lists_the_dsh_plan_and_writes_nothing() {
    let env = TestEnv::new();
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");
    let server = model_server();
    env.login(&server.url(""), KEY);
    assert_success(&run(&env, &["dsh", "--no-launch", "--yes"]));
    write_user_content(&env);

    let patch_before = dsh_patch(&env);
    let manifest_before = fs::read(dsh_manifest_path(&env)).expect("read manifest");
    let backups_before = backup_files(&env);

    let output = run(&env, &["uninstall", "--harness", "dsh", "--dry-run"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Uninstall plan:"), "plan: {text}");
    assert!(
        text.contains(&format!(
            "remove the tokencamp entries from {}",
            env.dsh_patch_path().display()
        )),
        "plan: {text}"
    );
    assert!(stderr(&output).contains("no files written"));

    assert_eq!(dsh_patch(&env), patch_before);
    assert_eq!(fs::read(dsh_manifest_path(&env)).unwrap(), manifest_before);
    assert_eq!(backup_files(&env), backups_before, "no backup in dry-run");
    assert_eq!(
        dsh.invocations().len(),
        1,
        "dry-run must not spawn any subprocess"
    );

    // The --force plan shows the whole-directory delete as its target entry.
    let output = run(
        &env,
        &["uninstall", "--harness", "dsh", "--dry-run", "--force"],
    );
    assert_success(&output);
    let text = stdout(&output);
    assert!(
        text.contains(&format!("delete {}", env.dsh_profile_dir().display())),
        "plan: {text}"
    );
    assert!(env.dsh_patch_path().exists(), "dry-run deletes nothing");
    assert_eq!(dsh_patch(&env), patch_before);

    let output = run(
        &env,
        &[
            "uninstall",
            "--harness",
            "dsh",
            "--dry-run",
            "--force",
            "--json",
        ],
    );
    assert_success(&output);
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["dry_run"], true);
    assert_eq!(value["harnesses"]["dsh"]["targets"][0]["action"], "delete");
    assert_eq!(
        value["harnesses"]["dsh"]["targets"][0]["path"],
        env.dsh_profile_dir().display().to_string()
    );
    assert!(env.dsh_profile_dir().exists(), "dry-run deletes nothing");
}

#[test]
fn uninstall_reports_dsh_in_the_json_shape() {
    let env = TestEnv::new();
    configure_dsh(&env);
    write_user_content(&env);

    let patch_before = dsh_patch(&env);
    let output = run(&env, &["uninstall", "--harness", "dsh", "--json", "--yes"]);
    assert_success(&output);
    assert!(output.stderr.is_empty(), "stderr: {}", stderr(&output));
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(value["dry_run"], false);
    assert_eq!(value["harnesses"]["dsh"]["targets"][0]["action"], "remove");
    assert_eq!(
        value["harnesses"]["dsh"]["targets"][0]["detail"],
        "the tokencamp entries"
    );
    assert_eq!(
        value["harnesses"]["dsh"]["targets"][0]["path"],
        env.dsh_patch_path().display().to_string()
    );
    assert_eq!(value["credentials"]["retained"], true);
    assert_eq!(value["credentials"]["command"], "tcamp logout --all");
    assert_eq!(value["binary"]["removed"], false);
    assert_eq!(value["binary"]["command"], "rm \"$(command -v tcamp)\"");
    assert!(value["warnings"].is_array());
    let backups = value["backups"].as_array().expect("backups array");
    assert_eq!(backups.len(), 2, "adopt backup + uninstall backup");
    assert!(!stdout(&output).contains(KEY));

    // The applied rewrite matches the plain run.
    let expected = "# user comment\n- id: mine\n  config:\n    custom: true\n# middle comment\n";
    assert_eq!(dsh_patch(&env), expected);
    assert!(patch_before.contains("- id: llm-pi-ai"));
}

#[test]
fn uninstall_output_never_leaks_a_literal_api_key() {
    let env = TestEnv::new();
    configure_dsh(&env);
    // A hand-written literal apiKey inside the owned entry is drift; a user
    // entry carries its own key. Neither may ever reach the plan, the
    // warnings, or the JSON error.
    let patch = dsh_patch(&env);
    let poisoned = patch
        .replacen(
            "        apiKeyEnv: TOKENCAMP_API_KEY\n",
            "        apiKeyEnv: TOKENCAMP_API_KEY\n        apiKey: sk-handwrote0123456789\n",
            1,
        )
        .replacen(
            "- id: agent-default-model\n",
            "- id: mine\n  config:\n    apiKey: sk-usertoken987654321\n- id: agent-default-model\n",
            1,
        );
    fs::write(env.dsh_patch_path(), &poisoned).expect("write keys");
    fs::write(env.dsh_profile_dir().join("notes.md"), "mine\n").expect("write foreign file");

    for args in [
        vec!["uninstall", "--harness", "dsh", "--dry-run"],
        vec!["uninstall", "--harness", "dsh", "--yes"],
        vec!["uninstall", "--harness", "dsh", "--yes", "--force"],
        vec!["uninstall", "--harness", "dsh", "--force", "--json"],
        vec![
            "uninstall",
            "--harness",
            "dsh",
            "--force",
            "--dry-run",
            "--json",
        ],
    ] {
        let output = run(&env, &args);
        let text = format!("{}{}", stdout(&output), stderr(&output));
        assert!(
            !text.contains("sk-handwrote0123456789"),
            "the owned literal key leaked: {text}"
        );
        assert!(
            !text.contains("sk-usertoken987654321"),
            "the user entry key leaked: {text}"
        );
        assert!(!text.contains("sk-…"), "no masked key echo either: {text}");
    }
    assert_eq!(dsh_patch(&env), poisoned, "nothing modified the patch");
}

#[test]
fn bare_uninstall_covers_dsh_and_has_no_target_when_unconfigured() {
    let env = TestEnv::new();
    // No DSH_HOME content at all.
    let output = run(&env, &["uninstall", "--json", "--yes"]);
    assert_success(&output);
    let value = json(&output);
    assert_eq!(value["ok"], true);
    assert_eq!(
        value["harnesses"]["dsh"]["targets"],
        serde_json::json!([]),
        "an unconfigured dsh has no target"
    );
    assert!(!env.dsh_patch_path().exists());
}

#[test]
fn uninstall_without_yes_on_a_non_tty_conflicts_for_dsh() {
    let env = TestEnv::new();
    configure_dsh(&env);
    let patch_before = dsh_patch(&env);

    let output = run(&env, &["uninstall", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("--yes"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("Uninstall plan:"),
        "the plan is printed first"
    );
    assert_eq!(dsh_patch(&env), patch_before);

    let output = run(&env, &["uninstall", "--harness", "dsh", "--json"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(output.stderr.is_empty());
    assert_eq!(stdout(&output).lines().count(), 1);
    let value = json(&output);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "config_conflict");
    assert!(value["error"]["hint"].as_str().unwrap().contains("--yes"));
    assert_eq!(dsh_patch(&env), patch_before);
}

#[test]
fn uninstall_without_a_manifest_keeps_the_dsh_patch_until_forced() {
    let env = TestEnv::new();
    configure_dsh(&env);
    fs::remove_file(dsh_manifest_path(&env)).expect("delete manifest");
    let patch_before = dsh_patch(&env);

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes"]);
    assert_success(&output);
    assert!(
        stderr(&output).contains("config_conflict"),
        "unmanaged entries are kept with a conflict warning: {}",
        stderr(&output)
    );
    assert_eq!(dsh_patch(&env), patch_before);

    // --force is the escape hatch: the directory contains only generated
    // files, so it is deleted whole.
    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes", "--force"]);
    assert_success(&output);
    assert!(!env.dsh_profile_dir().exists());
}
