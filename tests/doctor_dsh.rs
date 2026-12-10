//! The dsh doctor depth ticket: `tcamp doctor` runs the full four-state
//! check set for dsh (config, ownership, shadowing, models, backups) on top
//! of the binary and Node checks, stays read-only, and wires `--network` /
//! `--verify` to the dsh model list.

mod support;

use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::Value;
use support::{MockResponse, MockServer, TestEnv};

const KEY: &str = "sk-0123456789abcdef0123456789abcdef";
const VERSION: &str = "0.2.2-rc.1";
const DEFAULT_MODEL: &str = "deepseek/deepseek-v4.1-flash";
const ALL_MODELS: [&str; 6] = [
    "zhipu/glm-5.3",
    "deepseek/deepseek-v4-pro",
    "zhipu/glm-5.3-flash",
    "kimi/kimi-k2.7-code",
    "tokencamp/auto",
    "deepseek/deepseek-v4.1-flash",
];
const STORE_SECRET: &str = "sk-shadowed0123456789abcdef012345";

fn run(env: &TestEnv, args: &[&str]) -> Output {
    env.command().args(args).output().expect("run tcamp")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

fn json(output: &Output) -> Value {
    assert!(
        stderr(output).is_empty(),
        "stderr must stay empty: {}",
        stderr(output)
    );
    assert_eq!(
        stdout(output).lines().count(),
        1,
        "stdout must be exactly one JSON object: {}",
        stdout(output)
    );
    serde_json::from_str(&stdout(output)).expect("stdout is one JSON object")
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .expect("checks array")
        .iter()
        .find(|check| check["id"] == id)
        .unwrap_or_else(|| panic!("missing check {id}: {report}"))
}

fn check_status<'a>(report: &'a Value, id: &str) -> &'a str {
    check(report, id)["status"].as_str().expect("check status")
}

fn check_code<'a>(report: &'a Value, id: &str) -> &'a str {
    check(report, id)["code"].as_str().expect("check code")
}

fn model_routes() -> Vec<(&'static str, MockResponse)> {
    ALL_MODELS
        .iter()
        .map(|id| {
            let path: &'static str = Box::leak(format!("/v1/models/{id}").into_boxed_str());
            (path, MockResponse::json(200, r#"{"id":"model"}"#))
        })
        .collect()
}

fn model_server() -> MockServer {
    MockServer::start_routes(model_routes())
}

fn network_server() -> MockServer {
    let mut routes = model_routes();
    routes.push(("/v1/models", MockResponse::json(200, r#"{"data":[]}"#)));
    routes.push((
        "/v1/generation/*",
        MockResponse::json(404, r#"{"error":{"code":"generation_not_found"}}"#),
    ));
    routes.push((
        "/v1/chat/completions",
        MockResponse::json(
            200,
            r#"{"id":"chat","choices":[{"message":{"role":"assistant","content":"pong"}}]}"#,
        ),
    ));
    MockServer::start_routes(routes)
}

/// An owned dsh configuration: the web profile exists, tcamp adopted it, and
/// the binary and Node probes find healthy fakes.
fn configure_owned_dsh(env: &TestEnv, server: &MockServer) {
    env.create_web_profile();
    env.login(&server.url(""), KEY);
    env.fake_dsh(VERSION);
    env.fake_node("v24.9.0");
    let output = run(env, &["dsh", "--no-launch", "--force"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "adopt failed: {}",
        stderr(&output)
    );
}

fn manifest_path(env: &TestEnv) -> std::path::PathBuf {
    env.xdg_config.join("tokencamp/managed.toml")
}

fn dsh_credentials_path(env: &TestEnv) -> std::path::PathBuf {
    env.dsh_home.join(".credentials.yaml")
}

fn write_store(env: &TestEnv, body: &str) -> std::path::PathBuf {
    let path = dsh_credentials_path(env);
    fs::write(&path, body).expect("write dsh credential store");
    path
}

fn tree(path: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut entries = Vec::new();
    collect_tree(path, path, &mut entries);
    entries.sort();
    entries
}

fn collect_tree(root: &Path, path: &Path, entries: &mut Vec<(String, Option<Vec<u8>>)>) {
    let Ok(read_dir) = fs::read_dir(path) else {
        return;
    };
    for entry in read_dir {
        let entry = entry.expect("read entry");
        let entry_path = entry.path();
        let relative = entry_path
            .strip_prefix(root)
            .expect("entry under root")
            .display()
            .to_string();
        let metadata = entry.metadata().expect("entry metadata");
        if metadata.is_dir() {
            entries.push((relative, None));
            collect_tree(root, &entry_path, entries);
        } else {
            entries.push((
                relative,
                Some(fs::read(&entry_path).expect("read fixture file")),
            ));
        }
    }
}

#[test]
fn an_unconfigured_dsh_skips_config_ownership_and_backups() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.binary"), "warn");
    assert_eq!(check_status(&report, "harness.dsh.node"), "warn");
    assert_eq!(check_status(&report, "harness.dsh.config"), "skip");
    assert_eq!(
        check(&report, "harness.dsh.config")["message"],
        "not configured"
    );
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "skip");
    assert_eq!(
        check(&report, "harness.dsh.ownership")["message"],
        "not configured"
    );
    assert_eq!(check_status(&report, "harness.dsh.backups"), "skip");
    assert_eq!(
        check(&report, "harness.dsh.backups")["message"],
        "no backups recorded"
    );
    assert!(
        !env.dsh_profile_dir().exists(),
        "doctor must not create the harness profile"
    );
    assert!(
        !manifest_path(&env).exists(),
        "doctor must not create the ownership manifest"
    );
}

#[test]
fn a_configured_dsh_passes_config_ownership_and_backups() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.binary"), "pass");
    assert_eq!(report["harnesses"]["dsh"]["installed"], VERSION);
    assert_eq!(check_status(&report, "harness.dsh.node"), "pass");
    assert_eq!(check_status(&report, "harness.dsh.config"), "pass");
    assert_eq!(
        check(&report, "harness.dsh.config")["message"],
        env.dsh_patch_path().display().to_string()
    );
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "pass");
    assert_eq!(
        check(&report, "harness.dsh.ownership")["message"],
        "manifest ok"
    );
    assert_eq!(check_status(&report, "harness.dsh.backups"), "pass");
    assert_eq!(
        check(&report, "harness.dsh.backups")["message"],
        "1 backup present"
    );
    assert_eq!(report["harnesses"]["dsh"]["configured"], true);
    assert_eq!(
        report["harnesses"]["dsh"]["target"],
        env.dsh_patch_path().display().to_string()
    );
}

#[test]
fn an_unusable_node_probe_is_not_reported_as_below_the_floor() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);

    // Garbage version output: its own diagnosis, not the below-floor copy;
    // the severity stays the Below severity (fail, configured harness).
    env.fake_node("nonsense");
    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.node"), "fail");
    assert_eq!(check_code(&report, "harness.dsh.node"), "node_version");
    let message = check(&report, "harness.dsh.node")["message"]
        .as_str()
        .expect("node check message");
    assert!(
        message.contains("`node --version` printed \"nonsense\", which is not a usable version"),
        "{message}"
    );
    assert!(!message.contains("is below the required"), "{message}");

    // Empty version output keeps its own wording too, with no double space.
    env.fake_node("");
    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.node"), "fail");
    let message = check(&report, "harness.dsh.node")["message"]
        .as_str()
        .expect("node check message");
    assert!(
        message.contains("`node --version` failed or printed no usable version"),
        "{message}"
    );
    assert!(!message.contains("is below the required"), "{message}");
    assert!(!message.contains("  "), "no double space: {message}");
}

#[test]
fn an_unparsable_or_non_array_patch_fails_config_as_unreadable() {
    for contents in ["not yaml: [\n", "just: a mapping\n", "[1, 2\n"] {
        let env = TestEnv::new();
        env.write_dsh_patch(contents);

        let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

        assert_eq!(
            output.status.code(),
            Some(1),
            "{contents:?} stderr: {}",
            stderr(&output)
        );
        let report = json(&output);
        assert_eq!(check_status(&report, "harness.dsh.config"), "fail");
        assert_eq!(
            check_code(&report, "harness.dsh.config"),
            "config_unreadable"
        );
        assert!(
            check(&report, "harness.dsh.config")["message"]
                .as_str()
                .expect("message")
                .contains("not valid YAML or not a patch list"),
            "{contents:?}: {report}"
        );
        assert_eq!(
            fs::read_to_string(env.dsh_patch_path()).expect("patch"),
            contents,
            "doctor must not rewrite the patch"
        );
    }
}

#[test]
fn a_patch_recorded_by_the_manifest_but_missing_fails_with_the_rebuild_hint() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);
    fs::remove_file(env.dsh_patch_path()).expect("remove the patch");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.config"), "fail");
    assert_eq!(
        check_code(&report, "harness.dsh.config"),
        "config_unreadable"
    );
    let hint = check(&report, "harness.dsh.config")["hint"]
        .as_str()
        .expect("hint");
    assert!(
        hint.contains("tcamp dsh --no-launch"),
        "the hint must point at the rebuild command: {hint}"
    );
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "fail");
}

#[cfg(unix)]
#[test]
fn an_unwritable_profile_directory_fails_config_with_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);
    let directory = env.dsh_profile_dir();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o555))
        .expect("make the profile directory read-only");
    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755))
        .expect("restore the profile directory");

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.config"), "fail");
    assert_eq!(check_code(&report, "harness.dsh.config"), "permissions");
}

#[test]
fn semantic_drift_warns_ownership_but_config_stays_clean() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);
    let patch = env.dsh_patch_path();
    let contents = fs::read_to_string(&patch).expect("read patch");
    fs::write(
        &patch,
        contents.replacen(
            &format!("    model: {DEFAULT_MODEL}\n"),
            "    model: zhipu/glm-5.3\n",
            1,
        ),
    )
    .expect("edit the default model outside tcamp");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.config"), "pass");
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "warn");
    assert_eq!(check_code(&report, "harness.dsh.ownership"), "config_drift");
    assert!(
        check(&report, "harness.dsh.ownership")["message"]
            .as_str()
            .expect("message")
            .contains("modified outside tcamp"),
        "{report}"
    );
}

#[test]
fn decorative_name_keys_are_not_drift() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);
    let patch = env.dsh_patch_path();
    let contents = fs::read_to_string(&patch).expect("read patch");
    let decorated = contents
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
    fs::write(&patch, decorated).expect("decorate the patch like dsh's config editor");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "pass");
    assert_eq!(
        check(&report, "harness.dsh.ownership")["message"],
        "manifest ok"
    );
}

#[test]
fn missing_backups_warn_with_backup_missing() {
    let env = TestEnv::new();
    let server = model_server();
    configure_owned_dsh(&env, &server);
    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    for entry in fs::read_dir(&backups).expect("backups directory") {
        fs::remove_file(entry.expect("backup entry").path()).expect("remove backup");
    }

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.backups"), "warn");
    assert_eq!(check_code(&report, "harness.dsh.backups"), "backup_missing");
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "warn");
    assert_eq!(
        check_code(&report, "harness.dsh.ownership"),
        "backup_missing"
    );
}

#[test]
fn an_unowned_patch_conflicts_ownership_but_config_still_passes() {
    let env = TestEnv::new();
    env.create_web_profile();

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.config"), "pass");
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "fail");
    assert_eq!(
        check_code(&report, "harness.dsh.ownership"),
        "config_conflict"
    );
    assert!(
        check(&report, "harness.dsh.ownership")["message"]
            .as_str()
            .expect("message")
            .contains("exists but is not managed by tcamp"),
        "{report}"
    );
}

#[test]
fn a_broken_manifest_fails_ownership_without_being_rewritten() {
    let env = TestEnv::new();
    let manifest = manifest_path(&env);
    fs::create_dir_all(manifest.parent().expect("manifest directory"))
        .expect("create manifest directory");
    fs::write(&manifest, "version = 2\n").expect("write unsupported manifest");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.ownership"), "fail");
    assert_eq!(
        fs::read_to_string(&manifest).expect("read manifest"),
        "version = 2\n",
        "doctor must not rewrite the manifest"
    );
}

#[test]
fn a_shadowing_ref_in_the_credential_store_fails_without_printing_values() {
    let env = TestEnv::new();
    let store = write_store(
        &env,
        &format!("version: 1\nrecords: []\nrefs:\n  TOKENCAMP_API_KEY: {STORE_SECRET}\n"),
    );

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.shadowing"), "fail");
    assert_eq!(
        check_code(&report, "harness.dsh.shadowing"),
        "config_conflict"
    );
    let message = check(&report, "harness.dsh.shadowing")["message"]
        .as_str()
        .expect("message");
    assert!(
        message.contains(&store.display().to_string()),
        "the message must name the store: {message}"
    );
    assert!(
        message.contains("TOKENCAMP_API_KEY"),
        "the message must name the ref: {message}"
    );
    assert_eq!(
        check(&report, "harness.dsh.shadowing")["hint"],
        "remove the stored ref from the dsh credential store, or launch dsh directly; --force does not bypass shadowing"
    );
    assert!(
        !stdout(&output).contains(STORE_SECRET),
        "the stored value leaked: {}",
        stdout(&output)
    );
}

#[test]
fn a_store_without_a_tokencamp_ref_passes_shadowing() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);
    write_store(
        &env,
        "version: 1\nrecords: []\nrefs:\n  DEEPSEEK_API_KEY: sk-official\n",
    );

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.shadowing"), "pass");
    assert!(
        check(&report, "harness.dsh.shadowing")["message"]
            .as_str()
            .expect("message")
            .contains("no TOKENCAMP_API_KEY ref"),
        "{report}"
    );
}

#[test]
fn an_unparsable_credential_store_fails_shadowing_as_unreadable() {
    let env = TestEnv::new();
    write_store(&env, "refs: [ TOKENCAMP_API_KEY\n");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.shadowing"), "fail");
    assert_eq!(
        check_code(&report, "harness.dsh.shadowing"),
        "config_unreadable"
    );
    assert!(
        check(&report, "harness.dsh.shadowing")["message"]
            .as_str()
            .expect("message")
            .contains("cannot read the dsh credential store"),
        "{report}"
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_credential_store_fails_shadowing_as_unreadable() {
    use std::os::unix::fs::PermissionsExt;

    let env = TestEnv::new();
    let store = write_store(&env, "version: 1\nrecords: []\n");
    fs::set_permissions(&store, fs::Permissions::from_mode(0o000))
        .expect("make the store unreadable");

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.shadowing"), "fail");
    assert_eq!(
        check_code(&report, "harness.dsh.shadowing"),
        "config_unreadable"
    );
}

#[test]
fn the_offline_models_check_lists_the_six_dsh_models() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);

    let output = run(&env, &["doctor", "--harness", "dsh"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("pass  models"), "board: {text}");
    assert!(text.contains("6 mapped model(s)"), "board: {text}");
    for id in ALL_MODELS {
        assert!(text.contains(id), "board must list {id}: {text}");
    }
}

#[test]
fn an_incomplete_or_disabled_static_mapping_fails_model_mapping() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);
    let output = env
        .command()
        .args(["doctor", "--harness", "dsh", "--json"])
        .env("TCAMP_TEST_DOCTOR_MODEL_GAP", "dsh")
        .output()
        .expect("run tcamp");

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.models"), "fail");
    assert_eq!(check_code(&report, "harness.dsh.models"), "model_mapping");

    let env = TestEnv::new();
    env.login("https://example.test", KEY);
    let output = env
        .command()
        .args(["doctor", "--harness", "dsh", "--json"])
        .env("TCAMP_TEST_DOCTOR_MODEL_DISABLED", "dsh")
        .output()
        .expect("run tcamp");

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.models"), "fail");
    assert_eq!(check_code(&report, "harness.dsh.models"), "model_mapping");
}

#[test]
fn network_dsh_models_checks_request_all_six_ids() {
    let env = TestEnv::new();
    let server = network_server();
    env.login(&server.url(""), KEY);

    let output = run(&env, &["doctor", "--network", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.models"), "pass");
    assert!(
        check(&report, "harness.dsh.models")["message"]
            .as_str()
            .expect("message")
            .contains("all 6 mapped model(s)"),
        "{report}"
    );
    for id in ALL_MODELS {
        assert_eq!(
            server
                .requests()
                .iter()
                .filter(|request| request.path == format!("/v1/models/{id}"))
                .count(),
            1,
            "{id} must be requested exactly once"
        );
    }
}

#[test]
fn network_dsh_models_checks_fail_on_a_missing_or_unreachable_model() {
    let env = TestEnv::new();
    let routes: Vec<(&'static str, MockResponse)> = ALL_MODELS
        .iter()
        .map(|id| {
            let path: &'static str = Box::leak(format!("/v1/models/{id}").into_boxed_str());
            let response = if *id == "tokencamp/auto" {
                MockResponse::json(404, r#"{"error":{"code":"not_found"}}"#)
            } else {
                MockResponse::json(200, r#"{"id":"model"}"#)
            };
            (path, response)
        })
        .collect();
    let server = MockServer::start_routes(routes);
    env.login(&server.url(""), KEY);

    let output = run(&env, &["doctor", "--network", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.models"), "fail");
    assert!(
        check(&report, "harness.dsh.models")["message"]
            .as_str()
            .expect("message")
            .contains("tokencamp/auto"),
        "{report}"
    );

    let env = TestEnv::new();
    let url = env.unused_loopback_url();
    env.login(&url, KEY);
    let output = run(&env, &["doctor", "--network", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "harness.dsh.models"), "fail");
}

#[test]
fn verify_filtered_to_dsh_uses_the_dsh_default_model_and_one_chat_request() {
    let env = TestEnv::new();
    let server = network_server();
    env.login(&server.url(""), KEY);

    let output = run(&env, &["doctor", "--verify", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["network"], true);
    assert_eq!(report["verify"], true);
    assert_eq!(check_status(&report, "network.verify"), "pass");
    assert_eq!(check_status(&report, "harness.dsh.models"), "pass");

    let requests = server.requests();
    let chat: Vec<_> = requests
        .iter()
        .filter(|request| request.path == "/v1/chat/completions")
        .collect();
    assert_eq!(chat.len(), 1, "at most one real request: {chat:?}");
    let body: Value = serde_json::from_str(&chat[0].body).expect("chat body is JSON");
    assert_eq!(body["model"], DEFAULT_MODEL, "{report}");
    assert_eq!(body["max_tokens"], 1);
    assert_eq!(body["stream"], false);
    assert!(
        !requests
            .iter()
            .any(|request| request.path == "/v1/messages"),
        "dsh has no /v1/messages check: {requests:?}"
    );
}

#[test]
fn verify_without_the_dsh_filter_keeps_the_shared_default_model() {
    let env = TestEnv::new();
    let server = network_server();
    configure_owned_dsh(&env, &server);

    let output = run(&env, &["doctor", "--verify", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    assert_eq!(check_status(&report, "network.verify"), "pass");
    let requests = server.requests();
    let chat: Vec<_> = requests
        .iter()
        .filter(|request| request.path == "/v1/chat/completions")
        .collect();
    assert_eq!(chat.len(), 1, "exactly one real request");
    let body: Value = serde_json::from_str(&chat[0].body).expect("chat body is JSON");
    assert_eq!(
        body["model"], "zhipu/glm-5.3",
        "unfiltered verify keeps the shared default model: {body}"
    );
}

#[test]
fn the_dsh_filter_only_filters_the_harness_block_and_keeps_the_board_header() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);

    let output = run(&env, &["doctor", "--harness", "dsh", "--json"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let report = json(&output);
    let harnesses = report["harnesses"].as_object().expect("harnesses object");
    assert_eq!(harnesses.len(), 1);
    assert!(harnesses.contains_key("dsh"));
    let dsh_view = &harnesses["dsh"];
    let mut keys: Vec<&str> = dsh_view
        .as_object()
        .expect("dsh view object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["configured", "installed", "target"],
        "the doctor JSON gains no experimental field: {dsh_view}"
    );
    let checks = report["checks"].as_array().expect("checks");
    for id in ["connection.base_url", "network.reachable"] {
        assert!(
            checks.iter().any(|check| check["id"] == id),
            "{id} must stay in a filtered report"
        );
    }
    let ids: Vec<&str> = checks
        .iter()
        .filter(|check| check["scope"] == "harness")
        .map(|check| check["id"].as_str().expect("check id"))
        .collect();
    assert_eq!(
        ids,
        vec![
            "harness.dsh.binary",
            "harness.dsh.node",
            "harness.dsh.config",
            "harness.dsh.ownership",
            "harness.dsh.shadowing",
            "harness.dsh.models",
            "harness.dsh.backups",
        ],
        "the dsh check set in §11 table order: {ids:?}"
    );

    let human = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(human.status.code(), Some(0), "stderr: {}", stderr(&human));
    let text = stdout(&human);
    assert!(text.contains("dsh (experimental)"), "board: {text}");
    assert!(text.contains("Connection"), "board: {text}");
    assert!(text.contains("Network"), "board: {text}");
    assert!(!text.contains("  claude"), "board leaked claude: {text}");
    assert!(!text.contains("  pi\n"), "board leaked pi: {text}");
    assert!(!text.contains("  kimi\n"), "board leaked kimi: {text}");
}

#[test]
fn dsh_failures_exit_one_and_usage_errors_exit_two() {
    let env = TestEnv::new();
    env.create_web_profile();
    let output = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));

    let output = run(&env, &["doctor", "--harness", "nope"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
}

#[test]
fn doctor_never_writes_dsh_state_or_runs_dsh_beyond_version() {
    let env = TestEnv::new();
    let server = network_server();
    configure_owned_dsh(&env, &server);
    // A shadowing ref must not tempt doctor into touching the store either.
    write_store(
        &env,
        &format!("version: 1\nrecords: []\nrefs:\n  OTHER_REF: {STORE_SECRET}\n"),
    );

    let dsh_home_before = tree(&env.dsh_home);
    let config_before = tree(&env.xdg_config);
    let state_before = tree(&env.xdg_state);
    let requests_before = server.requests().len();

    let output = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(tree(&env.dsh_home), dsh_home_before, "changed the dsh home");
    assert_eq!(
        tree(&env.xdg_config),
        config_before,
        "changed the tcamp config tree"
    );
    assert_eq!(
        tree(&env.xdg_state),
        state_before,
        "changed the tcamp state tree"
    );
    assert_eq!(
        server.requests().len(),
        requests_before,
        "offline doctor made no requests"
    );

    for args in [
        vec!["doctor", "--network", "--harness", "dsh"],
        vec!["doctor", "--verify", "--harness", "dsh"],
        vec!["doctor"],
    ] {
        let output = run(&env, &args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?} stderr: {}",
            stderr(&output)
        );
        assert_eq!(
            tree(&env.dsh_home),
            dsh_home_before,
            "{args:?} changed the dsh home"
        );
        assert_eq!(
            tree(&env.xdg_config),
            config_before,
            "{args:?} changed the tcamp config tree"
        );
        assert_eq!(
            tree(&env.xdg_state),
            state_before,
            "{args:?} changed the tcamp state tree"
        );
    }

    // The fake dsh logs every non-`--version` invocation; doctor must not
    // have produced any.
    assert!(
        !env.bin_dir.join("dsh.invocations").exists(),
        "doctor invoked dsh for something other than --version"
    );
}

#[test]
fn a_fresh_doctor_run_creates_no_dsh_profile_or_store() {
    let env = TestEnv::new();
    env.login("https://example.test", KEY);

    let output = run(&env, &["doctor"]);

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        !env.dsh_home.join("profiles").exists(),
        "doctor must not create the harness profile directory"
    );
    assert!(
        !dsh_credentials_path(&env).exists(),
        "doctor must not create the credential store"
    );
    assert!(
        !env.xdg_state.join("tokencamp/locks").exists(),
        "doctor must not take or create the configuration lock"
    );
    assert_eq!(
        tree(&env.dsh_home),
        Vec::<(String, Option<Vec<u8>>)>::new(),
        "the dsh home stays byte-for-byte empty"
    );
}
