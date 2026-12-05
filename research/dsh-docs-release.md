# dsh 文档、版本与 experimental 发布门禁（#41）

Status: decided 2026-12-05 via HITL grilling（Q1–Q20 全部确认）. Ticket: #41. Map: #37. Depends on #38（Adapter 契约）、#39（catalog 契约）、#40（CLI / 生命周期契约）. 本文只含决策、文案与门禁，不含生产代码。

上游文档：[`research/dsh-adapter.md`](https://github.com/0xnicholas/tokencamp-tools/blob/research/dsh-adapter/research/dsh-adapter.md)、[`research/catalog-v4.1-flash.md`](https://github.com/0xnicholas/tokencamp-tools/blob/research/catalog-v4.1-flash/research/catalog-v4.1-flash.md)、[`research/dsh-cli-lifecycle.md`](https://github.com/0xnicholas/tokencamp-tools/blob/research/dsh-cli/research/dsh-cli-lifecycle.md)（下文引用形如 [#40 §11]）。事实基线：tcamp `main@b70eefe`（README 六个 H2、`tests/docs.rs` 白名单断言、`RELEASE-CHECKLIST.md` 已对 v0.1.0 签字、`scripts/check-release-gates.sh` 的隔离环境）。

## 0. 结论摘要

- **发布顺序**：catalog 单独发 `v0.2.0`，dsh 随后单独发 `v0.3.0`（正常 release，不是 prerelease）。dsh 的 GO/NO-GO 只决定 `v0.3.0` 是否打 tag；GO 之前 dsh 代码住在 `integration/dsh`，不进 `main`。
- **Verified version**：对 dsh 没有数值地板 / 上限，只有一个**完整版本字符串白名单**；名单只由真实 E2E 证据写入，发布时 = `#42` 同时通过 COMPAT-05 与 SMOKE-04 的版本；名单外一律 warn 继续。安装 hint 钉到白名单常量。
- **experimental 标记**跟着 dsh 的 id 走：help、`Detected harnesses`、codex hint、status `Stability` 列 / JSON、doctor board 头、launch 前提示、README——凡把 dsh 列为支持的 harness 的表面都带 `(experimental)`。
- **README** 只改白名单内三处（首段、Quickstart 第 5 行、Config 表第 4 行）加一句改字（`Releases are not signed or notarized.`）；Troubleshooting / Uninstall / 限制继续只在 docs 站，§9 给出 docs 站交接清单；docs 站有 dsh 页是 `v0.3.0` 的硬门禁（DOC-08）。
- **门禁规则**：核心路径任一失败 = dsh NO-GO（`v0.3.0` 不打 tag），三个稳定 harness 不受影响；非核心失败 = 条件 GO + 限制写进 changelog / release note / docs。**SMOKE-04 不允许 "accepted as blocked"**：没有真实 key 就是没有 GO。
- **既有发布资产**：`RELEASE-CHECKLIST.md` 改为按版本分块；`check-release-gates.sh` 隔离环境加 `DSH_HOME`；延迟 / 体积门禁数值不变。
- **毕业条件**（现在定标准、不在本 effort 执行）：dsh 发非 prerelease 稳定版 + 该版本通过 COMPAT-05 / SMOKE-04 + docs 同步 → 下一个 tcamp release 去掉标记。

## 1. 术语（#43 之后回写 `GLOSSARY.md`，与 #40 §1 一并）

沿用 #40 §1 的 **Harness profile**、**Verified version**、**Experimental**；本文把后两个的定义收敛为：

- **Verified version**：tcamp 用真实 harness 做过 T2 验收（COMPAT + SMOKE）的 harness 版本，以完整版本字符串（含预发布段）记录。dsh 只有"在 / 不在名单"两种状态，没有地板与上限。现有三个 harness 的 "tested version" 地板语义不变（见 map 的 Out of scope）。
- **Experimental**：harness 的稳定性属性，取值 `experimental`；非 experimental 的 harness 在 status 里显示为 `stable`。标记出现在所有把该 harness 列为"支持"的表面；不是 doctor 检查项；有明确的毕业条件（§10）。
- **核心路径 / 非核心能力**（候选新词）：experimental 发布门禁的两类行为——核心路径任一失败即 NO-GO，非核心能力失败为条件 GO。map Notes 已在用，建议回写。
- **Harness** 词条的 "v1 为 Claude Code、Pi、Kimi Code" 需补 dsh（experimental）。

## 2. 发布顺序、版本号与代码落点

| # | 决策 |
| --- | --- |
| R1 | **两个独立 release**：`v0.2.0` = catalog（`deepseek/deepseek-v4.1-flash` 进 Pi / Kimi，#39）；`v0.3.0` = dsh。两条独立 changelog 条目；dsh 条目绝不提前进 `v0.2.0`。 |
| R2 | `v0.3.0` 是**正常 release**（tag `v0.3.0`，不带 `-rc`）。理由：`install.sh` 默认取 latest，GitHub latest 不含 prerelease，预发布会让 `tcamp dsh` 到不了默认安装的用户；experimental 是 harness 属性，不是 release 属性。 |
| R3 | **代码落点**：实现 effort 在长生命周期分支 `integration/dsh` 上开发（沿用 `integration/v1` 模式）；`#43` 判 GO 且 T1 全绿后才合入 `main`，随即从 `main` 打 `v0.3.0`（release workflow 要求 tag 是 `origin/main` 祖先）。`main` 上的紧急修复 release（如 `v0.2.1`）因此永远不会带出未经 E2E 的 dsh；dsh 的 CHANGELOG 条目随分支走。 |
| R4 | **版本字面量规则**：README 首段版本（`v0.N supports …`）、`TCAMP_VERSION=v0.N.0` pin 示例、`tests/docs.rs` 对应字面量，在**每个 release PR 里机械同步**（`v0.2.0` PR 写 0.2，`v0.3.0` PR 写 0.3）。#39 所说的"catalog 不改 README"指内容，不含这条机械同步。 |
| R5 | `CHANGELOG.md` 的 `[Unreleased]` 在切 `v0.2.0` 时整体收进 `## [0.2.0]`（含 #48 / #49 的 Fixed 与 README 收缩的 Changed）；dsh 条目只在 `integration/dsh` 上出现，随 `v0.3.0` 收进 `## [0.3.0]`。 |

## 3. Verified version 白名单

| # | 决策 |
| --- | --- |
| V1 | **形态**：`&[&str]` 常量，完整版本字符串（保留 `-rc.N` 等预发布段），与 `dsh --version` 的 stdout **trim 后整串相等**比较。至少 1 项。不用 `launch::parse_version`（它丢预发布段 [#40 A10]）。 |
| V2 | **初始值** `["0.2.2-rc.1"]`（#38 唯一实测过的版本；rc.5 只做过 tarball 对比、0.2.3-alpha 未测，都不进名单）。 |
| V3 | **发布时的最终值** = `#42` 同时通过 COMPAT-05 与 SMOKE-04 的版本集合。rc.1 只有在 `#42` 真的 E2E 过它时才留在名单里——`#38` 的 `--dump-config` compose 不算 E2E。`v0.3.0` 发布 PR 只改这一处常量。 |
| V4 | **单一事实源与顺序**：名单按加入顺序排列，最后一项是最新验证的版本。preflight 的 `harness_version` warning、doctor `harness.dsh.binary` 的 warn、launch 前 experimental 提示里的版本列表（下文 `{verified}`，多项时逗号分隔 `0.2.2-rc.1, 0.2.2-rc.5`）、`harness_not_found` 安装 hint 里钉的版本（下文 `{latest verified}` = 最后一项），全部读同一个常量。 |
| V5 | **语义**：名单外 → warning、继续（#40 已定，不阻断）；没有"低于地板"或"高于上限"的分支。dsh 发稳定版后新增名单条目走同一规则（V3），不做配置迁移承诺（map 的 fog 不变）。 |
| V6 | **措辞范围**：dsh 起用 *verified version*；claude / pi / kimi 的 `is below the tested version {floor}` 文案与其 5 处测试断言（`tests/config_pi.rs:935,952`、`tests/config_kimi.rs:1092,1109`、`tests/doctor.rs:376`）**本轮不动**；统一留给 glossary 回写另议。 |

## 4. 英文文案（CLI 人类输出）

#40 §11 已给出结构；下表是 #41 定稿的 dsh 版本相关与 experimental 文案。`{verified}` / `{latest verified}` 按 V4 渲染。

| 场景 | code / exit | message | hint |
| --- | --- | --- | --- |
| dsh 缺失（launch，或 `--no-launch` 且 profile 目录缺失） | `harness_not_found` / 2 | `dsh is not installed or not on PATH` | `install dsh (npm install -g @deepseek-ai/dsh@{latest verified}; requires Node.js 24.9 or newer; see https://github.com/deepseek-ai/deepseek-harness)`；profile 目录已存在时追加 `, or re-run with --no-launch to update cordis.patch.yml only` |
| Node 门禁 | `harness_not_found` / 2 | `node 24.9.0 or newer is required to run dsh (found {version})` / `node is required to run dsh but was not found on PATH` | `install Node.js 24.9 or newer (https://nodejs.org) and make sure it is first on PATH`（#40 原文） |
| 版本不在白名单（preflight warning） | `harness_version` | `dsh {version} is not a verified version ({verified}); the launch will continue` | — |
| 版本不在白名单（doctor `harness.dsh.binary` warn） | `harness_version` | `dsh {version} is not a verified version ({verified})` | — |
| `--version` 执行失败 / 不可解析（doctor） | `harness_version_failed` / fail | `dsh --version failed or could not be parsed` | `reinstall the harness and re-run 'tcamp doctor'`（沿用现有） |
| experimental 提示（launch 前，stderr，无 code，在 version warning 之后、exec 之前） | — | `note: dsh support is experimental and verified with dsh {verified} only` | — |
| `after_help`（`QUICKSTART` 常量的尾行） | — | `Harnesses: claude, pi, kimi, dsh (experimental)` | — |
| 裸 `tcamp` 的探测行 | — | `Detected harnesses: claude, pi, kimi, dsh (experimental)`（只列 PATH 上存在的 harness；dsh 存在时带标记） | — |
| `tcamp codex` hint | `usage` / 2 | `Codex is not supported in v1; see README.md for the supported harnesses: claude, pi, kimi, and dsh (experimental)` | — |
| status 人类表 | — | 新增 `Stability` 列：`stable` / `experimental`（老三个 `stable`，dsh `experimental`） | — |
| status JSON | — | 每个 harness 对象新增 `"experimental": bool` | — |
| doctor board 头 | — | `  dsh (experimental)`（harness 行 = id + 标记；doctor **不加** experimental 检查项，doctor JSON **不加**字段） | — |

渲染规则：`{verified}` 单项时 `0.2.2-rc.1`；多项时逗号分隔；experimental 提示里始终以 `only` 结尾。中文 README 的标记沿用 glossary 的"英文词头"惯例写 **`（experimental）`**，不译成"实验性"。

## 5. README 改动清单（`README.md` + `README.zh-CN.md`）

前提：README 仍是 docs 入口（`fb62a14`，2026-11-14），六个 H2 不变，7 项白名单不变。ticket 正文里的"README Troubleshooting / Uninstall"是 README 收缩前的表述；这两节继续只在 docs 站（§9）。

### 5.1 改（三处内容 + 一句改字）

| 位置 | English | 简体中文 |
| --- | --- | --- |
| 首段第 3 句 | `v0.3 supports Claude Code, Pi, Kimi Code, and DeepSeek Harness (experimental).` | `v0.3 支持 Claude Code、Pi、Kimi Code 和 DeepSeek Harness（experimental）。` |
| Install："Pin" 句 | `Pin v0.3.0 with 'TCAMP_VERSION':`（R4：每个 release 同步） | `用 'TCAMP_VERSION' 锁定 v0.3.0：` |
| Install：pin 示例 | `TCAMP_VERSION=v0.3.0`（恰好一次） | 同左 |
| Install：签名句（改字） | `Releases are not signed or notarized.`（原 `v0.1 releases are …`） | `发布不签名、不公证。`（原 `v0.1 发布不签名、不公证。`） |
| Quickstart 代码块 | 追加第 5 行 `tcamp dsh` | 同左 |
| Quickstart 说明句 | `` `tcamp claude`, `tcamp pi`, `tcamp kimi`, and `tcamp dsh` (experimental) Configure and Launch their Harness. `` | `` `tcamp claude`、`tcamp pi`、`tcamp kimi` 和 `tcamp dsh`（experimental）会 Configure 并 Launch 对应的 Harness。`` |

Configuration 表（第 4 行为新增，前三行不动）：

```markdown
| Harness | Config target | Launch |
| --- | --- | --- |
| Claude Code | Overlay at `$XDG_CONFIG_HOME/tokencamp/harnesses/claude/settings.json` (fallback `~/.config/tokencamp/harnesses/claude/settings.json`) | `claude --settings <overlay>` |
| Pi | `$PI_CODING_AGENT_DIR/models.json` and `settings.json` (fallback `~/.pi/agent/models.json` and `~/.pi/agent/settings.json`), with defaults in `defaultProvider` and `defaultModel` | `pi --provider tokencamp --model <id>` |
| Kimi Code | `$KIMI_CODE_HOME/config.toml` (fallback `~/.kimi-code/config.toml`) | `kimi -m <alias>` |
| DeepSeek Harness (experimental) | `$DSH_HOME/profiles/tokencamp/cordis.patch.yml` (fallback `~/.dsh/profiles/tokencamp/cordis.patch.yml`) | `dsh --profile tokencamp` |
```

```markdown
| Harness | Config target | Launch |
| --- | --- | --- |
| Claude Code | Overlay：`$XDG_CONFIG_HOME/tokencamp/harnesses/claude/settings.json`（回退 `~/.config/tokencamp/harnesses/claude/settings.json`） | `claude --settings <overlay>` |
| Pi | `$PI_CODING_AGENT_DIR/models.json` 与 `settings.json`（回退 `~/.pi/agent/models.json` 与 `~/.pi/agent/settings.json`），默认值写入 `defaultProvider` 与 `defaultModel` | `pi --provider tokencamp --model <id>` |
| Kimi Code | `$KIMI_CODE_HOME/config.toml`（回退 `~/.kimi-code/config.toml`） | `kimi -m <alias>` |
| DeepSeek Harness（experimental） | `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（回退 `~/.dsh/profiles/tokencamp/cordis.patch.yml`） | `dsh --profile tokencamp` |
```

约束：dsh 表行不含 `--force` / `--yes` / `providers.tokencamp` / `api_key_env` / `Ownership manifest` / `Drift` / `Conflict`（`tests/docs.rs` 禁用 token）；`profiles/` 只出现在路径里，README 不出现 "profile" 的单独用法，也不用 "named profile"。Quickstart 代码块不加注释，仍是一句说明。SPEC §8 "文档权威"一条的"四行 quickstart、三行 Config target 表"在 `v0.3.0` 同步改为"五行 / 四行"（#43 交接项）。

### 5.2 不改

| 段落 | 处理 |
| --- | --- |
| Documentation | 三个 docs 链接不变；不加 dsh 专属深链 |
| Install 其余 | **不写** dsh / Node 的安装命令（三个老 harness 的安装也只在 docs 站）；不加 `--version`（Install 段禁用 token） |
| Security | 不变。dsh 的安全事实（凭据优先级、dsh 启动日志）属 docs 站 Security 页（§9） |
| License、文档首两段、语言行 | 不变 |
| Troubleshooting / Known limitations / Uninstall | **不新增 H2 / H3**（`tests/docs.rs` 缺席断言不动） |

## 6. `tests/docs.rs` 改动清单

| # | 测试 | 改动 |
| --- | --- | --- |
| T1 | `readmes_are_linked_and_share_the_docs_entry_structure` | `assert_contains(text, "v0.1")` → `"v0.3"`；must-contain 循环加 `"DeepSeek Harness"`。H2 集合、缺席断言、无 H3 断言不变 |
| T2 | `readmes_repeat_only_the_whitelisted_install_facts` | `TCAMP_VERSION=v0.1.0` → `v0.3.0`（仍恰好一次）；其余不变 |
| T3 | `readmes_keep_the_quickstart_to_four_commands_and_one_sentence` | 改名 `readmes_keep_the_quickstart_to_five_commands_and_one_sentence`；命令列表加 `"tcamp dsh"`；`removed` 列表不变 |
| T4 | `readmes_keep_the_three_row_config_table_with_both_pi_targets` | 改名 `readmes_keep_the_four_row_config_table_with_both_pi_targets`；以 `\|` 开头的行数 5 → 7（消息改 "…and four rows"）；token 列表加 `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`、`.dsh/profiles/tokencamp/cordis.patch.yml`、`dsh --profile tokencamp`、`DeepSeek Harness`；禁用 token 列表不变 |
| T5 | 新增 `readmes_mark_dsh_as_experimental_in_both_languages` | 两份 README：首段里 `DeepSeek Harness` 与 `experimental` 同行；Quickstart 段含 `tcamp dsh` 与 `experimental`；Config 表里以 `\| DeepSeek Harness` 开头的行含 `experimental` |
| T6 | `changelog_is_keep_a_changelog_and_has_a_complete_v0_1_0_section` | 扩展：存在 `## [0.2.0]`、`## [0.3.0]`、`[0.3.0]:` 比较链接；`## [0.3.0]` 段含 `tcamp dsh` 与 `experimental` |
| T7 | `readmes_delegate_troubleshooting_limits_and_uninstall_to_the_docs`、`readmes_use_glossary_terms_without_banned_synonyms`、`tests/release_workflow.rs` | **不动** |

明确**不加**的断言：不为单词 `profile` 加禁用（路径里的 `profiles/tokencamp/` 会让它又脆又假，现有 `named profile` 禁用足够）；不断言 dsh 表行的完整措辞，只断言 T4 / T5 的 token 与标记。

落点：T1–T2 的 0.2 版本同步在 `v0.2.0` release PR；T1–T6 的 dsh 改动在 `integration/dsh` → `v0.3.0` release PR。

## 7. 其它既有发布资产的改动

| 资产 | 改动 |
| --- | --- |
| `RELEASE-CHECKLIST.md` | 标题 `# tcamp v1 Release Checklist` → `# tcamp Release Checklist`；内容按版本分 H2：`## v0.1.0`（现有内容原样保留作历史，原 H2 降为 H3）、`## v0.2.0`、`## v0.3.0`；T1 / T2 表各在自己的版本块内。dsh T1 行：**每个 SPEC 矩阵 ID 一行**，沿用既有 ID 家族（`CFG-DSH-*`、`CLI-*` 增项、`DR-*` 增项、`UN-DSH-*`、`MOD-07`、`RED-*` 增项），具体行由 #43 交接定。"README/docs whitelist (post-v0.1.0)" 一节在 `v0.3.0` 时把第 4 / 5 项改为"五行 quickstart / 四行 Config target 表"，并新增第 8 项"dsh 的 `(experimental)` 标记" |
| `scripts/check-release-gates.sh` | 隔离环境加 `"DSH_HOME": os.path.join(root, "dsh")` 并把 `"dsh"` 加进 `makedirs` 循环（否则发布机上的真实 `~/.dsh` 会被 `status` / `doctor` 读到）；`tests/perf.rs` 与 `tests/packaging.rs` 的 needle 列表加 `"DSH_HOME"` |
| 延迟 / 体积门禁 | 数值不变（startup 100 ms、offline 500 ms、15 MiB / 6 MiB）；延迟测法维持"PATH 里没有 harness 二进制"，**不新增**"装了 dsh 的 doctor"门禁（与三个老 harness 一致）；新增 YAML 解析依赖若装不下 15 MiB 是实现问题，不改门禁 |
| `CHANGELOG.md` | 见 §8.4 |
| `SECURITY.md` | 不动 |
| `SPEC.md` | #43 交接：§8 版本行与白名单措辞；§4 加 dsh adapter 小节；§5 矩阵加 dsh T1 行（ID 家族同上） |

## 8. 发布门禁

### 8.1 门禁规则

| # | 规则 |
| --- | --- |
| G1 | **核心路径**（任一 fail → dsh NO-GO，`v0.3.0` 不打 tag，`integration/dsh` 不合入 `main`）：`tcamp dsh` 启动 Web UI；6 个模型可见；默认 `deepseek/deepseek-v4.1-flash`；流式回复；一轮 **non-thinking** tool loop；`--model` 切换生效；COMPAT-05 全 pass；dsh 的全部 T1 行 `pass`（release-only 的 PKG 类照旧 partial）。 |
| G2 | **非核心能力**（fail → 条件 GO，限制写进 CHANGELOG 条目、release note 与 §9 的 Known limitations）：vision（图片输入）；thinking + tools（`#44` 的结论决定是"未验证"还是"已禁用"）；`--patch` 透传的运行时行为。 |
| G3 | **稳定 harness 永不被 dsh 阻塞**：`v0.2.0` 独立发出；`v0.3.0` 里 claude / pi / kimi 的 T1 / T2 行与 `v0.2.0` 同一标准，dsh 的任何失败不改变它们的结论。 |
| G4 | **SMOKE-04 不允许 "accepted as blocked"**。`#46` 的再接受条款只覆盖 SMOKE-01 / 02；dsh 没有真实 key 的 E2E 就是没有 GO。experimental 标记的是 dsh 的 preview 状态，不是降低验证标准。 |
| G5 | 非核心的"条件 GO"必须附带：限制清单（docs Known limitations + release note）+ 触发重验的条件（例如 `#44` 的网关修复、`#42` 的 vision 复测）。 |
| G6 | 门禁签字人仍是 release manager（0xnicholas），不设独立 QA。 |

### 8.2 T2 新增行（`v0.3.0` 块）

| ID | 前提 | 动作 | 通过标准 |
| --- | --- | --- | --- |
| COMPAT-05 | 真实 `@deepseek-ai/dsh`（**白名单每个版本各跑一次**，`npm install -g @deepseek-ai/dsh@<v>`）、Node ≥ 24.9、合成 key、隔离 `DSH_HOME` | `tcamp dsh --no-launch`；`dsh --profile tokencamp --dump-config`；`tcamp dsh -- --version`；`tcamp status` / `tcamp doctor` | 写出 4 个 generated files + 两条 entry；`--dump-config` exit 0 且含 `providers.tokencamp` 与 6 个模型；`--version` 打印预期版本；`harness.dsh.binary` pass、`harness.dsh.node` pass；记录 Node 版本与 dsh 版本 |
| SMOKE-04 | COMPAT-05 通过的版本、真实 tokencamp key、可运行桌面 / 浏览器 | `tcamp dsh`（Web UI）；按 #42 的脚本：流式对话、读文件 + 改文件 / 跑命令的一轮 tool loop、`--model deepseek/deepseek-v4-pro` 与 `tokencamp/auto` 切换；vision 与 thinking+tools 作为非核心子项 | G1 全部成立；记录日期、OS/arch、dsh 版本、Node 版本、key 掩码、request id；原始截图 / 日志留在 `#42` 评论，checklist 行引用 `#42` |
| DOC-08 | `v0.3.0` 候选 | 人工审阅 | README EN / ZH 通过 T1–T6；docs 站 Start / Reference / Troubleshooting / Security 四页含 §9 的 dsh 内容。DOC-08 是**硬门禁**：README 宣称支持并指向 docs 为唯一权威，docs 没有 dsh 页就不发。owner：release manager；改动在 tokencamp-www |

### 8.3 `v0.2.0` 自己的门禁

- T1 全绿；`#39` §5 列出的 "five → six" 行更新进 `v0.2.0` 块的 T1 Notes（CFG-PI-03 / 08、CFG-KIMI-02 / 07、MOD-01 / 04 / 06、DR-09）。
- **重跑 COMPAT-02 / 03**（真实 Pi / Kimi 二进制 + 合成 key）：`pi --list-models --offline` 与 `kimi provider list --json` 列出六个模型；不新增行 ID。
- SMOKE-01 / 02 若 Base URL 仍未开通，按 `#46` 再接受条款由 release manager 签字接受——该条款只适用于这两行（G4）。
- dsh 的任何状态不影响 `v0.2.0`（G3）。

### 8.4 CHANGELOG 条目

`v0.2.0`（`#39` §6.3 第一条 + 现有 Unreleased 内容）：

```markdown
### Added

- `deepseek/deepseek-v4.1-flash` (1M context, text+image) is exposed to Pi
  and Kimi Code; Kimi alias `tokencamp/deepseek-v4.1-flash`.
```

`v0.3.0`：

```markdown
### Added

- `tcamp dsh` (experimental): configures DeepSeek Harness through a
  tcamp-owned `tokencamp` harness profile with an `openai-completions`
  provider, and launches `dsh --profile tokencamp`. It exposes six Catalog
  models and defaults to `deepseek/deepseek-v4.1-flash`. Requires Node.js
  24.9 or newer; verified with dsh {verified}, and other dsh versions print
  a warning and continue. Web UI profile only. [one sentence with the
  limitation #44 / #42 settled, e.g. "Thinking mode combined with tool
  calls is not supported through tokencamp."]
- `tcamp status` shows a `Stability` column (`stable` / `experimental`) and
  an `experimental` field in JSON output.
- `tcamp doctor` adds `harness.dsh.node` and the dsh config, ownership,
  shadowing, models, and backups checks.

### Changed

- `README.md` and `README.zh-CN.md` list DeepSeek Harness (experimental) in
  the quickstart and the Config target table.
```

不新增 "Known limitations" 节（Keep a Changelog 无此类型）；限制写在条目内。release note 由 release workflow 从 `## [0.3.0]` 提取，不另写。

## 9. docs 站交接清单（tokencamp-www，本 map Out of scope；DOC-08 的审阅依据）

| 页 | 需要有的 dsh 内容 |
| --- | --- |
| Start › Install | 前提：Node.js ≥ 24.9.0 且在 PATH 首位；`npm install -g @deepseek-ai/dsh@{latest verified}`；`dsh --version` 应打印名单内版本，其它版本 tcamp 只 warn；tcamp 不安装 / 不升级 dsh 与 Node |
| Start › Log in and Configure | `tcamp dsh` / `--no-launch`；首次运行由 dsh 的 web 模板生成 profile（**profile 缺失时 `--no-launch` 也要求 dsh 在 PATH**）；Web UI 默认 `127.0.0.1:3080`，`tcamp dsh -- --no-open`、`-- --port <n>`；`--` 之后拒绝 `--profile` / `--from-default-profile`；`--model` / `TOKENCAMP_MODEL` 只收 6 个 catalog id、只影响**新建** agent（已有 session 保持原选择） |
| Reference › Config targets | target `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（回退 `~/.dsh/…`）；tcamp 拥有 `llm-pi-ai` 与 `agent-default-model` 两条 entry，其余 entry / 注释保留；另 3 个 generated files 属 dsh；备份 keep 3；drift 语义判定；`--force` = adopt；非 web profile 不支持 |
| Reference › status / doctor | `Stability` 列与 JSON `experimental`；`harness.dsh.node`（已配置 fail / 未配置 warn）；`harness.dsh.binary` 的 verified-version 语义 |
| Reference › Uninstall | 默认只摘两条 entry、保留 profile；`--force` 删整个 profile，但目录里有非 generated files 即拒绝并列出；`$DSH_HOME` 下 sessions / credentials / logs 永不触碰；不卸载 dsh / Node（`npm uninstall -g @deepseek-ai/dsh`） |
| Troubleshooting | 1) `dsh is not installed` / `node 24.9.0 or newer is required` → 安装步骤；2) `is not a verified version` → 含义、装名单内版本、反馈；3) 配置后仍 401 → 查 `$DSH_HOME/.credentials.yaml` 的 `TOKENCAMP_API_KEY` ref（遮蔽；launch 阻断，`--force` 不绕过）；`DEEPSEEK_API_KEY` 与内置 DeepSeek provider **不算**遮蔽；4) 模型列表 / patch 不对 → 看 `cordis.patch.yml`；人工 `dsh --profile tokencamp --dump-config` 查看合成结果（**会重写 `cordis.yml`、不校验插件 config，仅作人工命令**）；profile 的 Web UI 运行中不要重复 `tcamp dsh` configure；5) `config_conflict: profile exists but is not managed by tcamp` → `--force` adopt；非 web profile → 手动；6) symlink 的 profile 目录（dotfile 管理器）v1 不支持；7) `--model` 对已有 session 无效；8) 卸载死角：entry 被改 + 有用户文件 + 想彻底清理 → 手改 patch；9) 隐私：dsh 的 `logs/startup-*.log` 可能含配置 / 凭据值，tcamp 不读不转述；dsh 打印的 `?token=` URL 是 dsh 的 stdout，别公开粘贴 |
| Security and limitations | experimental + 毕业条件；仅 Web UI profile / 入口；verified-version 政策；凭据优先级（存储 ref > 启动环境）；key 永不写入 profile；dsh 日志 caveat；thinking + tools（`#44`）；vision（`#42`） |
| Known limitations | headless / SDK / ACP / Desktop / 插件管理不支持；`--patch` 透传是逃生口、运行时未验证；dsh preview 版本间配置形状可能变（再验证政策） |

## 10. experimental 标记的毕业条件

现在定标准，不在本 effort 执行：(1) dsh 发布非 prerelease 的稳定版；(2) 该版本通过 COMPAT-05 + SMOKE-04（进白名单）；(3) docs 站同步。满足后的**下一个** tcamp release 在同一 PR 去掉：`after_help` / `Detected harnesses` / codex hint 的 `(experimental)`、status `Stability` 列（或全 `stable` 后删列——届时定）、doctor board 头、launch 前提示、README 首段 / Quickstart / 表行、changelog `Changed` 条目。owner：release manager。不满足就一直 experimental，不设时间条件。

## 11. 交给下游的指针（不复述决策）

- **#42 真实 E2E**：捕获清单追加——`node --version` 与 `dsh --version` 的耗时（dsh preflight 2s 预算的证据，DR-12）；哪些版本同时通过 COMPAT-05 与 SMOKE-04（决定 V3 的最终白名单）；`npm install -g @deepseek-ai/dsh@0.2.2-rc.1` 是否仍可安装（V2 / 安装 hint 的前提）。启动前确认 `.credentials.yaml` 无 `TOKENCAMP_API_KEY` ref（#40 F3）。
- **#44 thinking + tools**：其结论填充 §8.4 的限制句、§9 的 Known limitations 行，并决定是 G2 的"未验证"还是"已禁用"；默认 `reasoningEffort` 取值归 #44。
- **#43 收尾决策**：本文 §2–§10 是文档 / 版本 / 门禁部分的输入；术语回写见 §1；SPEC 改动见 §7；deferred 项：毕业条件（触发 + owner，§10）、`v0.2.0` 的 COMPAT-02 / 03 重跑与 `#46` 再接受（§8.3）。
- **map #37**：Out of scope 追加一行——统一 claude / pi / kimi 的 "tested version" 文案为 Verified version（§3 V6）。

## 12. 未验证项与风险

- dsh `--version` 是 Node CLI，冷启动耗时未知；preflight 2s 预算（DR-12）能否容纳 `node --version` + `dsh --version` 两次子进程，由 #42 测。
- 安装 hint 钉的 rc.1 若在 npm 上被 deprecate / unpublish，hint 会失效；#42 验证可安装性，必要时 V3 的名单自然换成可安装的版本。
- Base URL 未开通 → #42 无法执行 → `v0.3.0` 无限期等待（G4，设计使然）。
- 新 YAML 读取依赖对 15 MiB 体积门禁的影响未知；属实现风险。
- dsh developer preview 版本间的配置形状变化：白名单外只 warn，用户可能在未验证版本上遇到启动失败——troubleshooting 第 2 条承担解释责任。

## 13. 来源

- #38 / #39 / #40 的 resolution 与各自 `research/` 分支文档；#40 在 #41 上的输入评论（2026-12-05）。
- tcamp `main@b70eefe`：`README.md`、`README.zh-CN.md`、`tests/docs.rs`、`tests/release_workflow.rs`、`tests/perf.rs`、`tests/packaging.rs`、`RELEASE-CHECKLIST.md`、`CHANGELOG.md`、`SPEC.md` §8、`scripts/check-release-gates.sh`、`src/harness/launch.rs`、`src/doctor.rs`、`src/cli.rs`。
- 本 ticket 的 grilling 记录：#41（Q1–Q20，两轮，全部接受）。
