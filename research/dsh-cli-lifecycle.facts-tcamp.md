> 附录 A of `dsh-cli-lifecycle.md`（#40）。tcamp 现有契约的事实底稿，由只读子代理提取；仅事实，不含设计。HEAD 指 `main` 当时的 `ba8ce83`。

# tcamp 现有 CLI / 生命周期契约 FACT SHEET

> 仅事实，不做设计。仓库 `tokencamp-tools`，HEAD `ba8ce83`（main）。工作树有未提交改动（`CHANGELOG.md`、`tests/preflight.rs`、`tests/support/mod.rs`）；下文 `tests/preflight.rs` 行号取自工作树版本，其余取自 HEAD 状态。只读，未构建。

## 1. 命令树

全局 flag（clap `global = true`，`src/cli.rs:36-43`）：`-v/--verbose`、`--no-color`、`--json`；clap 自带 `-h/--help`、`-V/--version`；`color = Never`、`subcommand_required = false`（`src/cli.rs:27-34`）；`after_help` 固定文案 `"Harnesses: claude, pi, kimi"`（`src/cli.rs:23-25`）。

| 子命令 | flag | 位置 |
| --- | --- | --- |
| `claude` / `pi` / `kimi`（各一个 enum variant，共享 `HarnessArgs`） | `--no-launch`、`--dry-run`、`--model <ID>`、`--base-url <URL>`、`--force`、`--yes`、`[ARGS]...`（`last = true`，`allow_hyphen_values`） | `src/cli.rs:47-62`、`66-92` |
| `login` | `--key-stdin`、`--no-verify`（`conflicts_with = "verify"`）、`--verify`、`--force`、`--base-url <URL>` | `src/cli.rs:94-115` |
| `logout` | `--all`、`--base-url <URL>`（`conflicts_with = "all"`） | `src/cli.rs:117-124` |
| `status` | 无 | `src/cli.rs:62` |
| `doctor` | `--network`、`--verify`、`--harness <HARNESS>`（`Option<String>`，单值） | `src/cli.rs:126-137` |
| `uninstall` | `--harness <HARNESS>`（`Vec<String>`，可重复）、`--dry-run`、`--yes`、`--force` | `src/cli.rs:139-154` |

- Passthrough：存在，仅形如 `tcamp <harness> [--flags] -- <args>`，`harness_args` 原样追加到 argv 末尾（`claude.rs:422-437`、`pi.rs:126-135`、`kimi.rs:129-133`）。`--` 之前的未知 flag 由 clap 报错，hint 为 `"unknown flags before `--` are rejected; pass harness arguments after `--`"`（`src/cli.rs:333-336`）。
- Harness 名校验：没有通用 `<harness>` 位置参数；子命令名即 harness 名（enum）。字符串→枚举只有 `Harness::from_id`（`src/harness/mod.rs:42-44`），用于 `doctor --harness`（`src/doctor.rs:146-159`）与 `uninstall --harness`（`src/uninstall.rs:303-326`）；非法名 → `usage` exit 2，hint `"use one of: claude, pi, kimi"`。
- `--json` 与 launch 互斥：`tcamp claude --json` → usage error，hint `"use `tcamp claude --no-launch --json` or `tcamp claude --dry-run --json`"`（`src/cli.rs:214-223`）。裸跑 `tcamp --json` → `"`--json` requires a command"`（`src/cli.rs:203-208`）。
- 裸 `tcamp`：打印 help + `"Detected harnesses: ..."`（PATH 上有可执行文件者），exit 0（`src/cli.rs:210-212`、`278-292`）。`tcamp codex` 专项 hint：`"Codex is not supported in v1; see README.md for the supported harnesses: claude, pi, and kimi"`（`src/cli.rs:326-334`）。
- 不存在：`--fix`、`--project`、`--lang`、`--quiet`、`--no-color` 以外的颜色控制（SPEC §1 列为不进命令树，`SPEC.md:153`）。

## 2. 退出码与错误信封

- `ErrorCode` 8 种：`Usage`、`MissingKey`、`HarnessNotFound`、`ConfigConflict`、`ConfigUnreadable`、`Network`、`Authentication`、`Io`（`src/errors.rs:3-12`）。字符串 code 同名小写（`src/errors.rs:14-26`）。
- 映射：`Network | Authentication | Io => 1`，其余（usage/missing_key/harness_not_found/config_conflict/config_unreadable）`=> 2`（`src/errors.rs:28-33`）。无其他特殊码；exec 后退出码/信号归 harness（`src/harness/launch.rs:57-65` unix `exec`）。
- 退出码计算点：`run_with_args` → `ExitCode::from(code)`（dispatch 返回 `Ok(u8)`）或 `ExitCode::from(error.exit_code())`（`src/cli.rs:170-190`）；clap 解析错误 → `TcampError::usage` → 2（`src/cli.rs:294-312`）。`doctor` 自己返回 `if report.ok {0} else {1}`（`src/doctor.rs:142`）。
- 远端 code 可覆盖本地 code：`TcampError::with_code`，`code()` 优先 `remote_code`（`src/errors.rs:82-99`）。`request_id` 可选（`src/errors.rs:87-89`）。
- JSON 错误信封：`{"ok":false,"error":{"code","message","hint","request_id"?}}`，走 **stdout**（`src/output.rs:18-30`、`62-74`）。人类模式走 stderr：`error: <msg> [<code>]` + `hint: <hint>`，`-v` 时加 `request_id:` 行（`src/output.rs:76-89`）。
- 成功 JSON：`SuccessReport {ok, base_url, key:{masked,source,verified,verified_at}|null, harnesses:{<id>:{configured,target,action}}, warnings:[{code,message}]}`（`src/cli.rs:340-378`）；dry-run 用 `ConfigureReport` 多 `changes:[{path,action,diff}]`（`src/cli.rs:354-361`）。

## 3. 首次运行 / TTY

- TTY 判定：`is_tty()` = stdin 是终端；`is_interactive()` = stdin 且 stdout 都是终端（`src/terminal.rs:8-14`）。
- `tcamp <harness>`（非 `--no-launch`、非 `--dry-run`）：`ensure_launch_key(connection, is_interactive())` —— 有 key 直接返回；无 key 且非交互 → `missing_key_error`（"`no API key was provided`" / "run `tcamp login --key-stdin` or set TOKENCAMP_API_KEY"）exit 2；无 key 且交互 → 隐藏输入 `"API key: "` → auth probe → 存盘（`src/credentials/mod.rs:86-135`、`390-395`；`src/cli.rs:508-512`）。
- `--no-launch` / `--dry-run`：跳过引导，`require_key()` 缺 key → `missing_key` exit 2（`src/cli.rs:513`；`src/credentials/mod.rs:66-73`）。
- `--json` 不弹交互：首次写入确认条件 `prompt = !json && !args.yes && is_tty()`（`src/cli.rs:614`）；prompt 文案 `"Write it? [Y/n] "`，默认 yes，回车=写，`n/no`=不写（`src/engine`：`src/config/engine.rs:86-108`；`src/terminal.rs:42-47`）。拒绝 → 打印 `"No changes."` exit 0，不 launch（`src/cli.rs:656-660`）。
- `--yes` 仅回答上述首次写入确认；不替代 `--force`（unowned 冲突仍 exit 2）。
- Binary 缺失：不带 `--no-launch` → `require_binary` → `harness_not_found` exit 2，msg "`<bin> is not installed or not on PATH`"，hint "install <bin> (<install_url>), or re-run with `--no-launch` to write the configuration only"（`src/harness/launch.rs:18-37`）。该检查在 shadowing 与任何网络请求之前（`src/cli.rs:514-516`）。带 `--no-launch` → 不检查 binary，照常写配置（`tests/cli.rs` CLI-12；SPEC §6 `--no-launch` 条）。
- 版本低于地板：**仅 pi 与 kimi** 在 launch 前调用 `version_warning`，产出 `Warning{code:"harness_version"}`，继续 launch（`src/cli.rs:885-889`、`1036-1041`；`src/harness/launch.rs:89-107`）。**claude 的 configure/launch 路径不调用 `version_warning`**（grep 仅两处调用）——与 SPEC §6 "版本检查只在 Doctor 做，preflight 不跑 `--version`" 矛盾（见 §12 矛盾表）。`--version` 执行失败/无法解析 → 静默无警告（`launch.rs:91-97` 的 `.ok()?`）。

## 4. status

- 入口 `status::snapshot()`：`credentials::status()`（= `resolve_connection(None)`）+ `Manifest::load()`（失败 → warning `config_unreadable`，继续）+ 遍历 `Harness::ALL`（`src/status.rs:22-51`）。
- `installed` = `launch::binary_path(harness).is_some()`（PATH 上可执行文件，`src/status.rs:38`）。
- `target` = `harness::target_path`：claude→`claude_overlay_path()`；pi→`pi::paths()?.models`（`models.json`，不是 settings.json）；kimi→`config.toml`（`src/harness/mod.rs:55-61`）。
- `configured` / `conflict`（`src/status.rs:59-95`）：
  - 读 target 失败 → `configured:false, conflict:true` + warning（code = 错误 code）。
  - 文件不存在 → `false/false`（各 `inspect_status`）。
  - Claude：按整文件 marker `_tcamp{version,harness}` 判 `Owned`→`true/false`，`Unowned`→`false/true`（`claude.rs:280-297`）。**不参考 manifest**（entry 未传入）。
  - Pi：`providers.tokencamp` 存在时，`owned = entry.provider_entry == "tokencamp"` → `configured=owned, conflict=!owned`（`pi.rs:347-391`）。
  - Kimi：`providers.tokencamp` 或任一 `models."tokencamp/*"` 存在时同上规则（`kimi.rs:189-218`）。
- 人类输出（stdout，`src/cli.rs:1136-1168`）：`Base URL: …`、`API key: <masked> (source: <src>)` 或 `API key: none`、可选 `Verified at: …`、`Credentials: <path>`、空行、表头 `"Harness  Installed  Configured  Conflict  Target"`，行格式 `"{:<8} {:<10} {:<11} {:<9} {}"`，值为 `yes`/`no`。无 key 时 exit 0（`tests/status.rs:126-149`）。
- JSON（`StatusReport`，`src/cli.rs:1095-1105`）：`{ok, base_url, key, credentials, harnesses:{<id>:{installed,configured,target,conflict}}, warnings:[{code,message}]}`。
- 警告渲染（所有人类命令通用）：stderr `"warning: <message> [<code>]"`（`src/cli.rs:1199-1203`）。
- `experimental` / `preview` / `beta`：**不存在**任何 feature 标记概念。全仓 grep 仅命中 Claude overlay 的环境变量 `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS="1"`（`src/harness/claude.rs:388-389,412`；`SPEC.md:21,76,266,599`）与 SPEC §8 "不发 crates.io / npm"。README / RELEASE-CHECKLIST 无 preview/beta 字样。

## 5. doctor

- 入口 `doctor::run(args, json, verbose, color)`；只读、不拿锁（`src/doctor.rs:128-143`）。`--verify` 隐含 `--network`（`network_active = network || verify`，`src/doctor.rs:181`）。
- Check 结构：`{id, scope, harness, status, message, hint?, code?, request_id?}`，`status ∈ pass|warn|fail|skip`（serde lowercase）（`src/doctor.rs:30-93`）。`scope ∈ "connection"|"network"|"harness"`。
- 顶层报告：`{ok, base_url, key:{masked,source,verified,verified_at}|null, network, verify, harnesses:{<id>:{installed,configured,target}}, checks:[…], warnings:[warn 的 check id], summary:{pass,warn,fail,skip}}`（`src/doctor.rs:96-126`）。
- 命名约定：`<scope>.<name>`（connection/network）与 `harness.<harness-id>.<aspect>`；board 上 harness 块内去掉前缀只显示 aspect（`src/doctor.rs:1857-1862`）。
- 退出码：无 `fail` → 0；有 `fail` → 1；usage（非法/重复 `--harness`）→ 2（`src/doctor.rs:142`、`146-159`；`tests/doctor_json.rs:198-227`）。

| id | 触发条件 | pass | warn | fail | skip | 离线/联网 | 位置 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `credential.file` | 始终 | 存在、0600 | 不存在（有/无 env key 均 warn）；目录非 0700 | 不可读/symlink/非普通文件/非 0600/解析失败 | — | 离线 | `src/doctor.rs:399-533` |
| `credential.key` | 始终 | env 或文件 key | 形状非 `sk-`+32（`key_format`）；env 覆盖文件 | 无 key（`missing_key`） | — | 离线 | `558-666` |
| `connection.base_url` | 始终 | https；私网 http | — | 非法；公网 http（`usage`） | — | 离线 | `352-388` |
| `network.reachable` | `--network` | `GET <base>/v1/models` 2xx | — | 非 2xx/传输错误（`network`） | offline/no key/unusable base | 联网 | `253-292`；`net.rs:76-112` |
| `network.auth` | `--network` | probe 200（或 404 `generation_not_found`） | 其他已通过 auth 的 4xx | 401；5xx；网络 | 同上 | 联网 | `net.rs:114-146` |
| `network.verify` | `--verify` | chat 2xx | 403/429 | 401/402/400/404/5xx/网络；`model_not_found` | 未请求 / claude-only 时转 `.messages` | 联网 | `261-276`；`net.rs:147-275` |
| `harness.<h>.binary` | 始终 | 版本 ≥ 地板 | 未安装（`harness_not_found`）；版本 < 地板（`harness_version`） | `--version` 失败/无法解析（`harness_version_failed`） | —（未选的 harness 不出现） | 离线（会执行 `--version`） | `805-914` |
| `harness.<h>.config` | 始终 | 已配置且可写 | — | 路径/读取/解析错；不可写（`permissions`）；manifest 有记录但文件缺失（`config_unreadable`） | 未配置 | 离线 | `962-1084` |
| `harness.<h>.ownership` | 始终 | `"manifest ok"` | drift / 备份缺失（`config_drift`/`backup_missing`）；有 marker 无 manifest 条目 | manifest 错；Conflict（`config_conflict`）；Missing；entry.harness 不符 | 未配置 | 离线 | `1106-1293` |
| `harness.<h>.shadowing` | 始终 | 无遮蔽源 | Claude managed 不可读（`shadowing_managed_unreadable`，board 上按 fail 着色 `1878-1882`）；Kimi owned 字面量 key（`config_drift`） | Claude 冲突/不可读；Pi `auth.json` 含 `tokencamp` 或损坏；Kimi unowned 字面量（`config_conflict`） | — | 离线 | `1316-1496` |
| `harness.<h>.models` | 始终 | 离线：`"N mapped model(s): …"`；联网：全部 200 | — | 静态映射无效（`model_mapping`）；联网任一 404/不可达 | — | 离线+联网 | `1498-1574` |
| `harness.<h>.backups` | 始终 | `"N backup(s) present"` | 任一缺失/不可读（`backup_missing`） | — | manifest 不可用 / 无记录 | 离线 | `1734-1796` |
| `harness.claude.messages` | 仅 claude | `--verify --harness claude` 2xx | 默认未验证（`messages_unverified`） | verify 下 401/402/400/404/5xx/网络 | 未配置 / 非 claude-only 的 verify | 联网 | `1576-1615` |

- `--harness X` 只过滤 harness 块，Connection/Network 始终输出（`tests/doctor_json.rs:150`）。
- "expected N mapped models"（`src/doctor.rs:1617-1694`）：`static_mapping` 对每个 harness 取暴露模型 id 列表（claude=主模型+4 slot；pi=`exposed_ids()`；kimi=`exposed_model_ids()`），**硬编码 `ids.len() != 5` → 问题**（`1656-1658`）；并拒绝空串、`"auto"`、`@preset/` 前缀、`~` 前缀、不在 Catalog 的 id；kimi 额外要求 alias 数 == id 数且无重复。debug 下 `TCAMP_TEST_DOCTOR_MODEL_GAP/_DISABLED` 可注入（`1696-1711`）。
- binary 或 config 缺失时：binary 缺失 → warn 不 fail（`tests/doctor.rs:341-352`：3 个 `warn  binary`，exit 0）；config 缺失且无 manifest 条目 → `skip "not configured"`。
- 无 key：`credential.key` fail → exit 1，network 全 skip（`tests/doctor.rs:36-83`）。
- Node.js / 运行时版本检查：**没有**。版本检查只针对 harness 自身 `--version`；无 node/npm/npx 相关代码（全仓 grep）。SPEC/RELEASE-CHECKLIST 仅在 COMPAT 记录里提到 "installed with npm"（`RELEASE-CHECKLIST.md:163-164`），属证据叙述而非检查逻辑。

## 6. Preflight（`tcamp <harness>`，以 claude 为例 `src/cli.rs:500-693`）

顺序：① `resolve_connection(--base-url)`（Base URL 解析、HTTP policy，`usage`/warning `insecure_http`）；② 模型选择（`--model`/`TOKENCAMP_MODEL`）；③ 若 launch：`ensure_launch_key`；`require_key`；④ target 路径；⑤ **`require_binary`（仅非 `--no-launch`/`--dry-run`）**；⑥ shadowing；⑦ 非 dry-run：读 target → ownership 预检（claude）→ `Manifest::load()` → `require_launch_key` → **`preflight::check_models`**；⑧ `engine::converge`（写/确认/diff）；⑨ launch。
- 模型检查（`src/harness/preflight.rs:20-58, 60-87`）：`GET <base>/v1/models/<id>`，bearer，每请求 client timeout **2s**（`MODEL_CHECK_TIMEOUT`，第 7 行），多 id 用 `thread::scope` 并行。200-299=Found；**404=Missing → `TcampError::usage` exit 2**，msg `"the model(s) <ids> were not found at <base>"`，hint claude 为 "pass a different main model with `--model`, …"，pi/kimi 为 "pass a different model with `--model`, …"（`src/cli.rs:539-551`）。**超时/连接失败/其他 HTTP 状态/线程失败 → warning `model_check_failed`，msg `"could not verify model <id> at <base>: <detail>; continuing without the check"`，继续**。检查的 id：claude=`claude_model_ids(main)`（主+4 slot），pi/kimi=`[selection.model]`。404 在写配置之前返回（`tests/preflight.rs:90`）。
- `--dry-run`：不联网、不写、不拿锁（engine dry-run 分支 `src/config/engine.rs:69-83`），不检查 binary；shadowing 降级为 warning（`src/cli.rs:520-545`）。输出 `"no files written"` 到 stderr（`src/cli.rs:490`）。
- `--no-launch`：跳过 binary；shadowing 冲突/不可读降级为 `shadowing_conflict`/`shadowing_unreadable` warning；ownership 冲突与模型 404 仍 fail（`tests/preflight.rs:268`）。
- 留给 doctor 的：auth probe、`--verify`、`/v1/messages`、备份完整性、drift 报告、manifest 一致性报告、writability、`credential.file` 权限。claude launch 前 stderr 固定打 `MESSAGES_UNVERIFIED_HINT`（`src/cli.rs:688`）。

## 7. Shadowing

| harness | 检查来源 | launch 时（非 no-launch/dry-run） | `--no-launch` / `--dry-run` | `--force` | 位置 |
| --- | --- | --- | --- | --- | --- |
| claude | 用户 `$CLAUDE_CONFIG_DIR/settings.json`（默认 `~/.claude/settings.json`）；cwd 与 git root 下 `.claude/settings.json`、`.claude/settings.local.json`；managed（macOS `/Library/Application Support/ClaudeCode/managed-settings.json`，Linux `/etc/claude-code/managed-settings.json`）。键：非空 `env.ANTHROPIC_AUTH_TOKEN`、非空 `apiKeyHelper` | 任一 conflict → `config_conflict` exit 2，msg "Claude settings <path> set <key>, which would shadow the tcamp launch credential"，hint "`--force` does not bypass shadowing"；用户/项目文件不可读 → `config_unreadable` exit 2 | conflict/unreadable → warning `shadowing_conflict` / `shadowing_unreadable`；继续写 | 不绕过 | `src/harness/claude.rs:57-212`；`src/cli.rs:518-545` |
| pi | `auth.json` 顶层键名含 `tokencamp`（只读键名，不读值）；文件不可读/损坏 | → `config_conflict`（含 tokencamp）或 `config_unreadable` exit 2 | → warnings `shadowing_conflict`/`shadowing_unreadable` | 不绕过 | `pi.rs:852-934`；`src/cli.rs:710-714` |
| kimi | 无独立 shadowing 文件；等价物是 `[providers.tokencamp].api_key` 字面量（configure 时按 ownership 处理，doctor 记 warn/fail） | unowned 字面量 → unowned conflict exit 2；owned 字面量 → 下次 configure 替换为 `api_key_env` | 同左 | `--force` 可 adopt unowned | `kimi.rs:366-421`；doctor `1413-1496` |

- managed settings 不可读 → warning `shadowing_managed_unreadable`："cannot check Claude managed settings <path> for shadowing: <detail>; continuing without this check"（`claude.rs:195-208`）。
- `tests/shadowing.rs` 用例（行号）：`user_settings_auth_token_blocks_launch_before_any_network_call`(58)、`user_settings_api_key_helper_blocks_launch`(80)、`force_does_not_bypass_shadowing`(94)、`project_settings_block_launch`(111)、`project_local_settings_block_launch`(129)、`shared_settings_at_the_git_root_block_launch_from_a_subdirectory`(144)、`readable_managed_settings_block_launch`(165)、`unreadable_managed_settings_warn_and_continue`(188)、`no_launch_warns_about_shadowing_but_still_writes`(222)、`dry_run_warns_about_shadowing_without_blocking`(247)、`an_unreadable_user_settings_file_blocks_launch`(272)、`no_launch_warns_about_unreadable_user_settings_and_still_writes`(299)、`no_launch_json_reports_shadowing_in_the_warnings_array`(322)、`an_empty_auth_token_does_not_block_launch`(352)、`an_auth_json_without_tokencamp_does_not_block_pi_and_is_left_alone`(367)、`a_tokencamp_auth_entry_blocks_pi_launch_without_reading_or_changing_values`(385)、`force_does_not_bypass_the_pi_auth_shadowing_check`(418)、`pi_no_launch_reports_auth_shadowing_as_a_warning_and_still_writes`(437)、`a_corrupt_pi_auth_file_blocks_launch`(459)、`pi_dry_run_warns_about_auth_shadowing_without_writing`(479)。

## 8. Ownership / manifest / drift

- 路径：manifest `$XDG_CONFIG_HOME/tokencamp/managed.toml`（`src/config/paths.rs:27-40`）；备份 `$XDG_STATE_HOME/tokencamp/backups/<harness>/`；锁 `$XDG_STATE_HOME/tokencamp/locks/`（`paths.rs:42-51`）。
- Manifest：`version = 1`（`MANIFEST_VERSION`），`targets.<resolved-path>` 表，字段 `harness, created_file, adopted, provider_entry?, model_ids[], defaults{}, last_written_hash?, backups[], updated_at?`（`src/config/manifest.rs:13-27`、`104-150`）。key 为解析后的绝对路径字符串。拒绝 symlink、非普通文件、版本≠1（`manifest.rs:39-73`）。hash = `fnv1a64:<hex>`（`manifest.rs:257-264`）。写 0600 原子（`manifest.rs:151`）。
- 写引擎 `engine::converge`（`src/config/engine.rs:61-190`）：读 target → desired →（dry-run 分支）→ 可选 prompt（仅文件不存在）→ `lock::acquire(harness, resolved)` → 重读比对、重试一次 → `Manifest::load` → `inspect()` → drift warning `"the config target <path> was modified outside tcamp; managed values were rewritten"`（`config_drift`）→ 更新前 `backup::backup_target` → 原子写 → 更新 entry → save；manifest 写失败则回滚（`engine.rs:192-245`）。
- Drift 判定（configure 时）：`entry.last_written_hash != hash_bytes(当前内容)`（claude `src/cli.rs:606-611`；pi `pi.rs:644-648`；kimi `kimi.rs:402-406`）。status 时不报 drift（只报 configured/conflict）；doctor 报（`doctor.rs:1245-1251`）。
- 目标存在但无 manifest entry：
  - claude：`overlay_ownership` 按内容 marker 判定；无 marker → `Unowned` → 无 `--force` 时 `claude::unowned_conflict`："the config target <path> is not managed by tcamp"，hint "re-run with `--force` to back up the file and adopt it; tcamp never overwrites an unowned overlay without confirmation"（`claude.rs:218-226`）。`--force` → `adopted=true`，整文件重生成。
  - pi/kimi：`providers.tokencamp`（或 kimi alias）存在且 `entry.provider_entry != "tokencamp"` → 无 `--force` 时 `unowned_conflict`（`pi.rs:687-694`、`kimi.rs:698-706`）；`--force` → adopt，保留未知字段，`model_ids` 取 adopted 列表（`pi.rs:660-677`）。
  - kimi 字面量 `api_key`：视为同类冲突，`--force` 后备份并替换为 `api_key_env`（SPEC §3；`kimi.rs:366-421`）。
- 备份：目录 `backups/<harness>/`，文件名 `<basename>.<RFC3339 时间戳, ':'→'-'>.bak`，冲突加 `.N`；`KEEP_BACKUPS = 3`，按 mtime+路径升序裁剪最旧（`src/config/backup.rs:9-28, 71-78`）；0600（`fs.rs:200-212`）。仅 `Action::Update` 时写备份（`engine.rs:147-153`）。
- 锁：`locks/<harness>-<basename>.lock`，fs4 `try_lock` 轮询 10ms，超时 5s（`src/config/lock.rs:16, 28-93`）。uninstall 也加锁（`uninstall.rs:417`）。

## 9. Uninstall

- flag：`--harness`（可重复；空=全部）、`--dry-run`、`--yes`、`--force`；`--json` 全局。**无 `--all`**（空参即全部，`src/uninstall.rs:303-311`）。
- 流程（`src/uninstall.rs:122-262`）：选 harness → `Manifest::load()`（失败 exit 2）→ 计划（primary targets + manifest 中该 harness 的其他 target）→ 收集备份路径 → 非 json 打印 `"Uninstall plan:"` → 非 dry-run 且无 `--yes`：`json || !is_tty()` → `config_conflict` exit 2（"cannot confirm the uninstall plan without an interactive terminal"）；否则 `"Proceed with uninstall? [y/N] "`（`n/N` 或 EOF → `"No changes."` exit 0）。
- 每 target 动作（`src/uninstall.rs:20-33`）：`delete`（整个文件）/ `remove`（`Action::Rewrite`，重写去掉受管条目）/ `keep`（保留+warning `config_conflict` 或 `config_drift`）/ `none`。保留规则：adopted 且无 `--force` → keep `config_conflict`；被外部修改（hash 不等）且无 `--force` → keep `config_drift`（`claude.rs:246-275`、`pi.rs:444-470`、`kimi.rs:267-283`）。
- 每个写入 target 先备份再改（`uninstall.rs:418-427`）；manifest 删除 entry 并保存；备份文件与锁文件不删；凭据不动；二进制不动。
- 提示（stdout，`uninstall.rs:477-490`）：`"Credentials: <path> (kept; remove with `tcamp logout --all`)"`、`"Backups: <path> (kept)"` 或 `"Backups: none"`、`"Binary: not removed; delete it with `rm "$(command -v tcamp)"`"`。成功且有写入：`"Uninstalled the managed configuration."`。
- JSON（`src/uninstall.rs:549-591`）：`{ok:true, dry_run, harnesses:{<id>:{targets:[{path,action,detail,reason?}]}}, credentials:{path,retained:true,command:"tcamp logout --all"}, backups:[…], binary:{removed:false,command}, warnings:[Warning]}`。
- 退出码：成功 0；dry-run 遇首个读取错误 → 该错误码（通常 2）；应用时部分失败 → `io` exit 1，stderr 逐条 `error: failed to remove <path>: … [<code>]`（`uninstall.rs:279-301`；`tests/uninstall.rs:578`）。
- 凭据只能由 `tcamp logout [--all|--base-url]` 删除；uninstall 从不删 credentials.toml（`tests/uninstall.rs:127-130`）。

## 10. Redaction

- 掩码：`mask_key` → 长度<8 全掩 `"…"`，否则 `"sk-…<后4位>"`（`src/credentials/mod.rs:410-417`）。JSON 中 key 只以 `{masked, source, verified, verified_at}` 出现。
- 错误/警告文案不包含响应体：auth 错误只带 base_url 与 code（`credentials/mod.rs:493-512`）；probe 的 warning 文案为固定模板（`probe.rs:163-178`）；传输错误只说 "timed out"/"could not reach"（`probe.rs:181-186`）。
- 服务端可控字段过滤：`request_id` 需 ≤128、不含 key、无控制字符（`probe.rs:189-198`）；`error.code` 需 1..=64、`[A-Za-z0-9_.-]`、不含 key（`probe.rs:201-226`）。
- diff 打码：`diff::redact` 先替换 `sk-` token，再对 `SECRET_KEYS`（`ANTHROPIC_AUTH_TOKEN`、`ANTHROPIC_API_KEY`、`api_key`、`apiKey`、`auth_token`）后的字面值打码，环境变量引用（如 `$TOKENCAMP_API_KEY`）保留（`src/config/diff.rs:12-40, 68-131`）。
- doctor 对含控制字符的 key 显示 `"…"`（`src/doctor.rs:668-672`）。
- key 注入仅发生在 `launch_environment`（`claude.rs:439-455`：`TOKENCAMP_API_KEY`、`ANTHROPIC_AUTH_TOKEN`、`ANTHROPIC_API_KEY=""`；pi/kimi 仅 `TOKENCAMP_API_KEY`）。
- `tests/redaction.rs` 用例：`successful_login_status_and_logout_never_print_the_full_key`(94)、`login_from_the_environment_and_short_keys_are_always_masked`(138)、`rejected_keys_and_server_bodies_are_redacted`(179)、`auth_passed_warnings_do_not_echo_the_server_body`(222)、`server_controlled_codes_and_request_ids_cannot_leak_the_key`(241)、`every_harness_dry_run_in_human_and_json_form_is_redacted`(278)、`configure_outputs_configs_backups_and_state_never_contain_the_key`(308)、`dry_run_human_and_json_diffs_redact_literal_keys`(336)、`uninstall_plans_and_warnings_never_print_a_literal_key`(378)、`doctor_human_json_and_network_outputs_are_redacted`(411)、`corrupt_credentials_files_do_not_echo_their_contents`(457)。

## 11. 可扩展性（加第 4 个 harness 需触及的枚举点）

| 位置 | 内容 |
| --- | --- |
| `src/harness/mod.rs:14-20` | `enum Harness {Claude, Pi, Kimi}`；`:21` `ALL: [Self; 3]`；`:23-29` `id()`；`:35-40` `min_version()`；`:42-44` `from_id` |
| `src/harness/mod.rs:55-61` | `target_path` match |
| `src/harness/launch.rs:30-35` | `install_url` match；`binary()` = `id()`（恒等映射，`mod.rs:31-33`） |
| `src/cli.rs:47-62` | `Command` enum 三个 variant；`:66` `HarnessArgs` 共享 |
| `src/cli.rs:215`、`245-256`、`272-274` | dispatch 的 `Command::Claude\|Pi\|Kimi` 匹配与 `command_name` |
| `src/cli.rs:500-1054` | 三个几乎重复的 `configure_claude/pi/kimi` 函数（claude 无 `version_warning`，pi 有 settings 二次 converge，kimi 无 shadowing 检查） |
| `src/cli.rs:23-25` | `QUICKSTART` 硬编码 `"Harnesses: claude, pi, kimi"`；`:326-334` codex hint 文案硬编码三个名字 |
| `src/status.rs:36, 80-84` | 遍历 `ALL` + `inspect` match |
| `src/doctor.rs:148,154,211,715,926-950,1297-1311,1319-1409,1619-1641` | 选择、`claude_only`、`.messages` 特判、`config_state`/`conflict_message`/`inspect_shadowing`/`static_mapping` 四个 match |
| `src/doctor.rs:1656` | `ids.len() != 5` 硬编码 |
| `src/uninstall.rs:307,316,360-365,408-413` | 全选、错误文案、`plan_removal` match（pi 按 `settings.json` 文件名分流）、`primary_targets` |
| `src/config/paths.rs:31-36` | `claude_overlay_path()` 是唯一在 `config` 里按 harness 命名的路径函数 |

- 每个 adapter 当前的函数面：`HARNESS_ID`、`MIN_VERSION`、`paths()`、`resolve_model()`、merge/desired、`inspect_*`（configure 用 `Inspection`；status 用 `StatusSnapshot`）、`plan_removal()`、`unowned_conflict()`、`launch_args()`、`launch_environment()`、可选 `inspect_shadowing()`（仅 claude、pi）、`exposed_ids()`/`exposed_aliases()`（doctor）。没有 trait——所有分发都是 match（`src/harness/mod.rs`）。
- 测试/文档里硬编码 3：`tests/docs.rs:204-207`（README Config 表必须恰好 5 行 = 表头+分隔+3 行）、`tests/docs.rs:167`（quickstart 四条命令）、`tests/doctor.rs:350`（`warn  binary` 计数 3）、`tests/status.rs:70-74,136,141,170`（三 harness 循环断言）、`tests/cli.rs:23-55` help 断言。
- harness→binary：恒等（`Harness::binary()` 返回 `self.id()`，`mod.rs:31-33`）。

## 12. SPEC.md 交叉引用

| 主题 | SPEC 位置 |
| --- | --- |
| 命令树、flag、全局 flag、`--json` 形状、退出码、裸跑、codex | §1 "产品形态、命令树与输出契约" `SPEC.md:136-160` |
| Credential 优先级、掩码、Status 字段 | §2 `SPEC.md:162-206`（Status 行在 `:191` 附近，掩码 `:205`） |
| Ownership、manifest、备份、锁、`--force`/`--yes`、Uninstall、Shadowing、合并规则 | §3 `SPEC.md:207-242` |
| Adapter 契约与各 harness 细节 | §4 `SPEC.md:244-314`（Claude `:248-274`，Pi `:276-297`，Kimi `:299-314`） |
| Doctor 检查表、状态映射表、preflight 4 步、`--no-launch`/`--dry-run` 语义 | §6 `SPEC.md:344-388` |
| 首次引导触发条件、非 TTY、确认点、错误文案、request_id、Uninstall 流程 | §7 `SPEC.md:390-402` |
| 安全/错误模型、API key 边界 | §9 `SPEC.md:425-431` |
| 测试矩阵：CLI-01..14 | `SPEC.md:632-649` |
| 测试矩阵：DOCTOR DR-01..12 | `SPEC.md:651-666` |
| 测试矩阵：CFG-COMMON CFG-C-01..13（备份/锁/drift/shadowing/manifest） | `SPEC.md:575-592` |
| 测试矩阵：AUTH-08/14/18（status/env 优先级） | `SPEC.md:543-564` |
| NEG-01/02（codex、移除命令） | `SPEC.md:701-708` |
| Out of Scope（Codex/OpenCode/其他 Harness/`env`/`--fix`） | `SPEC.md:456-476` |
| Node/npm 相关陈述 | 仅：不发 crates.io/npm（`:421,476,689`）；COMPAT 证据提到 harness 经 npm 安装（`RELEASE-CHECKLIST.md:163-164`）。**无** "Node-based harness / npm-distributed harness" 的契约性表述 |
| experimental | 仅 Claude 的 tool search / experimental betas（`:21,76,266,599`）。**无** "experimental feature" 概念 |

### SPEC 与代码的矛盾/偏差

1. **版本检查在 preflight**：SPEC §6 "`--version`…preflight 不跑"（`SPEC.md:364`）与 DR-12 "不跑 … `--version`"；代码中 pi、kimi 在 launch 前调用 `version_warning`（`src/cli.rs:886,1038`），且 claude 不调用——三者不一致。
2. **`--version` 失败的处理**：SPEC §4 Claude 条说 "`--version` 本身失败在 Doctor 记 `fail`"（代码一致），但 launch 路径对 `--version` 失败完全静默。
3. **doctor `--harness` 重复**：SPEC 说"重复是用法错误 exit 2"（`SPEC.md:346,664`）；代码 `DoctorArgs.harness: Option<String>`，clap 对重复值报错 → 2（`tests/doctor_json.rs:198-227` 验证）。行为一致，但机制是 clap 而非显式校验。
4. **uninstall `--harness`**：SPEC §1 写"`--harness <name>`（可重复）"，§7 写"`--harness` 可只处理一个"——SPEC 内部措辞不一；代码为可重复（`src/cli.rs:141-143`）。
5. **status 的 drift**：SPEC AUTH-14 只列 installed/configured/target/conflict；代码 status 不计算 drift（无 hash 比对），与 SPEC 一致，但 doctor 的 `ConfigState::DriftOnly` 含义是"manifest 有记录但条目缺失"，而非 hash 漂移（`src/doctor.rs:681-686, 1218-1230`）。
6. **`credential.file` 缺失时的 warn 条件**：SPEC 表写"文件不存在但 `TOKENCAMP_API_KEY` 可用"为 warn；代码在无 env key 时也 warn（`src/doctor.rs:404-434`），仅文案追加 "; using TOKENCAMP_API_KEY"。

## Open facts

- `tests/preflight.rs` 工作树有未提交改动（+29/-?），HEAD 与工作树的行号可能不同；未读取其 diff 内容。
- `src/doctor/net.rs:147-275`（`verify_chat`/`verify_messages`）的状态→Outcome 细节只按 grep 结果摘要，未逐行核对 402/400 分支。
- `tests/support/mod.rs`、`tests/fixtures.rs`、`tests/nfr.rs` 未读；`fake_harness` 的实现细节未核实。
- README.zh-CN.md、GLOSSARY.md、docs 站内容未读（仅 README.md）。
- `cli_json.rs`、`config_common.rs` 在 SPEC 矩阵中被引用，但 `tests/` 下不存在同名文件（对应断言散落在 `tests/cli.rs`、`tests/doctor_json.rs` 等）；未逐一映射。
