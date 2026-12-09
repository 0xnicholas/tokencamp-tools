# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-09

### Added

- Pi exposes `deepseek/deepseek-v4.1-flash` from the shared catalog as
  `DeepSeek V4.1 Flash` (alias `deepseek-v4.1-flash`, context 1,048,576,
  curated max output 32,768), growing Pi's exposed models from five to six;
  updates to an existing `models.json` are append-only and leave the order,
  comments, trailing commas, key order, and whitespace of existing entries
  byte-identical (#55).
- The Pi entry for `deepseek-v4.1-flash` sets model-level `samplingParams`
  to `{"thinking":{"type":"disabled"}}` because the tokencamp API does not
  round-trip `reasoning_content`, so the Pi tool loop runs thinking-disabled
  for this model (#55).

### Changed

- `README.md` and `README.zh-CN.md` now link to the docs site as the sole
  authority and repeat only the install, quickstart, Config target, and
  security facts; troubleshooting, limitations, and uninstall moved to docs.

### Fixed

- The stalled-model-check budget test no longer flakily fails when the whole
  suite runs on a loaded machine: it asserts check overlap and give-up time
  at the stalling server instead of wall-clock totals, keeping the parallel
  2s budget regression guard (#48).
- The PTY tests (`auth_tty`, `cli_tty`, `config_tty`, `uninstall_tty`,
  `doctor`) no longer flakily time out under full-suite load: each PTY
  interaction waits on a generous 30s hang guard instead of a tight 10s
  window, and the PTY helper now kills and reaps the child on every exit
  path (including the wait-timeout panic path), so failing runs can no
  longer leak orphaned `tcamp`/harness processes or hang the reader thread
  (#49).

## [0.1.0] - 2026-11-07

### Added

- `tcamp login`, `logout`, `status`, and `doctor` commands for managing one
  tokencamp Connection and its Credential.
- Claude Code support through a tcamp-owned Overlay and `claude --settings`,
  with Launch-time API key injection.
- Pi support through `providers.tokencamp` in `models.json` and five exposed
  Catalog models.
- Kimi Code support through `[providers.tokencamp]` in `config.toml` and
  `tokencamp/*` model aliases.
- Ownership manifest, atomic writes, backups, Drift detection, Conflict
  handling with `--force`, and safe `tcamp uninstall`.
- Release archives for aarch64/x86_64 macOS and x86_64/aarch64 Linux musl,
  with `SHA256SUMS`, build provenance, and `install.sh`.
- Release gates for archive size and offline startup latency.

### Changed

- Pinned `jsonc-parser` to `0.26` so the crate keeps the Rust 1.85 MSRV;
  Pi's JSONC comment, trailing-comma, and key-order preservation is unchanged.

[Unreleased]: https://github.com/0xnicholas/tokencamp-tools/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/0xnicholas/tokencamp-tools/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/0xnicholas/tokencamp-tools/releases/tag/v0.1.0
