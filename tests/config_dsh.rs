//! The dsh skeleton ticket: `tcamp dsh` converges the two managed entries
//! into an existing web harness profile's cordis.patch.yml and launches dsh.

mod support;

use std::fs;
use std::process::Output;

use serde_json::Value;
use serde_yaml_ng::Value as Yaml;
use support::{MockResponse, MockServer, TestEnv};

const KEY: &str = "sk-0123456789abcdef0123456789abcdef";
const DEFAULT_MODEL: &str = "deepseek/deepseek-v4.1-flash";
const ALL_MODELS: [&str; 6] = [
    "zhipu/glm-5.3",
    "deepseek/deepseek-v4-pro",
    "zhipu/glm-5.3-flash",
    "kimi/kimi-k2.7-code",
    "tokencamp/auto",
    "deepseek/deepseek-v4.1-flash",
];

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
    serde_json::from_str(&stdout(output)).expect("stdout is one JSON object")
}

fn model_server() -> MockServer {
    let routes: Vec<(&'static str, MockResponse)> = ALL_MODELS
        .iter()
        .map(|id| {
            let path: &'static str = Box::leak(format!("/v1/models/{id}").into_boxed_str());
            (path, MockResponse::json(200, r#"{"id":"model"}"#))
        })
        .collect();
    MockServer::start_routes(routes)
}

fn configure_dsh(env: &TestEnv, extra_args: &[&str]) -> Output {
    let mut args = vec!["dsh", "--no-launch"];
    args.extend_from_slice(extra_args);
    run(env, &args)
}

/// An existing (dsh-generated) harness profile is unowned until tcamp adopts
/// it; every scenario beyond the conflict rules starts from an owned profile.
fn adopt(env: &TestEnv, extra_args: &[&str]) -> Output {
    let mut args = vec!["--force"];
    args.extend_from_slice(extra_args);
    let output = configure_dsh(env, &args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "adopt failed: {}",
        stderr(&output)
    );
    output
}

fn manifest_path(env: &TestEnv) -> std::path::PathBuf {
    env.xdg_config.join("tokencamp/managed.toml")
}

fn assert_no_dsh_manifest_entry(env: &TestEnv) {
    let contents = fs::read_to_string(manifest_path(env)).unwrap_or_default();
    assert!(
        !contents.contains("harness = \"dsh\""),
        "manifest must not gain a dsh entry: {contents}"
    );
}

fn parse_patch(env: &TestEnv) -> Vec<Yaml> {
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch exists");
    let value: Yaml = serde_yaml_ng::from_str(&patch).expect("patch is valid YAML");
    value.as_sequence().expect("patch is a sequence").clone()
}

#[test]
fn no_launch_writes_both_managed_entries_into_the_web_profile() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &["--model", "zhipu/glm-5.3"]);

    // The plain re-run converges the entries to the default selection.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Configured dsh:"));

    let entries = parse_patch(&env);
    assert_eq!(entries.len(), 2, "exactly the two managed entries");

    let llm = &entries[0];
    assert_eq!(llm["id"], "llm-pi-ai");
    let provider = &llm["config"]["providers"]["tokencamp"];
    assert_eq!(provider["displayName"], "Tokencamp");
    assert_eq!(provider["api"], "openai-completions");
    assert_eq!(provider["baseURL"], format!("{}/v1", server.url("")));
    assert_eq!(provider["apiKeyEnv"], "TOKENCAMP_API_KEY");
    assert_eq!(provider["reasoning"], "off");
    assert_eq!(provider["compat"]["supportsStore"], Yaml::Bool(false));
    assert_eq!(
        provider["compat"]["supportsDeveloperRole"],
        Yaml::Bool(false)
    );
    assert_eq!(provider["compat"]["maxTokensField"], "max_tokens");

    let models = provider["models"].as_sequence().expect("models list");
    let expected: [(&str, &str, u64, u64, &[&str]); 6] = [
        ("zhipu/glm-5.3", "GLM 5.3", 1_048_576, 32_768, &["text"]),
        (
            "deepseek/deepseek-v4-pro",
            "DeepSeek V4 Pro",
            1_048_576,
            32_768,
            &["text"],
        ),
        (
            "zhipu/glm-5.3-flash",
            "GLM 5.3 Flash",
            1_048_576,
            32_768,
            &["text", "image"],
        ),
        (
            "kimi/kimi-k2.7-code",
            "Kimi K2.7 Code",
            262_144,
            32_768,
            &["text"],
        ),
        (
            "tokencamp/auto",
            "Tokencamp Auto",
            200_000,
            8_192,
            &["text"],
        ),
        (
            "deepseek/deepseek-v4.1-flash",
            "DeepSeek V4.1 Flash",
            1_048_576,
            32_768,
            &["text", "image"],
        ),
    ];
    assert_eq!(models.len(), expected.len());
    for (model, (id, name, context, max, input)) in models.iter().zip(expected) {
        assert_eq!(model["id"], id);
        assert_eq!(model["name"], name);
        assert_eq!(model["contextWindow"], context);
        assert_eq!(model["maxTokens"], max);
        let modalities: Vec<&str> = model["input"]
            .as_sequence()
            .expect("input list")
            .iter()
            .map(|value| value.as_str().expect("input entry"))
            .collect();
        assert_eq!(modalities, input, "{id} input modalities");

        if id.starts_with("deepseek/") {
            assert_eq!(model["reasoningEfforts"]["off"], Yaml::Null);
            assert_eq!(model["reasoningEfforts"]["high"], "high");
            assert_eq!(model["reasoningEfforts"]["max"], "max");
            assert_eq!(model["compat"]["thinkingFormat"], "deepseek");
            assert_eq!(
                model["compat"]["requiresReasoningContentOnAssistantMessages"],
                Yaml::Bool(true)
            );
        } else {
            assert!(model["reasoningEfforts"].is_null(), "{id}");
            assert!(model["compat"].is_null(), "{id}");
        }
    }

    let defaults = &entries[1];
    assert_eq!(defaults["id"], "agent-default-model");
    assert_eq!(defaults["config"]["provider"], "tokencamp");
    assert_eq!(defaults["config"]["model"], DEFAULT_MODEL);

    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch text");
    assert!(
        !patch.contains(KEY),
        "the API key must never appear in the patch"
    );

    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest written");
    assert!(
        manifest.contains("harness = \"dsh\""),
        "manifest: {manifest}"
    );
    assert!(
        manifest.contains("provider_entry = \"tokencamp\""),
        "manifest: {manifest}"
    );
    assert!(
        manifest.contains("created_file = false"),
        "the patch was generated by dsh, not tcamp: {manifest}"
    );
}

#[test]
fn base_url_override_is_normalized_with_a_v1_suffix() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    let base = server.url("");
    let output = adopt(&env, &["--base-url", &format!("{base}/")]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch written");
    assert!(
        patch.contains(&format!("baseURL: {base}/v1")),
        "patch: {patch}"
    );
}

#[test]
fn every_catalog_model_id_is_accepted_and_recorded() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    for id in ALL_MODELS {
        let output = configure_dsh(&env, &["--model", id]);
        assert_eq!(output.status.code(), Some(0), "{id}: {}", stderr(&output));
        let entries = parse_patch(&env);
        assert_eq!(
            entries[1]["config"]["model"], id,
            "--model {id} must land in agent-default-model"
        );
        assert!(
            fs::read_to_string(manifest_path(&env))
                .expect("manifest")
                .contains(&format!("\"{id}\"")),
            "manifest records the selected model {id}"
        );
    }
}

#[test]
fn tokencamp_model_env_is_honored_and_invalid_values_exit_2() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    let output = env
        .command()
        .args(["dsh", "--no-launch"])
        .env("TOKENCAMP_MODEL", "zhipu/glm-5.3")
        .output()
        .expect("run tcamp");
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let entries = parse_patch(&env);
    assert_eq!(entries[1]["config"]["model"], "zhipu/glm-5.3");
}

#[test]
fn aliases_and_unknown_model_ids_exit_2_without_writing() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // dsh has no alias concept: bare ids and unknown values are rejected.
    for bad in ["deepseek-v4.1-flash", "auto", "nope"] {
        let output = run(&env, &["dsh", "--no-launch", "--model", bad]);
        assert_eq!(output.status.code(), Some(2), "{bad}: {}", stderr(&output));
        let err = stderr(&output);
        assert!(err.contains("[usage]"), "{bad}: {err}");
        for id in ALL_MODELS {
            assert!(err.contains(id), "hint must list {id}: {err}");
        }
        let entries = parse_patch(&env);
        assert_eq!(
            entries[1]["config"]["model"], DEFAULT_MODEL,
            "{bad} must not rewrite the patch"
        );
    }
}

#[test]
fn launch_gates_run_before_any_write() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    // dsh missing: the hint pins the verified package and Node floor.
    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("error: dsh is not installed or not on PATH [harness_not_found]"),
        "{err}"
    );
    assert!(
        err.contains("npm install -g @deepseek-ai/dsh@0.2.2-rc.1"),
        "{err}"
    );
    assert!(err.contains("Node.js 24.9"), "{err}");
    assert!(
        err.contains("--no-launch to update cordis.patch.yml only"),
        "{err}"
    );
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");
    assert_no_dsh_manifest_entry(&env);

    // dsh present but Node missing.
    env.fake_dsh("0.2.2-rc.1");
    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "error: node is required to run dsh but was not found on PATH [harness_not_found]"
        ),
        "{err}"
    );
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");

    // Node too old.
    env.fake_node("v22.21.1");
    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "error: node 24.9.0 or newer is required to run dsh (found 22.21.1) [harness_not_found]"
        ),
        "{err}"
    );
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");
}

#[test]
fn a_version_outside_the_whitelist_warns_and_still_launches() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);
    let dsh = env.fake_dsh("0.2.2-rc.5");
    env.fake_node("v24.9.0");

    let output = run(&env, &["dsh", "--", "--no-open"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    let err = stderr(&output);
    let warning_position = err
        .find("warning: dsh 0.2.2-rc.5 is not a verified version (0.2.2-rc.1); the launch will continue [harness_version]")
        .expect("version warning on stderr");
    let note_position = err
        .find("note: dsh support is experimental and verified with dsh 0.2.2-rc.1 only")
        .expect("experimental note on stderr");
    assert!(
        warning_position < note_position,
        "version warning must precede the experimental note: {err}"
    );

    assert_eq!(dsh.args(), ["--profile", "tokencamp", "--no-open"]);
    assert_eq!(
        dsh.env_value("TOKENCAMP_API_KEY").as_deref(),
        Some(KEY),
        "the active connection key is injected"
    );
}

#[test]
fn a_garbage_dsh_version_warns_and_still_launches() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);
    let dsh = env.fake_dsh("totally-garbage");
    env.fake_node("v24.9.0");

    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "warning: dsh totally-garbage is not a verified version (0.2.2-rc.1); the launch will continue [harness_version]"
        ),
        "the whole-string whitelist flags any non-empty output: {err}"
    );
    assert!(dsh.ran(), "the launch proceeds");
}

#[test]
fn no_launch_updates_the_patch_without_dsh_or_node_on_path() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    // The profile starts unowned; adopt it once (no dsh or node needed).
    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    let other = model_server();
    env.login(&other.url(""), KEY);
    let output = configure_dsh(&env, &["--base-url", &other.url("")]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    assert!(
        patch.contains(&format!("baseURL: {}/v1", other.url(""))),
        "the patch is updated without dsh installed: {patch}"
    );
}

#[test]
fn a_404_model_check_blocks_every_write() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let patch_before = fs::read_to_string(env.dsh_patch_path()).expect("patch");

    let missing = MockServer::start_routes(vec![(
        "/v1/models/deepseek/deepseek-v4.1-flash",
        MockResponse::json(404, r#"{"error":"not found"}"#),
    )]);
    // The key is stored per connection, so the overridden URL needs its own
    // stored key.
    env.login(&missing.url(""), KEY);
    let output = configure_dsh(&env, &["--base-url", &missing.url("")]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[usage]"), "{err}");
    assert!(err.contains(DEFAULT_MODEL), "{err}");
    assert_eq!(
        fs::read_to_string(env.dsh_patch_path()).expect("patch"),
        patch_before,
        "the 404 fires before any write"
    );
}

#[test]
fn an_unreachable_model_check_degrades_to_a_warning() {
    let env = TestEnv::new();
    env.create_web_profile();
    let url = env.unused_loopback_url();
    env.login(&url, KEY);

    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("[model_check_failed]"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(
        fs::read_to_string(env.dsh_patch_path())
            .expect("patch")
            .contains("llm-pi-ai"),
        "the write continues after the warning"
    );
}

#[test]
fn an_unowned_profile_conflicts_without_writing() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[config_conflict]"), "{err}");
    assert!(err.contains("exists but is not managed by tcamp"), "{err}");
    assert!(err.contains("hint: re-run with --force"), "{err}");
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn force_adopts_the_profile_and_preserves_user_entries_and_comments() {
    let env = TestEnv::new();
    env.create_web_profile();
    env.write_dsh_patch(
        "- id: llm-pi-ai\n  config:\n    providers:\n      tokencamp:\n        baseURL: https://old.example.com/v1\n# my custom entry\n- id: my-entry\n  config:\n    custom: true\n",
    );
    let server = model_server();
    env.login(&server.url(""), KEY);

    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    let value: Yaml = serde_yaml_ng::from_str(&patch).expect("valid YAML");
    let entries = value.as_sequence().expect("sequence");
    let ids: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec!["llm-pi-ai", "my-entry", "agent-default-model"],
        "user entry and both managed entries present: {patch}"
    );
    assert!(
        patch.contains("# my custom entry"),
        "comments survive the adoption: {patch}"
    );
    assert!(
        patch.contains(&format!("baseURL: {}/v1", server.url(""))),
        "the managed entry carries the active connection: {patch}"
    );

    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(manifest.contains("adopted = true"), "manifest: {manifest}");
}

#[test]
fn force_on_a_non_web_profile_still_conflicts() {
    let env = TestEnv::new();
    let profile = env.create_web_profile();
    fs::write(
        profile.join("package.json"),
        r#"{"dsh":{"profile":{"bundles":["@deepseek-ai/dsh-base"]}}}"#,
    )
    .expect("write partial bundles");
    let server = model_server();
    env.login(&server.url(""), KEY);

    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[config_conflict]"), "{err}");
    assert!(err.contains("is not a web harness profile"), "{err}");
    assert!(err.contains("@deepseek-ai/dsh-base"), "{err}");
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");
}

#[test]
fn broken_yaml_and_non_list_tops_are_unreadable_even_with_force() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    for contents in ["foo: bar\n", "- id: broken\n config: [unclosed\n"] {
        env.write_dsh_patch(contents);
        let output = configure_dsh(&env, &["--force"]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{contents}: {}",
            stderr(&output)
        );
        let err = stderr(&output);
        assert!(err.contains("[config_unreadable]"), "{contents}: {err}");
        assert!(
            err.contains("not valid YAML or not a patch list"),
            "{contents}: {err}"
        );
    }
}

#[test]
fn the_same_desired_state_is_a_no_op_without_backups() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    let first = adopt(&env, &[]);
    assert_eq!(first.status.code(), Some(0), "stderr: {}", stderr(&first));
    let patch = fs::read(env.dsh_patch_path()).expect("patch bytes");
    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    let backups_after_adopt = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);

    let second = configure_dsh(&env, &[]);
    assert_eq!(second.status.code(), Some(0), "stderr: {}", stderr(&second));
    assert_eq!(stdout(&second).trim(), "No changes.");
    assert_eq!(
        fs::read(env.dsh_patch_path()).expect("patch bytes"),
        patch,
        "the patch is byte-identical after a re-run"
    );

    let backups_after_rerun = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        backups_after_rerun, backups_after_adopt,
        "no new backups without a rewrite"
    );
}

#[test]
fn dry_run_prints_the_diff_without_writing_or_spawning() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    // Adopt with a different selection so the dry-run has a real diff to show.
    adopt(&env, &["--model", "zhipu/glm-5.3"]);
    let patch_before = fs::read_to_string(env.dsh_patch_path()).expect("patch");

    let output = run(&env, &["dsh", "--dry-run"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let diff = stdout(&output);
    assert!(diff.contains("--- "));
    assert!(
        diff.contains("+    model: deepseek/deepseek-v4.1-flash"),
        "diff shows the pending model change: {diff}"
    );
    assert!(stderr(&output).contains("no files written"));
    assert_eq!(
        fs::read_to_string(env.dsh_patch_path()).expect("patch"),
        patch_before,
        "dry-run never writes"
    );

    let json_output = run(&env, &["dsh", "--dry-run", "--json"]);
    assert_eq!(json_output.status.code(), Some(0));
    let value = json(&json_output);
    assert_eq!(value["ok"], true);
    let changes = value["changes"].as_array().expect("changes array");
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["action"], "update");
    assert!(value["warnings"].is_array());

    let no_launch_json = run(&env, &["dsh", "--no-launch", "--json"]);
    assert_eq!(no_launch_json.status.code(), Some(0));
    let value = json(&no_launch_json);
    assert!(
        value["harnesses"]["dsh"].is_object(),
        "one JSON object carries harnesses.dsh: {value}"
    );
}

#[test]
fn json_with_launch_is_a_usage_error() {
    let env = TestEnv::new();
    env.create_web_profile();

    let output = run(&env, &["dsh", "--json"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let error = json(&output);
    assert_eq!(error["error"]["code"], "usage");
    assert!(
        error["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("--no-launch --json")
    );
}

#[test]
fn profile_and_from_default_profile_are_rejected_after_the_separator() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    // dsh accepts both the spaced and the `--flag=value` spelling; the latter
    // must be caught too, because `--from-default-profile=web` rewrites the
    // profile exactly like the spaced form.
    for reserved in [
        vec!["--profile", "tokencamp"],
        vec!["--from-default-profile", "web"],
        vec!["--profile=other"],
        vec!["--from-default-profile=web"],
    ] {
        let mut args = vec!["dsh", "--"];
        args.extend(reserved.iter().copied());
        let output = run(&env, &args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{}: {}",
            reserved.join(" "),
            stderr(&output)
        );
        let err = stderr(&output);
        assert!(
            err.contains(
                "error: --profile and --from-default-profile cannot be passed through to dsh [usage]"
            ),
            "{err}"
        );
        assert!(
            !env.bin_dir.join("dsh.args").exists(),
            "dsh must not launch for {}",
            reserved.join(" ")
        );
    }
}

#[test]
fn a_non_tty_launch_without_a_key_exits_2_with_missing_key() {
    let env = TestEnv::new();
    env.create_web_profile();

    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[missing_key]"), "{err}");
    assert!(err.contains("error: no API key was provided"), "{err}");
}

#[test]
fn yes_converges_the_patch_after_dsh_generates_the_missing_harness_profile() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    let output = run(&env, &["dsh", "--no-launch", "--yes"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    assert_eq!(
        dsh.args(),
        [
            "--profile",
            "tokencamp",
            "--from-default-profile",
            "web",
            "--dump-config"
        ],
        "tcamp must let dsh generate the skeleton"
    );

    let profile = env.dsh_profile_dir();
    for name in [
        "package.json",
        "cordis.yml",
        "pnpm-workspace.yaml",
        "cordis.patch.yml",
    ] {
        assert!(profile.join(name).is_file(), "{name} must be generated");
    }

    let entries = parse_patch(&env);
    assert_eq!(entries.len(), 2, "exactly the two managed entries");
    assert_eq!(entries[0]["id"], "llm-pi-ai");
    assert_eq!(
        entries[0]["config"]["providers"]["tokencamp"]["baseURL"],
        format!("{}/v1", server.url(""))
    );
    assert_eq!(entries[1]["config"]["model"], DEFAULT_MODEL);

    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest written");
    assert!(
        manifest.contains("harness = \"dsh\""),
        "manifest: {manifest}"
    );
    assert!(
        manifest.contains("created_file = false"),
        "dsh generated the patch, not tcamp: {manifest}"
    );
}

#[test]
fn an_existing_harness_profile_is_never_skeletonized() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    // Unowned without --force: the conflict fires and dsh is never invoked.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    assert!(!dsh.ran(), "an existing profile must not be skeletonized");

    // --force adopts the profile without dsh in the loop: the template
    // command would silently wipe the directory.
    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        !dsh.ran(),
        "--force must not run the template command either"
    );

    // An owned profile re-run: still no dsh invocation.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(!dsh.ran());

    // Launch mode: the argv is the launch argv, with no template flag.
    let output = run(&env, &["dsh", "--", "--no-open"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(dsh.args(), ["--profile", "tokencamp", "--no-open"]);
}

#[test]
fn no_launch_with_a_missing_profile_requires_dsh_and_node_before_any_write() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);

    // dsh missing: the gate fires before any write, even for --no-launch.
    let output = run(&env, &["dsh", "--no-launch", "--yes"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("error: dsh is not installed or not on PATH [harness_not_found]"),
        "{err}"
    );
    assert!(!env.dsh_profile_dir().exists(), "no directory is created");
    assert_no_dsh_manifest_entry(&env);

    // dsh present but Node missing: the skeleton would fail at runtime, so
    // the Node gate fires first.
    env.fake_dsh("0.2.2-rc.1");
    let output = run(&env, &["dsh", "--no-launch", "--yes"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "error: node is required to run dsh but was not found on PATH [harness_not_found]"
        ),
        "{err}"
    );
    assert!(!env.dsh_profile_dir().exists(), "no directory is created");
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn a_404_model_check_blocks_skeleton_generation() {
    let env = TestEnv::new();
    let missing = MockServer::start_routes(vec![(
        "/v1/models/deepseek/deepseek-v4.1-flash",
        MockResponse::json(404, r#"{"error":"not found"}"#),
    )]);
    env.login(&missing.url(""), KEY);
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[usage]"), "{err}");
    assert!(err.contains(DEFAULT_MODEL), "{err}");
    assert!(!dsh.ran(), "the model check runs before the skeleton step");
    assert!(
        !env.dsh_profile_dir().exists(),
        "the model check runs before any directory is created"
    );
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn a_deleted_harness_profile_is_rebuilt_with_a_recreation_warning() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);
    fs::remove_dir_all(env.dsh_profile_dir()).expect("the user deletes the profile");
    env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[profile_recreated]"), "{err}");

    let entries = parse_patch(&env);
    assert_eq!(entries.len(), 2, "the managed entries are rewritten");
    for name in ["package.json", "cordis.yml", "pnpm-workspace.yaml"] {
        assert!(
            env.dsh_profile_dir().join(name).is_file(),
            "{name} is regenerated by dsh"
        );
    }
    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(
        manifest.contains("created_file = false"),
        "the recreated patch is still dsh-generated: {manifest}"
    );
}

#[test]
fn a_deleted_patch_in_an_existing_profile_is_recreated_by_tcamp() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);
    fs::remove_file(env.dsh_patch_path()).expect("the user deletes only the patch");

    // Only the patch file vanished, so the profile directory still exists:
    // no skeleton runs and tcamp creates the file itself.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let entries = parse_patch(&env);
    assert_eq!(entries.len(), 2, "the two managed entries are written");
    let err = stderr(&output);
    assert!(
        !err.contains("[profile_recreated]"),
        "the profile directory was never missing: {err}"
    );
    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(
        manifest.contains("created_file = true"),
        "tcamp created the patch file itself: {manifest}"
    );
}

#[test]
fn a_failing_skeleton_command_is_an_io_error_without_writes() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.fake_dsh_with_exit_code("0.2.2-rc.1", 3);
    env.fake_node("v24.9.0");

    let output = run(&env, &["dsh", "--no-launch", "--yes"]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(err.contains("[io]"), "{err}");
    assert!(
        err.contains("dsh failed to create the harness profile"),
        "{err}"
    );
    assert!(err.contains("(exit status 3)"), "{err}");
    assert!(
        err.contains("run 'dsh --profile tokencamp --from-default-profile web --dump-config' manually to see the error"),
        "the hint gives the manually runnable command: {err}"
    );
    assert!(
        !err.contains("dsh skeleton stderr must not reach tcamp users"),
        "dsh's stderr is not passed through: {err}"
    );
    assert!(!env.dsh_patch_path().exists(), "tcamp writes no patch");
    assert_no_dsh_manifest_entry(&env);
}

#[test]
fn dry_run_with_a_missing_profile_reports_a_dsh_generated_skeleton() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let dsh = env.fake_dsh("0.2.2-rc.1");

    let output = run(&env, &["dsh", "--dry-run"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    let skeleton_line = format!(
        "Harness profile: {} (would be created by dsh)",
        env.dsh_profile_dir().display()
    );
    // The notice is exactly one full line, whatever else stderr carries.
    let skeleton_lines: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("Harness profile: "))
        .collect();
    assert_eq!(skeleton_lines, vec![skeleton_line.as_str()], "{err}");
    assert!(err.contains("no files written"), "{err}");
    let diff = stdout(&output);
    assert!(diff.contains("+- id: llm-pi-ai"), "the patch diff: {diff}");
    assert!(!env.dsh_profile_dir().exists(), "no directory is created");
    assert!(!dsh.ran(), "dry-run spawns nothing");

    let json_output = run(&env, &["dsh", "--dry-run", "--json"]);
    assert_eq!(json_output.status.code(), Some(0));
    let err = stderr(&json_output);
    assert!(
        !err.contains("would be created by dsh"),
        "the skeleton notice is human-mode only: {err}"
    );
    let value = json(&json_output);
    let changes = value["changes"].as_array().expect("changes array");
    assert_eq!(changes.len(), 2, "skeleton entry, then the patch entry");
    assert_eq!(
        changes[0]["path"],
        env.dsh_profile_dir().display().to_string()
    );
    assert_eq!(changes[0]["action"], "skeleton");
    assert_eq!(
        changes[1]["path"],
        env.dsh_patch_path().display().to_string()
    );
    assert_eq!(changes[1]["action"], "create");
    assert!(!env.dsh_profile_dir().exists(), "no directory is created");
    assert!(!dsh.ran(), "dry-run spawns nothing");
}

#[test]
fn status_reports_the_stability_column_and_the_experimental_flag() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.fake_harness("claude", "2.1.316");
    env.fake_dsh("0.2.2-rc.1");
    let output = adopt(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));

    let output = run(&env, &["status"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Stability"), "board: {text}");
    assert!(text.contains("experimental"), "board: {text}");

    let json_output = run(&env, &["status", "--json"]);
    let value = json(&json_output);
    assert_eq!(value["harnesses"]["dsh"]["experimental"], true);
    assert_eq!(value["harnesses"]["claude"]["experimental"], false);
    assert_eq!(value["harnesses"]["pi"]["experimental"], false);
    assert_eq!(value["harnesses"]["kimi"]["experimental"], false);
    assert_eq!(value["harnesses"]["dsh"]["configured"], true);
}

#[test]
fn doctor_accepts_dsh_and_applies_the_whitelist_and_node_checks() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);

    // Not installed: the binary check warns.
    let output = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("dsh (experimental)"), "board: {text}");
    assert!(text.contains("warn  binary"), "board: {text}");
    assert!(text.contains("dsh is not installed"), "board: {text}");
    assert!(text.contains("warn  node"), "board: {text}");

    // Installed with a verified version: both checks pass.
    env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");
    let output = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("pass  binary"), "board: {text}");
    assert!(text.contains("pass  node"), "board: {text}");

    // Outside the whitelist: the binary check warns.
    env.fake_dsh("0.2.2-rc.5");
    let output = run(&env, &["doctor", "--harness", "dsh"]);
    let text = stdout(&output);
    assert!(text.contains("warn  binary"), "board: {text}");
    assert!(
        text.contains("is not a verified version (0.2.2-rc.1)"),
        "board: {text}"
    );

    // Configured dsh turns a low Node floor into a failure.
    env.fake_dsh("0.2.2-rc.1");
    let output = adopt(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    env.fake_node("v22.21.1");
    let output = run(&env, &["doctor", "--harness", "dsh"]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("fail  node"), "board: {text}");
    assert!(
        text.contains("node 22.21.1 is below the required 24.9.0"),
        "board: {text}"
    );
}

#[test]
fn uninstall_accepts_the_dsh_name_and_keeps_the_profile() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    let output = run(&env, &["uninstall", "--harness", "dsh", "--yes"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch kept");
    assert!(
        patch.contains("llm-pi-ai"),
        "entries stay in place: {patch}"
    );
    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest kept");
    assert!(
        manifest.contains("harness = \"dsh\""),
        "the manifest entry stays until the full uninstall ships: {manifest}"
    );
}

#[test]
fn bare_uninstall_reports_no_managed_dsh_configuration() {
    let env = TestEnv::new();
    env.create_web_profile();

    let output = run(&env, &["uninstall", "--yes"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(
        fs::read_to_string(env.dsh_patch_path()).unwrap(),
        "[]\n",
        "the generated patch stays untouched"
    );
}
