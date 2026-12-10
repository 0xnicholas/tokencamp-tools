#![cfg(unix)]

mod support;

use support::TestEnv;
use support::model_server;
use support::pty::{PtyStep, run_pty};

const KEY: &str = "sk-0123456789abcdef0123456789abcdef";

fn configure_pi(env: &TestEnv) {
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.command().args(["pi", "--no-launch"]).assert().success();
}

#[test]
fn confirming_the_uninstall_plan_removes_the_managed_configuration() {
    let env = TestEnv::new();
    configure_pi(&env);

    let mut command = env.std_command();
    command.args(["uninstall"]);
    let output = run_pty(
        command,
        &[PtyStep {
            await_text: "Proceed with uninstall? [y/N] ",
            send: "y\n",
        }],
    );

    assert_eq!(
        output.status.as_ref().and_then(|status| status.code()),
        Some(0),
        "pty output: {}",
        output.output
    );
    assert!(
        output.output.contains("Uninstall plan:"),
        "pty output: {}",
        output.output
    );
    assert!(!env.pi_models_path().exists());
    assert!(!env.pi_settings_path().exists());
    assert!(env.credentials_path().exists());
}

#[test]
fn declining_the_uninstall_plan_keeps_everything() {
    let env = TestEnv::new();
    configure_pi(&env);
    let models = std::fs::read(env.pi_models_path()).expect("read models");

    let mut command = env.std_command();
    command.args(["uninstall"]);
    let output = run_pty(
        command,
        &[PtyStep {
            await_text: "Proceed with uninstall? [y/N] ",
            send: "n\n",
        }],
    );

    assert_eq!(
        output.status.as_ref().and_then(|status| status.code()),
        Some(0),
        "pty output: {}",
        output.output
    );
    assert!(
        output.output.contains("No changes."),
        "pty output: {}",
        output.output
    );
    assert_eq!(
        std::fs::read(env.pi_models_path()).expect("models still exist"),
        models
    );
    assert!(env.pi_settings_path().exists());
}

fn configure_dsh(env: &TestEnv) {
    let server = model_server();
    env.login(&server.url(""), KEY);
    env.create_web_profile();
    env.command()
        .args(["dsh", "--no-launch", "--force"])
        .assert()
        .success();
}

fn dsh_patch(env: &TestEnv) -> String {
    std::fs::read_to_string(env.dsh_patch_path()).expect("read cordis.patch.yml")
}

fn dsh_manifest(env: &TestEnv) -> String {
    std::fs::read_to_string(env.xdg_config.join("tokencamp/managed.toml")).unwrap_or_default()
}

#[test]
fn confirming_the_dsh_uninstall_strips_the_entries_and_keeps_the_profile() {
    let env = TestEnv::new();
    configure_dsh(&env);

    let mut command = env.std_command();
    command.args(["uninstall", "--harness", "dsh"]);
    let output = run_pty(
        command,
        &[PtyStep {
            await_text: "Proceed with uninstall? [y/N] ",
            send: "y\n",
        }],
    );

    assert_eq!(
        output.status.as_ref().and_then(|status| status.code()),
        Some(0),
        "pty output: {}",
        output.output
    );
    assert!(
        output.output.contains("Uninstall plan:"),
        "pty output: {}",
        output.output
    );
    let patch = dsh_patch(&env);
    assert!(
        !patch.contains("llm-pi-ai") && !patch.contains("agent-default-model"),
        "both managed entries are gone: {patch}"
    );
    assert!(env.dsh_patch_path().exists(), "the patch file is kept");
    assert!(
        env.dsh_profile_dir().join("package.json").exists(),
        "the generated files are kept"
    );
    assert!(
        !dsh_manifest(&env).contains("harness = \"dsh\""),
        "the manifest entry is gone"
    );
    assert!(
        output.output.contains("Harness profile:"),
        "the kept profile hint shows: {}",
        output.output
    );
}

#[test]
fn declining_the_dsh_uninstall_keeps_everything() {
    let env = TestEnv::new();
    configure_dsh(&env);
    let patch_before = dsh_patch(&env);

    let mut command = env.std_command();
    command.args(["uninstall", "--harness", "dsh"]);
    let output = run_pty(
        command,
        &[PtyStep {
            await_text: "Proceed with uninstall? [y/N] ",
            send: "n\n",
        }],
    );

    assert_eq!(
        output.status.as_ref().and_then(|status| status.code()),
        Some(0),
        "pty output: {}",
        output.output
    );
    assert!(
        output.output.contains("No changes."),
        "pty output: {}",
        output.output
    );
    assert_eq!(dsh_patch(&env), patch_before);
    assert!(
        dsh_manifest(&env).contains("harness = \"dsh\""),
        "the manifest entry stays"
    );
}
