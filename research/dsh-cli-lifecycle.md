# dsh CLI / 生命周期契约（#40）

Status: decided 2026-12-05 via HITL grilling. Ticket: #40. Map: #37. Depends on #38（Adapter 契约）与 #39（catalog 契约）。本文只含决策与契约，不含生产代码。

事实基线：`@deepseek-ai/dsh` `0.2.2-rc.1` 实测（隔离 `DSH_HOME`）+ `0.2.2-rc.5` tarball 对比；tcamp `main`（`src/` 现状）。两份事实底稿作为附录随本分支提交：

- 附录 A：[`dsh-cli-lifecycle.facts-tcamp.md`](./dsh-cli-lifecycle.facts-tcamp.md) — tcamp 现有 CLI / status / doctor / preflight / shadowing / ownership / uninstall / redaction 契约（含 `path:line`）。
- 附录 B：[`dsh-cli-lifecycle.facts-dsh.md`](./dsh-cli-lifecycle.facts-dsh.md) — dsh 侧 profile 生命周期、凭据、启动、Node 探测事实（含包内 `path:line`）。

下文引用形如 `[A §5]`、`[B §4]` 指向附录章节。

## 0. 对既有记录的修正

1. **`--from-default-profile` 只能在 profile 目录不存在时调用。** #38 写的是"只能在缺失或 `--force` 时用"；实测它会静默清空 profile 目录里的全部内容（用户文件、改动全部消失，exit 0 无警告）[B §3, §6]。对已存在 profile，`--force` 的语义是 **adopt 合并**（§4），绝不是重新套模板。
2. **`dsh --dump-config` 不是校验门禁。** 它只检查 YAML 语法与"顶层数组、条目为 mapping"；未知 entry id 只是 stderr 警告 + exit 0，插件 config 不做 schema 校验 [B §5]。它还会无条件重写 `cordis.yml` [B §3, §6]。doctor 与 preflight 都不调用它。
3. **`$DSH_HOME/profiles/node_modules` 不是 launcher 生成的目录。** rc.1 只把它当作解析器里的虚拟拦截层 [B §3]；真实机器上该目录来源不明。tcamp 任何路径都不触碰它。
4. **dsh 自身不检查 Node 版本。** Node 22 能跑 `--version`/`--dump-config`；Node 23.11 下静默空跑 exit 0（`import.meta.main` 为 undefined）[B §10]。所以 Node 门禁必须由 tcamp 做（§3、§7）。

## 1. 术语（待 #43 之后回写 `GLOSSARY.md`）

- **Harness profile**：dsh 侧一个命名的配置树，位于 `$DSH_HOME/profiles/<name>/`；tcamp 只拥有 `tokencamp` 这一个。"profile" 单独使用仍禁止（GLOSSARY 的 Connection 条目把它列为 _Avoid_）。
- **Verified version**：tcamp 已验证可用的 harness 版本白名单条目；替代现有文案里的 "tested version"。对 dsh 用完整版本字符串（含预发布段）比较。
- **Experimental**：harness 的稳定性属性；experimental harness 不阻塞稳定 harness，标记出现在 help、status、launch 前提示，不作为 doctor 检查项。
- profile 的 4 个 dsh 生成文件（`package.json`、`cordis.yml`、`pnpm-workspace.yaml`、`cordis.patch.yml`）统称该 profile 的 **generated files**，不另造词。

## 2. 命令面

| # | 决策 |
| --- | --- |
| A1 | `tcamp dsh` 是第 4 个子命令 variant，共享 `HarnessArgs`：`--no-launch`、`--dry-run`、`--model <ID>`、`--base-url <URL>`、`--force`、`--yes`、`[ARGS]...`（`--` 之后）。全局 `--json`、`-v`、`--no-color` 照旧。[A §1] |
| A2 | Launch argv 固定为 `dsh --profile tokencamp <passthrough>`；tcamp 不加任何隐式 flag（不默认 `--no-open`、不改端口）；环境只注入 `TOKENCAMP_API_KEY=<active connection key>`；exec 继承 stdio。 |
| A3 | Passthrough 护栏：`--` 之后出现 `--profile` 或 `--from-default-profile` → usage error exit 2（后者会清空 profile，前者与 tcamp 自己的 `--profile` 冲突）。`--patch`、`--dump-config`、app flag（`--no-open`、`--port`、`--host` …）原样放行。 |
| A4 | `--model` / `TOKENCAMP_MODEL`：只接受 6 个 catalog id（`EXPOSED_MODELS`，#39），无别名（dsh 没有别名概念）；写入 `agent-default-model.config.model`。非法值 → usage exit 2，不写任何文件。注意：dsh 的该设置只影响新建 agent，已有 selection 的 session 保持原选择（#38 §3）——文档事项，归 #41。 |
| A5 | `--base-url` 进入 desired state：`baseURL = harness::api_base(active connection)`（规范化、带 `/v1`）。status 与 doctor 不比对 patch 里的 baseURL 与 active connection（与 Pi/Kimi 一致）。 |
| A6 | `--json` 与 launch 互斥，hint 沿用现有模式（`use tcamp dsh --no-launch --json or tcamp dsh --dry-run --json`）。 |
| A7 | 首次运行 / TTY：与 claude/pi/kimi 完全一致——有 launch 且无 key：交互（stdin+stdout 都是终端）→ 隐藏输入 `API key: ` → auth probe → 存盘；非交互 → `missing_key` exit 2。`--no-launch`/`--dry-run` 不引导，缺 key → `missing_key` exit 2。首次写确认 `Write it? [Y/n]` 仅在 `!json && !yes && is_tty()` 时出现，拒绝 → `No changes.` exit 0、不 launch。[A §3] |
| A8 | dsh 缺失且需要调用（launch，或 `--no-launch` 且 profile 目录缺失）→ `harness_not_found` exit 2，hint 见 §11。 |
| A9 | **Node 门禁**：按 `env node` 规则取 PATH 上第一个 `node`。需要调用 dsh 时，`node` 缺失或版本 < 24.9.0 → `harness_not_found` exit 2，发生在**任何写入之前**。`--no-launch` 且 profile 已存在（不会调用 dsh）→ 不查。复用现有 ErrorCode，不新增。 |
| A10 | **版本**：`dsh --version` 输出与 **Verified version 白名单做完整字符串比较**（保留 `-rc.N`；现有 `launch::parse_version` 会丢弃预发布段，分不清 rc.1 与 rc.5，不能用于 dsh [A §3]）。不在白名单 → warning `harness_version` 并继续，**不阻断**；`--version` 执行失败或不可解析 → preflight 静默继续，doctor 记 fail `harness_version_failed`。只在会调用 dsh 时跑一次 `--version`（与 pi/kimi 的现有代码行为一致；SPEC "只在 doctor" 的口径与代码本就不一致，不在本 ticket 处理）。白名单的数值与文案归 #41。 |
| A11 | **Experimental 标记**：(1) `after_help`：`Harnesses: claude, pi, kimi, dsh (experimental)`；裸 `tcamp` 的 `Detected harnesses:` 也列出 dsh；(2) status：人类表新增 `Stability` 列（`stable` / `experimental`），JSON 每个 harness 新增 `"experimental": bool`（老三个为 false）；(3) `tcamp dsh` launch 前向 stderr 打一行提示（文案归 #41，机制见 §11）；(4) doctor **不**加 experimental 检查项；(5) `tcamp codex` 的 hint 改为列出 dsh (experimental)；(6) `QUICKSTART` 常量不动。 |
| A12 | **`--dry-run`**：不起任何子进程（绝不调用 dsh）、不写、不拿锁、不查 node/dsh（与现有 dry-run 不查 binary 一致）。plan：`cordis.patch.yml` 以新文件 diff 展示；人类模式 stderr 一行 `Profile: <path> (would be created by dsh)`；JSON 必须以机器可读方式标明 skeleton 将被创建（字段名留给实现）。 |

**可见后果**：dsh 进入 `Harness::ALL` 后，所有用户的 `tcamp status` 多一行、`tcamp doctor` 多一条 `warn harness.dsh.binary: dsh is not installed`（exit 仍 0，与现有未安装 harness 的处理一致）。

## 3. Preflight 顺序（`tcamp dsh` launch 路径）

1. `resolve_connection(--base-url)`：Base URL 解析、HTTP policy（`usage` / warning `insecure_http`）。
2. 模型选择：`--model` > `TOKENCAMP_MODEL` > 默认 `deepseek/deepseek-v4.1-flash`；校验 ∈ 6 个 catalog id。
3. 若 launch：`ensure_launch_key`（A7）；`require_key`。
4. target 路径：`$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（`DSH_HOME` 非空环境变量优先，否则 `~/.dsh`，与 dsh 一致）。
5. `require_binary(dsh)` — 仅当会调用 dsh（launch，或 profile 目录缺失）。缺失 → A8。
6. Node 门禁 — 仅当会调用 dsh。不满足 → A9。
7. 版本 warning — 仅当会调用 dsh。A10。
8. 遮蔽检查（§8）：launch → 冲突即 `config_conflict` exit 2；`--no-launch`/`--dry-run` → warning。
9. 模型检查：`GET <base>/v1/models/<selected>`，2s 超时，只查选中的 1 个 id（与 Pi/Kimi 相同路径 [A §6]）。404 → `usage` exit 2，**在任何写入与 skeleton 创建之前**；超时/不可达/其它状态 → warning `model_check_failed`，继续。
10. Skeleton（仅 profile 目录缺失时，§4 B1）。
11. Converge `cordis.patch.yml`（lock → 备份 → 写 → manifest，§4）。
12. Launch：experimental 提示（stderr）→ `exec dsh --profile tokencamp <passthrough>`。

`--no-launch`：跳过 5–7 与 12，其余照跑；`--dry-run`：按 A12。

顺序说明：binary 先于 node——两者都缺时先报 "dsh is not installed" 更有行动性（装 dsh 必然带 node）。

## 4. Configure / 所有权

| # | 决策 |
| --- | --- |
| B1 | **Skeleton 由 dsh 生成**：profile 目录不存在时运行 `DSH_HOME=<home> dsh --profile tokencamp --from-default-profile web --dump-config`（exit 0、不起 Web UI、只写 4 个 generated files、无网络/无依赖安装 [B §3]）。目录存在时**绝不**调用（含 `--force`）。dsh 失败 → `io` exit 1，hint 指向手动命令（§11），不透传 dsh stderr。 |
| B2 | **tcamp 拥有两条完整 entry**：`llm-pi-ai`（其 `config` 整体 = #38 §2 的 desired state：`providers.tokencamp` 的 displayName / api / baseURL / apiKeyEnv / compat / 6 个 models）与 `agent-default-model`（`provider: tokencamp`、`model: <selected>`）。dsh 的 patch 以 entry 为替换单位、不做 entry 内合并 [B §1]，文本拼接也做不到 entry 内合并，所以 entry 内用户自加的 provider 会在下次 converge 时被重写（有 drift warning + 备份）；逃生口是 passthrough `--patch <file>`（dsh 原生叠加层）。其余 entry（用户 / Web UI 加的）与注释原样保留。entry 上的 `name:` 是 dsh config-editor 补的装饰键 [B §6]，比较时忽略。 |
| B3 | **写入方式**：按 `id` 定位 entry 的文本替换（找到 `- id: <x>` 到下一个顶层 `- ` 之间的字节区间替换/删除；不存在则追加），其它字节不动。布局不符合预期（flow style、`id` 不是首键、无法可靠定位）→ 退回整文件重生成 + warning `patch_reformatted` + 备份。解析/校验用新引入的 YAML 读取依赖（具体库留给实现，需过 `deny.toml`）。 |
| B4 | **Drift 三处统一为语义判定**：仅当两条 owned entry 的语义内容偏离 desired state（忽略 `name:`）才算 drift；用户在文件别处加 entry、dsh 补 `name:` 都不算。configure：备份 + 重写 + warning `config_drift`；doctor `harness.dsh.ownership` warn `config_drift`；uninstall 见 §9。 |
| B5 | **Adopt**：profile 目录存在但 manifest 无该 target 的 entry → `config_conflict` exit 2，不写。`--force` → adopt：备份 patch、合并两条 entry、保留用户 entry、manifest `adopted = true`。前提：`package.json` 的 `dsh.profile.bundles` ⊇ {`@deepseek-ai/dsh-base`, `@deepseek-ai/dsh-web-app`}（web profile）；否则 `config_conflict`，v1 无 override（只支持 Web UI profile，map Out of scope）。 |
| B6 | manifest 有 entry 但 profile 目录被用户删除 → 视同缺失：B1 重建 + 写 patch，并 warning `profile_recreated`。 |
| B7 | patch 存在但 YAML 不可解析 / 顶层不是数组 → `config_unreadable` exit 2，`--force` 也不救（无法安全合并）。 |
| B8 | manifest entry：`harness = "dsh"`、target = patch 绝对路径、`created_file = false`（文件由 dsh 模板生成）、`adopted`（B5）、`provider_entry = "tokencamp"`、`model_ids = [selected]`、`last_written_hash` 照记（供备份/参考；drift 不依赖它）、`backups[]`。manifest 版本不变，可选字段向后兼容。 |
| B9 | 锁 `locks/dsh-cordis.patch.yml.lock`（现有 lock 机制）。备份 `backups/dsh/cordis.patch.yml.<timestamp>.bak`，0600，keep 3，**每次重写前**（configure 更新、adopt、uninstall 重写）；generated files 不备份（可由 dsh 重建）。[A §8] |
| B10 | 并发：只用 tcamp 自己的锁；不去抢 dsh config-editor 的 `package.json.lock` [B §6]（耦合内部文件名，preview 可能变）。"profile 运行中不要重复 configure"是文档事项（#41）。 |
| B11 | symlink 与文件模式：沿用 `config::fs` 对现有 target 的既有策略，无 dsh 例外。dotfile 管理器把 profile 目录做成 symlink 的用户在 v1 需手动配置（#41 限制）。 |

## 5. Desired state 的边界

- 内容以 #38 §2 为准（provider patch、compat、6 个模型、`maxTokens` 上限、`reasoningEfforts`）；本 ticket 只决定**所有权边界**（B2）与**默认模型写入方式**（A4）。
- `reasoningEfforts` / `requiresReasoningContentOnAssistantMessages` 的取值若被 #44 改变，只影响 desired state 内容，不影响本契约的任何生命周期规则。
- key 永远不出现在 patch：只有 `apiKeyEnv: TOKENCAMP_API_KEY` 引用（#38 §4）。

## 6. status

| # | 决策 |
| --- | --- |
| C1 | `installed` = PATH 上存在可执行的 `dsh`（与其它 harness 同规则）。 |
| C2 | `target` = `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（tcamp 唯一写的文件；manifest key、备份文件名都基于它）。doctor / uninstall 的人类文案另外提 profile 目录。 |
| C3 | `configured` / `conflict`：目录或 patch 缺失 → `no / no`；patch 存在但 manifest 无 entry → `no / yes`；manifest 有 entry 且 patch 可解析并含 `llm-pi-ai`（带 `providers.tokencamp`）与 `agent-default-model` → `yes / no`；patch 不可解析 → `no / yes` + warning `config_unreadable`（对齐现有"读 target 失败"的处理 [A §4]）。status **不**评估 drift（与现有 harness 一致，留给 doctor）。 |
| C4 | `Stability` 列与 JSON `"experimental": bool`（A11）。 |
| C5 | 人类表行格式与列宽沿用现有（新增一列）。 |

## 7. doctor

Check id 命名沿用 `harness.<harness-id>.<aspect>`；状态 `pass | warn | fail | skip`；`--harness dsh` 过滤 harness 块，Connection/Network 块始终输出；退出码：有 fail → 1，否则 0，usage → 2（不变）。[A §5]

| check id | pass | warn | fail | skip |
| --- | --- | --- | --- | --- |
| `harness.dsh.binary` | `dsh --version` 输出 ∈ Verified version 白名单 | 未安装（`harness_not_found`）；不在白名单（`harness_version`） | `--version` 执行失败或输出不可解析（`harness_version_failed`） | — |
| `harness.dsh.node` | PATH 首个 `node` ≥ 24.9.0 | **未配置** dsh 时：`node` 缺失（`node_not_found`）/ 偏低（`node_version`） | **已配置** dsh 时：`node` 缺失 / 偏低（dsh 自己不报错、23.x 静默空跑 [B §10]） | — |
| `harness.dsh.config` | profile 目录与 patch 存在、可解析、目录可写 | — | 不可解析或顶层非数组（`config_unreadable`）；manifest 有 entry 而 patch 缺失（`config_unreadable`，hint 指向 `tcamp dsh --no-launch` 重建）；目录不可写（`permissions`） | 未配置 |
| `harness.dsh.ownership` | `manifest ok` | 语义 drift（`config_drift`）；备份缺失（`backup_missing`） | patch 存在而无 manifest entry（`config_conflict`）；manifest 错 | 未配置 |
| `harness.dsh.shadowing` | 无遮蔽 ref | — | `.credentials.yaml` 含 `TOKENCAMP_API_KEY` ref（`config_conflict`）；该文件不可读/不可解析（`config_unreadable`） | — |
| `harness.dsh.models` | 离线：`6 mapped model(s): …`；联网：6 个 id 全部 200 | — | 静态映射无效（`model_mapping`）；联网任一 404 / 不可达 | — |
| `harness.dsh.backups` | 同其它 harness | `backup_missing` | — | manifest 无记录 |

- `--network`：共享的 `network.reachable` / `network.auth` + `harness.dsh.models` 联网（6 个 id 经 `/v1/models/{id}`）。
- `--verify`：共享的 `network.verify`，用选中的 dsh 模型走现有 chat verifier（`/v1/chat/completions`），**无** dsh 专属的 `/v1/messages` 类检查。
- "patch 可解析"= tcamp 本地 YAML 解析 + 顶层数组校验（离线、无副作用）；**不**调用 `dsh --dump-config`（§0.2）。`--dump-config` 只作为 #41 troubleshooting 里的人工命令。
- doctor 只读：不拿配置锁、不创建 profile、不调用 dsh 的任何会写文件的路径（`--version` 除外）。

## 8. 遮蔽（Shadowing）

| # | 决策 |
| --- | --- |
| F1 | **唯一遮蔽源**：`$DSH_HOME/.credentials.yaml` 中存在 ref `TOKENCAMP_API_KEY`——查 `refs:` 映射的 key 名，也查旧扁平布局（顶层非 `version`/`records`/`refs` 的 key 名）[B §7]。**只读 key 名，不读值、不打印值。** |
| F2 | 优先级事实：dsh 的 文件 refs > 启动环境 > `<cwd>/.env` > `$DSH_HOME/.env` [B §7]。`.env` 来源低于启动环境，不能遮蔽 tcamp 注入的 key，不检查。 |
| F3 | launch 路径：存在 ref → `config_conflict` exit 2，**`--force` 不绕过**（与 claude/pi 一致 [A §7]）。`--no-launch` / `--dry-run` → warning `shadowing_conflict`，照常写 / 出 plan。 |
| F4 | `.credentials.yaml` 不可读或不可解析：launch → `config_unreadable` exit 2（对齐 claude 的 unreadable user settings）；`--no-launch`/`--dry-run` → warning `shadowing_unreadable`。文件不存在 → 无遮蔽（不警告）。文件模式不是 0600 不影响 tcamp 的判定（dsh 自己会拒绝加载，属 dsh 行为）。 |
| F5 | `DEEPSEEK_API_KEY` 与 dsh 内置 `deepseek-official` provider **不算**遮蔽：不同 provider，默认模型已是 tokencamp。不检查，只在 #41 文档说明。 |
| F6 | `apiKeyEnv` 保持 `TOKENCAMP_API_KEY`，不另造私有 ref 名（与 map Notes、`tcamp login` 的环境变量名一致；F1/F3 已覆盖碰撞）。 |
| F7 | 用户在 tokencamp provider entry 里手写字面量 `apiKey` → 属于 owned entry 的语义 drift，由 B4 的 converge 重写掉（launch 前必然先 converge），不单列检查；dry-run diff 中该字面量必须被打码（§10）。 |
| F8 | doctor：`harness.dsh.shadowing` 按上表。 |

## 9. 卸载（Uninstall）

| # | 决策 |
| --- | --- |
| G1 | flag 沿用：`tcamp uninstall [--harness dsh] [--dry-run] [--yes] [--force]`，全局 `--json`。 |
| G2 | **默认**：从 `cordis.patch.yml` 移除 tcamp 的两条 entry（文本拼接，B3），保留文件、generated files 与用户文件；manifest 删 entry。**adopted profile 也一样移除**（不套用现有"adopted 且无 `--force` → keep"规则：patch 文件本是 dsh 模板生成的，移除对用户内容无损）。 |
| G3 | **entry 被用户改过**（语义 drift，B4）→ `keep` + warning `config_drift`，`--force` 才动（与 Pi/Kimi 的"外部修改 → keep"一致）。 |
| G4 | **`--force`**：删除整个 `profiles/tokencamp/` 目录；但目录里除 4 个 generated files 之外还有任何条目（用户文件、`node_modules/`、`pnpm-lock.yaml`、`created-plugins/`、`.dsh-module-fallback` …）→ 拒绝：`config_conflict` exit 2，列出这些条目，不做任何改动。 |
| G5 | **绝不触碰** `$DSH_HOME` 下其它任何内容：`sessions/`、`storages/`、`logs/`、`attachments/`、`cache/`、`.credentials.yaml`、`.env`、`.anonymous-user-id`、其它 profile、`profiles/node_modules`。[B §6] |
| G6 | `--dry-run` 计划按 target 列出 `remove` / `keep` / `delete` / `none` 与原因；`--force` 的整目录删除作为 target 条目（`action: delete`，path = profile 目录）出现在计划里。 |
| G7 | 确认流程沿用：非 json、非 dry-run、无 `--yes` → `json || !is_tty()` 时 `config_conflict` exit 2，否则 `Proceed with uninstall? [y/N]`。 |
| G8 | JSON 报告结构沿用现有（`harnesses.dsh.targets[]`、`credentials`、`backups`、`binary`、`warnings`），hint 新增 `Sessions: <DSH_HOME>/sessions (kept)`；人类模式在未加 `--force` 时提示 `Profile: <path> (kept; re-run with --force to delete it)`。 |
| G9 | 凭据照旧永不由 uninstall 删除（`tcamp logout --all`）；tcamp 的 connection 是跨 harness 共享的。 |
| G10 | 已知 v1 死角：owned entry 被改 **且** profile 有用户文件 **且** 想清理 → G3 keep、G4 拒绝；用户需手改 patch。写进 #41 troubleshooting。 |

## 10. 脱敏

| # | 决策 |
| --- | --- |
| H1 | key 只经 `launch_environment` 注入 `TOKENCAMP_API_KEY`；patch、manifest、备份、lock、JSON、stderr/stdout 都不含 key。[A §10] |
| H2 | 遮蔽与错误文案只提路径与 ref 名；F1 的检测不读值。 |
| H3 | 新增测试点：用户自己的 entry 里若写了字面量 `apiKey: sk-...`（YAML 冒号形态），dry-run diff 与 uninstall 计划必须打码——`diff::redact` 的 `sk-` token 替换先于 SECRET_KEYS 规则 [A §10]，需有用例确认 YAML 形态被覆盖。 |
| H4 | dsh 自己的 `logs/startup-*.log` 可能含配置/凭据值 [B §7]：tcamp 不读、不转述该文件；写进 #41 说明。dsh 启动后打印的 `dsh web: http://127.0.0.1:<port>/?token=...` 属 dsh 的 stdout，不是 tcamp 输出。 |
| H5 | B1 的 skeleton 失败不透传 dsh stderr（H1/H2 同理）。 |

## 11. 建议英文文案（版本相关措辞 #41 可改）

| 场景 | code / exit | message | hint |
| --- | --- | --- | --- |
| passthrough 护栏 | `usage` / 2 | `--profile and --from-default-profile cannot be passed through to dsh` | `tcamp always selects the tokencamp profile; pass app arguments such as --no-open after --` |
| `--json` + launch | `usage` / 2 | 现有模式 | `use 'tcamp dsh --no-launch --json' or 'tcamp dsh --dry-run --json'` |
| dsh 缺失 | `harness_not_found` / 2 | `dsh is not installed or not on PATH` | `install dsh (npm install -g @deepseek-ai/dsh; see https://github.com/deepseek-ai/deepseek-harness)`；profile 已存在时追加 `, or re-run with --no-launch to update cordis.patch.yml only` |
| `--model` 非法 | `usage` / 2 | 现有模式（列出 6 个 id） | `pass a different model with --model` |
| Node 门禁 | `harness_not_found` / 2 | `node 24.9.0 or newer is required to run dsh (found {version})` / `node is required to run dsh but was not found on PATH` | `install Node.js 24.9 or newer (https://nodejs.org) and make sure it is first on PATH` |
| 版本不在白名单（preflight warning / doctor warn） | `harness_version` | `dsh {version} is not a verified version ({list}); the launch will continue` | — |
| 遮蔽（launch） | `config_conflict` / 2 | `the dsh credential store {path} defines TOKENCAMP_API_KEY, which would shadow the tcamp launch credential` | `remove the stored ref from the dsh credential store, or launch dsh directly; --force does not bypass shadowing` |
| 遮蔽（no-launch / dry-run warning） | `shadowing_conflict` | `the dsh credential store {path} defines TOKENCAMP_API_KEY, which would shadow a tcamp launch credential; the configuration was written anyway` | — |
| 凭据文件不可读 | `config_unreadable` / 2 或 warning `shadowing_unreadable` | `cannot read the dsh credential store {path}: {detail}` | `fix the file (chmod 600, valid YAML) or remove it, then re-run` |
| unowned profile | `config_conflict` / 2 | `the dsh profile {path} exists but is not managed by tcamp` | `re-run with --force to back up cordis.patch.yml and add the tokencamp entries; tcamp never edits an unowned profile without confirmation` |
| 非 web profile | `config_conflict` / 2 | `the dsh profile {path} is not a web profile (bundles: {list}); tcamp dsh supports the web profile only` | `remove or rename the profile and re-run, or manage it manually` |
| patch 不可解析 | `config_unreadable` / 2 | `cordis.patch.yml at {path} is not valid YAML or not a patch list` | `fix or remove the file, then re-run` |
| drift | warning `config_drift` | `cordis.patch.yml was changed outside tcamp; the tokencamp entries were rewritten (backup kept)` | — |
| 整文件重生成 | warning `patch_reformatted` | `cordis.patch.yml is not in the expected layout; tcamp regenerated the whole file (backup kept)` | — |
| 目录重建 | warning `profile_recreated` | `the dsh profile {path} was missing; it was recreated from the web template` | — |
| skeleton 失败 | `io` / 1 | `dsh failed to create the profile {path} (exit status {n})` | `run 'dsh --profile tokencamp --from-default-profile web --dump-config' manually to see the error` |
| 卸载拒绝 | `config_conflict` / 2 | `the dsh profile {path} contains files tcamp did not generate: {list}; refusing to delete it` | `remove them yourself, or re-run without --force to remove only the tokencamp entries` |
| experimental 提示（launch 前，stderr，无 code） | — | `note: dsh support is experimental and verified with dsh {versions} only` | — |
| dry-run | stderr | `Profile: {path} (would be created by dsh)` | — |
| 卸载 hint（人类模式） | stdout | `Sessions: {dsh_home}/sessions (kept)`；`Profile: {path} (kept; re-run with --force to delete it)` | — |
| doctor `harness.dsh.node` | `node_version` / `node_not_found` | `node {version} is below the required 24.9.0` / `node is not on PATH` | 同门禁 hint |
| doctor `harness.dsh.binary` | `harness_version` / `harness_not_found` / `harness_version_failed` | `dsh {version} is not a verified version ({list})` / `dsh is not installed` / `dsh --version failed or could not be parsed` | — |

## 12. 测试组（新增 / 调整）

测试支撑：fake `dsh`（`--version` 可配置输出；`--profile tokencamp --from-default-profile web --dump-config` 写 4 个 generated files 并记录 argv；`--profile tokencamp` 启动时记录 argv 与 env 到文件后 exit 0）+ fake `node`（`--version` 可配置）。沿有 `tests/support` 的 fake harness 机制。

| 文件 | 组 | 覆盖 |
| --- | --- | --- |
| `tests/config_dsh.rs` | DSH-CFG-01..17 | 01 skeleton argv 精确且仅目录缺失时；02 缺 dsh + 缺 profile 的 `--no-launch` → `harness_not_found`；03 缺 dsh + 有 profile 的 `--no-launch` 仍更新 patch、不调用 dsh；04 patch 内容（6 模型、compat、`apiKeyEnv`、`baseURL` 含 `--base-url` 规范化）；05 `--model`/`TOKENCAMP_MODEL` 6 id、别名拒绝、非法不写；06 unowned → 冲突不写；07 `--force` adopt 保留用户 entry + 注释、写备份、`adopted=true`；08 非 web profile `--force` 也拒绝；09 语义 drift（UI 改默认模型）→ warning + 重写、用户 entry 完好；10 dsh 补 `name:` → 不警告不重写；11 flow style / `id` 非首键 → 整文件重生成 + `patch_reformatted` + 备份；12 坏 YAML → `config_unreadable` 不写；13 目录被删 → 重建 + `profile_recreated`；14 备份 keep 3、0600；15 lock 文件；16 dry-run 不起子进程、不写、plan 含 profile 行；17 目录存在时 argv 日志中绝无 `--from-default-profile` |
| `tests/cli.rs` | DSH-CLI-01..07 | help `after_help` 与 `Detected harnesses`；codex hint；`--json` + launch；护栏；launch argv 顺序 + env `TOKENCAMP_API_KEY`；experimental 提示；`--base-url` 落 patch |
| `tests/cli_tty.rs` / `config_tty.rs` | DSH-TTY-01..03 | 交互引导；非 TTY `missing_key` exit 2；`Write it? [Y/n]` |
| `tests/preflight.rs` | DSH-PF-01..08 | node 门禁在任何写入前（缺失 / 22.x / 23.x）；`--no-launch` + 有 profile 跳过；版本不在白名单 warn 继续、`--version` 垃圾不阻断；遮蔽阻断且 `--force` 不绕过；`--no-launch` 遮蔽 warning；凭据文件不可读；404 在 skeleton 之前 exit 2 且 dsh 未被调用；不可达 warning 继续 |
| `tests/shadowing.rs` | DSH-SH-01..05 | `refs.TOKENCAMP_API_KEY` 阻断且输出不含值（文件内放假 secret 断言不出现）；旧扁平布局；无 ref 不阻断；`DEEPSEEK_API_KEY` 导出不阻断；0644 文件不阻断 |
| `tests/status.rs` | DSH-ST-01..03 | 行 + target 路径；C3 判定矩阵；`Stability` 列 + JSON `experimental` |
| `tests/doctor.rs` / `doctor_json.rs` / `doctor_network.rs` | DSH-DR-01..09 | §7 每个 check 的四态；`--harness dsh` 过滤；fail → exit 1；backups；`--network` 下 6 id 404 → fail；`--verify` 走 chat |
| `tests/uninstall.rs` / `uninstall_tty.rs` | DSH-UN-01..09 | 默认移除且 `$DSH_HOME` 根（sessions/storages/credentials）字节不变；`--force` 纯 generated files 可删；有用户文件拒绝、exit 2、无改动、消息列出；drift keep → `--force` 才动；adopted 默认移除；dry-run 计划；`--yes` / 非 TTY 无 `--yes` exit 2；JSON 报告；sessions hint |
| `tests/redaction.rs` | DSH-RED-01..03 | key 不落任何产物；YAML 字面量 `apiKey` 在 dry-run diff 与 uninstall 计划中打码；遮蔽文案不含值 |
| 既有调整 | — | `tests/docs.rs` README 表行 +1、`tests/doctor.rs` 未安装 warn 计数 3→4、`tests/status.rs` 三 harness 循环、`tests/cli.rs` help 断言、`tests/preflight.rs` 现有改动（工作树）不冲突 |

## 13. 交给下游的指针（不复述决策）

- **#41 文档 / 版本 / 发布门禁**：Verified version 白名单数值与 `harness_version`、experimental 提示的措辞；安装 hint 是否钉版本；troubleshooting 候选——`dsh --dump-config` 仅作人工命令、profile 运行中勿重复 configure、symlink profile 限制（B11）、卸载死角（G10）、`DEEPSEEK_API_KEY` 不算遮蔽（F5）、dsh 启动日志可能含配置值（H4）、`--model` 只影响新建 agent（A4）；README Configuration 表加 dsh 行；status `Stability` 列与 JSON 字段；RELEASE-CHECKLIST experimental 行。
- **#42 真实 E2E**：捕获一份经 Web UI 编辑过的 `cordis.patch.yml`（验证 B3 文本拼接假设：`{id, name, config}` 块式、`id` 首键）；确认按 #38 desired state 写出的 patch 能 boot、6 模型可见、默认 v4.1-flash；启动前确认 `.credentials.yaml` 无 `TOKENCAMP_API_KEY` ref（否则按 F3 阻断）；记录 `node --version` 与 `dsh --version` 作为白名单候选。
- **#43 收尾决策**：本文即 CLI/生命周期部分的输入；术语（§1）在 #43 之后回写 `GLOSSARY.md`。

## 14. 未验证项与风险

- rc.5 只做了 tarball 级对比（launcher flag、profile 文件集未变），运行时未测；0.2.3-alpha 未测。
- Node 22 下只验证了 `--version`/`--dump-config`，未验证 boot；Node 23.11 的静默空跑只在 rc.1 实测。
- B3 文本拼接对 dsh config-editor 写出的格式的鲁棒性需 #42 的真实样本；`dsh plugin` 产生的 `pnpm-lock.yaml`/`node_modules` 归入"用户文件"（G4）。
- `--patch` 叠加层运行时未实测（本契约不依赖它，只作为 B2 的逃生口提及）。
- 真实机器 `~/.dsh/profiles/node_modules` 来源不明；无论来源，tcamp 不触碰。

## 15. 来源

- #38 resolution 与 `research/dsh-adapter` 分支 `research/dsh-adapter.md`；#39 resolution 与 `research/catalog-v4.1-flash` 分支。
- 附录 A（tcamp 事实，`src/` 与 `tests/` 的 `path:line`）；附录 B（dsh 事实，`@deepseek-ai/dsh@0.2.2-rc.1` 安装包内 `path:line`，rc.5 tarball 对比）。
- 本 ticket 的 grilling 记录：#40。
