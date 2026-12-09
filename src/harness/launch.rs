use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::errors::TcampError;
use crate::harness::Harness;
use crate::warnings::Warning;

pub fn binary_path(harness: Harness) -> Option<PathBuf> {
    binary_on_path(harness.binary())
}

/// The first executable `name` on PATH, in PATH order.
pub fn binary_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| is_executable(candidate))
}

pub fn require_binary(harness: Harness) -> Result<PathBuf, TcampError> {
    binary_path(harness).ok_or_else(|| {
        TcampError::harness_not_found(
            format!("{} is not installed or not on PATH", harness.binary()),
            format!(
                "install {} ({}), or re-run with `--no-launch` to write the configuration only",
                harness.binary(),
                install_url(harness)
            ),
        )
    })
}

fn install_url(harness: Harness) -> &'static str {
    match harness {
        Harness::Claude => "https://docs.anthropic.com/en/docs/claude-code/setup",
        Harness::Pi => "https://github.com/badlogic/pi-mono",
        Harness::Kimi => "https://www.kimi.com/code",
        Harness::Dsh => "https://github.com/deepseek-ai/deepseek-harness",
    }
}

pub fn exec(
    harness: Harness,
    binary: &Path,
    args: &[OsString],
    environment: &[(String, String)],
) -> Result<(), TcampError> {
    let mut command = Command::new(binary);
    command.args(args);
    for (key, value) in environment {
        command.env(key, value);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        let error = command.exec();
        Err(TcampError::io(
            format!("failed to launch {}: {error}", harness.binary()),
            format!(
                "check that {} is executable and try again",
                binary.display()
            ),
        ))
    }

    #[cfg(not(unix))]
    {
        let status = command.status().map_err(|error| {
            TcampError::io(
                format!("failed to launch {}: {error}", harness.binary()),
                format!(
                    "check that {} is executable and try again",
                    binary.display()
                ),
            )
        })?;
        if status.success() {
            Ok(())
        } else {
            Err(TcampError::io(
                format!(
                    "{} exited with status {}",
                    harness.binary(),
                    status.code().unwrap_or(1)
                ),
                "fix the harness error and try again",
            ))
        }
    }
}

pub fn version_warning(harness: Harness, binary: &Path, floor: &str) -> Option<Warning> {
    let output = Command::new(binary).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = parse_version(&text)?;
    let floor = parse_version(floor)?;
    if version >= floor {
        return None;
    }
    Some(Warning::new(
        "harness_version",
        format!(
            "{} {} is below the tested version {}; the launch will continue",
            harness.binary(),
            render_version(version),
            render_version(floor)
        ),
    ))
}

pub(crate) fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    text.split_whitespace().find_map(|token| {
        let token = token.trim_start_matches('v');
        let core = token.split(['-', '+']).next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        Some((major, minor, patch))
    })
}

pub(crate) fn render_version((major, minor, patch): (u64, u64, u64)) -> String {
    format!("{major}.{minor}.{patch}")
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    path.metadata()
        .map(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}
