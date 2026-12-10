# tcamp Release Checklist

Every release records its evidence in a version block below. Acceptance tier
for every release: the Tier T1 automated matrix plus the Tier T2 manual
smoke, compatibility, and documentation review.

Result vocabulary: `pass` means the row's full expected behavior was executed locally and passed; `partial` means part of the row was executed locally and the remainder is release-only or has no direct test; `skipped` means the row requires a tag/release and was not executed; `blocked` means a required prerequisite is missing; `deferred` means the SPEC explicitly defers the row; `fail` means an executed check failed. Release-only portions are called out in Notes.

## v0.3.0

Scope: the dsh release — `tcamp dsh` (experimental) support for the DeepSeek
Harness per #52: the `llm-pi-ai` provider patch and six-model catalog in the
web harness profile, skeleton generation through `dsh`, the preflight gates
(Node.js ≥ 24.9.0, the Verified version whitelist), credential-store
shadowing, status/doctor/uninstall depth, and the release assets (README
EN/ZH, CHANGELOG, gate-script `DSH_HOME` isolation) assembled by #63.
Prepared on `integration/dsh` at branch `ticket/dsh-63-release`; the release
manager merges into `main` and tags `v0.3.0` from `origin/main` after the
gates below pass. The T1 matrix rows follow `SPEC.md` section 5: the dsh
increment adds 31 T1 rows (CFG-DSH-01..18, CLI-15..19, DR-13..15, MOD-07,
PKG-09, RED-01..03), and the T2 matrix adds COMPAT-05, SMOKE-04, and DOC-08.
Environment for the local run: macOS 13.7.8 (Ventura), Intel x86_64,
rustc/cargo 1.98.1 stable toolchain plus Rust 1.85.0. The deterministic suite
exercises dsh through the fake `dsh`/fake `node` fixtures with an isolated
`DSH_HOME`; the real-dsh executions are the pending T2 rows below.

### Local T1 run

| Command | Result | Measurement / note |
| --- | --- | --- |
| `cargo fmt --all -- --check` | pass | 0 diffs |
| `cargo clippy --all-targets --locked -- -D warnings` | pass | 0 warnings |
| `cargo test --locked` | pass | 495 passed, 0 failed, 1 ignored (the release-perf test, run separately below) |
| `cargo +1.85.0 check --all-targets --locked` | pass | MSRV 1.85.0 check completed |
| `cargo build --release --locked` | pass | `target/release/tcamp` 5,003,624 B; `tcamp --version` prints `tcamp 0.3.0` |
| `sh scripts/package.sh 0.3.0 x86_64-apple-darwin target/release/tcamp /tmp/tcamp-dist-2026-12-11` | pass | archive 2,388,021 B; entries `tcamp`, `LICENSE`; `.sha256` plus two-space `SHA256SUMS` |
| `sh scripts/check-release-gates.sh target/release/tcamp /tmp/tcamp-dist-2026-12-11/tcamp-0.3.0-x86_64-apple-darwin.tar.gz` | pass | p95 `--version` 29.1 ms, `--help` 25.5 ms, `status` 27.0 ms, `doctor` 29.1 ms (limits 100/100/500/500); the script's isolation env now includes a created `DSH_HOME` |
| `cargo test --locked --test perf -- --ignored` | pass | 1 passed; p95 `--version` 14.2 ms, `--help` 21.6 ms, `status` 21.7 ms, `doctor` 14.4 ms |
| `sh scripts/install-smoke.sh` | pass | `install-smoke: ok`; tampered checksum refused, existing install preserved, shellcheck and `sh -n` clean |

### T1 matrix (dsh increment)

Each dsh matrix ID from the `SPEC.md` section 5 matrix (#52) gets one row;
the Evidence column cites the suite that pins the row's expected behavior.
The full suite reran green at this tree; the deterministic dsh coverage runs
against the fake `dsh`/`node` fixtures, while real-dsh behavior is executed
by COMPAT-05/SMOKE-04 below.

| ID | Area | Evidence | Result | Notes |
| --- | --- | --- | --- | --- |
| CFG-DSH-01 | Skeleton creation | `tests/config_dsh.rs` | pass | Fake `dsh` argv is exactly `--profile tokencamp --from-default-profile web --dump-config`; skeleton failure exits 1 with code `io`, the manual-command hint, and no dsh stderr forwarding. |
| CFG-DSH-02 | Missing dsh + missing Harness profile | `tests/config_dsh.rs` | pass | `harness_not_found` exit 2 before any write; hint pins `@deepseek-ai/dsh@<latest verified>` and Node.js ≥ 24.9. |
| CFG-DSH-03 | Missing dsh + existing Harness profile | `tests/config_dsh.rs` | pass | Exit 0; `cordis.patch.yml` updates without calling `dsh` or probing Node. |
| CFG-DSH-04 | Provider patch | `tests/config_dsh.rs` | pass | Writes `llm-pi-ai` (`openai-completions`, normalized `baseURL`, `apiKeyEnv: TOKENCAMP_API_KEY`, provider `reasoning: off`, route compat switches, six models) and `agent-default-model` defaulting to `deepseek/deepseek-v4.1-flash`; repeat runs print `No changes.` and write nothing. |
| CFG-DSH-05 | Models/flags | `tests/config_dsh.rs` | pass | The six canonical ids write `agent-default-model`; aliases and invalid values exit 2 without writing, hint lists the six ids. |
| CFG-DSH-06 | Unowned conflict | `tests/config_dsh.rs` | pass | `config_conflict` exit 2, zero writes, hint explains the `--force` adopt. |
| CFG-DSH-07 | Force adopt (web) | `tests/config_dsh.rs` | pass | `--force` backs up first, merges the two managed entries, keeps user entries and comments, records `adopted=true`. |
| CFG-DSH-08 | Non-web reject | `tests/config_dsh.rs` | pass | `--force` still refuses with `config_conflict`; the bundles list is printed. |
| CFG-DSH-09 | Semantic drift | `tests/config_dsh.rs` | pass | `config_drift` warning; backup first, then the managed entries are rewritten; user entries and comments stay byte-identical. |
| CFG-DSH-10 | Decorative `name:` ignored | `tests/config_dsh.rs` | pass | dsh-added `name:` keys do not count as drift; no warning, no rewrite. |
| CFG-DSH-11 | Layout fallback | `tests/config_dsh.rs` | pass | Flow-style/`id`-not-first patches are regenerated whole with `patch_reformatted` and a backup. |
| CFG-DSH-12 | Unreadable YAML | `tests/config_dsh.rs` | pass | `config_unreadable` exit 2; no write or backup, `--force` does not help. |
| CFG-DSH-13 | Harness profile recreated | `tests/config_dsh.rs` | pass | Deleting the directory rebuilds the skeleton with the `profile_recreated` warning. |
| CFG-DSH-14 | Backups | `tests/config_dsh.rs` | pass | Timestamped `0600` backups before each rewrite, keep 3. |
| CFG-DSH-15 | Lock & symlink | `tests/config_dsh.rs` | pass | Locks `dsh-cordis.patch.yml.lock`; symlink handling follows the shared config-engine policy. |
| CFG-DSH-16 | Dry-run | `tests/config_dsh.rs` | pass | No subprocess, network, lock, or write; unified diff; the skeleton is marked as would-be-created by dsh. |
| CFG-DSH-17 | No template reset | `tests/config_dsh.rs` | pass | When the directory exists, the recorded argv never contains `--from-default-profile`. |
| CFG-DSH-18 | Shadowing | `tests/shadowing.rs` | pass | A `TOKENCAMP_API_KEY` ref (both layouts) blocks launch and `--force` does not bypass; `--no-launch`/`--dry-run` warn `shadowing_conflict`; unreadable stores report per mode; `DEEPSEEK_API_KEY` is not shadowing; values never printed. |
| CLI-15 | dsh CLI & Launch | `tests/cli.rs` | pass | `after_help`, `Detected harnesses:`, and the codex hint list `dsh (experimental)`; passthrough guard for `--profile`/`--from-default-profile`; launch argv and env exact; the experimental note follows the version warning; `--base-url` lands in the patch. |
| CLI-16 | dsh TTY first run | `tests/cli_tty.rs`, `tests/config_tty.rs` | pass | TTY hidden input → probe → `Write it? [Y/n]` → launch; `--yes` skips; non-TTY without a key exits 2 with `missing_key`. |
| CLI-17 | dsh status | `tests/status.rs` | pass | dsh row shows the `$DSH_HOME` target; the configured/conflict matrix follows the four states; the human table gains `Stability` (`stable`×3, dsh `experimental`) and `--json` reports `experimental` per harness. |
| CLI-18 | dsh uninstall (default) | `tests/uninstall.rs` | pass | Only the two managed entries are stripped; the patch, generated files, and the `$DSH_HOME` root (sessions/storages/logs/credentials) stay byte-identical; drifted entries `keep` with `config_drift` until `--force`. |
| CLI-19 | dsh uninstall (`--force` / plan / UX) | `tests/uninstall.rs`, `tests/uninstall_tty.rs` | pass | `--force` deletes a clean profile directory; foreign files are refused with the full list and zero changes; dry-run plans `remove`/`keep`/`delete`/`none`; non-TTY without `--yes` exits 2; TTY asks `Proceed with uninstall? [y/N]`. |
| DR-13 | dsh preflight | `tests/preflight.rs` | pass | Node gate runs before any write (missing/22.x/23.x); off-whitelist versions warn `harness_version` and continue; shadowing behaves per CFG-DSH-18; model 404 exits 2 before the skeleton; `--dry-run` probes nothing. |
| DR-14 | dsh doctor (offline) | `tests/doctor.rs`, `tests/doctor_json.rs` | pass | The seven `harness.dsh.*` checks cover pass/warn/fail/skip; an uninstalled dsh only warns and exits 0; the board header says `dsh (experimental)`; JSON stays read-only. |
| DR-15 | dsh doctor (network/verify) | `tests/doctor_network.rs` | pass | `--network --harness dsh` probes all six model ids (200 pass, 404/network fail); `--verify` sends at most one chat request, defaulting to `deepseek/deepseek-v4.1-flash` for a dsh-only filter. |
| MOD-07 | dsh models | `tests/config_dsh.rs`, `tests/models.rs` | pass | The six shared catalog models reuse the shared order and context/output values; default `deepseek/deepseek-v4.1-flash`; provider `reasoning: off`; `reasoningEfforts` on the two DeepSeek models; the vision model declares `input: [text, image]`. |
| PKG-09 | dsh release gates | `tests/packaging.rs`, `tests/perf.rs`, `tests/docs.rs` | pass | `scripts/check-release-gates.sh` isolates `DSH_HOME` and creates the directory; latency (startup p95 ≤ 100 ms, offline p95 ≤ 500 ms) and size (≤ 15 MiB / 6 MiB) limits unchanged; no "installed-dsh doctor" gate; YAML dependency passes `deny.toml`; README EN/ZH and CHANGELOG pass the D1–D6 doc tests. |
| RED-01 | dsh key boundary | `tests/redaction.rs`, `tests/config_dsh.rs` | pass | The sentinel key appears in no artifact (patch, manifest, backups, lock, stdout/stderr/JSON); skeleton failure does not forward dsh stderr. |
| RED-02 | YAML literal `apiKey` | `tests/redaction.rs` | pass | Dry-run diffs, JSON diffs, and uninstall plans mask a literal `apiKey: sk-...`; the full value never appears. |
| RED-03 | Shadowing redaction | `tests/shadowing.rs`, `tests/redaction.rs` | pass | Detection reads key names only; messages name the store path and ref; the planted fake secret appears in no output. |

### T2 matrix (manual)

Core path (any fail is a dsh NO-GO: `v0.3.0` is not tagged and
`integration/dsh` does not merge into `main`): the dsh Web UI launches, all
six models are visible, `deepseek/deepseek-v4.1-flash` is the default, the
reply streams, one non-thinking tool loop runs, `--model` switching takes
effect through tcamp's rewrite of `agent-default-model`, COMPAT-05 passes
for every whitelisted dsh version, and every dsh T1 row above is `pass`.
Non-core capabilities fail to a conditional GO with the limitation recorded
in the CHANGELOG entry, the release note, and the docs Known limitations
plus a re-verification trigger: vision; thinking + tools; the runtime
behavior of `--patch` passthrough. Stable harnesses are never blocked by
dsh. SMOKE-04 does not allow "accepted as blocked" (the issue #46
re-acceptance clause covers SMOKE-01/02 only), and DOC-08 is a hard gate:
`v0.3.0` is not tagged while the docs site lacks the dsh pages. The
sign-off is still the release manager. All three rows are `pending` until
the release manager executes them; they cannot be pre-filled by this
release-prep branch.

| ID | Date | OS/arch | Harness version | Key (masked) | Result | Request ID | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COMPAT-05 | pending | — | — | — | pending | — | For each whitelisted dsh version (currently `0.2.2-rc.1`): real `@deepseek-ai/dsh` on Node.js ≥ 24.9, synthetic key, isolated `DSH_HOME`. Run `tcamp dsh --no-launch`, `dsh --profile tokencamp --dump-config`, `tcamp dsh -- --version`, `tcamp status`, `tcamp doctor`. Pass: the four generated files plus the two entries are written; `--dump-config` exits 0 and contains `providers.tokencamp` with the six models; `--version` prints the expected version; `harness.dsh.binary` and `harness.dsh.node` pass; record the Node and dsh versions. |
| SMOKE-04 | pending | — | — | — | pending | — | Requires a COMPAT-05-verified dsh version, a real tokencamp key, and a runnable desktop/browser. Run `tcamp dsh` (Web UI): streaming conversation, one read-file + edit/command tool loop, `tcamp dsh --model deepseek/deepseek-v4-pro` and `--model tokencamp/auto` switching. Non-core sub-items: vision; thinking + tools; confirm High/Max Effort optionality and the warning under the final `reasoning: off` patch (E2E gap). Record date, OS/arch, dsh and Node versions, masked key, request id. SMOKE-04 does not allow "accepted as blocked". |
| DOC-08 | pending | — | — | — | pending | — | README EN/ZH pass the D1–D6 doc tests (automated, green above). The docs site Start / Reference / Troubleshooting / Security pages must cover the #52 §14 dsh content per the DOC-08 review checklist below. Hard gate: `v0.3.0` is not tagged while the docs site lacks the dsh pages. Owner: release manager; the page changes land in tokencamp-www. |

### DOC-08 review checklist (tokencamp-www)

Handover list assembled from #52 §14 for the release manager to execute in
tokencamp-www before tagging `v0.3.0` (Start, Reference, Troubleshooting,
and Security and limitations pages):

- Install: Node.js 24.9.0 or newer, first on PATH; `npm install -g @deepseek-ai/dsh@<latest verified>`; off-whitelist versions only warn; tcamp never installs or upgrades dsh or Node.
- Configure: `tcamp dsh` and `--no-launch`; `--no-launch` still requires dsh on PATH when the harness profile is missing; `--` passthrough and the two rejected flags (`--profile`, `--from-default-profile`); `--model` accepts the six ids and only affects newly created agents; the Web UI defaults to `127.0.0.1:3080`; `tcamp dsh -- --no-open` and `tcamp dsh -- --port <n>`.
- Config targets: the target path; the two owned entries, everything else preserved; the other 3 generated files belong to dsh; backups keep 3; Drift semantics; `--force` adopts; non-web harness profiles are unsupported.
- status / doctor: the `Stability` column and the JSON `experimental` field; `harness.dsh.node`; the Verified version semantics.
- Uninstall: by default only the entries are stripped and the harness profile is kept; `--force` deletes the whole harness profile but refuses foreign files and lists them; sessions, credentials, and logs are never touched; dsh and Node are not uninstalled (`npm uninstall -g @deepseek-ai/dsh`).
- Troubleshooting: missing install / Node version; what an unverified version means; 401 after configuration → the credential store `TOKENCAMP_API_KEY` ref (launch blocks and `--force` does not bypass) and `DEEPSEEK_API_KEY` is not shadowing; manual `dsh --profile tokencamp --dump-config` caveats; do not re-configure while the Web UI is running; unowned → `--force` adopt, non-web manual; symlinked harness profile directories are unsupported; `--model` does not affect existing sessions; uninstall corners; dsh log privacy and `?token=` URLs must not be pasted publicly.
- Security and limitations / Known limitations: experimental status and graduation conditions; the web-only harness profile; the Verified version policy; credential priority; the key is never written into the harness profile; the dsh log caveat; the #52 §17 limitation list (thinking, `tokencamp/auto`, vision, production Base URL, no `--model` switch, auto `reasoningEfforts`, provisional whitelist, web-only profile, Pi tool-loop evidence).

## v0.2.0

Scope: the catalog increment only — `deepseek/deepseek-v4.1-flash` exposed to
Pi from the shared catalog, growing Pi's exposed models from five to six
(#55). No dsh content: the dsh release is #63 (`v0.3.0`) and lands on
`integration/dsh` after `v0.2.0` is tagged. Prepared on 2026-12-09 at
`release/v0.2.0`; the code is identical to `origin/main` at `8168deb` — the
release-prep commit changes release literals, docs, and this checklist only.
The release manager merges the release-prep PR into `main` and tags `v0.2.0`
from `origin/main`. Environment for the local run: macOS 13.7.8 (Ventura), Intel
x86_64, rustc/cargo 1.98.1 stable toolchain plus Rust 1.85.0; harness
prerequisites on PATH: `pi` 1.8.0 and `kimi` 2.1.1.

### Local T1 run

| Command | Result | Measurement / note |
| --- | --- | --- |
| `cargo fmt --all -- --check` | pass | 0 diffs |
| `cargo clippy --all-targets --locked -- -D warnings` | pass | 0 warnings |
| `cargo test --locked` | pass | 376 passed, 0 failed, 1 ignored (the release-perf test, run separately below) |
| `cargo +1.85.0 check --all-targets --locked` | pass | MSRV 1.85.0 check completed |
| `cargo build --release --locked` | pass | `target/release/tcamp` 4,717,000 B; `tcamp --version` prints `tcamp 0.2.0` |
| `sh scripts/package.sh 0.2.0 x86_64-apple-darwin target/release/tcamp /tmp/tcamp-dist-2026-12-09` | pass | archive 2,256,817 B; entries `tcamp`, `LICENSE`; `.sha256` plus two-space `SHA256SUMS` |
| `sh scripts/check-release-gates.sh target/release/tcamp /tmp/tcamp-dist-2026-12-09/tcamp-0.2.0-x86_64-apple-darwin.tar.gz` | pass | p95 `--version` 18.0 ms, `--help` 17.4 ms, `status` 17.1 ms, `doctor` 17.4 ms (limits 100/100/500/500) |
| `cargo test --locked --test perf -- --ignored` | pass | 1 passed; p95 `--version` 10.1 ms, `--help` 10.2 ms, `status` 10.6 ms, `doctor` 10.6 ms |
| `sh scripts/install-smoke.sh` | pass | `install-smoke: ok`; tampered checksum refused, existing install preserved, shellcheck and `sh -n` clean |

### T1 matrix

The canonical matrix, including each row's tier, precondition/fixture,
action, and expected result, is `SPEC.md` section 5, and the per-row evidence
record of the 107 T1 rows remains the `v0.1.0` block below. The full suite
reran green at the `v0.2.0` tree (376 passed, 0 failed, 1 ignored). The rows
whose expected behavior the catalog increment changed re-executed with
updated evidence (`SPEC.md`'s Pi-side prose for these rows, plus MOD-03, was
revised by #55); the table below is all `pass`. The four rows whose verdict
is partly release-only (CLI-11, PKG-02, PKG-03, NFR-02) keep their `partial`
status from the `v0.1.0` record; their remainder is enforced by the
`v0.2.0` tag-triggered workflow:

| ID | Area | Evidence | Result | Notes |
| --- | --- | --- | --- | --- |
| CFG-PI-03 | Models/defaults | `tests/config_pi.rs` | pass | Six models with context/maxTokens, no cost, defaults only if missing/empty; `deepseek/deepseek-v4.1-flash` context 1,048,576, curated max output 32,768. |
| CFG-PI-08 | Models/tool loop | `tests/config_pi.rs`, `tests/mock_pi.rs` | pass | Six models; openai-completions; mock routing carries `deepseek/deepseek-v4.1-flash`; two-round tool loop unchanged. |
| CFG-KIMI-02 | Models | `tests/config_kimi.rs` | pass | Still five aliases, context 1,048,576/262,144, max_output 8192, default only if missing; both `tokencamp/deepseek-v4.1-flash` spellings are rejected for Kimi. |
| CFG-KIMI-07 | Models/tool loop | `tests/config_kimi.rs`, `tests/mock_kimi.rs` | pass | Five aliases; type=openai; `/v1/chat/completions`; two-round tool loop unchanged. |
| MOD-01 | Static table | `tests/models.rs` | pass | Pi six, Kimi five, Claude main slot + four slots; the context/output table carries the new Pi entry. |
| MOD-04 | Kimi fields | `tests/config_kimi.rs` | pass | Aliases/canonical unchanged; max_output 8192; defaults only if empty. |
| MOD-06 | Validation | `tests/models.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/preflight.rs` | pass | Claude canonical only; Pi six, Kimi five; invalid exit 2; model 404 exit 2; network warn. |
| DR-09 | Models | `tests/doctor.rs`, `tests/doctor_network.rs` | pass | Static mapping is derived from each harness's exposure table (Pi 6, Kimi 5, Claude main + four slots); offline doctor reports `6 mapped model(s)` for Pi including `deepseek/deepseek-v4.1-flash`; online model 200/404/network unchanged. |

### T2 matrix (manual)

Recheck 2026-12-09: `TOKENCAMP_API_KEY` is absent and no credentials file
exists; `api.tokencamp.com` is still unreachable from this machine (TCP 443
connection timeout), and the tokencamp Base URL remains unprovisioned per
the release manager's #46 confirmation. SMOKE-01/02 therefore remain
`blocked`; the release manager accepted the two blocked rows per the issue
#46 re-acceptance clause as part of the sign-off below. COMPAT-02/03 were
rerun on 2026-12-09 against the `v0.2.0` binary with synthetic keys in clean
environments; no new row IDs were added.

| ID | Date | OS/arch | Harness version | Key (masked) | Result | Request ID | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SMOKE-01 | 2026-12-09 | macOS 13.7.8 x86_64 | Pi 1.8.0 on PATH | — (no real key; Base URL not provisioned) | blocked | — | Rechecked 2026-12-09: still `blocked`; accepted as blocked by the release manager for `v0.2.0` per the issue #46 re-acceptance clause (see the sign-off below). Run in a clean HOME/XDG/PI_CODING_AGENT_DIR with Pi on PATH: `printf '%s' "$TOKENCAMP_API_KEY" \| tcamp login --key-stdin && tcamp pi --no-launch && tcamp pi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` Expect exit 0, `TCAMP_SMOKE_OK` on stdout, no `error:` on stderr, and a single run under $0.01. |
| SMOKE-02 | 2026-12-09 | macOS 13.7.8 x86_64 | Kimi 2.1.1 on PATH | — (no real key; Base URL not provisioned) | blocked | — | Rechecked 2026-12-09: still `blocked`; accepted as blocked by the release manager for `v0.2.0` per the issue #46 re-acceptance clause (see the sign-off below). Run in a clean HOME/XDG/KIMI_CODE_HOME with Kimi on PATH: `printf '%s' "$TOKENCAMP_API_KEY" \| tcamp login --key-stdin && tcamp kimi --no-launch && tcamp kimi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` Expect exit 0, `TCAMP_SMOKE_OK` on stdout, no `error:` on stderr, and a single run under $0.01. |
| SMOKE-03 | 2026-11-08 | — | Claude 2.1.316 installed for COMPAT-01 | — | deferred | — | Deferred by SPEC (carried unchanged): trigger is ops adding an anthropic deployment (`deepseek/deepseek-v4.1-flash` or `deepseek/deepseek-v4-pro`, base URL `https://api.deepseek.com/anthropic`); owner is the release manager/ops. When unblocked, run `tcamp claude --no-launch` then `tcamp claude -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'`. |
| COMPAT-01 | 2026-11-08 | macOS 13.7.8 x86_64 | Claude 2.1.304 (commit 17ab70404e5b), 2.1.316 (commit cd7ceb459c68) | `sk-...cdef` (synthetic) | pass | — | Carried from the v0.1.0 record below: real Claude Code binaries in clean temp HOME/XDG/`CLAUDE_CONFIG_DIR` with the overlay written and parsed, seeded settings unchanged, shadowing behavior confirmed, no live `/v1/messages` request. v0.2.0 does not touch the Claude adapter, and the suite asserts Claude's slots and written config contain no `v4.1-flash`. |
| COMPAT-02 | 2026-12-09 | macOS 13.7.8 x86_64 | Pi 1.8.0 (floor 1.4.0) | `sk-...cdef` (synthetic) | pass | — | Real Pi 1.8.0 in a clean temp HOME/XDG/`PI_CODING_AGENT_DIR` with the `v0.2.0` binary. `tcamp pi --no-launch` wrote `models.json` and `settings.json` (the unreachable-API `model_check_failed` warning is the known non-blocking behavior); `pi --list-models --offline` listed all six tokencamp models including `deepseek/deepseek-v4.1-flash` (context 1.0M, max-out 32.8K, thinking: no, images: yes); with a pre-seeded JSONC file containing a `//` comment, a trailing comma, and an unknown provider, the existing entries stayed byte-identical and the tokencamp provider was appended in place; `tcamp pi -- --version` printed 1.8.0. No live request. |
| COMPAT-03 | 2026-12-09 | macOS 13.7.8 x86_64 | Kimi 2.1.1 (floor = current) | `sk-...cdef` (synthetic) | pass | — | Real Kimi 2.1.1 in a clean temp HOME/`KIMI_CODE_HOME` with the `v0.2.0` binary. `kimi doctor config` reported `config.toml` valid; `kimi provider list --json` showed `type=openai`, exactly five aliases with `maxOutputSize: 8192` each (default `tokencamp/glm-5.3`) and no v4.1-flash alias; `tcamp kimi -- --version` printed 2.1.1. |
| COMPAT-04 | 2026-11-07 | macOS 13.7.8 x86_64; macOS arm64 + Linux x86_64 CI | n/a | n/a | pass | — | Carried: local `cargo test` covers the generic config path on macOS x86_64 (rerun green 2026-12-09); CI coverage on macos-15 arm64 and ubuntu-latest x86_64 is unchanged. Linux arm64 is not separately covered. |
| DOC-01 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; the README whitelist section (v0.1.0 block) governs post-v0.1.0 README coverage. The v0.2.0 README change is version-literal-only (`v0.2`, `TCAMP_VERSION=v0.2.0`), and `tests/docs.rs` is green in the rerun. |
| DOC-02 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; quickstart unchanged in v0.2.0. |
| DOC-03 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; configuration section unchanged in v0.2.0. |
| DOC-04 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; troubleshooting is docs-only and unchanged. |
| DOC-05 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; security/limits unchanged in v0.2.0; SECURITY.md still points to Private Vulnerability Reporting (`tests/release_workflow.rs` green). |
| DOC-06 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; uninstall is docs-only and unchanged. |
| DOC-07 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Carried; README EN/ZH keep the six aligned H2s and glossary/ban rules (`tests/docs.rs` green in the rerun). |

### Pre-sign-off checks

- `release/v0.2.0` merged into `main` as `1967af3` (PR #66); every PR check
  passed on the identical tree, and the tag is an ancestor of `origin/main`.
- The tag-triggered release workflow ([run
  48466394563](https://github.com/0xnicholas/tokencamp-tools/actions/runs/48466394563))
  is green: the four target builds and their `--version` checks, the full
  four-archive set with `.sha256` files, `SHA256SUMS`, and `install.sh`, the
  size/latency gates, and the publish job (release notes extracted from
  `## [0.2.0]`).
- SMOKE-01/02 remain blocked (no real tokencamp API key; the Base URL is not
  provisioned); the release manager accepts both blocked rows per the issue
  #46 re-acceptance clause below.
- SMOKE-03 remains deferred by SPEC (ops anthropic deployment); it does not
  block `v0.2.0`.
- The repository has no P0/P1 priority labels; the release manager confirms
  no open P0/P1 remains.

### Release sign-off

Signed by the release manager for `v0.2.0` after explicitly accepting the
blocked SMOKE-01/02 rows. COMPAT-01..04 and DOC-01..07 are complete; the
release-time checks are enforced by the tag-triggered workflow, and no open
P0/P1 remains.

| Role | Name | Date | Tag |
| --- | --- | --- | --- |
| Release manager | 0xnicholas | 2026-12-10 | v0.2.0 |

### Release result

- Tag: `v0.2.0` at `1967af3` (merge commit of PR #66).
- Workflow: [run 48466394563](https://github.com/0xnicholas/tokencamp-tools/actions/runs/48466394563) — `verify`, all four target `build` jobs, and `publish` succeeded.
- Release: [tcamp 0.2.0](https://github.com/0xnicholas/tokencamp-tools/releases/tag/v0.2.0); normal release (not a prerelease), notes extracted from `## [0.2.0]`.
- Assets: four `.tar.gz` targets, four `.sha256` files, `SHA256SUMS`, and `install.sh`; `shasum -a 256 -c SHA256SUMS` passed; every archive contains only `tcamp` and `LICENSE`; the x86_64 macOS binary reports `tcamp 0.2.0`.
- Note: the `main` push CI `test (macos-15)` job was cancelled by GitHub runner capacity; the identical tree passed that job in PR #66, and the tag workflow's `verify` and all four builds succeeded.

## v0.1.0

Environment for the local run: macOS 13.7.8 (Ventura), Intel x86_64, rustc/cargo 1.98.1, stable toolchain plus Rust 1.85.0. CI: `ubuntu-latest` x86_64 and `macos-15` arm64; the release workflow builds `x86_64-apple-darwin` on `macos-15-intel`. The SPEC matrix totals 121 rows: 107 T1 rows are in the T1 table below and 14 T2 rows (SMOKE 3, COMPAT 4, DOC 7) are in the T2 table. T2 is manual and cannot be completed by the deterministic suite. SMOKE requires a real tokencamp API key and a real Harness; COMPAT uses real Harness binaries and, because it makes no live request, a synthetic key.

Dates: the T1 and DOC rows dated 2026-11-07 are carried from the prior run; the T1 re-measurement and the COMPAT rows were executed on 2026-11-08. Code tip: `integration/v1` at `896c25e`; CI run 42476228862 on `27bc471` is green. The checklist is signed below for `v0.1.0`; the release manager explicitly accepted the blocked SMOKE-01/02 rows because no real tokencamp API key or reachable API was available. SMOKE-01/02 were rechecked on 2026-12-05 at `main` `3e3ab2c` and remain blocked (see the T2 matrix).

### Local T1 run

| Command | Result | Measurement / note |
| --- | --- | --- |
| `cargo fmt --all -- --check` | pass | 0 diffs |
| `cargo clippy --all-targets --locked -- -D warnings` | pass | 0 warnings |
| `cargo test --locked` | pass | 370 passed, 0 failed, 1 ignored (the release-perf test, run separately below) |
| `cargo +1.85.0 check --all-targets --locked` | pass | MSRV 1.85.0 check completed |
| `cargo build --release --locked` | pass | `target/release/tcamp` 4,716,304 B |
| `sh scripts/package.sh 0.1.0 x86_64-apple-darwin target/release/tcamp /tmp/tcamp-dist-2026-11-08` | pass | archive 2,255,333 B; entries `tcamp`, `LICENSE`; `.sha256` plus two-space `SHA256SUMS` |
| `sh scripts/check-release-gates.sh target/release/tcamp /tmp/tcamp-dist-2026-11-08/tcamp-0.1.0-x86_64-apple-darwin.tar.gz` | pass | p95 `--version` 8.5 ms, `--help` 11.4 ms, `status` 8.2 ms, `doctor` 12.8 ms (limits 100/100/500/500) |
| `cargo test --locked --test perf -- --ignored` | pass | 1 passed; p95 `--version` 4.6 ms, `--help` 4.5 ms, `status` 5.3 ms, `doctor` 5.5 ms |
| `sh scripts/install-smoke.sh` | pass | `install-smoke: ok`; tampered checksum refused, existing install preserved, shellcheck and `sh -n` clean |

CI for the integration tip (`integration/v1` `896c25e`, workflow run [42372338359](https://github.com/0xnicholas/tokencamp-tools/actions/runs/42372338359)) and the docs tip (`e73bdf4`, workflow run [42372608175](https://github.com/0xnicholas/tokencamp-tools/actions/runs/42372608175)): all six jobs succeeded in both runs. The table below records the `896c25e` run.

| CI job | Result | Duration |
| --- | --- | --- |
| `test (ubuntu-latest)` | pass | 1m35s |
| `test (macos-15)` | pass | 1m30s |
| `msrv (1.85)` | pass | 28s |
| `install-smoke (ubuntu-latest)` | pass | 39s |
| `install-smoke (macos-15)` | pass | 1m1s |
| `latency (record only)` | pass | 48s; p95 `--version` 1.3 ms, `--help` 1.2 ms, `status` 1.3 ms, `doctor` 1.3 ms |

The current `integration/v1` workflow uses `macos-15` (arm64), not `macos-14`; `b3e0853` replaced the label because `macos-14` jobs are cancelled before a runner is assigned. The earlier run on `1dde819` was cancelled while the macOS jobs were queued, so it is not used as evidence. The draft PR is #31 (`integration/v1` -> `main`). This checklist change is docs-only; the CI results above cover code tip `896c25e` and docs tip `e73bdf4`.

### T1 matrix

The canonical matrix, including each row's tier, precondition/fixture, action, and expected result, is `SPEC.md` section 5. This table records the executed result and concrete evidence for every row. `SPEC.md` assembles the decision set from #17 and the canonical matrix from #13; a scan finds no `TBD`/`TODO`/`待定` decision markers (the only match is the statement that none are allowed). PKG-06 and PKG-07 were updated from `skipped` to `pass` after the `v0.1.0` tag workflow ran; the Notes column preserves the sign-off context. The v0.1.0 evidence below predates the catalog increment: the model-count rows (CFG-PI-03/08, CFG-KIMI-02/07, MOD-01/04/06, DR-09) record five Pi models and were re-executed for `v0.2.0` in the block above.

| ID | Tier | Area | Evidence | Result | Notes |
| --- | --- | --- | --- | --- | --- |
| AUTH-01 | T1 | Login | `tests/auth.rs` | pass | 0700 dir, 0600 file, JSON ok, masked key. |
| AUTH-02 | T1 | Login | `tests/auth.rs` | pass | 200 probe writes verified_at. |
| AUTH-03 | T1 | Login | `tests/auth.rs` | pass | 401 does not save; self-hosted hint; TTY retry in auth_tty.rs. |
| AUTH-04 | T1 | Login | `tests/auth.rs` | pass | 402/403/429 save with warning; 5xx/timeout/unexpected 404 do not save. |
| AUTH-05 | T1 | Login | `tests/auth.rs` | pass | --no-verify makes zero requests. |
| AUTH-06 | T1 | Login | `tests/auth.rs` | pass | One minimal chat after probe: model auto, max_tokens 1, stream false. |
| AUTH-07 | T1 | Login UX | `tests/auth_tty.rs` | pass | TTY hidden input/retry; non-TTY missing key exit 2; env source. |
| AUTH-08 | T1 | Credential priority | `tests/auth.rs` | pass | Env overrides file and is not persisted. |
| AUTH-09 | T1 | Overwrite | `tests/auth.rs`, `tests/auth_tty.rs` | pass | Non-TTY needs --force; force refreshes created_at and clears verified_at; TTY yes/no. |
| AUTH-10 | T1 | Key shape | `tests/auth.rs` | pass | Shape warning only; empty/control chars exit 2; no --key flag. |
| AUTH-11 | T1 | Corrupt/symlink | `tests/auth.rs`, `tests/doctor.rs` | pass | Corrupt/version/symlink fail; 0644 doctor fail. |
| AUTH-12 | T1 | Atomic/concurrency | `tests/auth.rs` | pass | Two-process atomic login; injected rename failure preserves original. |
| AUTH-13 | T1 | Logout | `tests/auth.rs` | pass | Active/named/all removal; no auto-switch; harness config untouched. Running-harness restart and immediate Portal-revocation wording is asserted in `tests/auth.rs`. |
| AUTH-14 | T1 | Status | `tests/status.rs` | pass | Status is local only; active URL, masked key/source, verified_at, path, harness snapshot. |
| AUTH-15 | T1 | Redaction | `tests/redaction.rs` | pass | Sentinel key absent from all output, JSON, diff, and backups. |
| AUTH-16 | T1 | Portal hint | `tests/auth.rs`, `src/credentials/mod.rs` | pass | Self-hosted hint does not guess /keys; official-cloud portal hint is a src unit test. |
| AUTH-17 | T1 | Paths | `tests/auth.rs` | pass | XDG and ~/.config fallback; 0700/0600. |
| AUTH-18 | T1 | HTTP policy | `tests/url.rs` | pass | Public HTTP exit 2; loopback/private HTTP allowed with warning; HTTPS allowed. |
| URL-01 | T1 | Normalize | `tests/url.rs` | pass | Strips /v1 and trailing slash. |
| URL-02 | T1 | Precedence | `tests/url.rs` | pass | --base-url > env > active > default. |
| URL-03 | T1 | Active | `tests/url.rs` | pass | One key per base URL; login sets active; logout active clears without switching. |
| URL-04 | T1 | Harness base | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | Claude root; Pi/Kimi root+/v1; invalid URL exit 2. |
| CFG-C-01 | T1 | Paths/permissions | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | SPEC names tests/config_common.rs, which is absent. Adapter suites cover 0700/0600, existing mode, state/backup paths. |
| CFG-C-02 | T1 | Atomic write | `tests/config_claude.rs` | pass | SPEC path absent; Claude engine test injects rename failure and checks temp cleanup. |
| CFG-C-03 | T1 | Backup/rollback | `tests/config_claude.rs` | pass | SPEC path absent; timestamped 0600 backups, keep 3, manifest rollback, rollback-failure exit 2 with both paths. |
| CFG-C-04 | T1 | Lock | `tests/config_claude.rs` | pass | SPEC path absent; flock timeout, post-lock hash reread, one retry, persistent conflict exit 1. |
| CFG-C-05 | T1 | Symlink | `tests/config_claude.rs` | pass | SPEC path absent; symlink target write preserves link; broken/non-regular rejected. |
| CFG-C-06 | T1 | Parse failure | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | SPEC path absent; JSON/JSONC/TOML parse failures print path/location and write nothing. |
| CFG-C-07 | T1 | Merge scope | `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | SPEC path absent; JSONC comments/trailing commas and TOML comments/table order preserved. |
| CFG-C-08 | T1 | Secret boundary | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/redaction.rs` | pass | SPEC path absent; no key in targets; literal-key conflict backup 0600; redaction suite. |
| CFG-C-09 | T1 | Dry-run | `tests/cli.rs`, `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | Dry-run creates no dirs/locks/backups; diff on stdout, secret masked; JSON changes[]. |
| CFG-C-10 | T1 | Force/yes | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/uninstall.rs` | pass | --force adopts, --yes only answers TTY; non-TTY conflict exit 2. |
| CFG-C-11 | T1 | Drift/uninstall | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/uninstall.rs` | pass | Drift warns and converges; uninstall deletes only unchanged managed entries; modified kept. |
| CFG-C-12 | T1 | Shadowing | `tests/shadowing.rs` | pass | Claude/Pi/Kimi shadowing; values never printed; --force cannot bypass. |
| CFG-C-13 | T1 | Manifest missing | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/uninstall.rs` | pass | Missing manifest: Claude marker cleanup; Pi/Kimi require --force/manual; schema mismatch exit 2. |
| CFG-C-14 | T1 | Blast radius | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/uninstall.rs` | pass | No shell profile/wrapper/project config; uninstall aggregates failures exit 1. |
| CFG-CL-01 | T1 | Overlay | `tests/config_claude.rs` | pass | Overlay path, strict JSON, key order, idempotence, backup. |
| CFG-CL-02 | T1 | Env | `tests/config_claude.rs` | pass | Env keys and constants checked; no auth token in file. |
| CFG-CL-03 | T1 | Launch | `tests/config_claude.rs` | pass | --settings overlay; user settings untouched; CLAUDE_CONFIG_DIR shadow check. |
| CFG-CL-04 | T1 | Ownership | `tests/config_claude.rs` | pass | Unowned/version mismatch conflict; force backup+adopt; uninstall only unchanged. |
| CFG-CL-05 | T1 | Shadowing | `tests/shadowing.rs` | pass | Readable token/apiKeyHelper blocks; unreadable managed warns; values not printed. |
| CFG-CL-06 | T1 | Binary/version | `tests/config_claude.rs`, `tests/doctor.rs` | pass | Fake claude 2.1.303/2.1.304; missing binary exit 2 vs --no-launch success; doctor warn. |
| CFG-CL-07 | T1 | Messages/deferred | `tests/config_claude.rs`, `tests/doctor.rs`, `tests/doctor_network.rs` | pass | Deferred /v1/messages warning; verify one messages request; 404 deployment hint; 403/429 warn. |
| CFG-CL-08 | T1 | Models/flags | `tests/config_claude.rs` | pass | --model only main slot; invalid exit 2; no modelPicker/custom/small-fast keys. |
| CFG-PI-01 | T1 | File/path | `tests/config_pi.rs` | pass | PI_CODING_AGENT_DIR/fallback; $schema+providers; no project file. |
| CFG-PI-02 | T1 | Provider | `tests/config_pi.rs` | pass | Provider fields and compat flags exact. |
| CFG-PI-03 | T1 | Models/defaults | `tests/config_pi.rs` | pass | Five models, context/maxTokens, no cost; default only if missing/empty. Re-executed for `v0.2.0` with six models (see the v0.2.0 block). |
| CFG-PI-04 | T1 | JSONC preserve | `tests/config_pi.rs` | pass | Comments/trailing commas/order preserved; unrepresentable JSONC aborts. |
| CFG-PI-05 | T1 | Ownership | `tests/config_pi.rs` | pass | Unowned conflict; force backup+adopt; manifest ownership/hash; drift; uninstall. |
| CFG-PI-06 | T1 | Shadowing | `tests/shadowing.rs` | pass | auth.json tokencamp/corrupt blocks; values untouched. |
| CFG-PI-07 | T1 | Binary/version | `tests/config_pi.rs`, `tests/doctor.rs` | pass | Fake pi 1.3.x/1.4.0; missing binary; doctor warn; launch continues below floor. |
| CFG-PI-08 | T1 | Models/tool loop | `tests/config_pi.rs`, `tests/mock_pi.rs` | pass | Five models/aliases; openai-completions; two-round tool loop in mock_pi. Re-executed for `v0.2.0` with six models (see the v0.2.0 block). |
| CFG-KIMI-01 | T1 | File/provider | `tests/config_kimi.rs` | pass | KIMI_CODE_HOME/fallback; provider type/base_url/api_key_env. |
| CFG-KIMI-02 | T1 | Models | `tests/config_kimi.rs` | pass | Five aliases, canonical model, context 1048576/262144, max_output 8192; default only if missing. Re-executed for `v0.2.0` (see the v0.2.0 block). |
| CFG-KIMI-03 | T1 | TOML preserve | `tests/config_kimi.rs` | pass | TOML comments/blank lines/table order preserved; no marker comments. |
| CFG-KIMI-04 | T1 | Literal key | `tests/config_kimi.rs` | pass | Owned literal key backed up/removed; unowned conflict until force; never printed. |
| CFG-KIMI-05 | T1 | Ownership | `tests/config_kimi.rs` | pass | Unowned conflict; force adopt; manifest; drift; uninstall. |
| CFG-KIMI-06 | T1 | Binary/version | `tests/config_kimi.rs`, `tests/doctor.rs` | pass | Fake kimi 2.1.0/2.1.1; missing binary; doctor warn; launch uses -m alias. |
| CFG-KIMI-07 | T1 | Models/tool loop | `tests/config_kimi.rs`, `tests/mock_kimi.rs` | pass | Five aliases; type=openai; /v1/chat/completions; two-round tool loop in mock_kimi. Re-executed for `v0.2.0` (see the v0.2.0 block). |
| CLI-01 | T1 | Command tree | `tests/cli.rs` | pass | Command tree; bare run help+detected; no codex/opencode/env. |
| CLI-02 | T1 | Flags/passthrough | `tests/cli.rs` | pass | --json+launch conflict; -- passthrough; unknown flag hint. |
| CLI-03 | T1 | First run | `tests/cli_tty.rs`, `tests/config_tty.rs` | pass | TTY hidden key -> probe -> Write it? -> exec; non-TTY missing key exit 2; --no-launch no prompt. |
| CLI-04 | T1 | Daily/configured | `tests/cli.rs` | pass | Quiet when unchanged; Configured line on write; no repeat prompt. |
| CLI-05 | T1 | JSON | `tests/cli.rs`, `tests/doctor_json.rs`, `tests/auth.rs`, `tests/status.rs`, `tests/config_claude.rs` | pass | SPEC names tests/cli_json.rs, which is absent. JSON assertions are distributed across cli.rs, doctor_json.rs, auth.rs, status.rs, config_claude.rs. |
| CLI-06 | T1 | Streams/color | `tests/cli.rs` | pass | Prompts stderr, results stdout, color only TTY, NO_COLOR/--no-color/TERM=dumb. |
| CLI-07 | T1 | Exit codes | `tests/cli.rs` | pass | 0 success, 1 runtime/network/write, 2 usage/missing/conflict/unreadable; exec handoff. |
| CLI-08 | T1 | JSON shape | `tests/cli.rs`, `tests/doctor_json.rs`, `tests/auth.rs`, `tests/status.rs`, `tests/config_claude.rs` | pass | SPEC path absent; stable success/error shapes and dry-run changes[] asserted across the same distributed files; not every code has a dedicated case. |
| CLI-09 | T1 | Errors | `tests/cli.rs`, `tests/auth.rs`, `tests/config_claude.rs` | pass | 2-3 line error+hint; request_id only JSON/-v; no stack/body/key. |
| CLI-10 | T1 | Exec | `tests/cli.rs`, `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | Exec after configure; Launching stderr; -- args forwarded; no wrapper. |
| CLI-11 | T1 | 402 | `tests/auth.rs`, `tests/doctor_network.rs` | partial | Verify-path 402 is covered by auth.rs and doctor 402 by doctor_network.rs; there is no direct launch-time 402 test because tcamp never sees the Harness runtime 402. |
| CLI-12 | T1 | Missing harness | `tests/cli.rs`, `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/doctor.rs` | pass | Missing harness exit 2 with install link; --no-launch writes and exits 0; doctor warn. |
| CLI-13 | T1 | Status/uninstall | `tests/cli.rs`, `tests/uninstall.rs`, `tests/uninstall_tty.rs`, `tests/status.rs` | pass | Status local; uninstall plans, TTY/--yes, --harness, --dry-run, --force; credentials/backups/binary kept; partial failure exit 1. |
| CLI-14 | T1 | Language/version/help | `tests/cli.rs`, `tests/docs.rs` | pass | English CLI/help; semver; quickstart; docs parity by tests/docs.rs. |
| DR-01 | T1 | Read-only | `tests/doctor.rs` | pass | Read-only board; no --fix; no writes/locks/prompts. |
| DR-02 | T1 | credential.file | `tests/doctor.rs` | pass | Missing+env warn; dir/file mode, corrupt, version, symlink. |
| DR-03 | T1 | credential.key/base_url | `tests/doctor.rs` | pass | Key missing fail/shape warn/env warn; HTTPS/private HTTP pass; public HTTP/invalid fail. |
| DR-04 | T1 | network.reachable/auth | `tests/doctor_network.rs` | pass | Reachable/auth mapping with/without key; no key skips. |
| DR-05 | T1 | network.verify | `tests/doctor_network.rs` | pass | --verify implies network; one minimal chat, 30s; status mapping. |
| DR-06 | T1 | Harness binary | `tests/doctor.rs` | pass | Unselected skip; missing warn; below floor warn; version probe fail; floors 2.1.304/1.4.0/2.1.1. |
| DR-07 | T1 | Config/ownership/backups | `tests/doctor.rs` | pass | Unconfigured skip; parse/unwritable/missing target/symlink fail; manifest/drift/backup warnings. |
| DR-08 | T1 | Shadowing/messages | `tests/doctor.rs`, `tests/shadowing.rs` | pass | Claude/Pi/Kimi shadowing; Claude messages default warn/verify statuses. |
| DR-09 | T1 | Models | `tests/doctor.rs`, `tests/doctor_network.rs` | pass | Offline static mapping complete; online model 200/404/network. Re-executed for `v0.2.0` with the exposure-table mapping (see the v0.2.0 block). |
| DR-10 | T1 | Exit/filter | `tests/doctor.rs` | pass | Exit 0/1; usage 2; harness filter only harness blocks; invalid/repeat 2. |
| DR-11 | T1 | JSON shape | `tests/doctor_json.rs` | pass | One object; ok==fail 0; key.verified null offline; checks[] fields; summary. |
| DR-12 | T1 | Preflight | `tests/preflight.rs` | pass | Preflight budget 2s; only relevant checks; 404 exit 2; network warn; --no-launch/--dry-run. |
| MOD-01 | T1 | Static table | `tests/models.rs` | pass | Static Claude slot mapping; Pi/Kimi five models; context/output table. Re-executed for `v0.2.0` with Pi six (see the v0.2.0 block). |
| MOD-02 | T1 | Claude slots | `tests/config_claude.rs` | pass | Four ANTHROPIC_DEFAULT_*; no auto/preset/family; min window/32768 output. |
| MOD-03 | T1 | Pi fields | `tests/config_pi.rs` | pass | Pi provider/models fields; no cost; defaults only if empty. |
| MOD-04 | T1 | Kimi fields | `tests/config_kimi.rs` | pass | Kimi aliases/canonical; max_output 8192; defaults only if empty. Re-executed for `v0.2.0` (see the v0.2.0 block). |
| MOD-05 | T1 | Precedence | `tests/models.rs`, `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs` | pass | --model > env > default; empty env ignored; launch-only, config unchanged. |
| MOD-06 | T1 | Validation | `tests/models.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/preflight.rs` | pass | Claude canonical only; Pi/Kimi five; invalid exit 2; model 404 exit 2; network warn. Re-executed for `v0.2.0` with Pi six (see the v0.2.0 block). |
| PKG-01 | T1 | Crate | `tests/packaging.rs` | pass | Single package; edition 2024, MSRV 1.85, Apache-2.0, bin tcamp, release profile, lockfile. |
| PKG-02 | T1 | Targets | `.github/workflows/release.yml`, `tests/release_workflow.rs` | partial | Only the host x86_64-apple-darwin target was built, packaged, and `--version` checked locally. The other three targets and their `--version` checks run in the tag-triggered release workflow. |
| PKG-03 | T1 | Assets | `tests/packaging.rs` | partial | Local host archive contains only tcamp+LICENSE, `.sha256` and two-space `SHA256SUMS`; the full four-archive set is only produced at release time. |
| PKG-04 | T1 | install.sh | `tests/install_sh.rs` | pass | 21 installer tests: default dir, version pin, checksum, platform, atomic replace, PATH hint, no sudo/profile/quarantine/uninstall. |
| PKG-05 | T1 | install fail | `tests/install_sh.rs`, `scripts/install-smoke.sh`, `.github/workflows/ci.yml` | pass | install-smoke covers tampered checksum, existing install preservation, temp cleanup, shellcheck/sh -n. |
| PKG-06 | T1 | Release workflow | `.github/workflows/release.yml`, `tests/release_workflow.rs` | pass | Post-release: `v0.1.0` workflow run 42477876200 executed `verify`, all four target `build` jobs, and `publish`; workflow contract is also checked by tests/release_workflow.rs. At sign-off no `v*` tag had been pushed. |
| PKG-07 | T1 | CI/supply | `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `tests/release_workflow.rs`, `tests/nfr.rs` | pass | Post-release: `gh attestation verify` succeeded for `tcamp-0.1.0-x86_64-apple-darwin.tar.gz`, and GitHub release immutability is enabled (`gh api repos/0xnicholas/tokencamp-tools/immutable-releases` -> `enabled: true`). Contract tests pass and CI run 42370138121 is green. At sign-off the tag-only checks had not run. |
| PKG-08 | T1 | Docs/signing | `tests/docs.rs`, `tests/release_workflow.rs` | pass | No signing/notarization; Gatekeeper/xattr docs; PVR; no CONTRIBUTING/templates; uninstall binary hint; no updater. |
| NFR-01 | T1 | Startup latency | `tests/perf.rs` | pass | 2026-11-08 release-gate p95: --version 8.5ms, --help 11.4ms, status 8.2ms, doctor 12.8ms (limits 100/100/500/500). |
| NFR-02 | T1 | Binary size | `.github/workflows/release.yml`, `tests/packaging.rs` | partial | Host x86_64-apple-darwin size measured: 4,716,304 B uncompressed (4.50 MiB <=15 MiB); 2,255,333 B tar.gz (2.15 MiB <=6 MiB). The other targets are measured only at release time. |
| NFR-03 | T1 | No telemetry | `tests/nfr.rs` | pass | Zero outbound connections for offline commands; dead proxy; static audit finds no telemetry/update/analytics. |
| NFR-04 | T1 | Redaction | `tests/redaction.rs` | pass | Sentinel key absent from stdout/stderr/JSON/diff/backups; mask sk-...last4. |
| NEG-01 | T1 | Codex | `tests/cli.rs` | pass | Codex exit 2, no config writes, README hint; doctor has no Codex check. |
| NEG-02 | T1 | Removed commands | `tests/cli.rs` | pass | OpenCode/env/--project/--fix/--lang rejected, no writes. |
| NEG-03 | T1 | No proxy/wrapper | `tests/config_claude.rs`, `tests/config_pi.rs`, `tests/config_kimi.rs`, `tests/nfr.rs` | pass | No wrapper/proxy/shell profile/project config/keyring/hot rotation; NFR source audit. |
| NEG-04 | T1 | Platform/pro | `tests/packaging.rs`, `tests/perf.rs`, `.github/workflows/release.yml` | pass | No Windows artifacts; install.sh exits 2; no tokencamp-pro coupling/GUI/telemetry. |

### T2 matrix (manual)

Local runs on 2026-11-08 could not reach `https://api.tokencamp.com`; all model existence checks timed out and were emitted as non-blocking `model_check_failed` warnings. No live chat request succeeded.

Recheck 2026-12-05 (post-release carry-over, issue #46): `TOKENCAMP_API_KEY` is absent and no credentials file exists; `api.tokencamp.com` is unreachable from this machine (TCP 443 connection timeout), and the failure is identical through a known-working local proxy, which rules out a purely local block. The release manager confirmed the tokencamp Base URL `https://api.tokencamp.com` has not yet been provisioned/launched, so no real key can exist yet and the host is expectedly unreachable. Harness prerequisites are present (`pi` 1.8.0 and `kimi` 2.1.1 on PATH; `tcamp 0.1.0` built from `main` at `3e3ab2c`). SMOKE-01/02 therefore remain `blocked`, and per the issue #46 re-acceptance clause the release manager again explicitly accepted the two blocked rows for the next release.

| ID | Date | OS/arch | Harness version | Key (masked) | Result | Request ID | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SMOKE-01 | 2026-12-05 | macOS 13.7.8 x86_64 | Pi 1.5.0 (1.8.0 on PATH) | — (no real key; Base URL not provisioned) | blocked | — | Rechecked 2026-12-05 (see the T2 matrix intro): still `blocked`; re-accepted by the release manager. Run in a clean HOME/XDG/PI_CODING_AGENT_DIR with Pi on PATH: `printf '%s' "$TOKENCAMP_API_KEY" \| tcamp login --key-stdin && tcamp pi --no-launch && tcamp pi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` Expect exit 0, `TCAMP_SMOKE_OK` on stdout, no `error:` on stderr, and a single run under $0.01. |
| SMOKE-02 | 2026-12-05 | macOS 13.7.8 x86_64 | Kimi 2.1.1 | — (no real key; Base URL not provisioned) | blocked | — | Rechecked 2026-12-05 (see the T2 matrix intro): still `blocked`; re-accepted by the release manager. Run in a clean HOME/XDG/KIMI_CODE_HOME with Kimi on PATH: `printf '%s' "$TOKENCAMP_API_KEY" \| tcamp login --key-stdin && tcamp kimi --no-launch && tcamp kimi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` Expect exit 0, `TCAMP_SMOKE_OK` on stdout, no `error:` on stderr, and a single run under $0.01. |
| SMOKE-03 | 2026-11-08 | — | Claude 2.1.316 installed for COMPAT-01 | — | deferred | — | Deferred by SPEC: trigger is ops adding an anthropic deployment (`deepseek/deepseek-v4.1-flash` or `deepseek/deepseek-v4-pro`, base URL `https://api.deepseek.com/anthropic`); owner is the release manager/ops. Not blocking v1. When unblocked, run `tcamp claude --no-launch` then `tcamp claude -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'`. |
| COMPAT-01 | 2026-11-08 | macOS 13.7.8 x86_64 | Claude 2.1.304 (commit 17ab70404e5b), 2.1.316 (commit cd7ceb459c68) | `sk-...cdef` (synthetic) | pass | — | Both real Claude Code binaries were installed with npm under `/tmp` and passed the same checks in clean temp HOME/XDG/`CLAUDE_CONFIG_DIR`. `tcamp claude --no-launch` wrote the overlay; `claude --settings <overlay> doctor` parsed it without an invalid-settings report (the malformed-JSON control reported `Invalid settings`), and `tcamp claude -- --version`/`tcamp claude -- doctor` launched through `--settings` with the overlay's custom `ANTHROPIC_BASE_URL` visible. A seeded user `settings.json` (`{"cleanupPeriodDays": 30}`, SHA-256 `22a2153d48fe60f7d8f539718d51d8be0ed5f5cbaa42c1e12b482b5d978e6891`) was unchanged after both versions; an `apiKeyHelper` made launch exit 2 while `--no-launch` only warned (project/local/managed/unreadable variants are covered by `tests/shadowing.rs`). No live `/v1/messages` request. |
| COMPAT-02 | 2026-11-08 | macOS 13.7.8 x86_64 | Pi 1.4.0 (floor), 1.5.0 (current) | `sk-...cdef` (synthetic) | pass | — | Real Pi 1.4.0 (npm) and the installed Pi 1.5.0 both ran in clean temp HOME/PI_CODING_AGENT_DIR. `tcamp pi --no-launch` wrote `models.json` and `settings.json`; with a pre-seeded JSONC file containing a `//` comment, a trailing comma, and an unknown provider, tcamp preserved all of them; with `TOKENCAMP_API_KEY` exported, `pi --list-models --offline` listed all five tokencamp models with the configured context/max-out values; `tcamp pi -- --version` printed 1.4.0 and 1.5.0 respectively; 1.4.0 produced no below-floor warning. |
| COMPAT-03 | 2026-11-08 | macOS 13.7.8 x86_64 | Kimi 2.1.1 (floor = current) | `sk-...cdef` (synthetic) | pass | — | Real Kimi 2.1.1 in a clean temp HOME/KIMI_CODE_HOME. `kimi doctor config` reported `config.toml` valid; `kimi provider list --json` showed `type=openai`, five aliases, and `maxOutputSize: 8192` for every alias (default `tokencamp/glm-5.3`); `tcamp kimi -- --version` printed 2.1.1. |
| COMPAT-04 | 2026-11-07 | macOS 13.7.8 x86_64; macOS arm64 + Linux x86_64 CI | n/a | n/a | pass | — | Local `cargo test` covers the generic config path, 0700/0600, symlink, and flock contracts on macOS x86_64; CI run 42370138121 is green on macos-15 arm64 and ubuntu-latest x86_64. Linux arm64 is not separately covered. |
| DOC-01 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | README EN/ZH cover curl install, `TCAMP_VERSION`/`--version`, `SHA256SUMS`, supported platforms, `TCAMP_INSTALL_DIR`, PATH, and Gatekeeper right-click/`xattr`. |
| DOC-02 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Quickstart covers `tcamp login` -> `tcamp claude/pi/kimi`, first-run TTY prompt, non-TTY `missing_key`, and `--no-launch`. |
| DOC-03 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Configuration section covers target paths, Overlay, Ownership manifest, Drift/Conflict/`--force`, and no key in a target. |
| DOC-04 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Troubleshooting covers no key, 401, 402, network, missing/old Harness, corrupt config, and Claude 404/anthropic deployment. |
| DOC-05 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Security/limits cover 0600 credentials, launch-time injection, Portal revocation, uninstall keeping credentials, and Codex/Claude live Smoke/Windows/no keyring/hot rotation/project-level limitations; SECURITY.md points to Private Vulnerability Reporting. |
| DOC-06 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | Uninstall section covers cleanup, keeping credentials/backups, `rm "$(command -v tcamp)"`, and no updater. |
| DOC-07 | 2026-11-07 | macOS 13.7.8 x86_64 | n/a | n/a | pass | n/a | README EN/ZH have eight aligned H2 sections; GLOSSARY terms are used, banned synonyms are absent (`tests/docs.rs`), and CLI output stays English. |

### README/docs whitelist (post-v0.1.0)

`README.md` and `README.zh-CN.md` are entry points to the docs site; `docs.tokencamp.com` is the sole authority for user-facing facts. The README review on 2026-11-14 checked the seven-item duplication whitelist; nothing else from the docs site is repeated.

| # | Whitelisted fact | README location | Docs authority |
| --- | --- | --- | --- |
| 1 | canonical install command | Install | Start › Install |
| 2 | one `TCAMP_VERSION=v0.1.0` pin example | Install | Start › Install |
| 3 | OS support line | Install | Start › Install |
| 4 | four-line quickstart | Quickstart | Start › Log in and Configure and launch |
| 5 | three-row Config target table | Configuration | Reference › Config targets |
| 6 | no updater, re-run the installer | Install | Reference › Uninstall |
| 7 | not signed or notarized | Install | Start › Install |

The README H2 set is Documentation, Install, Quickstart, Configuration, Security, License; Troubleshooting, Known limitations, and Uninstall are docs-only. The v0.1 corrections C2 (Pi `settings.json` with `defaultProvider`/`defaultModel`) and C3 (a pre-existing literal key is kept in the `0600` pre-change backup) are stated in the retained sections; C4, C5, C8, and C12 were removed together with their sections and remain documented on the docs site. `cargo test --test docs` asserts the H2 parity, the three top-level and per-section docs links, the whitelist entries, and the absence of the removed sections. This section supersedes the README coverage recorded in DOC-01..DOC-07 for releases after v0.1.0: DOC-07's "eight aligned H2 sections" describes the v0.1.0 README, while the post-v0.1.0 README has the six H2s listed above. The whitelist's pin example tracks the current release (`TCAMP_VERSION=v0.2.0` as of `v0.2.0`).

### Known deviations

- Resolved 2026-11-14: the SPEC now names `macos-15` (arm64) for PR CI and `macos-15-intel` for the x86_64 macOS release build. The earlier `macos-14` label was replaced because those jobs were cancelled before runner assignment.
- The SPEC evidence paths `tests/config_common.rs` and `tests/cli_json.rs` do not exist as standalone files; their coverage is distributed across the adapter suites and `tests/cli.rs`, `tests/doctor_json.rs`, `tests/auth.rs`, `tests/status.rs`, and `tests/config_claude.rs`, as noted row by row.
- T2 smoke, real-Harness compatibility, documentation review, and release-manager sign-off remain manual; they are not part of the deterministic suite. COMPAT-01..04 and DOC-01..07 are recorded above; SMOKE-01/02 were explicitly accepted as blocked for `v0.1.0` by the release manager.

### Outstanding before sign-off

- The Pi and Kimi smoke rows remain blocked on a real tokencamp API key and on reachability of `https://api.tokencamp.com`; they were explicitly accepted for `v0.1.0` and must still be run in a clean HOME on the next available release machine.
- The Claude compatibility row is complete; no live `/v1/messages` request was required.
- The Claude smoke row is deferred by SPEC (ops anthropic deployment); it does not block v1.
- The three non-host release targets and the tag-triggered release workflow are enforced by the `v0.1.0` workflow: the other-target builds and their `--version` checks, the full four-archive set, the publish job (including extraction of the `## [0.1.0]` CHANGELOG section as release notes), and the size checks must pass before the release is published. A workflow failure blocks publication.
- PR #31 (`integration/v1` -> `main`) must be merged before tagging; the release tag must be cut from `main` because the release workflow checks that the tag is an ancestor of `origin/main`.
- No P0/P1 priority labels exist in this repository; the release manager confirmed that no open P0/P1 remains.

Post-release status (2026-11-14): PR #31 is merged, `v0.1.0` is tagged at `2b2e348`, and workflow run 42477876200 completed `verify`, all four target builds, and `publish`. The tag-only items above are therefore evidenced; SMOKE-01/02 remain accepted as blocked and SMOKE-03 remains deferred. Recheck 2026-12-05 (issue #46): SMOKE-01/02 remain blocked — the tokencamp Base URL is not yet provisioned; the release manager explicitly re-accepted the two blocked rows (evidence in the T2 matrix intro).

### Release sign-off

Signed by the release manager for `v0.1.0` after explicitly accepting the blocked SMOKE-01/02 rows. COMPAT-01..04 and DOC-01..07 are complete; the release-time checks are enforced by the tag-triggered workflow, and no open P0/P1 remains.

| Role | Name | Date | Tag |
| --- | --- | --- | --- |
| Release manager | 0xnicholas | 2026-11-08 | v0.1.0 |

### Release result

- Tag: `v0.1.0` at `2b2e348` (merge commit of PR #31).
- Workflow: [run 42477876200](https://github.com/0xnicholas/tokencamp-tools/actions/runs/42477876200) — `verify`, all four target `build` jobs, and `publish` succeeded.
- Release: [tcamp 0.1.0](https://github.com/0xnicholas/tokencamp-tools/releases/tag/v0.1.0).
- Assets: four `.tar.gz` targets, four `.sha256` files, `SHA256SUMS`, and `install.sh`. `shasum -a 256 -c SHA256SUMS` passed; every archive contains only `tcamp` and `LICENSE`; the x86_64 macOS binary reports `tcamp 0.1.0`.
