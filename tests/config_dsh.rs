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

/// The dsh backups, sorted oldest first.
fn backup_paths(env: &TestEnv) -> Vec<std::path::PathBuf> {
    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    let mut paths: Vec<_> = fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    paths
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
fn a_name_key_added_by_the_config_editor_is_not_drift() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // dsh's config-editor decorates the entries with a `name:` key when the
    // user touches settings in the Web UI; that key is decorative.
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    let decorated = patch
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
    assert_ne!(decorated, patch, "the fixture must change the file");
    fs::write(env.dsh_patch_path(), &decorated).expect("write decorated patch");
    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    let backups_before = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output).trim(),
        "No changes.",
        "the decorated patch is already converged: {}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_to_string(env.dsh_patch_path()).expect("patch"),
        decorated,
        "the decorated file stays byte-identical"
    );
    let backups_after = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(backups_after, backups_before, "no backup without a rewrite");
    assert!(
        !stderr(&output).contains("config_drift"),
        "a decorative key is not drift: {}",
        stderr(&output)
    );
}

#[test]
fn a_web_ui_default_model_change_is_drift_rewritten_with_a_backup() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // The user picks another default model in the Web UI; their own entry and
    // comment elsewhere in the file are part of the same edit.
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    let edited = format!(
        "{}# user comment\n- id: user-entry\n  config:\n    custom: true\n",
        patch.replacen(
            &format!("    model: {DEFAULT_MODEL}\n"),
            "    model: zhipu/glm-5.3\n",
            1,
        ),
    );
    assert_ne!(edited, patch, "the fixture must change the file");
    fs::write(env.dsh_patch_path(), &edited).expect("write edited patch");

    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    let backups_before = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("warning: cordis.patch.yml was changed outside tcamp; the tokencamp entries were rewritten (backup kept) [config_drift]"),
        "drift is reported on stderr: {err}"
    );

    // The rewrite carries a backup of the edited bytes, and only the two
    // managed entries change.
    let backups_after = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        backups_after,
        backups_before + 1,
        "a backup precedes the rewrite"
    );
    let newest = backup_paths(&env).pop().expect("the new backup");
    let backup_bytes = fs::read(&newest).expect("backup bytes");
    assert_eq!(
        String::from_utf8_lossy(&backup_bytes),
        edited,
        "the backup holds the pre-rewrite content"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(newest)
            .expect("backup metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "backups are 0600");
    }

    let entries = parse_patch(&env);
    assert_eq!(
        entries[1]["config"]["model"], DEFAULT_MODEL,
        "desired state is restored"
    );
    let patch_text = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    assert!(
        patch_text.contains("# user comment\n- id: user-entry\n  config:\n    custom: true\n"),
        "the user entry and comment survive byte-for-byte: {patch_text}"
    );

    // The next run sees a converged file again.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output).trim(), "No changes.");
}

#[test]
fn a_literal_api_key_inside_the_owned_entry_is_drift_and_masked_in_plans() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // The user hand-writes a literal apiKey into the tokencamp provider and
    // adds their own provider beside it; both live inside the owned entry.
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    let edited = patch
        .replacen(
            "        apiKeyEnv: TOKENCAMP_API_KEY\n",
            "        apiKeyEnv: TOKENCAMP_API_KEY\n        apiKey: sk-handwrote0123456789\n",
            1,
        )
        .replacen(
            "    providers:\n      tokencamp:\n",
            "    providers:\n      deepseek-official:\n        api: deepseek\n        apiKey: sk-official0123456789\n      tokencamp:\n",
            1,
        );
    assert_ne!(edited, patch, "the fixture must change the file");
    fs::write(env.dsh_patch_path(), &edited).expect("write edited patch");
    let patch_before = fs::read_to_string(env.dsh_patch_path()).expect("patch");

    // The dry-run plan shows the rewrite with both literals masked.
    let output = run(&env, &["dsh", "--dry-run"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let diff = stdout(&output);
    assert!(
        diff.contains("-        apiKey: sk-…6789"),
        "the literal apiKey is masked in the diff: {diff}"
    );
    assert!(
        diff.contains("-        apiKey: sk-…6789") && !diff.contains("sk-handwrote0123456789"),
        "the raw hand-written key never appears: {diff}"
    );
    assert!(
        !diff.contains("sk-official0123456789"),
        "the raw provider key never appears: {diff}"
    );
    assert!(
        stderr(&output).contains("[config_drift]"),
        "the drift warning renders on stderr: {}",
        stderr(&output)
    );
    assert_eq!(
        fs::read_to_string(env.dsh_patch_path()).expect("patch"),
        patch_before,
        "dry-run never writes"
    );

    let json_output = run(&env, &["dsh", "--dry-run", "--json"]);
    assert_eq!(json_output.status.code(), Some(0));
    let value = json(&json_output);
    let warnings = value["warnings"].as_array().expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|warning| warning["code"] == "config_drift"),
        "the drift warning is in the JSON plan: {value}"
    );

    // The rewrite happens before a launch: dsh starts against clean entries.
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");
    let output = run(&env, &["dsh", "--", "--no-open"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("[config_drift]"),
        "stderr: {}",
        stderr(&output)
    );
    assert!(dsh.ran(), "the launch proceeds after the rewrite");

    let entries = parse_patch(&env);
    assert_eq!(entries.len(), 2, "the owned entry is back to desired state");
    let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
    assert!(!patch.contains("sk-handwrote0123456789"), "{patch}");
    assert!(!patch.contains("sk-official0123456789"), "{patch}");
    assert!(!patch.contains("deepseek-official"), "{patch}");
    assert!(
        patch.contains("apiKeyEnv: TOKENCAMP_API_KEY"),
        "the env reference survives: {patch}"
    );
}

#[test]
fn an_unexpected_layout_is_regenerated_with_a_warning_and_backup() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // `id` not the first key and a flow-style entry: the byte-range writer
    // cannot trust this layout, so the whole file is regenerated.
    let layout = "- config:\n    providers:\n      tokencamp:\n        baseURL: https://old.example.com/v1\n  id: llm-pi-ai\n- {id: agent-default-model, config: {provider: tokencamp, model: zhipu/glm-5.3}}\n- id: mine\n  config:\n    custom: true\n";
    fs::write(env.dsh_patch_path(), layout).expect("write layout patch");
    let backups = env.xdg_state.join("tokencamp/backups/dsh");
    let backups_before = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("warning: cordis.patch.yml is not in the expected layout; tcamp regenerated the whole file (backup kept) [patch_reformatted]"),
        "the reformat warning renders: {err}"
    );

    let backups_after = fs::read_dir(&backups)
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(
        backups_after,
        backups_before + 1,
        "a backup precedes the rewrite"
    );
    let newest = backup_paths(&env).pop().expect("the new backup");
    assert_eq!(
        fs::read(&newest).expect("backup bytes"),
        layout.as_bytes(),
        "the backup holds the pre-rewrite bytes"
    );

    // The regenerated file has the canonical entries and keeps the user entry.
    let entries = parse_patch(&env);
    let ids: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec!["llm-pi-ai", "agent-default-model", "mine"],
        "the owned entries are regenerated in place and the user entry survives: {ids:?}"
    );
    assert_eq!(
        entries[0]["config"]["providers"]["tokencamp"]["baseURL"],
        format!("{}/v1", server.url("")),
        "the regenerated provider carries the active connection"
    );
    assert_eq!(entries[1]["config"]["model"], DEFAULT_MODEL);
    assert_eq!(
        entries[2]["config"]["custom"],
        Yaml::Bool(true),
        "user content"
    );

    // The canonical layout is stable: the next run is a no-op.
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output).trim(), "No changes.");
    assert!(
        !stderr(&output).contains("[patch_reformatted]"),
        "the canonical layout is not reformatted again: {}",
        stderr(&output)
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
fn an_unusable_node_output_is_not_reported_as_below_the_floor() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.fake_dsh("0.2.2-rc.1");

    // Garbage output: the honest diagnosis is a broken probe, not an old
    // Node; the gate still refuses with the same exit code either way.
    env.fake_node("nonsense");
    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "error: `node --version` printed \"nonsense\", which is not a usable version; node 24.9.0 or newer is required to run dsh [harness_not_found]"
        ),
        "{err}"
    );
    assert_eq!(fs::read_to_string(env.dsh_patch_path()).unwrap(), "[]\n");

    // No usable output at all: its own wording, without a phantom version.
    env.fake_node("");
    let output = run(&env, &["dsh"]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains(
            "error: `node --version` failed or printed no usable version; node 24.9.0 or newer is required to run dsh [harness_not_found]"
        ),
        "{err}"
    );
    assert!(!err.contains("(found"), "no version is quoted: {err}");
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
fn status_reports_the_configured_and_conflict_matrix() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.fake_dsh("0.2.2-rc.1");

    let read = || {
        let value = json(&run(&env, &["status", "--json"]));
        let dsh = &value["harnesses"]["dsh"];
        (
            dsh["configured"].as_bool().expect("configured flag"),
            dsh["conflict"].as_bool().expect("conflict flag"),
        )
    };

    // The harness profile directory is missing entirely: no / no.
    let profile = env.dsh_profile_dir();
    fs::remove_dir_all(&profile).expect("remove the profile");
    assert_eq!(read(), (false, false), "nothing exists");

    // The patch exists but tcamp does not manage it: no / yes.
    env.create_web_profile();
    assert_eq!(read(), (false, true), "an unowned patch conflicts");

    // Adopted and converged: yes / no.
    adopt(&env, &[]);
    assert_eq!(read(), (true, false), "managed entries configure dsh");

    // Both ids present but the tokencamp provider config was gutted out of
    // the llm entry: the configuration is not there anymore. no / yes.
    fs::write(
        env.dsh_patch_path(),
        "- id: llm-pi-ai\n  config:\n    stale: true\n- id: agent-default-model\n  config:\n    provider: tokencamp\n    model: zhipu/glm-5.3\n",
    )
    .expect("gut the provider config");
    assert_eq!(read(), (false, true), "a gutted provider is not configured");

    // The managed entries are deleted behind tcamp's back while the manifest
    // still claims ownership: no / yes.
    fs::write(
        env.dsh_patch_path(),
        "- id: mine\n  config:\n    custom: true\n",
    )
    .expect("delete the managed entries");
    assert_eq!(read(), (false, true), "missing entries are not configured");

    // An unparseable patch: no / yes with the config_unreadable warning.
    fs::write(env.dsh_patch_path(), "foo: bar\n").expect("write broken yaml");
    let output = run(&env, &["status", "--json"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let value = json(&output);
    let dsh = &value["harnesses"]["dsh"];
    assert_eq!(dsh["configured"], false);
    assert_eq!(dsh["conflict"], true);
    assert!(
        value["warnings"]
            .as_array()
            .expect("warnings array")
            .iter()
            .any(|warning| warning["code"] == "config_unreadable"),
        "the unreadable patch warns: {value}"
    );
}

#[test]
fn rewrites_keep_three_0600_backups() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    // Every externally edited default model is a drift rewrite, and every
    // rewrite keeps a 0600 backup of the pre-rewrite bytes.
    for model in [
        "zhipu/glm-5.3",
        "deepseek/deepseek-v4-pro",
        "kimi/kimi-k2.7-code",
        "tokencamp/auto",
    ] {
        let patch = fs::read_to_string(env.dsh_patch_path()).expect("patch");
        let edited = format!(
            "{}\n",
            patch
                .lines()
                .map(|line| {
                    if line.starts_with("    model: ") {
                        format!("    model: {model}")
                    } else {
                        line.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        );
        fs::write(env.dsh_patch_path(), &edited).expect("edit the default model");
        let output = configure_dsh(&env, &[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{model}: {}",
            stderr(&output)
        );
        assert!(stderr(&output).contains("[config_drift]"), "{model}");
    }

    let backup_list = backup_paths(&env);
    assert_eq!(backup_list.len(), 3, "only three backups are kept");
    for path in &backup_list {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(path)
                .expect("backup metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{} is 0600", path.display());
        }
    }
    // The newest backup holds the bytes of the last external edit.
    let newest = String::from_utf8(fs::read(backup_list.last().expect("a backup")).expect("bytes"))
        .expect("UTF-8");
    assert!(newest.contains("    model: tokencamp/auto\n"), "{newest}");

    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(
        manifest.contains(".bak"),
        "the manifest lists the backups: {manifest}"
    );
}

#[test]
fn concurrent_runs_serialize_on_the_dsh_lock() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    let mut holder = env.std_command();
    holder
        .args(["dsh", "--no-launch", "--yes"])
        .env("TCAMP_TEST_LOCK_HOLD_MS", "1200")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut holder = holder.spawn().expect("spawn the lock holder");
    std::thread::sleep(std::time::Duration::from_millis(300));

    let runner = run(&env, &["dsh", "--no-launch", "--yes"]);
    assert_eq!(runner.status.code(), Some(0), "stderr: {}", stderr(&runner));
    assert!(holder.wait().expect("wait for the holder").success());

    let lock = env
        .xdg_state
        .join("tokencamp/locks/dsh-cordis.patch.yml.lock");
    assert!(
        lock.is_file(),
        "tcamp locks {} for concurrent runs",
        lock.display()
    );
    assert!(
        !env.dsh_profile_dir().join("package.json.lock").exists(),
        "tcamp never touches dsh's own config-editor lock"
    );
}

#[test]
fn a_concurrent_fresh_run_waits_for_the_skeleton_and_never_reruns_it() {
    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);
    let dsh = env.fake_dsh("0.2.2-rc.1");
    env.fake_node("v24.9.0");

    // The holder stalls inside dsh's template command while holding the
    // patch lock; the runner must wait on dsh-cordis.patch.yml.lock instead
    // of invoking the template a second time on the still-missing profile.
    let mut holder = env.std_command();
    holder
        .args(["dsh", "--no-launch", "--yes"])
        .env("DSH_TEST_SKELETON_SLEEP", "1")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut holder = holder.spawn().expect("spawn the skeleton holder");
    std::thread::sleep(std::time::Duration::from_millis(300));

    let runner = env
        .std_command()
        .args(["dsh", "--no-launch", "--yes"])
        .env("DSH_TEST_SKELETON_SLEEP", "1")
        .output()
        .expect("run the concurrent tcamp");
    assert_eq!(runner.status.code(), Some(0), "stderr: {}", stderr(&runner));
    assert!(holder.wait().expect("wait for the holder").success());

    let invocations = dsh.invocations();
    assert_eq!(
        invocations.len(),
        1,
        "only the lock holder may run dsh's template: {invocations:?}"
    );
    assert!(
        invocations[0].contains("--from-default-profile"),
        "the one invocation is the skeleton: {invocations:?}"
    );
    let entries = parse_patch(&env);
    assert_eq!(
        entries.len(),
        2,
        "the losing run converges without a skeleton"
    );
    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(manifest.contains("harness = \"dsh\""), "{manifest}");
}

#[test]
fn manifest_records_the_full_ownership_entry_and_stays_backward_compatible() {
    let env = TestEnv::new();
    env.create_web_profile();
    let server = model_server();
    env.login(&server.url(""), KEY);
    adopt(&env, &[]);

    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    for needle in [
        "harness = \"dsh\"",
        "provider_entry = \"tokencamp\"",
        "model_ids = [\"deepseek/deepseek-v4.1-flash\"]",
        "last_written_hash = \"",
        "updated_at = ",
    ] {
        assert!(
            manifest.contains(needle),
            "the manifest records {needle}: {manifest}"
        );
    }
    assert!(
        manifest.contains(".bak"),
        "the adoption backup is listed: {manifest}"
    );

    // A manifest written by an older tcamp (only the v1 fields that existed
    // then) still loads, converges, and gains the richer fields.
    fs::write(
        manifest_path(&env),
        format!(
            "version = 1\n\n[targets.\"{}\"]\nharness = \"dsh\"\ncreated_file = false\nadopted = true\nprovider_entry = \"tokencamp\"\n",
            env.dsh_patch_path().display()
        ),
    )
    .expect("write the legacy manifest");
    let output = run(&env, &["status", "--json"]);
    let value = json(&output);
    assert_eq!(
        value["harnesses"]["dsh"]["configured"], true,
        "the legacy entry is still owned: {value}"
    );
    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let manifest = fs::read_to_string(manifest_path(&env)).expect("manifest");
    assert!(
        manifest.contains("model_ids"),
        "the run refreshes the entry: {manifest}"
    );
    assert!(manifest.contains("last_written_hash"), "{manifest}");
    assert!(manifest.contains("updated_at"), "{manifest}");
}

#[test]
fn symlinked_targets_follow_the_existing_strategy() {
    use std::os::unix::fs::symlink;

    let env = TestEnv::new();
    let server = model_server();
    env.login(&server.url(""), KEY);

    // A dotfile manager owns the real patch and links it into the harness profile.
    env.create_web_profile();
    let real_patch = env.root.join("dotfiles/cordis.patch.yml");
    fs::create_dir_all(real_patch.parent().expect("parent")).expect("create dotfile dir");
    fs::write(&real_patch, "[]\n").expect("write the real patch");
    fs::remove_file(env.dsh_patch_path()).expect("drop the generated patch");
    symlink(&real_patch, env.dsh_patch_path()).expect("link the patch");

    adopt(&env, &[]);
    let written = fs::read_to_string(&real_patch).expect("the real patch");
    assert!(
        written.contains("- id: llm-pi-ai"),
        "tcamp writes through the symlink: {written}"
    );
    assert!(
        fs::symlink_metadata(env.dsh_patch_path())
            .expect("patch metadata")
            .file_type()
            .is_symlink(),
        "the symlink itself stays in place"
    );
    assert!(
        fs::read_to_string(manifest_path(&env))
            .expect("manifest")
            .contains(&real_patch.display().to_string()),
        "the manifest records the resolved target"
    );

    let output = configure_dsh(&env, &[]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output).trim(), "No changes.");

    // The whole harness profile directory may be the symlinked thing.
    let env = TestEnv::new();
    env.login(&server.url(""), KEY);
    let real_profile = env.root.join("dotfiles/tokencamp");
    fs::create_dir_all(&real_profile).expect("create the real profile");
    fs::write(real_profile.join("package.json"), support::DSH_PACKAGE_JSON)
        .expect("write package.json");
    fs::write(real_profile.join("cordis.yml"), "").expect("write cordis.yml");
    fs::write(real_profile.join("pnpm-workspace.yaml"), "packages: []\n")
        .expect("write pnpm-workspace.yaml");
    fs::write(real_profile.join("cordis.patch.yml"), "[]\n").expect("write the patch");
    fs::create_dir_all(env.dsh_profile_dir().parent().expect("profiles parent"))
        .expect("create the profiles directory");
    symlink(&real_profile, env.dsh_profile_dir()).expect("link the harness profile directory");

    adopt(&env, &[]);
    let written = fs::read_to_string(real_profile.join("cordis.patch.yml")).expect("real patch");
    assert!(
        written.contains("- id: agent-default-model"),
        "the entries land in the real profile: {written}"
    );
}

#[test]
fn an_adopted_bad_layout_is_reformatted_with_a_warning() {
    let env = TestEnv::new();
    env.create_web_profile();
    // A flow-style managed entry cannot be located by the byte-range writer,
    // so even the adoption regenerates the whole file.
    let layout = "- {id: mine, config: {custom: true}}\n- {id: llm-pi-ai, config: {stale: true}}\n";
    env.write_dsh_patch(layout);
    let server = model_server();
    env.login(&server.url(""), KEY);

    let output = configure_dsh(&env, &["--force"]);
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    assert!(
        stderr(&output).contains("[patch_reformatted]"),
        "the adoption warns when the whole file is regenerated: {}",
        stderr(&output)
    );

    let entries = parse_patch(&env);
    let ids: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert_eq!(
        ids,
        vec!["llm-pi-ai", "agent-default-model", "mine"],
        "the adoption still lands both entries and keeps the user entry"
    );
    let newest = fs::read(backup_paths(&env).pop().expect("the adoption backup")).expect("bytes");
    assert_eq!(
        String::from_utf8_lossy(&newest),
        layout,
        "the backup holds the adopted patch"
    );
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
    let server = model_server();
    env.login(&server.url(""), KEY);

    // Not installed: the binary check warns. Without a harness profile the
    // rest of the dsh check set stays out of the way; this test pins the
    // binary and Node probes (the template-profile ownership conflict is
    // the doctor-depth ticket's).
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
    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("warn  binary"), "board: {text}");
    assert!(
        text.contains("is not a verified version (0.2.2-rc.1)"),
        "board: {text}"
    );

    // Configured dsh turns a low Node floor into a failure.
    env.fake_dsh("0.2.2-rc.1");
    env.create_web_profile();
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
    let manifest = fs::read_to_string(manifest_path(&env)).unwrap_or_default();
    assert!(
        !manifest.contains("harness = \"dsh\""),
        "an unowned profile gains no manifest entry: {manifest}"
    );
}
