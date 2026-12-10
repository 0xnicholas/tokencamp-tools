# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2026-12-11

### Added

- `tcamp dsh` (experimental) configures and launches the DeepSeek Harness:
  it writes the two tcamp-owned entries into `cordis.patch.yml` inside the
  web harness profile — the `llm-pi-ai` provider (`api: openai-completions`,
  `baseURL` normalized from the configured root, `apiKeyEnv: TOKENCAMP_API_KEY`,
  provider-level `reasoning: off`) with the six shared catalog models and
  `agent-default-model` defaulting to `deepseek/deepseek-v4.1-flash` — and
  generates the harness profile skeleton through `dsh` itself when the
  directory is missing (#57, #58). The web harness profile is the only
  supported profile, and Launch starts the dsh Web UI; dsh has no `--model`
  command-line switch, so model selection goes through tcamp's
  `agent-default-model` rewrite or the Web UI picker.
- dsh support carries its own preflight gates: Node.js 24.9.0 or newer must
  be first on PATH, and the dsh version is compared as whole strings against
  the Verified version whitelist (currently `0.2.2-rc.1`); off-whitelist
  versions warn and continue, the install hint pins
  `@deepseek-ai/dsh@<latest verified>`, and tcamp never installs or upgrades
  dsh or Node. The whitelist is provisional until COMPAT-05 and SMOKE-04
  confirm the final value (#52).
- The dsh credential store resolves ahead of the launch environment: a
  stored `TOKENCAMP_API_KEY` ref in `$DSH_HOME/.credentials.yaml` blocks
  launch with `config_conflict` before any write, and `--force` does not
  bypass shadowing, while `--no-launch` and `--dry-run` warn with
  `shadowing_conflict` and still write the configuration (#60).
- `tcamp uninstall` understands dsh: by default it strips only the two
  tcamp-managed entries and keeps the harness profile, sessions, credentials,
  and logs untouched; `--force` deletes the whole harness profile but refuses
  while it contains files tcamp did not generate (#61).
- `tcamp status` marks dsh in a new `Stability` column (the three older
  harnesses stay `stable`; dsh is `experimental`) and reports an
  `experimental` field per harness in `--json`.
- `tcamp doctor` runs the full dsh check set: `harness.dsh.binary`
  (Verified version probe), `harness.dsh.node` (Node.js 24.9.0 or newer),
  config parsing, ownership and drift of `cordis.patch.yml`, credential-store
  shadowing, the six-model mapping, and backups; `--network` probes all six
  model ids, and `--verify` defaults to `deepseek/deepseek-v4.1-flash` when
  only dsh is selected (#62).
- Limitations of this release, recorded here instead of a Known limitations
  section: Thinking is unverified through tokencamp: keep Effort at Off.
  `tokencamp/auto` is unverified (the local gateway returned `502
  upstream_error` at route selection) and stays in the six-model list for
  catalog consistency. Vision is untested. The production Base URL
  (`https://api.tokencamp.com/v1`) is unverified until its first real use.
  Symlinked harness profile directories and the runtime behavior of `--patch`
  passthrough are unverified (#52).

### Changed

- `README.md` and `README.zh-CN.md` list DeepSeek Harness (experimental)
  alongside Claude Code, Pi, and Kimi Code in the opening paragraph, the
  Quickstart commands, and the Config target table.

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

[Unreleased]: https://github.com/0xnicholas/tokencamp-tools/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/0xnicholas/tokencamp-tools/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/0xnicholas/tokencamp-tools/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/0xnicholas/tokencamp-tools/releases/tag/v0.1.0
