mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use support::{TestEnv, model_server};

const KEY: &str = "sk-0123456789abcdef0123456789abcdef";
const TOKEN: &str = "sk-shadowed0123456789abcdef012345";

fn login(env: &TestEnv, base_url: &str) {
    env.login(base_url, KEY);
}

fn run(env: &TestEnv, args: &[&str]) -> Output {
    env.command().args(args).output().expect("run tcamp")
}

fn run_in(env: &TestEnv, directory: &Path, args: &[&str]) -> Output {
    env.command()
        .current_dir(directory)
        .args(args)
        .output()
        .expect("run tcamp")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn overlay_path(env: &TestEnv) -> PathBuf {
    env.claude_overlay_path()
}

fn write_json(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().expect("settings parent")).expect("create settings dir");
    fs::write(path, contents).expect("write settings");
}

fn assert_blocked(output: &Output, claude: &support::FakeHarness, expected_path: &Path, key: &str) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    let message = stderr(output);
    assert!(message.contains("config_conflict"), "stderr: {message}");
    assert!(
        message.contains(&expected_path.display().to_string()),
        "stderr must name the source path: {message}"
    );
    assert!(message.contains(key), "stderr must name the key: {message}");
    assert!(
        !message.contains(TOKEN),
        "stderr must not print the shadowed value: {message}"
    );
    assert!(!claude.ran(), "a shadowed launch must not exec the harness");
}

#[test]
fn user_settings_auth_token_blocks_launch_before_any_network_call() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let settings = env.claude_config.join("settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run(&env, &["claude"]);

    assert_blocked(&output, &claude, &settings, "ANTHROPIC_AUTH_TOKEN");
    assert!(
        server.requests().is_empty(),
        "shadowing must be checked before model requests"
    );
    assert!(!overlay_path(&env).exists());
}

#[test]
fn user_settings_api_key_helper_blocks_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let settings = env.claude_config.join("settings.json");
    write_json(&settings, r#"{"apiKeyHelper": "/bin/echo hidden"}"#);

    let output = run(&env, &["claude"]);

    assert_blocked(&output, &claude, &settings, "apiKeyHelper");
}

#[test]
fn force_does_not_bypass_shadowing() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let settings = env.claude_config.join("settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run(&env, &["claude", "--force"]);

    assert_blocked(&output, &claude, &settings, "ANTHROPIC_AUTH_TOKEN");
}

#[test]
fn project_settings_block_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let project = env.root.join("project");
    let settings = project.join(".claude/settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run_in(&env, &project, &["claude"]);

    assert_blocked(&output, &claude, &settings, "ANTHROPIC_AUTH_TOKEN");
}

#[test]
fn project_local_settings_block_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let project = env.root.join("project");
    let settings = project.join(".claude/settings.local.json");
    write_json(&settings, r#"{"apiKeyHelper": "helper"}"#);

    let output = run_in(&env, &project, &["claude"]);

    assert_blocked(&output, &claude, &settings, "apiKeyHelper");
}

#[test]
fn shared_settings_at_the_git_root_block_launch_from_a_subdirectory() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let project = env.root.join("project");
    let nested = project.join("src/nested");
    fs::create_dir_all(project.join(".git")).expect("create git marker");
    fs::create_dir_all(&nested).expect("create nested directory");
    let settings = project.join(".claude/settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run_in(&env, &nested, &["claude"]);

    assert_blocked(&output, &claude, &settings, "ANTHROPIC_AUTH_TOKEN");
}

#[test]
fn readable_managed_settings_block_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let managed = env.root.join("managed-settings.json");
    write_json(
        &managed,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = env
        .command()
        .args(["claude"])
        .env("TCAMP_TEST_CLAUDE_MANAGED_SETTINGS", &managed)
        .output()
        .expect("run tcamp");

    assert_blocked(&output, &claude, &managed, "ANTHROPIC_AUTH_TOKEN");
}

#[cfg(unix)]
#[test]
fn unreadable_managed_settings_warn_and_continue() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let managed = env.root.join("managed-settings.json");
    fs::write(&managed, r#"{"env":{}}"#).expect("write managed settings");
    fs::set_permissions(&managed, fs::Permissions::from_mode(0o000))
        .expect("make managed settings unreadable");

    let output = env
        .command()
        .args(["claude"])
        .env("TCAMP_TEST_CLAUDE_MANAGED_SETTINGS", &managed)
        .output()
        .expect("run tcamp");

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(claude.ran(), "an unreadable managed file must not block");
    let message = stderr(&output);
    assert!(message.contains("warning:"), "stderr: {message}");
    assert!(
        message.contains(&managed.display().to_string()),
        "stderr must name the managed path: {message}"
    );
    assert!(
        message.contains("shadowing_managed_unreadable"),
        "stderr: {message}"
    );
}

#[test]
fn no_launch_warns_about_shadowing_but_still_writes() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let settings = env.claude_config.join("settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run(&env, &["claude", "--no-launch"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(message.contains("warning:"), "stderr: {message}");
    assert!(message.contains("shadowing_conflict"), "stderr: {message}");
    assert!(
        message.contains(&settings.display().to_string()),
        "stderr: {message}"
    );
    assert!(!message.contains(TOKEN), "stderr: {message}");
    assert!(overlay_path(&env).exists());
}

#[test]
fn dry_run_warns_about_shadowing_without_blocking() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let settings = env.claude_config.join("settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run(&env, &["claude", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(server.requests().is_empty());
    let message = stderr(&output);
    assert!(message.contains("shadowing_conflict"), "stderr: {message}");
    assert!(
        message.contains(&settings.display().to_string()),
        "stderr: {message}"
    );
    assert!(!overlay_path(&env).exists());
}

#[cfg(unix)]
#[test]
fn an_unreadable_user_settings_file_blocks_launch() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let settings = env.claude_config.join("settings.json");
    write_json(&settings, r#"{"env": {}}"#);
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o000))
        .expect("make user settings unreadable");

    let output = run(&env, &["claude"]);

    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(message.contains("config_unreadable"), "stderr: {message}");
    assert!(
        message.contains(&settings.display().to_string()),
        "stderr: {message}"
    );
    assert!(!claude.ran());
    assert!(!overlay_path(&env).exists());
}

#[cfg(unix)]
#[test]
fn no_launch_warns_about_unreadable_user_settings_and_still_writes() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let settings = env.claude_config.join("settings.json");
    write_json(&settings, r#"{"env": {}}"#);
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o000))
        .expect("make user settings unreadable");

    let output = run(&env, &["claude", "--no-launch"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(
        message.contains("shadowing_unreadable"),
        "stderr: {message}"
    );
    assert!(overlay_path(&env).exists());
}

#[test]
fn no_launch_json_reports_shadowing_in_the_warnings_array() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let settings = env.claude_config.join("settings.json");
    write_json(
        &settings,
        &format!(r#"{{"env":{{"ANTHROPIC_AUTH_TOKEN":"{TOKEN}"}}}}"#),
    );

    let output = run(&env, &["claude", "--no-launch", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(output.stderr.is_empty(), "stderr: {}", stderr(&output));
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8(output.stdout).expect("stdout"))
            .expect("stdout is one JSON object");
    let warnings = value["warnings"].as_array().expect("warnings array");
    let warning = warnings
        .iter()
        .find(|warning| warning["code"] == "shadowing_conflict")
        .unwrap_or_else(|| panic!("missing shadowing warning: {value}"));
    let message = warning["message"].as_str().expect("warning message");
    assert!(message.contains(&settings.display().to_string()));
    assert!(message.contains("ANTHROPIC_AUTH_TOKEN"));
    assert!(!message.contains(TOKEN));
    assert!(overlay_path(&env).exists());
}

#[test]
fn an_empty_auth_token_does_not_block_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let claude = env.fake_harness("claude", "2.1.316");
    let settings = env.claude_config.join("settings.json");
    write_json(&settings, r#"{"env": {"ANTHROPIC_AUTH_TOKEN": ""}}"#);

    let output = run(&env, &["claude"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(claude.ran());
}

#[test]
fn an_auth_json_without_tokencamp_does_not_block_pi_and_is_left_alone() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let auth = r#"{"other":{"type":"oauth"}}"#;
    fs::write(env.pi_auth_path(), auth).expect("write auth.json");
    env.fake_harness("pi", "1.4.0");

    let output = run(&env, &["pi"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(
        fs::read_to_string(env.pi_auth_path()).expect("read auth.json"),
        auth
    );
}

#[test]
fn a_tokencamp_auth_entry_blocks_pi_launch_without_reading_or_changing_values() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    let shadowed = "sk-shadowed0123456789abcdef012345";
    let auth = format!(r#"{{"tokencamp":{{"type":"api_key","key":"{shadowed}"}}}}"#);
    fs::write(env.pi_auth_path(), &auth).expect("write auth.json");
    let pi = env.fake_harness("pi", "1.4.0");

    let output = run(&env, &["pi"]);

    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(message.contains("config_conflict"), "stderr: {message}");
    assert!(
        message.contains(&env.pi_auth_path().display().to_string()),
        "stderr: {message}"
    );
    assert!(message.contains("tokencamp"), "stderr: {message}");
    assert!(
        !message.contains(shadowed),
        "stderr leaked the value: {message}"
    );
    assert!(!pi.ran());
    assert!(server.requests().is_empty());
    assert_eq!(
        fs::read_to_string(env.pi_auth_path()).expect("read auth.json"),
        auth
    );
    assert!(!env.pi_models_path().exists());
}

#[test]
fn force_does_not_bypass_the_pi_auth_shadowing_check() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    fs::write(
        env.pi_auth_path(),
        r#"{"tokencamp":{"type":"api_key","key":"sk-shadowed"}}"#,
    )
    .expect("write auth.json");
    let pi = env.fake_harness("pi", "1.4.0");

    let output = run(&env, &["pi", "--force"]);

    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(stderr(&output).contains("config_conflict"));
    assert!(!pi.ran());
}

#[test]
fn pi_no_launch_reports_auth_shadowing_as_a_warning_and_still_writes() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    fs::write(
        env.pi_auth_path(),
        r#"{"tokencamp":{"type":"api_key","key":"sk-shadowed"}}"#,
    )
    .expect("write auth.json");

    let output = run(&env, &["pi", "--no-launch"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("shadowing_conflict"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(env.pi_models_path().exists());
}

#[test]
fn a_corrupt_pi_auth_file_blocks_launch() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    fs::write(env.pi_auth_path(), "{\"tokencamp\":").expect("write auth.json");
    let pi = env.fake_harness("pi", "1.4.0");

    let output = run(&env, &["pi"]);

    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("config_unreadable"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(!pi.ran());
    assert!(!env.pi_models_path().exists());
}

#[test]
fn pi_dry_run_warns_about_auth_shadowing_without_writing() {
    let env = TestEnv::new();
    let server = model_server();
    login(&env, &server.url(""));
    fs::write(
        env.pi_auth_path(),
        r#"{"tokencamp":{"type":"api_key","key":"sk-shadowed"}}"#,
    )
    .expect("write auth.json");

    let output = run(&env, &["pi", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(server.requests().is_empty());
    let message = stderr(&output);
    assert!(message.contains("shadowing_conflict"), "stderr: {message}");
    assert!(
        message.contains(&env.pi_auth_path().display().to_string()),
        "stderr: {message}"
    );
    assert!(!env.pi_models_path().exists());
}

// ---------------------------------------------------------------------------
// dsh: `$DSH_HOME/.credentials.yaml` shadows the tcamp launch credential.
// The fixture store always carries a fake secret; every test asserts the
// secret never reaches stdout / stderr / JSON and the file is never touched.
// ---------------------------------------------------------------------------

/// A fake secret stored under the shadowing ref; never a real credential.
const DSH_SECRET: &str = "sk-shadowed0123456789abcdef012345";
const DSH_VERSION: &str = "0.2.2-rc.1";
const DSH_ALL_MODELS: [&str; 6] = [
    "zhipu/glm-5.3",
    "deepseek/deepseek-v4-pro",
    "zhipu/glm-5.3-flash",
    "kimi/kimi-k2.7-code",
    "tokencamp/auto",
    "deepseek/deepseek-v4.1-flash",
];

fn dsh_credentials_path(env: &TestEnv) -> PathBuf {
    env.dsh_home.join(".credentials.yaml")
}

fn write_dsh_credentials(env: &TestEnv, contents: &str) -> PathBuf {
    let path = dsh_credentials_path(env);
    fs::write(&path, contents).expect("write dsh credential store");
    path
}

fn credentials_bytes(env: &TestEnv) -> Vec<u8> {
    fs::read(dsh_credentials_path(env)).expect("read dsh credential store")
}

/// The dsh model check queries the selected model; the default selection is
/// the sixth catalog model, so the dsh tests need all six routes.
fn dsh_model_server() -> support::MockServer {
    let routes: Vec<(&'static str, support::MockResponse)> = DSH_ALL_MODELS
        .iter()
        .map(|id| {
            let path: &'static str = Box::leak(format!("/v1/models/{id}").into_boxed_str());
            (path, support::MockResponse::json(200, r#"{"id":"model"}"#))
        })
        .collect();
    support::MockServer::start_routes(routes)
}

/// The default-model ref store in dsh's new layout, with a fake secret.
fn refs_store() -> String {
    format!("version: 1\nrecords: []\nrefs:\n  TOKENCAMP_API_KEY: {DSH_SECRET}\n")
}

fn assert_launch_blocked(
    output: &Output,
    credentials: &Path,
    expected_code: &str,
    expected_message_part: &str,
    expected_hint_part: &str,
    dsh: &support::FakeHarness,
) {
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(output));
    let message = stderr(output);
    assert!(
        message.contains(&format!("error: {expected_message_part}")),
        "stderr: {message}"
    );
    assert!(
        message.contains(&format!("[{expected_code}]")),
        "stderr: {message}"
    );
    assert!(message.contains(expected_hint_part), "stderr: {message}");
    assert!(
        message.contains(&credentials.display().to_string()),
        "stderr must name the credential store path: {message}"
    );
    assert!(
        !message.contains(DSH_SECRET),
        "stderr leaked the stored secret: {message}"
    );
    assert!(
        !stdout_text(output).contains(DSH_SECRET),
        "stdout leaked the stored secret: {}",
        stdout_text(output)
    );
    assert!(!dsh.ran(), "a shadowed launch must not exec dsh");
}

fn stdout_text(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

#[test]
fn a_tokencamp_ref_in_the_dsh_credential_store_blocks_launch_before_any_write() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, &refs_store());
    let patch_before = fs::read(env.dsh_patch_path()).expect("patch bytes");
    let dsh = env.fake_dsh(DSH_VERSION);
    // The adopt run already performed its model check; the launch under test
    // must add none.
    let requests_before = server.requests().len();

    let output = run(&env, &["dsh"]);

    assert_launch_blocked(
        &output,
        &credentials,
        "config_conflict",
        &format!(
            "the dsh credential store {} defines TOKENCAMP_API_KEY, which would shadow the tcamp launch credential",
            credentials.display()
        ),
        "--force does not bypass shadowing",
        &dsh,
    );
    assert_eq!(
        server.requests().len(),
        requests_before,
        "shadowing must be checked before the model check"
    );
    assert_eq!(
        fs::read(env.dsh_patch_path()).expect("patch bytes"),
        patch_before,
        "a shadowed launch writes nothing"
    );
    assert_eq!(
        credentials_bytes(&env),
        fs::read(&credentials).expect("the store was never rewritten")
    );
}

#[test]
fn force_does_not_bypass_the_dsh_credential_store_shadowing() {
    let env = TestEnv::new();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    let credentials = write_dsh_credentials(&env, &refs_store());
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = run(&env, &["dsh", "--force"]);

    assert_launch_blocked(
        &output,
        &credentials,
        "config_conflict",
        &format!(
            "the dsh credential store {} defines TOKENCAMP_API_KEY, which would shadow the tcamp launch credential",
            credentials.display()
        ),
        "--force does not bypass shadowing",
        &dsh,
    );
    assert!(
        !env.dsh_profile_dir().exists(),
        "the block happens before the skeleton could be created"
    );
    assert!(
        !env.xdg_config.join("tokencamp/managed.toml").exists(),
        "the block happens before any manifest write"
    );
}

#[test]
fn a_flat_layout_tokencamp_api_key_ref_also_blocks_launch() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(
        &env,
        &format!("version: 1\nTOKENCAMP_API_KEY: {DSH_SECRET}\n"),
    );
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = run(&env, &["dsh"]);

    assert_launch_blocked(
        &output,
        &credentials,
        "config_conflict",
        &format!(
            "the dsh credential store {} defines TOKENCAMP_API_KEY, which would shadow the tcamp launch credential",
            credentials.display()
        ),
        "--force does not bypass shadowing",
        &dsh,
    );
}

#[test]
fn no_launch_warns_about_dsh_shadowing_but_still_writes() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, &refs_store());
    let stored = credentials_bytes(&env);

    let output = run(&env, &["dsh", "--no-launch"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(
        message.contains(&format!(
            "warning: the dsh credential store {} defines TOKENCAMP_API_KEY, which would shadow a tcamp launch credential; the configuration was written anyway [shadowing_conflict]",
            credentials.display()
        )),
        "stderr: {message}"
    );
    assert!(
        !message.contains(DSH_SECRET) && !stdout_text(&output).contains(DSH_SECRET),
        "the stored secret must never be printed: {message}"
    );
    assert_eq!(
        credentials_bytes(&env),
        stored,
        "tcamp must never modify the credential store"
    );
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch written");
    assert!(
        patch.contains("apiKeyEnv: TOKENCAMP_API_KEY"),
        "apiKeyEnv stays TOKENCAMP_API_KEY: {patch}"
    );
}

#[test]
fn dry_run_warns_about_dsh_shadowing_and_still_prints_the_plan() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, &refs_store());
    let stored = credentials_bytes(&env);
    let patch_before = fs::read(env.dsh_patch_path()).expect("patch bytes");
    // The adopt run already performed its model check; dry-run adds none.
    let requests_before = server.requests().len();

    let output = run(&env, &["dsh", "--dry-run", "--model", "zhipu/glm-5.3"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(
        server.requests().len(),
        requests_before,
        "dry-run performs no model check"
    );
    let message = stderr(&output);
    assert!(
        message.contains("[shadowing_conflict]"),
        "stderr: {message}"
    );
    assert!(
        message.contains(&credentials.display().to_string()),
        "stderr: {message}"
    );
    let out = stdout_text(&output);
    assert!(
        out.contains("model: zhipu/glm-5.3"),
        "the plan is still printed: {out}"
    );
    assert!(
        !out.contains(DSH_SECRET) && !message.contains(DSH_SECRET),
        "the stored secret must never be printed"
    );
    assert_eq!(
        fs::read(env.dsh_patch_path()).expect("patch bytes"),
        patch_before,
        "dry-run writes nothing"
    );
    assert_eq!(credentials_bytes(&env), stored);
}

#[test]
fn no_launch_json_reports_dsh_shadowing_in_the_warnings_array() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    write_dsh_credentials(&env, &refs_store());
    let stored = credentials_bytes(&env);

    let output = run(&env, &["dsh", "--no-launch", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(output.stderr.is_empty(), "stderr: {}", stderr(&output));
    let value: serde_json::Value =
        serde_json::from_str(&stdout_text(&output)).expect("stdout is one JSON object");
    let warnings = value["warnings"].as_array().expect("warnings array");
    let warning = warnings
        .iter()
        .find(|warning| warning["code"] == "shadowing_conflict")
        .unwrap_or_else(|| panic!("missing shadowing warning: {value}"));
    let message = warning["message"].as_str().expect("warning message");
    assert!(
        message.contains(&dsh_credentials_path(&env).display().to_string()),
        "the warning names the credential store: {message}"
    );
    assert!(message.contains("TOKENCAMP_API_KEY"));
    assert!(
        !stdout_text(&output).contains(DSH_SECRET),
        "JSON leaked the stored secret: {}",
        stdout_text(&output)
    );
    assert_eq!(
        credentials_bytes(&env),
        stored,
        "tcamp must never modify the credential store"
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_dsh_credential_store_blocks_launch() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, &refs_store());
    fs::set_permissions(&credentials, fs::Permissions::from_mode(0o000))
        .expect("make the credential store unreadable");
    let patch_before = fs::read(env.dsh_patch_path()).expect("patch bytes");
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = run(&env, &["dsh"]);

    assert_launch_blocked(
        &output,
        &credentials,
        "config_unreadable",
        &format!(
            "cannot read the dsh credential store {}",
            credentials.display()
        ),
        "fix the file (chmod 600, valid YAML) or remove it, then re-run",
        &dsh,
    );
    assert_eq!(
        fs::read(env.dsh_patch_path()).expect("patch bytes"),
        patch_before,
        "an unreadable store blocks before any write"
    );
}

#[test]
fn an_unparsable_dsh_credential_store_blocks_launch() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, "refs: [ TOKENCAMP_API_KEY\n");
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = run(&env, &["dsh"]);

    assert_launch_blocked(
        &output,
        &credentials,
        "config_unreadable",
        &format!(
            "cannot read the dsh credential store {}",
            credentials.display()
        ),
        "fix the file (chmod 600, valid YAML) or remove it, then re-run",
        &dsh,
    );
}

#[test]
fn no_launch_warns_about_an_unparsable_dsh_credential_store_and_still_writes() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(&env, "refs: [ TOKENCAMP_API_KEY\n");

    let output = run(&env, &["dsh", "--no-launch"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(
        message.contains("warning: cannot read the dsh credential store"),
        "stderr: {message}"
    );
    assert!(
        message.contains("[shadowing_unreadable]"),
        "stderr: {message}"
    );
    assert!(
        message.contains(&credentials.display().to_string()),
        "stderr: {message}"
    );
    assert!(
        env.dsh_patch_path().exists(),
        "the patch was written anyway"
    );
}

#[test]
fn dry_run_warns_about_an_unparsable_dsh_credential_store() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    write_dsh_credentials(&env, "refs: [ TOKENCAMP_API_KEY\n");
    let patch_before = fs::read(env.dsh_patch_path()).expect("patch bytes");

    let output = run(&env, &["dsh", "--dry-run"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let message = stderr(&output);
    assert!(
        message.contains("[shadowing_unreadable]"),
        "stderr: {message}"
    );
    assert_eq!(
        fs::read(env.dsh_patch_path()).expect("patch bytes"),
        patch_before,
        "dry-run writes nothing"
    );
}

#[test]
fn a_missing_dsh_credential_store_does_not_warn() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    adopt_dsh(&env);
    let dsh = env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    assert!(!dsh_credentials_path(&env).exists(), "fixture has no store");

    let output = run(&env, &["dsh"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(dsh.ran(), "the launch proceeds");
    let message = stderr(&output);
    assert!(
        !message.contains("shadowing"),
        "a missing store must not produce any shadowing warning: {message}"
    );
}

#[cfg(unix)]
#[test]
fn a_world_readable_dsh_credential_store_does_not_block() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    let credentials = write_dsh_credentials(
        &env,
        "version: 1\nrecords: []\nrefs:\n  OTHER_REF: not-a-secret\n",
    );
    fs::set_permissions(&credentials, fs::Permissions::from_mode(0o644))
        .expect("make the credential store world-readable");
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = run(&env, &["dsh"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(dsh.ran(), "the file mode alone never blocks");
    let message = stderr(&output);
    assert!(
        !message.contains("shadowing"),
        "a 0644 mode is left to dsh to report: {message}"
    );
}

#[test]
fn a_deepseek_api_key_ref_and_env_var_are_not_shadowing() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = dsh_model_server();
    login(&env, &server.url(""));
    env.fake_dsh(DSH_VERSION);
    env.fake_node("v24.9.0");
    adopt_dsh(&env);
    write_dsh_credentials(
        &env,
        &format!("version: 1\nrecords: []\nrefs:\n  DEEPSEEK_API_KEY: {DSH_SECRET}\n"),
    );
    let dsh = env.fake_dsh(DSH_VERSION);

    let output = env
        .command()
        .env("DEEPSEEK_API_KEY", "sk-official-not-tcamp")
        .args(["dsh"])
        .output()
        .expect("run tcamp");

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(dsh.ran(), "the launch proceeds");
    let message = stderr(&output);
    assert!(
        !message.contains("shadowing"),
        "DEEPSEEK_API_KEY never shadows the tcamp launch credential: {message}"
    );
}

/// Adopt the web harness profile once; every other scenario starts owned.
fn adopt_dsh(env: &TestEnv) {
    let output = run(env, &["dsh", "--no-launch", "--force"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "adopt failed: {}",
        stderr(&output)
    );
}
