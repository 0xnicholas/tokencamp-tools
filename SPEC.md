# tcamp v1 SPEC

本文件是 `tcamp` v1 的实现契约，由实现 effort 的第一步汇编，后续 ticket 以它为准。

- **Part I** 汇编自 [#17](https://github.com/0xnicholas/tokencamp-tools/issues/17)（v1 规格：产品、实现决策、测试决策、范围）与 [#52](https://github.com/0xnicholas/tokencamp-tools/issues/52)（`v0.3.0` dsh experimental 规格，canonical 来源：map [#37](https://github.com/0xnicholas/tokencamp-tools/issues/37) + [#43](https://github.com/0xnicholas/tokencamp-tools/issues/43) 交接评论）。`v0.2.0` catalog 的“5 → 6”修订随 catalog 票（[#55](https://github.com/0xnicholas/tokencamp-tools/issues/55)）合入。
- **Part II** 汇编自 [#13](https://github.com/0xnicholas/tokencamp-tools/issues/13) 的 resolution comment（验收清单、测试矩阵、smoke 流程、非功能门槛、traceability），并按 [#52](https://github.com/0xnicholas/tokencamp-tools/issues/52) / [#53](https://github.com/0xnicholas/tokencamp-tools/issues/53) 追加 dsh 验收矩阵行。其中 map 流程相关的第 1 节（规格完成条件）与第 10 节（对 map 的影响）不属于实现契约，未收录。
- **测试矩阵**是 canonical 验收契约：v1 既有 121 行按 #13 原样复制（例外：AUTH-15、NFR-04、PKG-08 与 DOC-01..07 按 [#35](https://github.com/0xnicholas/tokencamp-tools/issues/35) 修订），`v0.3.0` dsh 新增 34 行（31 行 T1 + 3 行 T2），共 155 行（见 Part II §4）；`v0.1.0` 历史证据与既有“五个模型”行不在 dsh 汇编中改写。
- **术语**以仓库根 `GLOSSARY.md` 为准；平台词汇按 tokencamp-pro 的 `CONTEXT.md` 复用。
- **语言约定**：代码、标识符、commit message 用 English；内部设计文档中文；CLI 人类输出 English；README 英文 + `README.zh-CN.md`；中文里的稳定性标记统一写 `（experimental）`，不译成“实验性”。
- **文档权威**：用户面向事实以 docs 站为唯一权威；`README.md` 与 `README.zh-CN.md` 只做入口、7 项白名单重复与 Security 摘要（见 Implementation Decisions §8）。

# Part I — v1 产品规格（#17）

## Problem Statement

今天，一个已经持有 tokencamp API key 的用户，想把 Claude Code、Pi 或 Kimi Code 接到 tokencamp，必须自己完成一整套容易出错的接线：

- 不同 Harness 对 Base URL 的语义不同：Claude Code 要 origin，Pi / Kimi Code 的 OpenAI-compatible 路径要带 `/v1`。
- 不同 Harness 的鉴权方式不同：tokencamp 只认 `Authorization: Bearer`；Claude Code 的 `ANTHROPIC_API_KEY` 会发 `x-api-key`；Pi 的 `auth.json`、Kimi Code 的 `api_key` 都可能遮蔽启动时注入的 API key。
- 每个 Harness 都有默认模型名（`claude-*` 等），不显式钉 Catalog model 就会 404。
- Claude Code 默认开启 tool search、experimental betas 和 thinking，而 tokencamp 的 `/v1/messages` 当前不建模这些 content block。
- Config target 格式各异：Claude Code 是严格 JSON，Pi 是带 `//` 与 trailing comma 的 JSONC，Kimi Code 是 TOML；手改容易破坏注释、键序或用户已有配置。
- 没有统一的“我现在连的是哪个 Base URL、API key 是否有效、哪个 Harness 已配置、怎么安全撤销”的视图。
- 把 API key 写进 Harness 配置会造成长期泄露风险；用户需要的是 Launch 时注入，而不是落盘。

结果是：用户要么放弃，要么复制一份过时或错误的配置，遇到 401 / 404 后无法判断是 API key、Base URL、Catalog model 还是 Harness 的问题。

## Solution

`tcamp`：一个 Rust 单二进制 CLI，按 Harness 分子命令。用户用已有 API key 登录一次，`tcamp claude` / `tcamp pi` / `tcamp kimi` 会按当前 Active connection 和静态 Model mapping 收敛该 Harness 的用户级 Config target，然后 Launch Harness。`--no-launch` 只 Configure；`--dry-run` 只看 diff；`tcamp uninstall` 安全撤销 tcamp 写入的 Managed entry。

用户可见结果：

- API key 只存在 `0600` 凭据文件中，或由 `TOKENCAMP_API_KEY` 提供；Harness 配置永远不落 API key，Launch 时注入。
- 只改 tcamp 拥有的 Managed entry：Claude Code 用独立 Overlay + `--settings`，Pi / Kimi Code 只 upsert `tokencamp` Provider entry 与 tcamp 创建的模型条目；不碰用户默认值、shell profile、wrapper、项目级配置。
- 默认免费 Auth probe 验证 API key；`doctor` 离线体检，`--network` 只做免费检查，`--verify` 才发一次最小真实请求。
- 静态 curated Model mapping，`--model` > `TOKENCAMP_MODEL` > 默认；不静默回退。
- CLI 人类输出 English，文档中文；`--json` 给脚本稳定形状，退出码稳定，API key 全程掩码。
- macOS 双架构 + Linux musl 双架构，curl 安装脚本 + GitHub Releases，校验和验证，v1 不签名不公证。

## User Stories

1. **安装**：作为 macOS / Linux 用户，我希望用一条 curl 命令安装到 `$HOME/.local/bin`，以便不需要 sudo 或包管理器。
2. **版本锁定**：作为 CI 用户，我希望用 `--version` / `TCAMP_VERSION` 锁定安装版本，以便重复构建。
3. **校验和**：作为安全敏感用户，我希望安装器验证 SHA-256，以便发现损坏或篡改。
4. **版本与帮助**：作为新用户，我希望 `tcamp --version` 和 `tcamp help` 给出可执行信息，以便确认安装成功。
5. **裸跑**：作为新用户，我希望直接运行 `tcamp` 看到帮助和检测到的 Harness，以便知道下一步。
6. **多平台**：作为 macOS / Linux 用户，我希望 Intel / Apple Silicon 和 x86 / arm Linux 都有产物，以便在现有机器上使用。
7. **首次登录**：作为持有 API key 的用户，我希望在 TTY 中隐藏输入 API key，以便不把它留在 shell 历史。
8. **stdin 登录**：作为 CI 用户，我希望 `tcamp login --key-stdin` 从 stdin 读 API key，以便非交互登录。
9. **环境变量**：作为自动化用户，我希望 `TOKENCAMP_API_KEY` 优先于凭据文件，以便临时覆盖。
10. **默认校验**：作为用户，我希望 Login 默认用免费 Auth probe 验证 API key，以便不产生费用。
11. **离线保存**：作为离线用户，我希望 `--no-verify` 保存 API key，以便稍后验证。
12. **深度校验**：作为用户，我希望 `--verify` 发一次最小真实 chat 请求，以便确认余额 / 模型 / 限流。
13. **401**：作为用户，我希望 401 时不保存 API key 并给出 Portal 链接，以便修复。
14. **402 / 403 / 429**：作为用户，我希望这些情况保存 API key 并警告，以便知道 key 有效但账户、权限或限流有问题。
15. **网络失败**：作为用户，我希望网络、5xx 或无法判定时不保存并提示 `--no-verify`，以便避免存坏 key。
16. **覆盖**：作为用户，我希望覆盖已有 API key 时在 TTY 确认，非 TTY 需要 `--force`，以便避免误覆盖。
17. **一 Base URL 一 API key**：作为自托管用户，我希望每个 Base URL 独立保存 API key，以便连接多个 tokencamp。
18. **规范化**：作为用户，我希望 `.../v1/` 和 `.../prefix/v1` 被规范化，以便不会拼出 `/v1/v1`。
19. **优先级**：作为用户，我希望 `--base-url` > `TOKENCAMP_BASE_URL` > Active connection > 默认，以便明确当前连接。
20. **HTTP 策略**：作为安全敏感用户，我希望公网明文 HTTP 被拒绝、内网 / loopback HTTP 允许并警告，以便不泄露 API key。
21. **Active connection**：作为用户，我希望 Login 成功把该 Base URL 设为 Active，Logout Active 时清空而不自动切换，以便连接状态可预测。
22. **Logout**：作为用户，我希望 `logout` / `--base-url` / `--all` 删除本机凭据，以便撤销本机访问。
23. **运行中提示**：作为用户，我希望 Logout 提醒运行中的 Harness 仍持旧 API key、Portal 吊销才立即生效，以便知道止损方式。
24. **Status**：作为用户，我希望 `status` 只做本地快照，显示 Active connection、掩码 API key、来源、验证时间、存储路径和 Harness 状态，以便快速排查。
25. **掩码**：作为用户，我希望所有输出只显示 `sk-…` 加后四位，以便不泄露 API key。
26. **权限**：作为安全敏感用户，我希望凭据目录 `0700`、文件 `0600`、原子写、拒绝 symlink，以便本机其他用户无法读取。
27. **损坏文件**：作为用户，我希望损坏或版本不支持的凭据文件报错且不覆盖，以便手工修复。
28. **Claude Overlay**：作为 Claude Code 用户，我希望 tcamp 写独立 Overlay 并用 `--settings` Launch，以便不改我的 `~/.claude/settings.json`。
29. **Claude 日常**：作为 Claude Code 用户，我希望 `tcamp claude` 配置后 Launch、`--no-launch` 只 Configure，以便融入日常。
30. **Claude key 边界**：作为 Claude Code 用户，我希望 API key 只在 Launch 时注入，以便不落盘。
31. **Claude 遮蔽**：作为 Claude Code 用户，我希望用户 / 项目 / managed settings 有 token 或 `apiKeyHelper` 时拒绝 Launch，以便不会用错凭据。
32. **Claude managed 不可读**：作为 Claude Code 用户，我希望 managed settings 不可读时警告并继续、Doctor 记 warn，以便不阻塞但可诊断。
33. **Claude 槽位**：作为 Claude Code 用户，我希望主模型和 opus / sonnet / haiku / fable Slot 都钉到 Catalog model，以便不会请求 `claude-*` 而 404。
34. **Claude 兼容开关**：作为 Claude Code 用户，我希望 tcamp 关闭 tool search、experimental betas 和 thinking，以便避开 tokencamp 未建模的 content block。
35. **Claude 上下文**：作为 Claude Code 用户，我希望 context 与 max output 使用保守静态值，以便不溢出。
36. **Claude 模型覆盖**：作为 Claude Code 用户，我希望 `--model` 只覆盖本次主模型，以便不改变配置。
37. **Claude 非法模型**：作为 Claude Code 用户，我希望 `auto`、`@preset/...`、`~family-latest` 被拒绝并给出可用 id，以便避免 404。
38. **Claude 未验证提示**：作为 Claude Code 用户，我希望 Launch 前看到 `/v1/messages` 能力未验证的提示，以便知道当前是 config-only。
39. **Claude Verify**：作为 Claude Code 用户，我希望 `doctor --verify --harness claude` 发一次 `/v1/messages`，以便在 ops 补 Anthropic deployment 后验证。
40. **Claude 版本**：作为 Claude Code 用户，我希望低于 `2.1.304` 只警告，以便不阻塞但知道风险。
41. **Pi models.json**：作为 Pi 用户，我希望 tcamp 写 `models.json` 的 `providers.tokencamp`，保留注释、trailing comma 和键序，以便不破坏我的文件。
42. **Pi Provider entry**：作为 Pi 用户，我希望 Provider entry 使用 `openai-completions`、Bearer 和 `$TOKENCAMP_API_KEY`，以便直接走 `/v1/chat/completions`。
43. **Pi 模型**：作为 Pi 用户，我希望看到 6 个精选 Catalog model，以便选择主、强、便宜、Kimi coding、auto 和 1M context + 视觉的 v4.1-flash。
44. **Pi 默认值**：作为 Pi 用户，我希望默认 Provider entry / 模型只在缺失或为空时补，以便不覆盖我的选择。
45. **Pi 遮蔽**：作为 Pi 用户，我希望 `auth.json` 有 `tokencamp` 或损坏时拒绝 Launch，以便不会用旧 key。
46. **Pi Launch**：作为 Pi 用户，我希望 `tcamp pi` 用 `--provider tokencamp --model <id>` Launch，以便本次选择明确。
47. **Pi tool loop**：作为 Pi 用户，我希望 chat tool loop 两轮能工作，以便正常使用工具。
48. **Pi Responses 边界**：作为 Pi 用户，我希望 tcamp 不使用 `openai-responses`，以便避免 `function_call_output` 400。
49. **Pi 未安装**：作为 Pi 用户，我希望 `--no-launch` 即使 `pi` 不在 PATH 也能写配置，以便预配置。
50. **Kimi config.toml**：作为 Kimi Code 用户，我希望 tcamp 用 `toml_edit` 只 upsert 自己的表，保留注释、空行和表顺序，以便不破坏配置。
51. **Kimi Provider entry**：作为 Kimi Code 用户，我希望 `type = "openai"`、`base_url = "<root>/v1"`、`api_key_env = "TOKENCAMP_API_KEY"`，以便 Bearer 加 chat completions。
52. **Kimi alias**：作为 Kimi Code 用户，我希望 5 个 `tokencamp/*` alias，以便用 `-m` 选择。
53. **Kimi max output**：作为 Kimi Code 用户，我希望每个模型 `max_output_size = 8192`，以便不触发 context 闸门。
54. **Kimi 字面量 key**：作为 Kimi Code 用户，我希望 tcamp 移除自己写过的字面量 `api_key` 并改用环境变量；unowned 字面量 key 视为 Conflict，以便不泄露。
55. **Kimi 默认值**：作为 Kimi Code 用户，我希望 `default_model` 只在缺失或为空时写，以便不覆盖我的默认。
56. **Kimi Launch**：作为 Kimi Code 用户，我希望 `tcamp kimi` 用 `-m <alias>` Launch，以便本次选择明确。
57. **Kimi tool loop**：作为 Kimi Code 用户，我希望 chat tool loop 工作，以便正常使用工具。
58. **原子写**：作为用户，我希望所有配置写入是原子、带备份、带锁、保留权限，以便失败不留下半个文件。
59. **symlink**：作为用户，我希望 symlink 被解析到目标并保留链接、broken / non-regular 被拒绝，以便不破坏我的布局。
60. **Conflict**：作为用户，我希望已有非 tcamp 条目时默认拒绝并给修法，`--force` 先备份再 Adopt，以便不静默覆盖。
61. **Drift**：作为用户，我希望手改受管字段时收到 Drift 警告但仍可收敛，以便知道配置被覆盖。
62. **Uninstall**：作为用户，我希望 Uninstall 只删 tcamp 创建且未被改过的条目，改过的保留并警告，`--force` 才删，以便安全撤销。
63. **Ownership manifest 丢失**：作为用户，我希望 Claude 可靠 `_tcamp` 标记清理，Pi / Kimi 不自动动并要求 `--force` 或手工，以便不误删。
64. **爆炸半径**：作为用户，我希望 tcamp 不写 shell profile、不生成 wrapper、不做项目级配置，以便影响面可控。
65. **dry-run**：作为用户，我希望 `--dry-run` 只读、打印打码 diff、不建目录 / 不拿锁 / 不写状态，以便预览。
66. **首次引导**：作为首次使用的 TTY 用户，我希望隐藏输入 API key、验证、确认写入路径后 Launch，以便一次完成。
67. **非 TTY**：作为 CI 用户，我希望缺 API key 时 exit 2 并提示 `login --key-stdin` 或环境变量，以便脚本化。
68. **日常安静**：作为日常用户，我希望配置无变化时只看到 `Launching ...`，有变化时看到 `Configured ...`，以便不刷屏。
69. **JSON**：作为脚本用户，我希望 `--json` 恰好一个对象，成功、失败、Doctor、dry-run 形状稳定，以便解析。
70. **退出码**：作为脚本用户，我希望 `0/1/2` 语义稳定，exec 后归 Harness，以便编排。
71. **透传**：作为用户，我希望 `--` 后参数原样传给 Harness、`--` 前未知 flag 报错，以便使用 Harness 原生参数。
72. **402**：作为用户，我希望 402 只警告不阻断 Configure / Launch，并给账单或预算下一步，以便不被误挡。
73. **英文 CLI**：作为用户，我希望 CLI / help 英文、文档中文，以便与 tokencamp 生态一致。
74. **Doctor 离线**：作为用户，我希望默认 Doctor 只读离线，给出 `pass/warn/fail/skip` 和下一步，以便不花钱。
75. **Doctor 网络**：作为用户，我希望 `--network` 只做免费 reachability 和 Auth probe，以便确认连通性。
76. **Doctor Verify**：作为用户，我希望 `--verify` 最多发一个最小真实请求，以便确认现在能发请求。
77. **Doctor JSON**：作为脚本用户，我希望 Doctor `--json` 有 `checks`、`warnings`、`summary` 和稳定退出码，以便 CI。
78. **Doctor 过滤**：作为用户，我希望 `--harness` 只过滤 Harness 块，Connection / Network 始终显示，以便聚焦。
79. **preflight**：作为用户，我希望 Launch 前只跑必要的本地和模型存在性检查、不跑 Auth probe 或付费检查，以便快且省钱。
80. **模型默认**：作为用户，我希望静态 curated 默认和 `--model` > `TOKENCAMP_MODEL` > 默认，以便可预测。
81. **模型校验**：作为用户，我希望 Launch 前用 `/v1/models/{id}` 检查存在性，404 时 exit 2、网络失败警告继续，以便不静默回退。
82. **无静默回退**：作为用户，我希望模型下架或改名时不自动换模型，以便我知道发生了什么。
83. **打包**：作为发布经理，我希望四个 target、固定资产名、校验和和 provenance，以便可重复发布。
84. **发布**：作为发布经理，我希望 tag `v*` 触发 verify / build / publish、CHANGELOG 缺失时失败、prerelease 正确，以便发布可控。
85. **不签名**：作为 macOS 用户，我希望 docs 说明 Gatekeeper 右键打开或 `xattr`、install.sh 不自动绕过，README 只保留 `not signed or notarized`，以便知情。
86. **卸载二进制**：作为用户，我希望 `tcamp uninstall` 清配置但保留凭据 / 备份 / 二进制，并提示 `rm "$(command -v tcamp)"`，以便分离配置与二进制。
87. **无遥测**：作为隐私敏感用户，我希望除显式网络操作外 0 出站请求，以便不泄露使用数据。
88. **Codex 负向**：作为用户，我希望 `tcamp codex` exit 2、不写任何 Codex 配置、指向 README，以便知道 Codex 不在 v1。
89. **旧命令负向**：作为用户，我希望 `opencode`、`env`、`--project`、`--fix`、`--lang` 不存在，以便范围清晰。
90. **不改 tokencamp-pro**：作为维护者，我希望 v1 纯客户端、不改 tokencamp-pro，以便范围可控。

## Implementation Decisions

### 1. 产品形态、命令树与输出契约

- `tcamp` 是 `tokencamp-tools` 的第一件 Tool：单二进制 Rust CLI，单 package（库 + 二进制入口），`edition = "2024"`、`rust-version = "1.85"`、`license = "Apache-2.0"`、初始版本 `0.1.0`；不与 tokencamp-pro 版本联动。
- 概念模块边界：`cli`（解析、输出、退出码）、`credentials`（Connection / Credential / 验证）、`config`（路径、锁、备份、Ownership manifest、原子写、diff）、`harness/{claude,pi,kimi,dsh}`（Config target、Desired state、格式合并、遮蔽检查、Launch 参数；`dsh` 自 `v0.3.0` 起作为 experimental 加入）、`doctor`（检查注册与报告）、`errors`（类型化错误到退出码 / JSON）。所有权、锁、备份、原子写、manifest 集中在 `config`，Adapter 不重复实现。
- 命令树：

| 命令 | 主要 flag |
| --- | --- |
| `tcamp claude\|pi\|kimi\|dsh` | `--no-launch` `--dry-run` `--model <id>` `--base-url <url>` `--force` `--yes` `--json` `--no-color`（`dsh` 为 `v0.3.0` experimental，详见 §4） |
| `tcamp login` | `--key-stdin` `--no-verify` `--verify` `--force` `--base-url` `--json` |
| `tcamp logout` | `--all` `--base-url` `--json` |
| `tcamp status` | `--json` |
| `tcamp doctor` | `--network` `--verify` `--harness <name>` `--json` |
| `tcamp uninstall` | `--harness <name>`（可重复） `--dry-run` `--yes` `--force` `--json` |
| `tcamp help [command]` | — |

- 全局：`-h/--help`、`-V/--version`、`-v/--verbose`。`tcamp` 裸跑打印 help 和检测到的 Harness（`v0.3.0` 起 `after_help` 与 `Detected harnesses:` 对 `dsh` 带 `(experimental)` 标记），exit 0。
- `--json` 与 Launch 互斥：`tcamp claude --json` / `tcamp dsh --json` 是 usage error（exit 2），hint 指向 `--no-launch`（dsh 同时提示 `--dry-run --json`）。
- `--` 之后原样透传给 Harness（dsh 护栏拒绝 `--profile` 与 `--from-default-profile`，见 §4）；`--` 之前未知 flag 是 usage error（exit 2），hint 指向 `--`。
- 人类模式：进度、提示、确认走 stderr；结果（保存行、Status、dry-run diff）走 stdout。颜色只在 TTY，尊重 `NO_COLOR`、`--no-color`、`TERM=dumb`；无转圈或光标动画。
- `--json`：stdout 恰好一个 JSON 对象；警告进 `warnings[]`，stderr 只留致命 I/O。成功形状为 `{ok, base_url, key:{masked, source, verified, verified_at}, harnesses:{...}, warnings:[]}`；失败形状为 `{ok:false, error:{code, message, hint, request_id?}}`；`--dry-run --json` 返回 `changes:[{path, action:"create"|"update"|"none", diff}]`，diff 打码（dsh 缺失 Harness profile 时另以机器可读条目在 `changes[]` 标明骨架将由 dsh 创建）。本地固定 code：`missing_key`、`harness_not_found`、`config_conflict`、`config_unreadable`、`network`、`usage`。
- 退出码：`0` 成功；`1` 运行期失败（网络不可达、超时、401、5xx、写一半 I/O 失败）；`2` 用户可修的前置问题（用法、缺 API key、Harness 未安装且未带 `--no-launch`［dsh 目录缺失时 `--no-launch` 同样要求 dsh 与 Node］、Conflict、Config target 损坏、需要确认但无法交互）。Configure 成功后 `exec` Harness；信号、Ctrl-C、退出码都归 Harness。
- `tcamp codex` exit 2，不写任何 Codex 配置，错误信息说明 Codex 不在 v1 支持范围并指向 README（`v0.3.0` 起 hint 列出 `claude, pi, kimi, and dsh (experimental)`）。`opencode`、`env`、`--project`、`--fix`、`--lang` 不进入命令树。
- `status` 只做本地检查，不发网络请求；`doctor`、`uninstall` 使用 state board；日常 Configure / Launch 保持安静。
- CLI 人类输出与 help 用 English；文档中文；v1 不做 i18n 或 `--lang`。

### 2. Credential、Connection 与 Base URL

- v1 只用一个凭据文件：`$XDG_CONFIG_HOME/tokencamp/credentials.toml`，未设置时 `~/.config/tokencamp/credentials.toml`（macOS / Linux 同路径）。目录 `0700`，文件 `0600`，原子写（同目录临时文件 + `fsync` + `rename` + 父目录 `fsync`），拒绝跟随 symlink。
- 优先级：`TOKENCAMP_API_KEY`（当前进程）> 凭据文件。环境变量不落盘。
- Base URL 解析顺序：`--base-url` > `TOKENCAMP_BASE_URL` > Active connection > `https://api.tokencamp.com`。
- Base URL 规范化：trim 尾部 `/`；如果末尾是 `/v1` 则去掉；其他路径前缀保留。例：`https://host/v1/` → `https://host`；`https://host/prefix/v1` → `https://host/prefix`。Claude Code 的 `ANTHROPIC_BASE_URL` 用 API root；Pi / Kimi Code / dsh 的 `baseUrl` / `base_url` / `baseURL` 用 `<root>/v1`。
- 一个 Base URL 对应一个 Credential；v1 不做命名 profile、account 或多 key。`tcamp login --base-url X` 验证成功后把 X 设为 Active connection；`logout` 当前 Active 时清空 Active，不自动切到别的 Connection。
- HTTP 策略：HTTPS 之外只允许 loopback、RFC1918、link-local 的 `http://`，打印警告；公网明文 HTTP 拒绝。
- `TOKENCAMP_API_KEY` 只覆盖当前调用的 API key，不改变 Active connection，不落盘。
- Login 输入优先级：`--key-stdin` 读取 stdin 并 trim；TTY 且无 `--key-stdin` 时隐藏输入；非 TTY 且无 `--key-stdin` 时，如果 `TOKENCAMP_API_KEY` 已设置则使用并打印来源，否则 usage error exit 2。TTY 下即使环境变量已设置也走隐藏输入，避免静默使用旧 key。不提供 `--key <字面量>`。
- Login 不创建、不吊销 API key；创建与吊销都在 Portal 操作。
- API key 形状不是 `sk-` + 32 字符时只警告，不硬拒；空值或控制字符硬拒。同一 Base URL 已有 key：TTY 确认覆盖；非 TTY 必须 `--force`，否则 exit 2；覆盖时更新 `created_at`、清空 `verified_at`。
- 默认验证：免费 Auth probe `GET <base>/v1/generation/<uuidv4>`，超时 10s。200 或 404 且 `error.code == "generation_not_found"` 视为有效；401 无效；其他 4xx（402/403/429 等，auth 已过）视为有效但警告；网络错误、超时、5xx、404 但 code 不是 `generation_not_found` 视为无法判定。
- `--no-verify`：跳过所有网络检查，保存，`verified_at` 留空，exit 0。
- `--verify`：额外发一次真实最小 chat：`POST <base>/v1/chat/completions`，`model: "auto"`、`max_tokens: 1`、一条 `user` 消息、`stream: false`、超时 30s。401 不保存；auth 已过但余额 / 模型 / 限流有问题的 4xx 仍保存并警告。
- 默认 probe 通过才写文件；不保存未验证的 key，除非显式 `--no-verify`。
- 失败矩阵：

| 结果 | 保存 | 退出码 | 输出 |
| --- | --- | --- | --- |
| 200 / 404 `generation_not_found` | 是 | 0 | 保存并验证，掩码 key 与 Base URL |
| 401 `authentication` | 否 | 1 | API key 无效或已过期；官方云给 `https://tokencamp.com/keys`；自托管只打印 Base URL，不猜 Portal 路径；TTY 允许重试一次 |
| 402 / 403 / 429（auth 已过） | 是 | 0 | 警告具体 code，提示余额、权限或限流 |
| 网络不可达 / 超时 / 5xx / 无法判定 | 否 | 1 | 无法连接；提示 `--no-verify` |
| 文件损坏 / schema 版本不支持 | 否 | 2 | 打印路径；不覆盖；提示修复或删除 |

- 错误输出带 `code` 与 `x-request-id`（有的话）；完整 API key 永不出现在任何输出。
- Logout：删除当前 Active Connection；`--base-url` 指定单个；`--all` 清空全部 Connection 与 Active。只动凭据文件，不碰 Harness 配置。输出提醒：运行中的 Harness 仍持有旧 key 直到重启；要立即失效，请在 Portal 吊销。
- Login 覆盖已有 key 时输出提醒：key 已替换；运行中的 Harness 需重启才会用新 key。
- Status：显示 Active Base URL、掩码 API key、来源（file / env）、`verified_at`、凭据路径，以及 claude / pi / kimi / dsh 的 installed / configured / target / conflict。支持 `--json`。
  - **dsh 契约（`v0.3.0`）**：
    - `installed` = PATH 上存在可执行的 `dsh`（与其它 Harness 同规则）；`target` = `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（fallback `~/.dsh/profiles/tokencamp/cordis.patch.yml`）。
    - `configured` / `conflict` 判定矩阵：Harness profile 目录或 patch 缺失 → `no / no`；patch 存在但 manifest 无 entry → `no / yes`；manifest 有 entry 且 patch 可解析并含带 `providers.tokencamp` 的 `llm-pi-ai` 与 `agent-default-model` → `yes / no`；patch 不可解析 → `no / yes` + warning `config_unreadable`。status **不**评估 Drift，也不比对 patch 里的 `baseURL` 与 Active connection（与 Pi / Kimi 一致）。
    - 人类表新增 `Stability` 列（`stable` / `experimental`；claude / pi / kimi 为 `stable`，dsh 为 `experimental`），行格式与列宽沿用现有；JSON 每个 Harness 对象新增 `"experimental": bool`（claude / pi / kimi 为 `false`，dsh 为 `true`）。
- 凭据文件 schema（`version = 1`）：

```toml
version = 1
active = "https://api.tokencamp.com"

[connections."https://api.tokencamp.com"]
api_key = "sk-..."
created_at = "2026-11-01T10:00:00Z"
verified_at = "2026-11-01T10:00:01Z"
```

- `version` 不认识或 TOML 损坏：报错、打印路径、不覆盖、exit 2。`verified_at` 只在验证通过时写入；`--no-verify` 时省略。不存 Portal 用户名、workspace 或其他派生字段。
- API key 输出分两层：`tcamp` 自己生成或输出的日志、错误、JSON、Status、diff 与 hint 永不包含完整 API key；变更前备份按原文件字节保存（`0600`），用户预置在 Config target 中的字面量 API key（README 称 `literal key`）可能存在于备份中，但 `tcamp` 从不打印其值。掩码格式为 `sk-…` + 后四位（key 太短则全掩）。

### 3. 配置所有权、写入引擎与 Uninstall

- v1 只写用户级、只增不改用户选择：
  - Claude Code：tcamp-owned Overlay `$XDG_CONFIG_HOME/tokencamp/harnesses/claude/settings.json`；Launch 用 `claude --settings <path>`；绝不改 `$CLAUDE_CONFIG_DIR/settings.json`（默认 `~/.claude/settings.json`）。
  - Pi：只 upsert `$PI_CODING_AGENT_DIR/models.json`（默认 `~/.pi/agent/models.json`）里的 `providers.tokencamp` 和 tcamp 创建的模型条目；不碰 `models-store.json`；`settings.json` 仅在 `defaultProvider` / `defaultModel` 缺失或为空时补默认值，不覆盖用户已有选择。
  - Kimi Code：只 upsert `$KIMI_CODE_HOME/config.toml`（默认 `~/.kimi-code/config.toml`）里的 `[providers.tokencamp]` 和 `[models."tokencamp/*"]`；`default_model` 仅在缺失或为空时写，不覆盖用户已有选择。
  - DeepSeek Harness（`dsh`，experimental）：专属 Harness profile `$DSH_HOME/profiles/tokencamp/`（`DSH_HOME` 取非空环境变量，否则 `~/.dsh`），Config target 为其中的 `cordis.patch.yml`；只拥有 `llm-pi-ai` 与 `agent-default-model` 两条完整 Managed entry；绝不触碰 `$DSH_HOME` 下的 `sessions/`、`storages/`、`logs/`、`attachments/`、`.credentials.yaml`、`.env`、`.anonymous-user-id`、其它 Harness profile 与 `profiles/node_modules`（Shadowing 检测仅读 `.credentials.yaml` 的 key 名）。
- 不写 shell profile、不生成 wrapper、不做项目级配置、不改任何用户默认值。`--project` 不在 v1。
- 每次 `tcamp <harness>` 先收敛 Desired state 再 Launch；收敛失败不 Launch。`--no-launch` 只 Configure。
- tcamp 状态目录：`$XDG_CONFIG_HOME/tokencamp/`（fallback `~/.config/tokencamp/`）；备份与锁：`$XDG_STATE_HOME/tokencamp/`（fallback `~/.local/state/tokencamp/`）。记录解析后的绝对路径；不把 `~` 展开后写进 Harness 配置值。
- 写入：同目录临时文件 → `fsync` → `rename` → `fsync` 父目录。缺失目录按 `0700` 创建；新文件 `0600`；已有文件保留 mode；备份 `0600`。
- symlink：解析最终目标，在目标目录原子写，保留链接；broken 或 non-regular 拒绝；tcamp 凭据与状态文件绝不跟随 symlink。
- 每个 Config target 一把 `flock`（状态目录，5s 超时）；拿到锁后重读并比对 hash；若读后被改，重试一次，仍冲突 exit 1。
- 修改已有 Config target 前写时间戳备份（状态目录、`0600`、每个 target 保留最近 3 份）；Ownership manifest 记录备份路径；不自动整文件回滚。
- 目标解析或结构校验失败：exit 2，打印路径与行列号，不写、不备份。`rename` 失败：原文件不动，临时文件清理，exit 1。配置写成功但 manifest 写失败：尝试从备份回滚；回滚失败 exit 2，打印两个路径。
- `--dry-run`：只读，不建目录、不拿锁、不写备份或状态；输出 unified diff，敏感值打码；解析失败 exit 2，否则 0。
- `--force`：只用于覆盖 tcamp 不拥有的东西和非 TTY 冲突确认；不跳过解析、校验、原子写、备份。`--yes`：只回答 TTY 交互确认，不能替代 `--force`；非 TTY 冲突无 `--force` exit 2。
- 密钥边界：Config target 只写非密接线（Base URL、Catalog model、Pi `apiKey: "$TOKENCAMP_API_KEY"`、Kimi `api_key_env`、Claude Overlay env 不含 token）。已有字面量 API key 视为 Conflict：先按原文件字节备份（`0600`，因此备份可能含该字面量 API key），要求 `--force`，绝不打印值；force 后替换为环境变量引用。
- Ownership manifest：`managed.toml`（`0600`，`version = 1`）与凭据同目录，按解析后的 Config target 路径记录：Harness、文件是否由 tcamp 创建、Provider entry 是否创建或被 Adopt、tcamp 创建的模型 id、受管对象的 last-written hash、备份路径、时间戳。不存敏感值。
- Claude Overlay 整文件所有，带 `_tcamp: {version, harness}` 标记；缺标记或 version 不匹配 → Conflict。manifest 只记录备份与版本。
- Pi / Kimi 使用键级所有权，不在共享配置里放标记键：
  - Pi 拥有 `providers.tokencamp` 的 `name` / `baseUrl` / `api` / `apiKey` 和 tcamp 创建的 `models[]` 条目；未知字段保留。
  - Kimi 拥有 `[providers.tokencamp]` 的 `type` / `base_url` / `api_key_env`（并移除 tcamp 写过的 `api_key`）和 `[models."tokencamp/*"]` 的已知字段；未知字段保留。
- owned：每次按 Active connection 与 Model mapping 重算、覆盖已知字段、保留未知；用户改过受管字段时警告 Drift，但仍覆盖。
- unowned 或 manifest 丢失：已存在的 `tokencamp` Provider entry 或 alias 是 Conflict；exit 2 给修法；`--force` 先备份再 Adopt，保留未知字段。
- Uninstall：只删 tcamp 创建且仍等于 last-written 的条目；用户改过的留着并警告；`--force` 才删。`--force` 接管的用户条目默认保留并警告，只有 `--force` Uninstall 才删。tcamp 创建的文件语义为空时删除；凭据、备份、二进制不动。
  - **dsh Uninstall 契约（`v0.3.0`）**：flag 沿用 `tcamp uninstall [--harness dsh] [--dry-run] [--yes] [--force]` 与全局 `--json`；不带 `--harness` 时同样覆盖 dsh（未配置时无 target）。
    - **默认**：从 `cordis.patch.yml` 按 `id` 文本拼接移除 tcamp 的两条 Managed entry（改写前先 0600 备份），保留 patch 文件、4 个 generated files 与用户文件，manifest 删除 entry。**Adopted 的 Harness profile 默认同样只摘 entry**（不套用“adopted 且无 `--force` → keep”规则：patch 本由 dsh 模板生成，移除两条 entry 对用户内容无损）。
    - **Drift**：两条 owned entry 被用户改过（语义 Drift）→ `keep` + warning `config_drift`，不动文件；`--force` 才动。
    - **`--force` 删除守卫**：删除整个 `$DSH_HOME/profiles/tokencamp/` 目录；但目录里除 4 个 generated files（`package.json`、`cordis.yml`、`pnpm-workspace.yaml`、`cordis.patch.yml`）之外还有任何条目（用户文件、`node_modules/`、`pnpm-lock.yaml`、`created-plugins/` 等）→ 拒绝（`config_conflict` exit 2），列出这些条目，不做任何改动（连 entry 也不摘）。
    - **不触碰边界**：绝不触碰 `$DSH_HOME` 下其它任何内容（`sessions/`、`storages/`、`logs/`、`attachments/`、`cache/`、`.credentials.yaml`、`.env`、`.anonymous-user-id`、其它 Harness profile、`profiles/node_modules`）；凭据永不由 uninstall 删除（提示 `tcamp logout --all`）；不卸载 dsh 或 Node。
    - **`--dry-run`、确认、输出与死角**：`--dry-run` 计划按 target 列出 `remove` / `keep` / `delete` / `none` 与原因，`--force` 整目录删除作为 target 条目（`action: delete`，path = Harness profile 目录）出现；确认流程与 JSON 报告结构沿用现有（`harnesses.dsh.targets[]`、`credentials`、`backups`、`binary`、`warnings`）；人类模式输出 `Sessions: <dsh_home>/sessions (kept)`，未加 `--force` 时输出 `Harness profile: <path> (kept; re-run with --force to delete it)`；已知死角（docs Troubleshooting）：owned entry 被改**且** Harness profile 有用户文件**且**想彻底清理 → keep + 拒绝，需用户手改 patch。
- manifest 丢失时：Claude Overlay 可靠 `_tcamp` 标记清理；Pi / Kimi / dsh 不自动动，要求 `--force` 或手工。
- Shadowing 检查：
  - Claude：检查用户 settings（跟随 `$CLAUDE_CONFIG_DIR`，fallback `~/.claude/settings.json`）、项目 shared / local（按 cwd / git root 的 `.claude/settings.json`、`.claude/settings.local.json`）、可读的 managed settings（macOS `/Library/Application Support/ClaudeCode/managed-settings.json`，Linux `/etc/claude-code/managed-settings.json`）。任一有非空 `env.ANTHROPIC_AUTH_TOKEN` 或 `apiKeyHelper` → 拒绝 Launch，打印来源路径与键名，不打印值；managed 不可读 → 警告并继续，Doctor 记 warn；`--force` 不能绕过。
  - Pi：只读 `$PI_CODING_AGENT_DIR/auth.json` 的顶层 provider 名，绝不读值；有 `tokencamp` → 拒绝并提示删条目或切换登录；文件损坏 → 拒绝。
  - Kimi：`[providers.tokencamp]` 有 owned 字面量 `api_key` → 备份并移除，改 `api_key_env`；unowned → Conflict / `--force`。值永不打印。
  - DeepSeek Harness（`dsh`）：只读 `$DSH_HOME/.credentials.yaml` 的 key 名（`refs:` 映射及旧扁平布局），绝不读值或改文件；存在 `TOKENCAMP_API_KEY` ref 时 Launch 报 `config_conflict` exit 2（`--force` 不绕过），`--no-launch` / `--dry-run` 降为 `shadowing_conflict` 警告；不可读 / 不可解析时 Launch 报 `config_unreadable` exit 2、`--no-launch` / `--dry-run` 降为 `shadowing_unreadable` 警告（完整规则见 §4 DeepSeek Harness）。
  - Shadowing 检查不因 `--force` 放行；所有读取只用于存在性或键名判断，不缓存、不落盘、不打印；`--dry-run` 同样。
- 合并规则：
  - Claude Overlay：严格 JSON（无注释、无 trailing comma），2 空格缩进，末尾换行，键顺序 `$schema` → `_tcamp` → `env`；每次从 Desired state 重新生成；相同不写；变化前备份；缺标记或 version 不匹配 → Conflict；不合并用户 settings。
  - Pi `models.json`：Pi 方言是 `//` 行注释 + trailing comma，无块注释。tcamp 按同一方言读写，保留注释、trailing comma、键序、空白、缩进；只 upsert `providers.tokencamp` 和 owned `models[]`；未知字段保留；新条目追加；缩进沿用文件，检测不到用 2 空格；新建文件写 `$schema` + `providers`，已有文件不强行补 `$schema`；无法保留注释 → abort exit 2，不“去注释重写”，`--force` 也不。
  - Kimi `config.toml`：`toml_edit`；只 upsert `[providers.tokencamp]` 和 `[models."tokencamp/*"]`；保留注释、空行、其他表顺序；新表追加末尾；已有表原地更新已知字段，未知字段保留；不写 `default_model` 的已有值；不加标记注释；写前做结构 / 引用校验，不调用 `kimi doctor config`；解析或校验失败 → abort。
  - DeepSeek Harness `cordis.patch.yml`：按 `id` 定位顶层 entry 的文本替换，保留其它用户 entry、注释与空白；布局不符合预期（flow style、`id` 非首键、无法可靠定位）时整文件重生成 + warning `patch_reformatted` + 备份；YAML 解析与顶层数组校验由本地 YAML 读取依赖完成，不调用 `dsh --dump-config`；解析失败或顶层非数组 → `config_unreadable` exit 2，`--force` 也不救（完整规则见 §4 DeepSeek Harness）。
  - 通用：只改 Managed entry；不格式化整文件、不排序、不删除用户内容；内容一致且 hash 匹配不写；保留换行风格，新文件 LF；`--dry-run` diff 打码。

### 4. Harness Adapter 契约

每个 Adapter 负责：Harness id、binary 名、版本策略（Claude Code / Pi / Kimi Code 为数值地板 `tested version`；dsh 为完整字符串 **Verified version** 白名单）、Config target 路径解析、从 Active connection + Model mapping + 本次覆盖生成 Desired state、格式合并规则、Shadowing 检查、Launch argv / env。Adapter 不实现锁、备份、manifest、原子写，这些由 `config` 统一完成。

#### Claude Code

- Config target：Overlay 文件；Launch `claude --settings <overlay>`；`CLAUDE_CONFIG_DIR` 只用于定位用户 settings 做 Shadowing 检查，不写它。
- Overlay `env` 写入：

| 键 | 值 |
| --- | --- |
| `ANTHROPIC_BASE_URL` | API root（不带 `/v1`） |
| `ANTHROPIC_API_KEY` | 空串，压掉 shell 或用户 settings 里的 `x-api-key` |
| `ANTHROPIC_AUTH_TOKEN` | 不写入文件；Launch 时由 tcamp 注入 |
| `ANTHROPIC_MODEL` | `zhipu/glm-5.3`，可被 `--model` / `TOKENCAMP_MODEL` 覆盖 |
| `ANTHROPIC_DEFAULT_OPUS_MODEL` | `deepseek/deepseek-v4-pro` |
| `ANTHROPIC_DEFAULT_SONNET_MODEL` | `zhipu/glm-5.3` |
| `ANTHROPIC_DEFAULT_HAIKU_MODEL` | `zhipu/glm-5.3-flash` |
| `ANTHROPIC_DEFAULT_FABLE_MODEL` | `deepseek/deepseek-v4-pro` |
| `CLAUDE_CODE_MAX_CONTEXT_TOKENS` | `1048576`，或本次主模型 / Slot 中最小已知窗口；未知模型 `200000` |
| `CLAUDE_CODE_MAX_OUTPUT_TOKENS` | `32768` |
| `ENABLE_TOOL_SEARCH` | `false` |
| `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS` | `1` |
| `MAX_THINKING_TOKENS` | `0` |

- 不写 `ANTHROPIC_SMALL_FAST_MODEL`、`modelPicker`、`ANTHROPIC_CUSTOM_MODEL_OPTION`、`ANTHROPIC_DEFAULT_*_MODEL_SUPPORTED_CAPABILITIES`、`CLAUDE_CODE_ENABLE_GATEWAY_MODEL_DISCOVERY`；不写 `~/.claude.json`。
- Launch 注入 `TOKENCAMP_API_KEY`，并映射为 `ANTHROPIC_AUTH_TOKEN`；`ANTHROPIC_API_KEY` 为空。Launch 前若检测到可读 Shadowing 来源则拒绝；managed settings 不可读只警告。
- 版本地板 `2.1.304`；低于地板只 `warn`，不阻止 Configure / Launch；`--version` 本身失败在 Doctor 记 `fail`。
- `/v1/messages` 当前只服务有 `provider_type: anthropic` deployment 的模型；默认环境没有该 deployment，因此 v1 是 config-only。`tcamp claude` Launch 前在 stderr 打一行“`/v1/messages` capability unverified; requires an anthropic deployment; run `tcamp doctor --harness claude`”，不阻断。Doctor 默认 `warn`；`doctor --verify --harness claude` 发一次 `/v1/messages`，404 `model_not_found` 给 deployment hint。
- `--model` 只覆盖本次主模型，opus / sonnet / haiku / fable Slot 不变；不写 Config target。Claude Code 只接受 canonical Catalog model id；`auto`、`@preset/...`、`~family-latest` 拒绝，exit 2 并列出可用 id。
- 已知限制写入 docs Security › Platform support and limitations：thinking 被关闭；prompt cache 在 message content block 上退化；tool search 关闭；Claude Code live Smoke deferred。

#### Pi

- Config target：`models.json`；新建文件含 `$schema` + `providers`。Provider entry：

| 字段 | 值 |
| --- | --- |
| `name` | `tokencamp` |
| `baseUrl` | `<root>/v1` |
| `api` | `openai-completions` |
| `apiKey` | `$TOKENCAMP_API_KEY` |
| `compat.maxTokensField` | `max_tokens` |
| `compat.supportsDeveloperRole` | `false` |
| `compat.supportsStore` | `false` |
| `compat.supportsReasoningEffort` | `false` |

- `models[]` 6 项（顺序跟随共享目录表）：`zhipu/glm-5.3`、`deepseek/deepseek-v4-pro`、`zhipu/glm-5.3-flash`、`kimi/kimi-k2.7-code`、`tokencamp/auto`、`deepseek/deepseek-v4.1-flash`。每项含 `id`、`name`、`input`（默认 `["text"]`；`zhipu/glm-5.3-flash` 与 `deepseek/deepseek-v4.1-flash` 加 `"image"`）、`contextWindow`、`maxTokens`、必要的模型级 `compat`；不写 `cost`。仅 `deepseek/deepseek-v4.1-flash` 额外写模型级 `samplingParams: {"thinking": {"type": "disabled"}}`（tokencamp 网关不往返 `reasoning_content`，Pi 上的 tool loop 须是 thinking-disabled tool loop）。已有 `models.json` 只把 `deepseek/deepseek-v4.1-flash` 追加到 `models[]` 末尾；已有条目的顺序、注释、trailing comma、键序与空白不变。
- `defaultProvider: "tokencamp"` / `defaultModel: "zhipu/glm-5.3"` 仅在缺失或为空时补；不覆盖已有选择。tcamp 写入的默认值记录进 manifest；Uninstall 只在仍等于 last-written 且用户未改时删除。
- Launch：`pi --provider tokencamp --model <id>`，并注入 `TOKENCAMP_API_KEY`。`--model` 只接受 6 个暴露模型或 alias（alias `deepseek-v4.1-flash` 映射 canonical id）；非法 exit 2 并列出 6 个。
- 不使用 `openai-responses`（tool loop 第二轮会因 `function_call_output` 400）；不默认使用 `anthropic-messages`；不写项目级 `models.json`；不写 `models-store.json`；不读写 `auth.json` 的值。
- Pi `auth.json` 顶层有 `tokencamp` 或文件损坏 → 拒绝 Launch；提示删条目或切换登录。不读值、不打印、不改文件。
- 版本地板 `1.4.0`；低于地板只 `warn`；未安装时 `--no-launch` 仍写配置，不带 `--no-launch` exit 2。
- tool loop 走 `/v1/chat/completions` 的 `assistant.tool_calls` + `role: "tool"` + `tool_call_id`；v1 以此作为可用性契约。

#### Kimi Code

- Config target：`config.toml`；Provider entry：

| 字段 | 值 |
| --- | --- |
| `type` | `openai` |
| `base_url` | `<root>/v1` |
| `api_key_env` | `TOKENCAMP_API_KEY` |

- 模型 alias 5 项：`tokencamp/glm-5.3`、`tokencamp/deepseek-v4-pro`、`tokencamp/glm-5.3-flash`、`tokencamp/kimi-k2.7-code`、`tokencamp/auto`。每项含 `provider = "tokencamp"`、`model`（canonical Catalog model id；auto 用 `tokencamp/auto`）、`max_context_size`、`max_output_size = 8192`、可选 `display_name`。
- `default_model` 仅在缺失或为空时写 `tokencamp/glm-5.3`；不覆盖已有值。tcamp 写入的默认值记录进 manifest；Uninstall 只在仍等于 last-written 且用户未改时删除。
- Launch：`kimi -m <alias>`，并注入 `TOKENCAMP_API_KEY`。`--model` 只接受 5 个 alias 或 canonical id；非法 exit 2 并列出 5 个。
- 不使用 `type = "anthropic"`（会发 `x-api-key`）；不使用 `openai_responses`；不写 `default_model` 的已有值；不加标记注释；不调用 `kimi provider remove`。
- 版本地板 `2.1.1`；低于地板只 `warn`；未安装时 `--no-launch` 仍写配置，不带 `--no-launch` exit 2。
- tool loop 走 `/v1/chat/completions`；`max_output_size = 8192` 避免 Kimi 默认 `min(131072, max_context_size)` 触发 tokencamp 的 context 闸门。

#### DeepSeek Harness（`dsh`，experimental，`v0.3.0`）

- **Harness 标识与命令面**：第 4 个 Harness，id 与 binary 名均为 `dsh`，进入 `Harness::ALL`；`tcamp dsh` 共享 `HarnessArgs`（`--no-launch`、`--dry-run`、`--model <ID>`、`--base-url <URL>`、`--force`、`--yes`、`--` 后 `[ARGS]...`），全局 `--json` / `-v` / `--no-color` 照旧；harness 名校验、`doctor --harness dsh` 与 `uninstall --harness dsh` 均接受 `dsh`。对所有用户的可见后果：`tcamp status` 多一行；`tcamp doctor` 多一条 `warn harness.dsh.binary: dsh is not installed`（exit 仍 0）；无 `--harness` 的 `tcamp uninstall` 覆盖 dsh（未配置时无 target）。
- **Harness profile 位置与 generated files**：
  - 专属 Harness profile：`$DSH_HOME/profiles/tokencamp/`（`DSH_HOME` 取非空环境变量，否则 `~/.dsh`，与 dsh 一致）。
  - **Config target**：`$DSH_HOME/profiles/tokencamp/cordis.patch.yml`（tcamp 唯一写的文件；manifest key、锁名 `dsh-cordis.patch.yml.lock`、备份 `backups/dsh/cordis.patch.yml.<时间戳>.bak` 均基于它）。
  - 4 个 dsh **generated files**：`package.json`（`dsh.profile.bundles` = `@deepseek-ai/dsh-base` + `@deepseek-ai/dsh-web-app`）、`cordis.yml`、`pnpm-workspace.yaml`、`cordis.patch.yml`。
  - 其它路径一概不碰：`$DSH_HOME` 下的 `sessions/`、`storages/`、`logs/`、`attachments/`、`.credentials.yaml`、`.env`、`.anonymous-user-id`、其它 Harness profile、`profiles/node_modules`，tcamp 任何路径都不读写（Shadowing 检测仅读 `.credentials.yaml` 的 key 名）。
- **骨架生成生命周期**：
  - 仅当 Harness profile **目录不存在**时，tcamp 调用 `dsh --profile tokencamp --from-default-profile web --dump-config` 生成骨架（exit 0、不启动 Web UI、不联网、不装依赖，写出 4 个 generated files，其中 `cordis.patch.yml` 初始为 `[]`、`cordis.yml` 为空）。
  - 目录已存在时**绝不**调用，带 `--force` 也不（`--from-default-profile` 会静默清空目录）。
  - 骨架命令失败 → `io` exit 1，hint 给出可手动执行的同一条命令，不透传 dsh 的 stderr，且不写 patch 或 manifest。因此 `--no-launch` 在目录缺失时也要求 `dsh` 在 PATH（及满足 Node 门禁）。
- **Desired state：两条 Managed entry 与 provider patch 契约**：
  - tcamp 拥有两条**完整** entry：`llm-pi-ai`（完整 `config`）与 `agent-default-model`（`provider: tokencamp`、`model: <选中模型>`）。dsh 的 patch 以 entry 为替换单位，不做 entry 内合并。
  - 6 个模型复用 `v0.2.0` 之后的共享目录表 `EXPOSED_MODELS`（顺序跟随该表：`zhipu/glm-5.3`、`deepseek/deepseek-v4-pro`、`zhipu/glm-5.3-flash`、`kimi/kimi-k2.7-code`、`tokencamp/auto`、`deepseek/deepseek-v4.1-flash`）；`contextWindow` / `maxTokens` 直接取 `CatalogModel` 的 context window 与 curated max output；显示名、输入模态、Effort 档位与 compat 为 dsh Adapter 内按 id 关联的静态属性。

```yaml
- id: llm-pi-ai
  config:
    providers:
      tokencamp:
        displayName: Tokencamp
        api: openai-completions
        baseURL: <active connection 的 Base URL>/v1
        apiKeyEnv: TOKENCAMP_API_KEY
        reasoning: off
        compat:
          supportsStore: false
          supportsDeveloperRole: false
          maxTokensField: max_tokens
        models:
          - id: deepseek/deepseek-v4.1-flash # 其余 5 个模型字段同构，取值见下表
            name: DeepSeek V4.1 Flash
            contextWindow: 1048576
            maxTokens: 32768
            input: [text, image]
            reasoningEfforts:
              off:
              high: high
              max: max
            compat:
              thinkingFormat: deepseek
              requiresReasoningContentOnAssistantMessages: true
- id: agent-default-model
  config:
    provider: tokencamp
    model: deepseek/deepseek-v4.1-flash
```

| # | id | name | contextWindow | maxTokens | input | 模型级 reasoningEfforts / compat |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `zhipu/glm-5.3` | GLM 5.3 | 1048576 | 32768 | `[text]` | 无 |
| 2 | `deepseek/deepseek-v4-pro` | DeepSeek V4 Pro | 1048576 | 32768 | `[text]` | `off` / `high` / `max`；`thinkingFormat: deepseek`；`requiresReasoningContentOnAssistantMessages: true` |
| 3 | `zhipu/glm-5.3-flash` | GLM 5.3 Flash | 1048576 | 32768 | `[text, image]` | 无 |
| 4 | `kimi/kimi-k2.7-code` | Kimi K2.7 Code | 262144 | 32768 | `[text]` | 无 |
| 5 | `tokencamp/auto` | Tokencamp Auto | 200000 | 8192 | `[text]` | 无 |
| 6 | `deepseek/deepseek-v4.1-flash` | DeepSeek V4.1 Flash | 1048576 | 32768 | `[text, image]` | 同 2 |

  - patch 契约要点：
    - `baseURL` = active connection Base URL 规范化后加 `/v1`（契约默认 `https://api.tokencamp.com/v1`，自托管经 `--base-url` 覆盖）；status 与 doctor 不比对 patch 里的 `baseURL` 与 active connection。
    - `apiKeyEnv` 恒为 `TOKENCAMP_API_KEY`；API key 永不出现在 patch。
    - **provider 级 `reasoning: off`**：`tcamp dsh` 只承诺 thinking-disabled tool loop。DeepSeek 模型的 `reasoningEfforts` 保留 `off` / `high` / `max`（dsh 配置校验拒绝只有 `off`），`high` / `max` 保留可选但不承诺；保留 `requiresReasoningContentOnAssistantMessages: true`（tokencamp-pro 补上 reasoning replay 后仍需该键）。docs 与 release note 限制措辞为：`"Thinking is unverified through tokencamp: keep Effort at Off."`。
    - 路由级 `compat`（`supportsStore: false`、`supportsDeveloperRole: false`、`maxTokensField: max_tokens`）沿用 Pi Adapter；`input` 省略时 dsh 默认 `[text]`，vision 模型显式写 `[text, image]`。
    - 含 `/` 的 model id 被 dsh 原样接受，不做翻译；dsh 没有 alias 概念。`--model` / `TOKENCAMP_MODEL` 只接受 6 个 Catalog model id（默认 `deepseek/deepseek-v4.1-flash`），非法值 exit 2 且不写任何文件，hint 列出 6 个 id；选中模型写入 `agent-default-model.config.model`（dsh 无 `--model` CLI 开关；该设置只影响新建 agent，已有 session 保持原选择）。
- **写入、所有权、语义 Drift 与冲突矩阵**：
  - **写入方式**：按 `id` 定位 entry 的文本替换——找到 `- id: <x>` 到下一个顶层 `- ` 之间的字节区间替换或删除，不存在则追加，其它字节与注释不动。布局不符合预期（flow style、`id` 不是首键、无法可靠定位）→ 退回整文件重生成 + warning `patch_reformatted` + 备份。解析与语义比较由本地 YAML 读取依赖完成（须过 `deny.toml` 与 15 MiB 体积门禁），**不**调用 `dsh --dump-config`（其只查语法与顶层数组、无条件重写 `cordis.yml` 且冷启动慢，只作 docs Troubleshooting 人工命令）。
  - **语义 Drift**（configure / doctor / uninstall 三处同源判定）：仅当两条 owned entry 的语义内容偏离 desired state 才算 Drift；dsh config-editor 补的 `name:` 装饰键比较时忽略；文件别处新增的用户 entry 与注释不算 Drift。configure：先备份再重写 + warning `config_drift`；用户在 `llm-pi-ai` 内自加 provider 或手写字面量 `apiKey` 属 owned entry 的语义 Drift，下次 converge 会被重写（带 warning 与备份；逃生口为 passthrough `--patch <file>`，运行时未验证）。
  - **冲突矩阵**：
    - Harness profile 目录存在但 manifest 无该 target 的 entry（unowned）→ `config_conflict` exit 2，零改动不写。
    - `--force` = **Adopt**：备份 patch、合并两条 entry、保留用户 entry 与注释、manifest `adopted = true`。前提：`package.json` 的 `dsh.profile.bundles` ⊇ `{@deepseek-ai/dsh-base, @deepseek-ai/dsh-web-app}`（web Harness profile）；否则仍 `config_conflict`（本版无 override，仅支持 Web UI 的 Harness profile）。
    - manifest 有 entry 但 Harness profile 目录被用户删除 → 视同缺失：重建骨架 + 写 patch + warning `profile_recreated`。
    - patch 存在但 YAML 不可解析或顶层不是数组 → `config_unreadable` exit 2，`--force` 也不救。
  - **manifest、锁、备份与 symlink**：manifest entry 记录 `harness = "dsh"`、target = patch 绝对路径、`created_file`（骨架由 dsh 生成时为 `false`）、`adopted`、`provider_entry = "tokencamp"`、`model_ids = [选中模型]`、`last_written_hash`（供参考，Drift 不依赖它）、`backups[]`、`updated_at`；manifest schema 版本不变，向后兼容。锁名 `dsh-cordis.patch.yml.lock`（不抢 dsh 的 `package.json.lock`）。备份 `backups/dsh/cordis.patch.yml.<时间戳>.bak`，0600，保留 3 份，每次重写前（configure 更新、Adopt、uninstall 重写）均备份；generated files 不备份。symlink 沿用现有策略（dotfile 管理器将目录做成 symlink 本版不支持）。
- **preflight 顺序**（“会调用 dsh” = Launch，或 Harness profile 目录缺失需要生成骨架）：
  1. 解析 active connection（`--base-url`、HTTP policy）。
  2. 模型选择：`--model` > `TOKENCAMP_MODEL` > 默认 `deepseek/deepseek-v4.1-flash`；校验 ∈ 6 个 Catalog model id，非法 → usage exit 2，不写任何文件。
  3. 若 Launch：`ensure_launch_key`；`require_key`。
  4. target 路径解析（`DSH_HOME`）。
  5. `dsh` binary——仅当会调用 dsh；缺失 → `harness_not_found` exit 2（先于 Node 检查，两者皆缺时先提示装 dsh 更有行动性）。
  6. Node 门禁——仅当会调用 dsh。
  7. Verified version 警告——仅当会调用 dsh。
  8. Shadowing：Launch 冲突 → `config_conflict` exit 2；`--no-launch` / `--dry-run` → warning `shadowing_conflict`（不可读对应 `config_unreadable` / `shadowing_unreadable`）。
  9. 模型检查：`GET <base>/v1/models/<选中 id>`，2s 超时，只查选中的 1 个 id；404 → usage exit 2，**发生在任何写入与骨架创建之前**；超时 / 不可达 / 其它状态 → warning `model_check_failed` 并继续。
  10. 骨架生成——仅当 Harness profile 目录缺失。
  11. Converge `cordis.patch.yml`（锁 → 备份 → 写 → manifest）。
  12. Launch：stderr 输出 experimental 提示（在版本 warning 之后）→ exec。
  - `--no-launch`：跳过 12；目录已存在时同时跳过 5–7（不查 dsh / Node / 版本，直接更新 patch）。
  - `--dry-run`：不起任何子进程、不联网、不写、不拿锁、不查 node / dsh；Shadowing 降为 warning；plan 中 `cordis.patch.yml` 以 diff 展示，目录缺失时人类模式 stderr 输出 `Harness profile: <path> (would be created by dsh)`，JSON 在 `changes[]` 内以机器可读条目显式标明骨架将由 dsh 创建。
- **Node 与 Verified version 门禁**：
  - **binary**：需调用 dsh 而 `dsh` 不在 PATH → `harness_not_found` exit 2，hint 钉到白名单最后一项 `@deepseek-ai/dsh@{latest verified}` 并提 Node ≥ 24.9（Harness profile 目录已存在时追加 `--no-launch` 提示）。
  - **Node 门禁**：按 PATH 顺序取首个 `node`，`node` 缺失或 `node --version` < 24.9.0 → `harness_not_found` exit 2（复用现有 ErrorCode），发生在**任何写入之前**（dsh 自身不检查 Node，23.x 下静默空跑 exit 0）。`--no-launch` 且 Harness profile 已存在时不查。
  - **Verified version 白名单**：单一 `&[&str]` 常量，保存完整版本字符串（保留 `-rc.N`），与 `dsh --version` stdout trim 后**整串相等**比较（不使用丢弃预发布段的数值版本解析）；至少 1 项，按加入顺序排列，最后一项为 `{latest verified}`。初始值为 `["0.2.2-rc.1"]`（provisional；终值由 tcamp 侧 COMPAT-05 + SMOKE-04 复核定稿）。单一事实源驱动 preflight `harness_version` warning、doctor `harness.dsh.binary` warn、Launch 前 experimental 提示（多项逗号分隔）与安装 hint。名单外 → warning 继续，无地板/上限分支；`--version` 执行失败或不可解析 → preflight 静默继续，doctor 记 fail `harness_version_failed`。
- **Shadowing**：
  - 唯一遮蔽源：`$DSH_HOME/.credentials.yaml` 中存在 `TOKENCAMP_API_KEY` ref——检查 `refs:` 映射的 key 名及旧扁平布局（顶层除 `version` / `records` / `refs` 外的 key 名）。只读 key 名，不读值、不打印值、不改文件。`.env`（`<cwd>/.env` / `$DSH_HOME/.env`）优先级低于启动环境，不构成遮蔽、不检查。
  - Launch：存在 ref → `config_conflict` exit 2，**`--force` 不绕过**；`--no-launch` / `--dry-run` → warning `shadowing_conflict` 并继续。
  - 凭据库不可读或不可解析：Launch → `config_unreadable` exit 2；`--no-launch` / `--dry-run` → warning `shadowing_unreadable`。文件不存在 → 无遮蔽不警告；模式非 0600 不影响 tcamp 判定（留给 dsh 报错）。
  - `DEEPSEEK_API_KEY` 与 dsh 内置 `deepseek-official` provider 不算遮蔽。`apiKeyEnv` 保持 `TOKENCAMP_API_KEY`。用户手写字面量 `apiKey` 属语义 Drift，Launch 前收敛重写，dry-run diff 须打码。
- **Launch argv、透传护栏与 experimental 标记**：
  - Launch argv 固定 `dsh --profile tokencamp <passthrough>`，不加任何隐式 flag（不默认 `--no-open`、不改端口）；环境只注入 `TOKENCAMP_API_KEY=<active connection key>`，exec 继承 stdio，退出码 / 信号归 dsh，不生成 wrapper。
  - 透传护栏：`--` 之后出现 `--profile` 或 `--from-default-profile` → usage exit 2；`--patch`、`--dump-config` 与 app flag（`--no-open`、`--port`、`--host` 等）原样放行。
  - `--json` 与 Launch 互斥（usage exit 2）；首次运行 / TTY / 缺 key / `Write it? [Y/n]` / `--yes` 与其它 Harness 一致。
  - **experimental 标记**跟随 dsh id 出现在 7 处表面：(1) `after_help` 的 `Harnesses: claude, pi, kimi, dsh (experimental)`；(2) 裸 `tcamp` 的 `Detected harnesses:`（PATH 存在 dsh 时带标记）；(3) `tcamp codex` hint；(4) `status` 的 `Stability` 列与 JSON `experimental`；(5) `doctor` board 的 `dsh (experimental)` 行头（doctor 不加 experimental 检查项、doctor JSON 不加字段）；(6) Launch 前 stderr 提示（在版本 warning 之后、exec 之前）；(7) README EN/ZH。`QUICKSTART` 常量不动。
- **英文文案契约（CLI 人类输出，#52 §16）**：`{verified}` 渲染白名单（多项逗号分隔），`{latest verified}` 为白名单最后一项；英文文案统一用 `harness profile` 而非裸 `profile`。

| 场景 | code / exit | message | hint |
| --- | --- | --- | --- |
| passthrough 护栏 | `usage` / 2 | `--profile and --from-default-profile cannot be passed through to dsh` | `tcamp always selects the tokencamp harness profile; pass app arguments such as --no-open after --` |
| dsh 缺失 | `harness_not_found` / 2 | `dsh is not installed or not on PATH` | `install dsh (npm install -g @deepseek-ai/dsh@{latest verified}; requires Node.js 24.9 or newer; see https://github.com/deepseek-ai/deepseek-harness)`；目录已存在时追加 `, or re-run with --no-launch to update cordis.patch.yml only` |
| Node 门禁 | `harness_not_found` / 2 | `node 24.9.0 or newer is required to run dsh (found {version})` 或 `node is required to run dsh but was not found on PATH` | `install Node.js 24.9 or newer (https://nodejs.org) and make sure it is first on PATH` |
| 版本不在白名单（preflight） | warning `harness_version` | `dsh {version} is not a verified version ({verified}); the launch will continue` | 无 |
| experimental 提示（Launch 前，stderr） | 无 | `note: dsh support is experimental and verified with dsh {verified} only` | 无 |
| 遮蔽（Launch） | `config_conflict` / 2 | `the dsh credential store {path} defines TOKENCAMP_API_KEY, which would shadow the tcamp launch credential` | `remove the stored ref from the dsh credential store, or launch dsh directly; --force does not bypass shadowing` |
| 遮蔽（no-launch / dry-run） | warning `shadowing_conflict` | `the dsh credential store {path} defines TOKENCAMP_API_KEY, which would shadow a tcamp launch credential; the configuration was written anyway` | 无 |
| 凭据库不可读 | `config_unreadable` / 2 或 warning `shadowing_unreadable` | `cannot read the dsh credential store {path}: {detail}` | `fix the file (chmod 600, valid YAML) or remove it, then re-run` |
| unowned Harness profile | `config_conflict` / 2 | `the dsh harness profile {path} exists but is not managed by tcamp` | `re-run with --force to back up cordis.patch.yml and add the tokencamp entries; tcamp never edits an unowned harness profile without confirmation` |
| 非 web Harness profile | `config_conflict` / 2 | `the dsh harness profile {path} is not a web harness profile (bundles: {list}); tcamp dsh supports the web harness profile only` | `remove or rename the harness profile and re-run, or manage it manually` |
| patch 不可解析 | `config_unreadable` / 2 | `cordis.patch.yml at {path} is not valid YAML or not a patch list` | `fix or remove the file, then re-run` |
| Drift | warning `config_drift` | `cordis.patch.yml was changed outside tcamp; the tokencamp entries were rewritten (backup kept)` | 无 |
| 整文件重生成 | warning `patch_reformatted` | `cordis.patch.yml is not in the expected layout; tcamp regenerated the whole file (backup kept)` | 无 |
| 目录重建 | warning `profile_recreated` | `the dsh harness profile {path} was missing; it was recreated from the web template` | 无 |
| 骨架失败 | `io` / 1 | `dsh failed to create the harness profile {path} (exit status {n})` | `run 'dsh --profile tokencamp --from-default-profile web --dump-config' manually to see the error` |
| 卸载拒绝 | `config_conflict` / 2 | `the dsh harness profile {path} contains files tcamp did not generate: {list}; refusing to delete it` | `remove them yourself, or re-run without --force to remove only the tokencamp entries` |
| dry-run | stderr | `Harness profile: {path} (would be created by dsh)` | 无 |
| 卸载提示 | stdout | `Sessions: {dsh_home}/sessions (kept)`；`Harness profile: {path} (kept; re-run with --force to delete it)` | 无 |
| doctor `harness.dsh.node` | `node_version` / `node_not_found` | `node {version} is below the required 24.9.0` / `node is not on PATH` | 同 Node 门禁 hint |
| doctor `harness.dsh.binary` | `harness_version` / `harness_not_found` / `harness_version_failed` | `dsh {version} is not a verified version ({verified})` / `dsh is not installed` / `dsh --version failed or could not be parsed` | `--version` 失败时沿用现有：`reinstall the harness and re-run 'tcamp doctor'` |
| help / 探测 / codex | 无 | `Harnesses: claude, pi, kimi, dsh (experimental)`；`Detected harnesses: … dsh (experimental)`；`Codex is not supported in v1; see README.md for the supported harnesses: claude, pi, kimi, and dsh (experimental)` | 无 |

### 5. Model mapping 与覆盖

- v1 使用编译期静态 curated 表，随 `tcamp` 发版维护；不使用 `~family-latest` 运行时解析，不默认 `tokencamp/auto`。
- Claude Code Slot：

| Slot | 默认 Catalog model |
| --- | --- |
| `ANTHROPIC_MODEL` | `zhipu/glm-5.3` |
| `ANTHROPIC_DEFAULT_OPUS_MODEL` | `deepseek/deepseek-v4-pro` |
| `ANTHROPIC_DEFAULT_SONNET_MODEL` | `zhipu/glm-5.3` |
| `ANTHROPIC_DEFAULT_HAIKU_MODEL` | `zhipu/glm-5.3-flash` |
| `ANTHROPIC_DEFAULT_FABLE_MODEL` | `deepseek/deepseek-v4-pro` |

- Pi 默认 `zhipu/glm-5.3`；Kimi Code 默认 `tokencamp/glm-5.3`；dsh（`v0.3.0`，基于 `v0.2.0` 扩展后的 6 模型共享目录表）默认 `deepseek/deepseek-v4.1-flash`，暴露全部 6 个 Catalog model 且无别名（模型表见 §4 DeepSeek Harness）。
- Pi 暴露 6 个模型（`v0.2.0` 起含 `deepseek/deepseek-v4.1-flash`）：`zhipu/glm-5.3`、`deepseek/deepseek-v4-pro`、`zhipu/glm-5.3-flash`、`kimi/kimi-k2.7-code`、`tokencamp/auto`、`deepseek/deepseek-v4.1-flash`；Kimi Code 暴露 5 个模型：`zhipu/glm-5.3`、`deepseek/deepseek-v4-pro`、`zhipu/glm-5.3-flash`、`kimi/kimi-k2.7-code`、`tokencamp/auto`（Kimi 本版不加 v4.1-flash）；`tokencamp/auto` 是显式选项，不是默认。
- context / max output：

| Harness | context | max output |
| --- | --- | --- |
| Claude Code | `CLAUDE_CODE_MAX_CONTEXT_TOKENS = 1048576`，或主模型 / Slot 中最小已知窗口；未知 `200000` | `CLAUDE_CODE_MAX_OUTPUT_TOKENS = 32768` |
| Pi | glm / deepseek `1048576`；kimi `262144`；auto `200000` | 具体模型 `32768`；auto `8192` |
| Kimi Code | glm / deepseek `1048576`；kimi `262144`；auto `200000` | 全部 `8192` |
| DeepSeek Harness（`dsh`，`v0.3.0`） | glm / deepseek（含 v4.1-flash）`1048576`；kimi `262144`；auto `200000` | 具体模型 `32768`；auto `8192` |

- 覆盖优先级：`--model` > `TOKENCAMP_MODEL` > 内置默认。只覆盖主 / 默认模型；Claude Code 的 opus / sonnet / haiku / fable Slot 保持不变。对 Claude / Pi / Kimi，`--model` 只影响本次 Launch，不写 Config target；对 dsh（无 `--model` CLI 开关），`--model` / `TOKENCAMP_MODEL` 写入 `agent-default-model.config.model`（只影响新建 agent），且只接受 6 个 canonical Catalog model id（无 alias）。`TOKENCAMP_MODEL` 为空视同未设置。
- Claude Code 只接受 canonical Catalog model id；拒绝 `auto`、`@preset/...`、`~family-latest`；非法值 exit 2，hint 列出可用 id。
- Pi 只接受 6 个暴露模型，Kimi Code 只接受 5 个暴露模型（canonical id 或 alias）；未暴露的 id exit 2，hint 按各 Harness 列出对应暴露模型。Kimi 的 canonical id 映射到对应 `tokencamp/<name>` alias；`tokencamp/auto` 直接使用；v4.1-flash 的两种拼写（canonical id 与 `tokencamp/deepseek-v4.1-flash`）在 Kimi 上都 exit 2。
- Drift 处理：不做运行时选择或自动回退；Configure / Launch 前尽力用公开 `GET /v1/models/{id}` 校验本次相关模型存在且未过期；网络不可达时警告并继续（不阻塞离线 Configure）；404 时 exit 2，hint 用 `--model` 或升级 `tcamp`。Doctor 重复检查。新模型不会自动进入默认值；`tcamp` 发版更新 curated 表。`/v1/models` 只用于存在性 / 过期检查，不用于选择模型；不依赖 `/feed/models`。

### 6. Doctor、Verify 与 preflight

- Doctor 是只读体检：检查 Connection、Harness 配置与可选网络连通性，输出 `pass / warn / fail / skip`；不写文件、不建目录、不拿锁、不交互、无 `--fix`。Status 仍是纯本地快照；`tcamp <harness>` 只跑 preflight 子集，不跑完整 Doctor。
- Doctor 退出码独立于全局 CLI：`0` 没有任何 `fail`（`warn` / `skip` 允许）；`1` 至少一个 `fail`；`2` 仅用法错误（未知 flag、非法或重复 `--harness`、`--json` 与其他选项冲突等）。`--json` 的 `ok` 与 `fail == 0` 同义。
- 检查项：
  - Connection：`credential.file`（路径、可读性、TOML、schema、权限、symlink）、`credential.key`（来源、非空、形状、env 覆盖）、`connection.base_url`（合法、规范化、HTTPS、内网 HTTP）。
  - Network：`network.reachable`（`GET <base>/v1/models`，仅 `--network`）、`network.auth`（免费 Auth probe，10s）、`network.verify`（仅 `--verify`，一次最小真实请求）。
  - Harness：`harness.<name>.binary`（存在、版本地板；未安装 `warn`，`--version` 失败 `fail`）、`harness.<name>.config`（解析、结构、可写性）、`harness.<name>.ownership`（manifest、所有权、Drift、备份）、`harness.<name>.shadowing`、`harness.<name>.models`（静态映射完整性；联网时 `/v1/models/{id}`）、`harness.<name>.backups`。
  - Claude 额外：`harness.claude.messages`（默认 `warn`；`--verify --harness claude` 时发一次 `/v1/messages`）。
- 状态语义：`pass` 健康；`warn` 可用但有降级、未验证或不影响本次运行的问题，不改变退出码；`fail` 会阻止 Configure / Launch 或让请求必然失败，退出码 1；`skip` 不适用（未选、未配置、未安装、未联网）。
- 无 API key 时，`credential.key` 记 `fail`，`network.reachable` / `network.auth` / `network.verify` 全部 `skip`。
- 各检查的状态映射：

| 检查 | pass | warn | fail |
| --- | --- | --- | --- |
| `credential.file` | 文件存在、可读、TOML 合法、`version = 1`、文件 `0600` | 文件不存在但 `TOKENCAMP_API_KEY` 可用；目录不是 `0700` | 不可读、损坏、版本不支持、文件不是 `0600`、symlink 或非普通文件 |
| `credential.key` | 从 env 或文件拿到非空 key | 形状不是 `sk-` + 32；env 覆盖了存量文件 key | 完全没有 key |
| `connection.base_url` | 合法、规范化；HTTPS；内网 / loopback HTTP | — | URL 非法；公网明文 HTTP |
| `network.reachable` | 2xx | — | 网络错误 / 超时、非 2xx |
| `network.auth` | 200，或 404 且 `generation_not_found` | auth 已过的其他 4xx | 401；404 但 code 不是 `generation_not_found`；5xx、网络错误、超时 |
| `network.verify` | 2xx | 403 / 429 | 401 / 402 / 400 / 404 / 5xx / 网络 / 超时 |
| `harness.<name>.binary` | 存在且版本 >= 地板 | 找不到；版本低于地板 | `--version` 执行失败或无法解析 |
| `harness.<name>.config` | 解析通过；目标或最近存在的父目录可写 | — | 解析 / 结构损坏；目标不可写；manifest 说已配置但目标缺失；broken symlink / 非普通文件 |
| `harness.<name>.ownership` | manifest 合法、所有权一致、无 Drift、备份存在 | Drift；备份缺失 / 不可读；Claude Overlay 有 `_tcamp` 但 manifest 缺失 | manifest schema / 版本不支持；Pi / Kimi 已有 `tokencamp` Provider entry 但 manifest 缺失；Claude Overlay 缺 `_tcamp`；unowned Conflict |
| `harness.<name>.shadowing` | 没有遮蔽来源 | managed settings 不可读；Kimi owned 字面量 `api_key`（下次 Configure 会移除） | Claude 可读 settings 有非空 `env.ANTHROPIC_AUTH_TOKEN` 或 `apiKeyHelper`；Pi `auth.json` 损坏或含 `tokencamp`；Kimi unowned 字面量 `api_key` |
| `harness.<name>.models` | 离线：映射完整且无禁用值；联网：所有映射 id 200 | — | 离线：映射缺槽 / 含 Claude 禁用值；联网：任一 id 404、网络错误、超时 |
| `harness.<name>.backups` | 都存在 | 任一缺失 / 不可读 | — |
| `harness.claude.messages` | `--verify --harness claude` 下 2xx | 默认未验证；需要 Anthropic deployment | `--verify --harness claude` 下 401 / 402 / 400 / 404 / 5xx / 网络 / 超时；404 `model_not_found` 给 deployment hint |
- **dsh Doctor 契约（`v0.3.0`，7 个 check 的四态表）**：check id 沿用 `harness.dsh.<aspect>`，退出码规则不变（有 fail → 1，否则 0，用法 → 2）；`--harness dsh` 只过滤 harness 块，Connection / Network 块始终输出；doctor 全程只读（不拿配置锁、不创建 Harness profile，除 `--version` 外不调用 dsh 的任何写文件路径；“patch 可解析”用本地 YAML 解析 + 顶层数组校验，**不**调用 `dsh --dump-config`）；board 行头为 `dsh (experimental)`，不加 experimental 检查项，doctor JSON `checks[].harness` 支持 `"dsh"` 且不新增 `experimental` 字段；未安装 dsh 时仅多一条 `warn harness.dsh.binary` 且 exit 仍 0。

| check id | pass | warn | fail | skip |
| --- | --- | --- | --- | --- |
| `harness.dsh.binary` | `dsh --version` 输出在 Verified version 白名单内 | 未安装（`harness_not_found`）；不在白名单（`harness_version`） | `--version` 执行失败或输出不可解析（`harness_version_failed`） | 无 |
| `harness.dsh.node` | PATH 首个 `node` ≥ 24.9.0 | 未配置 dsh 时：`node` 缺失（`node_not_found`）或偏低（`node_version`） | 已配置 dsh 时：`node` 缺失或偏低 | 无 |
| `harness.dsh.config` | Harness profile 目录与 patch 存在、可解析、目录可写 | 无 | 不可解析或顶层非数组（`config_unreadable`）；manifest 有 entry 而 patch 缺失（`config_unreadable`，hint 指向 `tcamp dsh --no-launch` 重建）；目录不可写（`permissions`） | 未配置 |
| `harness.dsh.ownership` | `manifest ok` | 语义 Drift（`config_drift`）；备份缺失（`backup_missing`） | patch 存在而无 manifest entry（`config_conflict`）；manifest 错 | 未配置 |
| `harness.dsh.shadowing` | 无遮蔽 ref | 无 | 凭据库含 `TOKENCAMP_API_KEY` ref（`config_conflict`）；凭据库不可读 / 不可解析（`config_unreadable`） | 无 |
| `harness.dsh.models` | 离线：`6 mapped model(s): …`；联网：6 个 id 全部 200 | 无 | 静态映射无效（`model_mapping`）；联网任一 404 / 不可达 | 无 |
| `harness.dsh.backups` | 同其它 Harness | `backup_missing` | 无 | manifest 无记录 |

- 版本策略：Claude Code `2.1.304`、Pi `1.4.0`、Kimi Code `2.1.1` 沿用数值地板（`tested version`），低于地板只记 `warn`，不阻止 Configure / Launch，`--version` 执行失败或无法解析记 `fail`；dsh 专用 **Verified version** 完整字符串白名单（名单外 warn 继续，无地板/上限，见 §4 DeepSeek Harness）。
- `doctor --network` 只做免费检查：`network.reachable` 与 `network.auth`（对 dsh 同时经 `/v1/models/{id}` 校验 6 个模型 id）；不隐式发真实 chat。
- `doctor --verify` 隐含 `--network`，整次最多发一个真实请求，不重试，30s 超时，`max_tokens: 1`、`stream: false`、一条 `user` 消息：
  - 默认（全部 Harness）或 `--harness pi|kimi`：`POST /v1/chat/completions`，`model: "zhipu/glm-5.3"`，检查 id `network.verify`。
  - `--harness dsh`：`POST /v1/chat/completions`，`model: "deepseek/deepseek-v4.1-flash"`（dsh 默认模型），检查 id `network.verify`；无 dsh 专属 `/v1/messages` 类检查。
  - `--harness claude`：`POST /v1/messages`，同样用 `zhipu/glm-5.3`，检查 id `harness.claude.messages`。
  - 全选时只发一次 chat 请求；Claude 的 `.messages` 保持 `warn`，除非显式 `--harness claude`。
  - 2xx `pass`；403 / 429 `warn`；401 / 402 / 400 / 404 / 5xx / 网络 / 超时 `fail`。Claude 的 404 `model_not_found` hint 指向 `provider_type: anthropic` deployment 前置，并建议先用 `--harness pi` 验证 key。
- Doctor 人类输出是 state board，每个检查一行，`hint:` 另起一行缩进；`--json` 始终输出恰好一个对象：`{ok, base_url, key:{masked,source,verified,verified_at}, network, verify, harnesses:{...}, checks:[{id,scope,harness,status,message,hint,code,request_id}], warnings:[...], summary:{pass,warn,fail,skip}}`。`checks[].scope` 为 `connection|network|harness`；`harness` 为 `claude|pi|kimi|dsh|null`；`warnings` 是 `status == "warn"` 的 check id；`summary` 只统计实际输出的检查。完整 API key 永不出现在 JSON、日志、错误、diff 或 hint。
- `--harness <name>` 只过滤 Harness 块；Connection / Network 检查始终显示；只接受一个值，重复是用法错误 exit 2。
- preflight（`tcamp <harness>`；以下为 Claude / Pi / Kimi 通用流程，dsh 的 12 步 preflight 含 binary / Node ≥ 24.9.0 / `dsh --version` 与骨架生成，详见 §4 DeepSeek Harness）：
  1. 本地：`credential.key`、`connection.base_url`、binary 存在、Config target 解析 / ownership / Conflict、Shadowing。
  2. 模型：对本次 Launch 相关 id 做免费 `GET /v1/models/{id}`；Pi / Kimi 只查主 / 默认模型和 `--model` 覆盖；Claude 查主模型 + 四 Slot + 覆盖，去重；并行请求，总预算 2s；404 → exit 2；网络错误 / 超时 → `warn` 并继续。
  3. 收敛配置；失败不 Launch。
  4. `exec` Harness。
- preflight 不跑 Auth probe、不跑 `--verify`；Claude / Pi / Kimi 的 preflight 不跑 `--version`（dsh 在会调用 dsh 时跑一次 `dsh --version` 与 Node 门禁，见 §4）；warn 打到 stderr，不摆 state board。失败按全局退出码：本地 / 模型 404 = `2`，网络 / 写入 = `1`。
- `--no-launch`：对 Claude / Pi / Kimi 跳过 binary 与 Shadowing 的阻塞（即使 binary 不在 PATH 也写配置）；对 dsh，仅当 Harness profile 目录已存在时跳过 binary / Node / 版本检查，目录缺失需要生成骨架时仍要求 `dsh` 与 Node ≥ 24.9.0（见 §4）。所有 Harness 在 `--no-launch` 下 Shadowing 仍检查并记 `warn`，Credential / Base URL / Config target 解析 / ownership / Conflict / 模型 404 仍然失败，网络错误只 `warn`。
- `--dry-run`：不联网、不写、不拿锁、不建目录、不起任何子进程；只查 Credential / Base URL / Config target 解析 / Conflict（Shadowing 降为 `warn`），打印 unified diff；解析失败 exit 2，否则 0；不做 binary 或 Node 检查。

### 7. CLI 首次运行、确认与错误体验

- v1 采用混合 UX：日常 A（Quiet Unix）+ 首次 B（Guided）+ `status` / `doctor` / `uninstall` 用 C（State board）。
- 首次引导触发条件：`tcamp <harness>`（不带 `--no-launch`）、stdin 与 stdout 是 TTY、有效 Base URL 没有 API key、没有 `--json`。引导内容：隐藏输入 API key → 免费 Auth probe 验证 → 若该 Harness 还没配置，打印 Config target 路径并问 `Write it? [Y/n]` → 写配置 → `exec` Launch。
- 非 TTY 同场景：`error: no API key ... [missing_key]`，exit 2；hint 指向 `tcamp login --key-stdin` 或 `TOKENCAMP_API_KEY`。
- `--no-launch` 不触发引导；缺 API key 就 error / hint，exit 2。
- 已有 API key：日常 A。配置无变化只打一行 `Launching <harness> ...`（stderr）；有写入打一行 `Configured <harness>: <path>`。
- 确认只发生在：首次引导里的首次写入、Login 覆盖已有 API key（TTY 确认 / 非 TTY `--force`）、Uninstall 计划。已配置的 Harness 不再问写入。
- `--yes` 只回答确认，不替代 `--force`；`--force` 不跳过解析、校验、原子写、备份。`--json` 不弹任何交互；需要确认时必须 `--yes` / `--force`，否则 exit 2。
- 错误文案：人类模式 2–3 行 `error: <原因> [<code>]`；`hint: <下一步>`。`request_id` 默认不打印：`--json` 放 `error.request_id`；`-v` 加一行 `request_id: ...`；有 request_id 时 hint 末尾提示 re-run with `-v`。不打印栈、原始响应体或完整 API key；`-v` 也不。
- 402 / 余额：不新增付费预检；只有 `--verify`、`doctor --network` 或 Harness 真实请求能看到 402。402 时 warning + 下一步：官方云打印 `https://tokencamp.com` 并提示检查 Portal 的 billing / usage；自托管提示检查 workspace budget。不阻断 Configure / Launch；`--verify --no-launch` 遇 402 写完配置后 exit 0 带 warning。
- Status / Uninstall：Status 只做本地检查（`v0.3.0` 起新增 `Stability` 列与 JSON `experimental` 字段，详见 §2）；Uninstall 默认处理全部 Harness，先打印计划，TTY 确认，`--yes` 跳过；非 TTY 或 `--json` 无 `--yes` 时 exit 2；`--harness` 可只处理一个；`--dry-run` 只打印计划。保留凭据（打印路径与 `tcamp logout --all`）、不删二进制（打印 `rm "$(command -v tcamp)"`）、备份保留并打印路径；`--force` 才删用户改过的条目（dsh 的默认摘 entry 与 `--force` 删除 Harness profile 守卫详见 §3）；部分失败汇总后 exit 1。
- `--model` 对 Claude / Pi / Kimi 只影响本次 Launch（映射到 Harness 原生 model 参数或本次 env），不改写 Config target；对 dsh 因无 `--model` CLI 开关，经收敛写入 `agent-default-model.config.model` 生效（只影响新建 agent）。

### 8. 打包、分发、发布与非功能门槛

- 单 package；release profile `lto = "thin"`、`strip = "symbols"`、`codegen-units = 1`；根 `.gitignore` 忽略 `/target`；提交 `Cargo.lock`。
- 依赖：`clap` 4（derive）、`serde` + `serde_json`、`toml_edit`、`jsonc-parser`、`reqwest`（`default-features = false`，`blocking` + `json` + `rustls-tls`）、`uuid`（v4）、`thiserror`、`dirs`、`fs4`、`anstream` + `anstyle`、`jiff`；`v0.3.0` dsh 新增本地 YAML 读取依赖（选型须通过 `deny.toml` 与 15 MiB 体积门禁）。dev：`tempfile`、`assert_cmd`、`predicates`、`libc`（PTY 测试）。不引入 `tokio`、`anyhow`、`keyring`、`openssl`。
- Target：`aarch64-apple-darwin`、`x86_64-apple-darwin`（`MACOSX_DEPLOYMENT_TARGET=11.0`）、`x86_64-unknown-linux-musl`、`aarch64-unknown-linux-musl`。Linux 只发 musl 静态；macOS 双架构统一 deployment target 11.0。
- 版本：crate `0.1.0`；`tcamp --version` 输出 `tcamp 0.1.0`；tag `v0.1.0`；预发布 `v0.2.0-rc.1`；严格 semver；不把 git SHA 塞进 `--version`。
- 资产：`tcamp-<version>-<target>.tar.gz`（版本不带 `v`）；包内只有 `tcamp` 与 `LICENSE`，位于归档根，无外层目录；每个资产一个 `.sha256`；合并的 `SHA256SUMS`（`sha256sum` 标准格式，两个空格分隔）；只发 `.tar.gz`。
- `install.sh`：仓库根文件，每次发布原样上传为资产；规范命令 `curl -fsSL https://github.com/0xnicholas/tokencamp-tools/releases/latest/download/install.sh | sh`；POSIX `sh`（`set -eu`，无 bashism）；`--version v0.1.0` 锁定版本。
- `install.sh` 环境变量：`TCAMP_INSTALL_DIR` 默认 `$HOME/.local/bin`（不存在则 `0755` 创建）；`TCAMP_VERSION` 默认空（latest），`--version` 优先；`TCAMP_RELEASES_URL` 默认 `https://github.com/0xnicholas/tokencamp-tools/releases`，给 CI 与镜像用，不写进 README。
- `install.sh` 平台检测：`uname -s`（`Darwin` / `Linux`）+ `uname -m`（`arm64` / `aarch64` → aarch64；`x86_64` / `amd64` → x86_64）；其他（Windows / MSYS、i686）exit 2 并列出支持范围。
- `install.sh` 流程：下载 tarball 与 `SHA256SUMS` 到 `mktemp -d`；用 `sha256sum` 或 `shasum -a 256` 校验（都缺则失败）；解包并确认 `tcamp` 存在；在目标目录写临时文件，`install -m 0755`，`mv` 原子替换；运行 `tcamp --version` 与请求版本比对。
- `install.sh` 失败语义：替换前任何失败（网络、缺工具、校验和不匹配、解包失败）不动已有安装，清理临时目录；校验和不匹配 exit 1，输出 `refusing to install`；不支持平台或用法错误 exit 2；已安装版本与新版相同仍重写；不做 sudo、不修改 shell profile、不自动去 quarantine、不写 Harness 配置；无 `--uninstall`；装完若目标目录不在 `PATH`，打印一行 `export PATH="<dir>:$PATH"`，不改文件。
- 发布工作流：`.github/workflows/release.yml`，仅 push tag `v*` 触发。`verify` job 跑 `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（ubuntu）。`build` job 四 target 矩阵，`needs: verify`，`cargo build --release --locked --target <t>`，打包 + 校验和，上传 artifact。`publish` job `needs: build`，先确认 tag 是 `origin/main` 的祖先，再 `gh release create "$TAG" --verify-tag` 上传四个 tarball、四个 `.sha256`、`SHA256SUMS`、`install.sh`。
- Release notes 从 `CHANGELOG.md` 提取 `## [<version>]` 一节；缺失则发布失败，不自动生成。`CHANGELOG.md` 手工维护（Keep a Changelog）。tag 含 `-` → `--prerelease`。`permissions: contents: write`；provenance 需要时加 `id-token: write` + `attestations: write`；`concurrency` 保证同时只有一个发布；资产中不允许出现契约外的文件。
- 签名与公证：v1 不签名、不公证。curl 下载不带 quarantine，`install.sh` 安装不会触发 Gatekeeper；浏览器直接下 Release 的用户会遇到拦截。docs Start › Install 写明右键打开或 `xattr -d com.apple.quarantine`；README 只保留 `not signed or notarized`、`no updater, re-run the installer` 与 docs 链接；`install.sh` 不自动去 quarantine。
- 文档权威：用户面向事实以 docs 站（Start / CLI reference / Security and limitations）为唯一权威；`README.md` 与 `README.zh-CN.md` 只做入口、7 项白名单重复与 Security 摘要。白名单共 7 项：canonical install 命令、一条 `TCAMP_VERSION` pin 示例、OS 支持行、五行 quickstart、四行 Config target 表（`v0.3.0` 起追加 `tcamp dsh` 与 `DeepSeek Harness (experimental)` 行）、`no updater, re-run the installer`、`not signed or notarized`（`v0.3.0` 签名句改为 `Releases are not signed or notarized.` / `发布不签名、不公证。`）。Security 摘要保留 `0600`/`0700`、原子写、Launch 注入、字面量 API key 备份 caveat、Portal 吊销与无 telemetry/更新检查。Troubleshooting、Known limitations、Uninstall 与 ownership 细节只在 docs。**版本措辞范围**：`Verified version` 是 dsh 专用措辞（完整字符串白名单）；Claude Code / Pi / Kimi Code 的 `tested version` 地板语义、文案与既有测试断言不动。中文里的稳定性标记统一写 `（experimental）`，不译成“实验性”。
- `v0.3.0`（dsh，experimental）发布门禁与资产：
  - `v0.3.0` 为正常 release（tag 不带 `-rc`）；dsh 代码与 CHANGELOG 条目在 GO 前住 `integration/dsh`，GO 且 T1 全绿后合入 `main` 并打 `v0.3.0`。`RELEASE-CHECKLIST.md` 按版本分 H2（`## v0.1.0` 保留历史、`## v0.2.0`、`## v0.3.0`）。发布门禁脚本隔离环境增加 `DSH_HOME`（防止读取发布机真实 `~/.dsh`），延迟与体积门禁数值不变，不新增“装了 dsh 的 doctor”门禁。
  - **核心路径**（Web UI 启动、6 模型可见、默认 `deepseek/deepseek-v4.1-flash`、流式回复、一轮 thinking-disabled tool loop、`--model` 切换生效、COMPAT-05 全 pass、dsh T1 全 pass）任一失败即 dsh NO-GO；**非核心能力**（vision、thinking + tools、`--patch` 透传运行时行为）失败为条件 GO，限制与重验触发条件写入 CHANGELOG、release note 与 docs Known limitations。**SMOKE-04 不允许 `accepted as blocked`**；**DOC-08 是硬门禁**；稳定 Harness 永不被 dsh 阻塞。
  - **experimental 毕业条件**（仅定标准，不在本 effort 执行）：dsh 发布非 prerelease 稳定版 + 该版本通过 COMPAT-05 与 SMOKE-04（入白名单）+ docs 站同步 → 下一 release 同 PR 去掉全部 experimental 标记（owner：release manager）。
- 仓库卫生：`README.md` 英文 + `README.zh-CN.md`，二者同节结构并遵守文档白名单；`SECURITY.md` 只指向 GitHub Private Vulnerability Reporting；v1 不加 `CONTRIBUTING.md`、issue 模板、PR 模板；不加 per-file license header；`Cargo.toml` 写 `license = "Apache-2.0"`。
- CI 与供应链：PR CI `fmt --check`、`clippy -D warnings`、`test`，矩阵 `ubuntu-latest` + `macos-15`（`macos-14` runner 无法分配；release build 的 `x86_64-apple-darwin` 使用 `macos-15-intel`）；MSRV job；每周 `cargo-deny`（advisories + licenses）；Dependabot（cargo 与 actions，周更、分组）；Actions 用 major tag；每个 workflow 最小 `permissions`；发布构建 `--locked`；每个资产用 `actions/attest-build-provenance` 生成 provenance；开启 GitHub Release immutability；不发 crates.io / npm。
- `install-smoke`：ubuntu + macOS 本地构建 archive 与校验和，摆成 `releases/latest/download/` 结构，用 `TCAMP_RELEASES_URL` 指向本地，真实执行 `install.sh` 到临时 `TCAMP_INSTALL_DIR`，断言 `tcamp --version`；再加篡改校验和的负例，断言 exit 1 且目标目录无二进制；另跑 `shellcheck` 与 `sh -n`。
- 非功能门槛：release build 上 `tcamp --version` / `--help` p95 ≤ 100ms；离线 `status` / `doctor` p95 ≤ 500ms；未压缩二进制 ≤ 15 MiB/target；`tar.gz` ≤ 6 MiB/target。发布时硬门禁；PR 只记录延迟。除 Login、Doctor `--network` / `--verify`、preflight 模型检查外 0 出站请求；无更新检查、无分析、无遥测。

### 9. 安全与错误模型

- 类型化错误：每个错误映射到 `code`、人类 message、hint、退出码；服务器错误保留 `code` 与 `x-request-id`（有的话）。本地固定 code 见第 1 节。
- API key 边界与脱敏：只存凭据文件或环境变量；只由 `tcamp <harness>` Launch 时注入；Harness 配置不含字面量 key；`tcamp` 自己生成的 stdout、stderr、JSON、diff、日志、错误与 hint 永不含完整 key；变更前备份按原文件字节保存（`0600`），可能含用户预置的字面量 API key，但 `tcamp` 不打印其值；掩码为 `sk-…` + 后四位。
  - **dsh 脱敏契约（`v0.3.0`）**：API key 只经 Launch 环境注入 `TOKENCAMP_API_KEY`，patch、manifest、备份、锁、JSON、stdout / stderr 均不含 key；Shadowing 检测只读 `.credentials.yaml` 的 key 名而不读值，遮蔽与错误文案只提路径与 ref 名；`--dry-run` diff 与 `uninstall` 计划 / warning 必须打码用户 entry 里的 YAML 冒号形态字面量 `apiKey: sk-...`；骨架生成失败时不透传 dsh 的 stderr；dsh 自己的 `logs/startup-*.log`（可能含配置 / 凭据值）tcamp 不读不转述，dsh 打印的 `?token=` URL 属 dsh 自身 stdout（写进 docs 隐私提示）。
- 同用户进程可见环境变量是 v1 接受的边界；不是防同用户恶意进程的机制。运行中的 Harness 持有启动时的 key；轮换后需重启；Portal 吊销对网关立即生效。
- 不写 `~/.claude.json`、不写 shell profile、不生成 wrapper、不做代理 / 网关 / 路由、不转发流量、不做项目级配置、不接 OS keyring。
- 版本风险：Claude Code / Pi / Kimi Code 迭代很快，Adapter 的数值地板（`tested version`）与已知限制写进 Doctor、docs 和测试；dsh 为 developer preview，采用 **Verified version** 完整字符串白名单（名单外仅 warn 继续），完整已知限制清单（9 项，见 Further Notes）写进 release note 与 docs；模型目录可能漂移，静态 curated 表随 tcamp 发版更新。

## Testing Decisions

- 好测试只验证外部行为：用户可见的文件内容、文件权限、stdout / stderr 通道、退出码、`--json` 形状、发往 tokencamp 的 HTTP 请求、传给 Harness 的 argv / env、`exec` 后的退出码。不断言私有结构体、内部调用次数或实现细节；错误文案允许实现润色，但 `code`、hint 的存在、输出通道和退出码是契约。
- 主测试缝（唯一产品缝）：编译后的 `tcamp` 二进制。所有 CLI、Credential、Config、Harness Adapter、Doctor 行为都通过它测试；测试进程使用临时 `HOME`、`XDG_CONFIG_HOME`、`XDG_STATE_HOME`、`CLAUDE_CONFIG_DIR`、`PI_CODING_AGENT_DIR`、`KIMI_CODE_HOME`，fake `claude` / `pi` / `kimi` 可执行文件（记录 argv / env，返回指定版本或退出码），以及 loopback 上的本地 mock HTTP server。repo 目前没有代码，因此这是新建的最高缝；不在库内部另开测试缝。
- **`v0.3.0`（dsh）测试缝增项（全部复用既有缝，不新增产品内缝）**：
  - **环境夹具**：在既有隔离环境中增加三项——`DSH_HOME` 指向测试根目录（`status` / `doctor` 永不读真实 `~/.dsh`）；fake `dsh`（`--version` 打印可配置**裸版本串**；`--profile tokencamp --from-default-profile web --dump-config` 写出 4 个 generated files 并记录 argv；`--profile tokencamp <args>` 记录 argv 与 env 后按配置退出码退出；支持模拟骨架失败）；fake `node`（`--version` 打印可配置版本如 `v26.2.0` / `v22.x` / `v23.11.x`，因测试 `PATH` 仅含 fake，每条走 dsh 的用例均显式提供 fake `node`）。另备夹具样本：dsh config-editor 布局（`{id, name, config}`、`id` 首键）、flow style、坏 YAML、web 与非 web `package.json`、`.credentials.yaml`（`refs:` 布局与旧扁平布局，内放假 secret 断言不出现在任何输出）。fake 保真度由 T2 `COMPAT-05` 兜底。
  - **文档测试改动项 `D1–D6`（`tests/docs.rs`）**：`D1` 版本字面量同步与 `DeepSeek Harness` must-contain；`D2` pin 示例 `TCAMP_VERSION=v0.3.0` 仍恰好一次；`D3` quickstart 五条命令（改名 `readmes_keep_the_quickstart_to_five_commands_and_one_sentence`，追加 `"tcamp dsh"`）；`D4` Config 表的 `|` 行 5 → 6（表头 + 分隔 + 3 → 4 行数据；改名 `readmes_keep_the_four_row_config_table_with_both_pi_targets`），加 `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`、`.dsh/profiles/tokencamp/cordis.patch.yml`、`dsh --profile tokencamp`、`DeepSeek Harness` 四个 token；`D5` 新增 `readmes_mark_dsh_as_experimental_in_both_languages`（首段、Quickstart 段、Config 表行两语均标 `experimental`）；`D6` CHANGELOG 断言扩到 `## [0.2.0]`、`## [0.3.0]`、`[0.3.0]:` 比较链接及 `## [0.3.0]` 含 `tcamp dsh` 与 `experimental`。既有缺席断言与禁用 token 不动，不为单词 `profile` 加禁用。
  - **发布资产 needle 缝**（`tests/packaging.rs`、`tests/perf.rs`）：门禁脚本字符串断言列表加 `"DSH_HOME"`。
- 分发缝：`install.sh` 是独立产物，在 shell 脚本边界测试：本地 archive + `SHA256SUMS` + `TCAMP_RELEASES_URL` + 临时 `TCAMP_INSTALL_DIR`，覆盖正例、篡改校验和、缺 sha 工具、不支持平台、已有安装不被破坏。该缝不复用到产品库。
- 矩阵与先例：#13 的 121 行测试矩阵是 v1 canonical 验收契约（`v0.3.0` dsh 按 #52 / #53 追加 34 行，共 155 行；`v0.2.0` catalog 的“5 → 6”修订归 #55）。T1 覆盖 AUTH、URL、CFG-COMMON、CFG-CLAUDE、CFG-PI、CFG-KIMI、CFG-DSH、CLI、DOCTOR、MOD、PKG、NFR、RED、NEG；T2 覆盖 SMOKE、COMPAT、DOC；T3 可选 nightly，不设发布门槛。
- 关键测试组：
  - AUTH：Login 的有效 / 无效 / 过期 key、网络失败、402 / 403 / 429、覆盖确认、`--no-verify`、`--key-stdin`、env 优先级、Logout、Status、掩码、权限、损坏文件、并发写。
  - URL：规范化、优先级、Active 切换、Harness Base URL 形态、HTTP 策略。
  - CFG-COMMON：原子写、备份、锁、symlink、解析失败、合并范围、密钥边界、dry-run、`--force` / `--yes`、Drift、Uninstall、manifest 丢失、Shadowing、爆炸半径。
  - CFG-CLAUDE：Overlay 生成、`--settings` Launch、四 Slot、兼容开关、Shadowing、版本、`/v1/messages` 提示与 Verify。
  - CFG-PI：`models.json` JSONC 保留、Provider entry、5 模型、默认值、`auth.json` Shadowing、tool loop、版本。
  - CFG-KIMI：`config.toml` TOML 保留、Provider entry、5 alias、`max_output_size`、字面量 key、默认值、tool loop、版本。
  - CLI：命令树、首次引导、确认矩阵、JSON、退出码、`--` 透传、402、Status / Uninstall、英文输出。
  - DOCTOR：每个 check id 的 `pass/warn/fail/skip`、0/1/2 退出码、`--json` 形状、`--harness` 过滤、`--network` 免费边界、`--verify` 的单请求与错误映射、preflight 阻塞矩阵。
  - MOD：静态映射、Slot、context / max output、覆盖优先级、模型存在性校验、无静默回退。
  - PKG：四 target、资产命名、`install.sh` 正负例、release workflow、CHANGELOG / ancestor 失败、CI / 供应链。
  - NFR：启动延迟、二进制大小、无遥测、日志脱敏。
  - NEG：Codex / OpenCode / `env` / `--project` / `--fix` / `--lang` / Windows / 无 pro 改动。
- T1 使用 local mock HTTP server 断言 request line、headers、body、stream 形状；使用 fake Harness 断言 `--settings`、`--provider/--model`、`-m`、注入的 `TOKENCAMP_API_KEY` 与 `ANTHROPIC_AUTH_TOKEN`、`exec` 退出码。T2 使用真实 Harness + 真实 tokencamp API key，从干净临时 Home 开始，按 #13 的 SMOKE 流程执行 `tcamp login` → `tcamp <harness> --no-launch` → `tcamp <harness> -- -p '...'`，记录 Harness 版本、掩码 key、request id 和成本。
- 每个 T1 行必须在 `ubuntu-latest` + `macos-15` 全绿（`macos-14` runner 无法分配，见 §8）；T2 的 Pi / Kimi 真实 Smoke、真实 Harness 兼容和文档清单必须完成；没有 open 的 P0/P1；发布经理在 `RELEASE-CHECKLIST.md` 签字。Claude Code live Smoke 是 deferred：触发条件是 ops 在目标环境添加 `provider_type: anthropic` deployment（`deepseek/deepseek-v4.1-flash` 或 `deepseek/deepseek-v4-pro`，base URL `https://api.deepseek.com/anthropic`），owner 是发布经理 / ops；未补测不阻塞 v1。
- 验收分两层：规格完成 = 决策集完整、可执行、无未决设计问题、#13 矩阵原样可复制；实现发布 = T1 全绿、T2 完成、文档清单通过、无 P0/P1、签字。`SPEC.md` 由实现 effort 第一步汇编，不在本规格的交付物内。

## Out of Scope

- 修改 tokencamp-pro 的网关、计费、目录 API；v1 纯客户端。Codex 未来若支持，需要 tokencamp-pro 改 `/v1/responses`，作为独立 effort。
- 做代理、网关或路由：`tcamp` 只写配置，不转发流量；包括 Codex 的 Responses → Chat 本地 shim。
- 服务端 API key 管理（创建、吊销、额度）；用户在 Portal 操作。
- 浏览器 / 设备码登录、OAuth 拿 API key。
- 用量追踪、桌面 / 工具栏、全局 Provider entry 切换、GUI。
- 模型感知优化（tool search、系统提示词、按模型调参）。
- Windows、Homebrew、自动更新。
- 团队 / 组织级 profile 与共享配置；个人多账号 / 命名 profile；OS keyring / Keychain。
- 让直接运行 `claude` / `pi` / `kimi` 也带上 tokencamp 配置；v1 只支持 `tcamp <harness>` Launch。
- 运行中 Harness 的热轮换；v1 需重启，Portal 吊销是立即止损。
- OpenCode（用户暂缓）；未来恢复另开 effort。
- Codex v1 支持：`codex` 不进命令树；`tcamp codex` exit 2、不写配置、指向 README；Doctor 不检测 Codex。未来若做，需 tokencamp-pro 改协议子集，另案 ADR，作为独立 effort。
- Cursor、Cline、Aider 等其他 Harness。
- tokencamp-www 文档站页面改动。
- 工具包的后续 Tool 与品牌 / 商业策略。
- `tcamp env` 这类给任意 OpenAI / Anthropic 兼容客户端打印环境变量的通用逃生口。
- 项目级（repo 内）配置与 `--project`。
- `--fix` 自动修复、`--lang` / i18n、shell completion、man page。
- 发布到 crates.io / npm；Developer ID 签名 / 公证；Windows 产物。

## Further Notes

- Canonical 来源：v1 为 map #1、已关闭的 child tickets #2–#16（#3 OpenCode 已移出范围）、#13 的验收契约与 121 行测试矩阵；`v0.3.0` dsh（experimental）为 [#52](https://github.com/0xnicholas/tokencamp-tools/issues/52)、map [#37](https://github.com/0xnicholas/tokencamp-tools/issues/37)、交接评论 [#43](https://github.com/0xnicholas/tokencamp-tools/issues/43)（决议：条件 GO）及已关闭 tickets #38–#44、#50、#51。本文件是这些决策的汇编，不新增设计取舍；实现时不需要再问设计问题。
- 领域词汇以仓库根 `GLOSSARY.md` 为准：Toolkit / Tool / tcamp、Harness / Experimental / Adapter / Provider entry、Base URL / Connection / Active connection / Credential / API key、Login / Logout、Config target / Desired state / Managed entry / Overlay / Harness profile / Ownership manifest、Conflict / Adopt / Drift / Shadowing、Configure / Launch、Auth probe / Verify / Doctor / Smoke / Verified version / Core path & Non-core capability / Reasoning replay / Thinking-disabled tool loop、Slot / Model mapping / Catalog model / Model reference。平台词汇按 tokencamp-pro 的 `CONTEXT.md` 原样复用。
- 已确认的平台事实：tokencamp 的 `/v1` 只认 `Authorization: Bearer`；OAuth token 不能调 `/v1`；`GET /v1/models` 公开只读，不能校验 key；`GET /v1/generation/{id}` 可用作免费 Auth probe；`/v1/messages` 只服务有 `provider_type: anthropic` deployment 的模型，当前生产 / 预发无可查部署、本地 dev 0 个 Anthropic deployment；`/v1/responses` 是 stateless 子集，拒绝 `include`（含空数组）与 `function_call` / `function_call_output` 回放。
- 已确认的 Harness 事实：Claude Code `2.1.316` 的 `ANTHROPIC_BASE_URL` 要 origin、`ANTHROPIC_AUTH_TOKEN` 发 Bearer、`ANTHROPIC_API_KEY` 发 `x-api-key`；自定义 Base URL 默认开启 tool search，未知模型默认 adaptive thinking；Pi `1.4.0` 的 `models.json` 是 JSONC，`openai-completions` 走 chat completions，`openai-responses` 的 tool loop 第二轮会 400；Kimi Code `2.1.1` 的 `type = "openai"` 走 Bearer + chat completions，`type = "anthropic"` 发 `x-api-key`，`max_output_size` 必须设小值避免 context 闸门。
- Deferred 项（均写明触发条件与 owner）：
  - Claude Code live Smoke：触发条件 = ops 在目标环境添加 `provider_type: anthropic` deployment；owner = 发布经理 / ops；未补测不阻塞 v1。
  - `SPEC.md` 汇编：实现 effort 第一步，原样复制本 issue 与 #13 矩阵；owner = 实现者。
  - T3 nightly 与真实 key 的额外 Smoke：可选，不设发布门槛；owner = 发布经理。
- 已知风险：Claude Code / Pi / Kimi Code 版本迭代快，版本地板和字段可能漂移；tokencamp 生产 / 预发 Base URL 仍标 provisional；模型目录与 deployment 可能变化；静态 curated 表需要随发版维护；macOS 无 Developer ID，v1 不签名不公证；PR CI 没有 Intel macOS runner；`x86_64-apple-darwin` 在 release workflow 的 `macos-15-intel` runner 上构建并做 `--version` Smoke。
- 实现顺序建议：先按 #13 汇编 `SPEC.md`，再搭 Cargo 骨架与 `install.sh` / release workflow，然后实现 Credential 与 Config 引擎（原子写、manifest、合并、Shadowing），再实现三个 Adapter 与 Model mapping，接着 CLI / Doctor / preflight，最后按 121 行矩阵补 T1、执行 T2、写 README 英文与 `README.zh-CN.md`。
- **`v0.3.0`（dsh）已知限制清单**（写进 release note 与 docs Known limitations，#52 §17）：
  1. **Thinking: unverified.** `"Thinking is unverified through tokencamp: keep Effort at Off."` tokencamp 目前不往返 `reasoning_content`；单轮证据显示请求被接受，replay 行为未验证；待 tokencamp-pro 发布该字段后重评。
  2. **`tokencamp/auto`: unverified.** 本地网关在路由选择返回 `502 upstream_error`（非 dsh 故障）；为目录一致性保留在 6 模型列表中。
  3. **Vision: untested.**
  4. **生产 Base URL 未验证**：E2E 走本地网关；契约默认 `https://api.tokencamp.com/v1` 随实现 effort 首次真实使用时确认。
  5. **dsh 无 `--model` 命令行开关**：模型切换只有 UI picker 或 tcamp 重写 patch。
  6. **`tokencamp/auto` 未声明 `reasoningEfforts`**：auto 会话选 Effort = High 会被客户端拒（`UNSUPPORTED_REASONING_EFFORT`），写进 troubleshooting。
  7. **Verified version 白名单 provisional**：`0.2.2-rc.1` 目前仅 dsh 侧证据。
  8. 仅 Web UI 的 Harness profile；symlink 的 Harness profile 目录本版不支持；`--patch` 透传运行时未验证。
  9. Pi 上 v4.1-flash 的 tool loop 真实证据随 SMOKE-01（#46）；SMOKE-01 通过前，release note 不宣称“Pi 上 v4.1-flash 的 tool loop 已验证”。
- **`v0.3.0` 实现期确认项**（非设计问题，实现时确认并记入 PR，#52 §17）：(a) 最终 patch（`reasoning: off`）下 High / Max 的实际可选性与 warn 行为（SMOKE-04 增项）；(b) 白名单复核时是否顺带验证 rc.5 / latest；(c) `network.verify` 在仅过滤 `--harness dsh` 下的模型取值（默认 `deepseek/deepseek-v4.1-flash`）；(d) `--dry-run --json` 在 `changes[]` 标记骨架将由 dsh 创建的字段名；(e) 本地 YAML 读取依赖选型（过 `deny.toml` 与 15 MiB 体积门禁）。
- 文档语言：代码、标识符、commit 用 English；内部设计文档中文；CLI 人类输出 English；README 英文 + `README.zh-CN.md`；docs 站为用户面向事实的唯一权威。


# Part II — v1 验收契约与测试矩阵（#13）

## 结论：v1 验收契约

本 ticket 把「v1 规格完成」与「实现发布」分开验收：

- **规格完成（本 map 关闭条件）**：决策集完整、可执行、无 TBD；测试矩阵是实现 effort 的发布契约，不在本 map 执行。
- **实现发布（后续 effort）**：T1 自动化全绿、T2 手动 smoke/兼容/文档通过、无 P0/P1，发布经理签字。

Canonical spec = map + 已关闭 ticket + 本 comment；`SPEC.md` 由实现 effort 的第一步按本 comment 的目录汇编，不另开 wayfinder ticket。
### 2. v1 发布完成条件

- T1 在 `ubuntu-latest` + `macos-15` 全绿（`macos-14` runner 无法分配，见 §8）。
- T2 的 Pi/Kimi 真实 smoke 与真实 harness 版本兼容性全部完成。
- README 英文 + `README.zh-CN.md` 作为 docs 入口通过 `tests/docs.rs`；docs 权威页（Start / CLI reference / Security and limitations）文档清单通过。
- 没有 open 的 P0/P1 缺陷。
- 由切 tag 的发布经理在 `RELEASE-CHECKLIST.md` 上签字，不设独立 QA 角色。

### 3. 验收清单

- [ ] **AUTH**：登录、凭据、logout、status、key 脱敏全部通过（AUTH-01..18）。
- [ ] **URL**：base URL 规范化、优先级、active 切换全部通过（URL-01..04）。
- [ ] **CFG-COMMON**：原子写、备份、锁、symlink、所有权、drift、shadowing、uninstall 全部通过（CFG-C-01..14）。
- [ ] **CFG-CLAUDE**：overlay、四槽位、启动、遮蔽检测、deferred smoke 提示通过（CFG-CL-01..08）。
- [ ] **CFG-PI**：models.json、JSONC 保留、provider/model 契约、tool loop 通过（CFG-PI-01..08）。
- [ ] **CFG-KIMI**：config.toml、TOML 保留、alias、max_output、tool loop 通过（CFG-KIMI-01..07）。
- [ ] **CLI**：命令树、首次引导、确认矩阵、JSON、退出码、uninstall、status 通过（CLI-01..14）。
- [ ] **DOCTOR**：所有 check id 的 pass/warn/fail/skip、退出码、JSON、preflight 通过（DR-01..12）。
- [ ] **MOD**：静态映射、槽位、context/max output、覆盖优先级、模型校验通过（MOD-01..06）。
- [ ] **PKG**：四 target、资产、install.sh、release workflow、CI/供应链通过（PKG-01..08）。
- [ ] **NFR**：启动延迟、二进制大小、无遥测、日志脱敏通过（NFR-01..04）。
- [ ] **NEG**：Codex/OpenCode/env/Windows/pro 改动等负向边界通过（NEG-01..04）。
- [ ] **SMOKE / COMPAT / DOC**：T2 手动项完成并签字（SMOKE-01..03、COMPAT-01..04、DOC-01..07；DOC 审查 README 入口 + docs 权威页）。

`v0.3.0`（dsh，experimental，#52 / #53 新增）：

- [ ] **CFG-DSH**：Harness profile 骨架、两条 Managed entry、provider patch、冲突/Adopt、语义 Drift、布局回退、备份/锁、dry-run 与 Shadowing 全部通过（CFG-DSH-01..18）。
- [ ] **CLI（dsh 增项）**：命令面/护栏/Launch/experimental 提示、TTY 首次引导、Status（`Stability` 列与 JSON `experimental`）、Uninstall（默认只摘 entry 与 `--force` 删 Harness profile 守卫）全部通过（CLI-15..19）。
- [ ] **DOCTOR（dsh 增项）**：preflight 顺序/Node 门禁/Verified version、离线 7 项四态检查/过滤/board/JSON/只读、`--network` 与 `--verify` 全部通过（DR-13..15）。
- [ ] **MOD / PKG / RED（dsh 增项）**：dsh 6 模型映射与 `--model` 校验（MOD-07）、门禁脚本 `DSH_HOME` / 依赖 / 文档测试 D1–D6（PKG-09）、产物脱敏 / YAML 字面量 `apiKey` 打码 / 遮蔽脱敏（RED-01..03）全部通过。
- [ ] **T2（dsh）**：COMPAT-05、SMOKE-04（核心路径全过，不允许 `accepted as blocked`）、DOC-08（docs 站硬门禁）完成并由发布经理签字。

### 4. 测试矩阵说明

- **T1（PR + release 必过）**：确定性自动化测试；local mock HTTP、fake harness、临时 HOME/XDG；不依赖真实网络或真实 harness。
- **T2（release 必过）**：发布前手动；真实 harness + 真实 tokencamp key + 文档审查。
- **T3（可选）**：nightly 或不设门槛；失败不阻塞发布，但记录。

矩阵列：`ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate`。

证据约定：

- T1 evidence 写测试文件组（实现时落到 `tests/`）。`CFG-C-01..14` 与 `CLI-05` / `CLI-08` 的 Evidence 列保留 #13 的占位文件名；实现后的覆盖分布在 `tests/config_claude.rs`、`tests/config_pi.rs`、`tests/config_kimi.rs`、`tests/cli.rs`、`tests/doctor_json.rs`、`tests/auth.rs`、`tests/status.rs` 等，逐行映射见 `RELEASE-CHECKLIST.md` 的 Known deviations。
- T2 evidence 写进仓库根 `RELEASE-CHECKLIST.md`，列：`ID | Date | OS/arch | Harness version | Key (masked) | Result | Request ID | Notes`；DOC-01..07 的 README 入口部分另由 `tests/docs.rs` 机器断言。
- 矩阵 canonical 在本 comment；`SPEC.md` 汇编时原样复制。AUTH-15、NFR-04、PKG-08 与 DOC-01..07 由 [#35](https://github.com/0xnicholas/tokencamp-tools/issues/35) 在 #34 README docs 入口化后修订：AUTH-15 / NFR-04 对齐 §2 的“输出脱敏 + 备份保留原文件字节”两层 API key 规则；PKG-08 与 DOC 的审查对象为 README 入口 + docs 权威页；其余行保持 #13 原文。
- `v0.3.0`（dsh，experimental）按 [#52](https://github.com/0xnicholas/tokencamp-tools/issues/52) / [#53](https://github.com/0xnicholas/tokencamp-tools/issues/53) 追加 34 行（31 行 T1 + 3 行 T2），不改写既有 v0.1.0 121 行与既有“五个模型”行（`CFG-PI-03 / 08`、`CFG-KIMI-02 / 07`、`MOD-01 / 04 / 06`、`DR-09`；catalog 的“5 → 6”修订归 #55）。新增编号规则：`CFG-DSH-01..17`（dsh Adapter 契约）+ `CFG-DSH-18`（dsh Shadowing，沿用 `CFG-CL-05` / `CFG-PI-06` 先例）；`CLI-15..19`（CLI/Launch、TTY、Status、Uninstall 默认与 `--force`）；`DR-13..15`（dsh preflight、离线 doctor 与联网 doctor）；`MOD-07`（dsh 模型映射）；`PKG-09`（发布门禁脚本 `DSH_HOME`、YAML 依赖与文档测试 D1–D6）；`RED-01..03`（dsh 产物、YAML 字面量 `apiKey` 与遮蔽脱敏）；T2 的 `SMOKE-04`、`COMPAT-05`、`DOC-08`。

### 5. 测试矩阵

#### AUTH — 登录、凭据、logout、status

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| AUTH-01 | T1 | Login | clean HOME/XDG；mock 返回 404 `generation_not_found`；`$KEY` 有效 | `printf '%s' "$KEY" \| tcamp login --key-stdin` | exit 0；保存；目录 0700、文件 0600；JSON `ok:true`；key 掩码 | `tests/auth.rs` | PR+rel |
| AUTH-02 | T1 | Login | mock probe 200 | 同上 | exit 0；保存；`verified_at` 写入 | `tests/auth.rs` | PR+rel |
| AUTH-03 | T1 | Login | mock 401 `authentication` | 同上 | 不保存；exit 1；提示 `<portal>/keys`；TTY 可重试一次；无完整 key | `tests/auth.rs` | PR+rel |
| AUTH-04 | T1 | Login | mock 402/403/429；mock 5xx/网络超时/意外 404 | 同上 | 402/403/429：保存、exit 0、warning code；5xx/网络/意外 404：不保存、exit 1、提示 `--no-verify` | `tests/auth.rs` | PR+rel |
| AUTH-05 | T1 | Login | `--no-verify` | `tcamp login --key-stdin --no-verify` | 0 网络请求；保存；`verified_at` 缺失；exit 0 | `tests/auth.rs` | PR+rel |
| AUTH-06 | T1 | Login | `--verify`；mock probe + chat | `tcamp login --key-stdin --verify` | 额外一次最小 chat：`model:"auto"`、`max_tokens:1`、`stream:false`；401 不保存；402 保存并 warning | `tests/auth.rs` | PR+rel |
| AUTH-07 | T1 | Login UX | TTY / 非 TTY；env 有/无 key | 分别运行 login | TTY 隐藏输入、401 重试一次；非 TTY 无 `--key-stdin`/env exit 2 `missing_key`；非 TTY env 打印来源；TTY env 仍提示输入 | `tests/auth_tty.rs` | PR+rel |
| AUTH-08 | T1 | Credential priority | `TOKENCAMP_API_KEY` + 文件 key 同时存在 | `status --json` | env 覆盖文件；env 不落盘；`key.source="env"` | `tests/auth.rs` | PR+rel |
| AUTH-09 | T1 | Overwrite | 同 base URL 已有 key | 非 TTY 无 `--force`；再 `--force`；TTY 确认 yes/no | 无 force exit 2；force 覆盖并更新 `created_at`、清空 `verified_at`；TTY yes 覆盖，no 不写且 exit 0 | `tests/auth.rs` | PR+rel |
| AUTH-10 | T1 | Key shape | 非 `sk-`+32；空值/控制字符；`--key` 字面量 | 分别 login | 形状异常只 warning 仍可保存；空/控制字符 exit 2；`--key` 不存在 | `tests/auth.rs` | PR+rel |
| AUTH-11 | T1 | Corrupt/symlink | 损坏 TOML；`version` 不支持；credential symlink；file 0644 | login / doctor | 损坏/版本 exit 2 打印路径不覆盖；symlink 拒绝；0644 doctor `fail` | `tests/auth.rs`、`tests/doctor.rs` | PR+rel |
| AUTH-12 | T1 | Atomic/concurrency | 并发 login；模拟 rename 失败 | 两进程同时写；注入 rename 失败 | 原子写；last-writer-wins 不损坏；rename 失败原文件不动、临时文件清理、exit 1 | `tests/auth.rs` | PR+rel |
| AUTH-13 | T1 | Logout | active connection；`--base-url` 指定；`--all` | `tcamp logout ...` | 删当前/指定/全部；active 清空，不自动切；不碰 harness 配置；提示运行中 harness 仍持旧 key、Portal 吊销立即生效 | `tests/auth.rs` | PR+rel |
| AUTH-14 | T1 | Status | 有 key、harness 已配置 | `tcamp status` / `--json` | 显示 active base URL、掩码 key、source、`verified_at`、存储路径、harness installed/configured/target/conflict；无完整 key | `tests/status.rs` | PR+rel |
| AUTH-15 | T1 | Redaction | 固定 sentinel key；覆盖所有命令/错误/diff/备份 | 全命令扫描 stdout/stderr/JSON/备份 | sentinel key 不出现在 stdout/stderr/JSON/diff；备份扫描只确认 `tcamp` 保存的 API key 不进入备份，用户预置的字面量 API key 可留在 `0600` 备份；`request_id` 只在 JSON 或 `-v`；无栈/原始响应体 | `tests/redaction.rs` | PR+rel |
| AUTH-16 | T1 | Portal hint | 官方云 401；自托管 401 | login | 官方云给 `https://tokencamp.com/keys`；自托管只打印 base URL，不猜路径 | `tests/auth.rs` | PR+rel |
| AUTH-17 | T1 | Paths | 自定义 `XDG_CONFIG_HOME`；未设置 | login | 凭据在 `$XDG_CONFIG_HOME/tokencamp/credentials.toml`；fallback `~/.config/tokencamp/`；0700/0600 | `tests/auth.rs` | PR+rel |
| AUTH-18 | T1 | HTTP policy | 公网 `http://`；loopback/RFC1918/link-local `http://`；https | login/status | 公网明文拒绝 exit 2；内网/本地 HTTP 允许并 warning；HTTPS 允许 | `tests/url.rs` | PR+rel |

#### URL — base URL 与 connection

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| URL-01 | T1 | Normalize | `https://host/v1/`、`https://host/prefix/v1`、尾部斜杠 | login/status | 存为不带 `/v1` 的 root：`https://host`、`https://host/prefix`；尾斜杠去掉 | `tests/url.rs` | PR+rel |
| URL-02 | T1 | Precedence | `--base-url`、`TOKENCAMP_BASE_URL`、active、默认同时存在 | login/status | `--base-url` > env > active > `https://api.tokencamp.com` | `tests/url.rs` | PR+rel |
| URL-03 | T1 | Active | 两个 base URL；login 成功；logout active | 切换 active | 一 base URL 一 key；login 成功设为 active；logout active 清空、不自动切；非 active logout 不影响 active | `tests/url.rs` | PR+rel |
| URL-04 | T1 | Harness base | Claude / Pi / Kimi configure | 检查写入值 | Claude `ANTHROPIC_BASE_URL` 用 root；Pi `baseUrl`/Kimi `base_url` 用 `<root>/v1`；非法 URL exit 2 | `tests/config_claude.rs`、`tests/config_pi.rs`、`tests/config_kimi.rs` | PR+rel |

#### CFG-COMMON — 配置写入通用契约

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CFG-C-01 | T1 | Paths/permissions | clean HOME/XDG；已有 0644 配置 | configure | 新目录 0700、新文件 0600；已有文件保留 mode；state/backup 在 `$XDG_STATE_HOME/tokencamp/`，fallback `~/.local/state/tokencamp/` | `tests/config_common.rs` | PR+rel |
| CFG-C-02 | T1 | Atomic write | 模拟 rename 失败 | configure | 原文件不动；临时文件清理；exit 1 | `tests/config_common.rs` | PR+rel |
| CFG-C-03 | T1 | Backup/rollback | 已有配置；模拟 manifest 写失败；模拟回滚失败 | configure | 改动前写时间戳备份（0600，保留 3 份）；manifest 记录；manifest 失败回滚；回滚失败 exit 2 并打印两个路径 | `tests/config_common.rs` | PR+rel |
| CFG-C-04 | T1 | Lock | 两进程同时 configure；持锁超过 5s | configure | flock 5s 超时；拿到锁后重读 hash；读后被改重试一次；仍冲突 exit 1 | `tests/config_common.rs` | PR+rel |
| CFG-C-05 | T1 | Symlink | 配置为 symlink；broken symlink；非普通文件 | configure | 解析最终目标、目标目录原子写、保留链接；broken/非普通拒绝 | `tests/config_common.rs` | PR+rel |
| CFG-C-06 | T1 | Parse failure | 损坏 JSON/JSONC/TOML；结构不合法 | configure / `--dry-run` | exit 2；打印路径+行列号；不写、不备份 | `tests/config_common.rs` | PR+rel |
| CFG-C-07 | T1 | Merge scope | 已有未知字段、注释、键序、缩进、换行风格 | configure | 只改受管条目；未知字段/注释/顺序保留；不格式化整文件、不排序、不删用户内容；新文件 LF | `tests/config_common.rs` | PR+rel |
| CFG-C-08 | T1 | Secret boundary | 已有字面量 key；正常 configure | configure/uninstall | 配置不落 key；Pi 用 `$TOKENCAMP_API_KEY`；Kimi 用 `api_key_env`；Claude overlay 不含 token；字面量 key 当冲突、备份 0600、需 `--force`、永不打印 | `tests/config_common.rs` | PR+rel |
| CFG-C-09 | T1 | Dry-run | clean/existing；`--dry-run`；`--dry-run --json` | `tcamp <harness> --dry-run` | 不建目录、不拿锁、不写备份/状态；stdout unified diff；stderr `no files written`；secret 打码；解析失败 exit 2，否则 0；JSON `changes[]` | `tests/cli.rs` | PR+rel |
| CFG-C-10 | T1 | Force/yes | unowned 条目；非 TTY 冲突；TTY 确认 | configure/uninstall | `--force` 只覆盖 unowned/确认，不跳过解析/校验/原子写/备份；`--yes` 只答 TTY 确认，不能替代 force；非 TTY 冲突无 force exit 2 | `tests/config_common.rs` | PR+rel |
| CFG-C-11 | T1 | Drift/uninstall | 用户改受管字段；tcamp 创建的条目未改；改过；`--force` | configure/uninstall | drift warning 但仍覆盖；uninstall 只删 tcamp 创建且仍等于 last-written 的条目；改过的留着并 warning；force 才删；文件语义为空时删除；凭据/备份/二进制不动 | `tests/config_common.rs` | PR+rel |
| CFG-C-12 | T1 | Shadowing | Claude 用户/项目/ managed token/apiKeyHelper；Pi auth.json；Kimi 字面量 key | configure/launch | Claude 可读冲突拒绝启动，managed 不可读 warning；Pi `tokencamp`/损坏拒绝；Kimi owned 字面量备份移除，unowned 冲突；`--force` 不能绕过；值永不打印 | `tests/shadowing.rs` | PR+rel |
| CFG-C-13 | T1 | Manifest missing | 删 `managed.toml`；Claude overlay 有 `_tcamp`；Pi/Kimi 有条目 | configure/uninstall | Claude 可靠 marker 清理；Pi/Kimi 不自动动，要求 `--force` 或手工；manifest schema/版本不支持 exit 2 | `tests/config_common.rs` | PR+rel |
| CFG-C-14 | T1 | Blast radius | 任意 configure/uninstall | 检查文件系统 | 不写 shell profile、不生成 wrapper、不做项目级；uninstall 跨 harness 尽力执行、汇总失败 exit 1；备份路径打印 | `tests/config_common.rs` | PR+rel |

#### CFG-CLAUDE — Claude Code adapter

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CFG-CL-01 | T1 | Overlay | clean HOME；已有 overlay | `tcamp claude --no-launch` | 写 `$XDG_CONFIG_HOME/tokencamp/harnesses/claude/settings.json`；严格 JSON、2 空格、末尾换行、键序 `$schema`→`_tcamp`→`env`；相同 desired state 不写；变化前备份 | `tests/config_claude.rs` | PR+rel |
| CFG-CL-02 | T1 | Env | configure | 检查 overlay `env` | `ANTHROPIC_BASE_URL`=root；`ANTHROPIC_AUTH_TOKEN` 不落文件；`ANTHROPIC_API_KEY=""`；`ANTHROPIC_MODEL` + 四个 `ANTHROPIC_DEFAULT_*_MODEL`；`ENABLE_TOOL_SEARCH=false`；`CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS=1`；`MAX_THINKING_TOKENS=0`；`CLAUDE_CODE_MAX_CONTEXT_TOKENS`=1048576 或已知更小窗口；`CLAUDE_CODE_MAX_OUTPUT_TOKENS=32768` | `tests/config_claude.rs` | PR+rel |
| CFG-CL-03 | T1 | Launch | 已配置；fake `claude` | `tcamp claude --no-launch` / launch | 启动传 `--settings <overlay>`；不修改 `$CLAUDE_CONFIG_DIR/settings.json`（默认 `~/.claude/settings.json`）；`CLAUDE_CONFIG_DIR` 用于遮蔽检查 | `tests/config_claude.rs` | PR+rel |
| CFG-CL-04 | T1 | Ownership | overlay 缺 `_tcamp`/版本不匹配；用户改过；uninstall | configure/uninstall | 冲突 exit 2；`--force` 先备份再接管；uninstall 只删未改的 overlay，改过留着 warning，force 才删 | `tests/config_claude.rs` | PR+rel |
| CFG-CL-05 | T1 | Shadowing | 用户/项目/local/managed settings 有 token 或 `apiKeyHelper`；managed 不可读 | launch | 可读冲突拒绝启动并打印路径+键名；managed 不可读 warning 并继续；`--force` 不能绕过；值不打印 | `tests/shadowing.rs` | PR+rel |
| CFG-CL-06 | T1 | Binary/version | fake `claude` 不在 PATH；版本 2.1.303 / 2.1.304 | launch / doctor | 未安装：不带 `--no-launch` exit 2 给安装链接；`--no-launch` 写配置 exit 0；doctor 未安装 warn；低于 2.1.304 doctor warn 但启动继续 | `tests/config_claude.rs`、`tests/doctor.rs` | PR+rel |
| CFG-CL-07 | T1 | Messages/deferred | 无 anthropic deployment；`doctor --verify --harness claude` | launch / doctor | `tcamp claude` exec 前 stderr 一行 `/v1/messages capability unverified; requires an anthropic deployment; run tcamp doctor --harness claude`，不阻断；doctor 默认 `warn`；verify 发一次 `/v1/messages`，404 `model_not_found` 给 deployment hint；401/402/400/404/5xx/网络 fail，403/429 warn | `tests/config_claude.rs`、`tests/doctor.rs` | PR+rel |
| CFG-CL-08 | T1 | Models/flags | `--model` canonical / `auto` / `@preset/...` / `~family-latest` | `tcamp claude --model ...` | 只覆盖主模型；opus/sonnet/haiku/fable 不变；配置不变；非法值 exit 2 并列出可用 id；不写 `modelPicker`、`ANTHROPIC_CUSTOM_MODEL_OPTION`、`ANTHROPIC_SMALL_FAST_MODEL`、capabilities | `tests/config_claude.rs` | PR+rel |

#### CFG-PI — Pi adapter

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CFG-PI-01 | T1 | File/path | clean HOME；`PI_CODING_AGENT_DIR` 设置/未设置 | `tcamp pi --no-launch` | 写 `$PI_CODING_AGENT_DIR/models.json`（fallback `~/.pi/agent/models.json`）；新文件含 `$schema` + `providers`；不写项目级 models.json | `tests/config_pi.rs` | PR+rel |
| CFG-PI-02 | T1 | Provider | configure | 检查 `providers.tokencamp` | `name:"tokencamp"`；`baseUrl:"<root>/v1"`；`api:"openai-completions"`；`apiKey:"$TOKENCAMP_API_KEY"`；`compat.maxTokensField:"max_tokens"`、`supportsDeveloperRole:false`、`supportsStore:false`、`supportsReasoningEffort:false` | `tests/config_pi.rs` | PR+rel |
| CFG-PI-03 | T1 | Models/defaults | clean；已有 defaultProvider/defaultModel | configure | 6 个模型 `zhipu/glm-5.3`、`deepseek/deepseek-v4-pro`、`zhipu/glm-5.3-flash`、`kimi/kimi-k2.7-code`、`tokencamp/auto`、`deepseek/deepseek-v4.1-flash`（仅该项 `input` 含 `image` 且带 `samplingParams: {"thinking":{"type":"disabled"}}`）；含 id/name/input/contextWindow/maxTokens/compat；不写 cost；已有 models.json 只追加 v4.1-flash；default 仅在缺失/为空时补 | `tests/config_pi.rs` | PR+rel |
| CFG-PI-04 | T1 | JSONC preserve | 已有 `//` 注释、trailing comma、未知字段、键序、空白 | configure | 保留注释/trailing comma/键序/空白/缩进；只 upsert；新条目追加；已有文件不强行补 `$schema`；无法保留注释 abort exit 2，`--force` 也不重写 | `tests/config_pi.rs` | PR+rel |
| CFG-PI-05 | T1 | Ownership | 已有非 tcamp `providers.tokencamp`；manifest 丢失；drift；uninstall | configure/uninstall | unowned 冲突 exit 2；`--force` 备份+adopt、保留未知字段；manifest 记录 ownership/model ids/hash/备份；drift warning 但覆盖；uninstall 语义同 CFG-C-11 | `tests/config_pi.rs` | PR+rel |
| CFG-PI-06 | T1 | Shadowing | `auth.json` 含 `tokencamp`；损坏；正常 | launch | 含 `tokencamp` 拒绝并提示删条目/切换登录；损坏拒绝；不读值、不打印、不改 `auth.json` | `tests/shadowing.rs` | PR+rel |
| CFG-PI-07 | T1 | Binary/version | fake `pi` 缺失；版本 1.3.x / 1.4.0 | launch / doctor | 未安装：不带 `--no-launch` exit 2；`--no-launch` 写配置 exit 0；doctor 未安装 warn；低于 1.4.0 warn，启动继续 | `tests/config_pi.rs`、`tests/doctor.rs` | PR+rel |
| CFG-PI-08 | T1 | Models/tool loop | 6 个暴露模型；local mock chat + tool loop | `tcamp pi --model ...`；mock 两轮 | 只接受 6 个模型/alias（含 `deepseek/deepseek-v4.1-flash` 与 alias `deepseek-v4.1-flash`）；非法 exit 2（含 catalog 没有的 `deepseek-flash`）；写 `openai-completions` 不写 `openai-responses`；`assistant.tool_calls` + `role:"tool"` 两轮成功 | `tests/config_pi.rs`、`tests/mock_pi.rs` | PR+rel |

#### CFG-KIMI — Kimi Code adapter

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CFG-KIMI-01 | T1 | File/provider | clean HOME；`KIMI_CODE_HOME` 设置/未设置 | `tcamp kimi --no-launch` | 写 `$KIMI_CODE_HOME/config.toml`（fallback `~/.kimi-code/config.toml`）；`[providers.tokencamp]`：`type:"openai"`、`base_url:"<root>/v1"`、`api_key_env:"TOKENCAMP_API_KEY"` | `tests/config_kimi.rs` | PR+rel |
| CFG-KIMI-02 | T1 | Models | clean；已有 `default_model` | configure | 5 个 alias `tokencamp/glm-5.3`、`tokencamp/deepseek-v4-pro`、`tokencamp/glm-5.3-flash`、`tokencamp/kimi-k2.7-code`、`tokencamp/auto`；`provider:"tokencamp"`、canonical model、`max_context_size`、`max_output_size=8192`；default 仅在缺失/为空时写 | `tests/config_kimi.rs` | PR+rel |
| CFG-KIMI-03 | T1 | TOML preserve | 已有注释、空行、其他表、未知字段 | configure | `toml_edit` 保留注释/空行/表顺序；只 upsert；新表追加末尾；未知字段保留；不写 `default_model` 已有值；不加标记注释 | `tests/config_kimi.rs` | PR+rel |
| CFG-KIMI-04 | T1 | Literal key | owned/unowned `api_key` 字面量 | configure | owned：备份并移除，改 `api_key_env`；unowned：冲突 exit 2，`--force` 才接管；值永不打印 | `tests/config_kimi.rs` | PR+rel |
| CFG-KIMI-05 | T1 | Ownership | 非 tcamp provider/alias；manifest 丢失；drift；uninstall | configure/uninstall | unowned 冲突 exit 2；force 备份+adopt；manifest 记录；drift warning 但覆盖；uninstall 同 CFG-C-11 | `tests/config_kimi.rs` | PR+rel |
| CFG-KIMI-06 | T1 | Binary/version | fake `kimi` 缺失；版本 2.1.0 / 2.1.1 | launch / doctor | 未安装：不带 `--no-launch` exit 2；`--no-launch` 写配置 exit 0；doctor 未安装 warn；低于 2.1.1 warn，启动继续；launch 用 `-m <alias>` | `tests/config_kimi.rs`、`tests/doctor.rs` | PR+rel |
| CFG-KIMI-07 | T1 | Models/tool loop | 5 个 alias；local mock chat/tool loop | `tcamp kimi --model ...`；mock 两轮 | 只接受 5 个 alias/canonical；非法 exit 2；`type=openai` 走 `/v1/chat/completions`；tool loop 成功；不使用 `type=anthropic` | `tests/config_kimi.rs`、`tests/mock_kimi.rs` | PR+rel |

#### CFG-DSH — DeepSeek Harness (dsh) adapter

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CFG-DSH-01 | T1 | Skeleton creation | clean `DSH_HOME`（Harness profile 目录缺失）；fake `dsh` + fake `node` ≥ 24.9；另有骨架命令返回非零的负例 | `tcamp dsh --no-launch` | fake `dsh` argv 恰为 `--profile tokencamp --from-default-profile web --dump-config`，写出 4 个 generated files 后 tcamp 写入两条 Managed entry，manifest `created_file=false`；骨架失败 → `io` exit 1，message 带退出码，hint 给出同一手动命令，不透传 dsh stderr，不写 patch/manifest | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-02 | T1 | Missing dsh + missing Harness profile | Harness profile 目录缺失；PATH 无 `dsh` | `tcamp dsh --no-launch` | `harness_not_found` exit 2，发生在任何写入之前；hint 钉 `@deepseek-ai/dsh@{latest verified}` 并提 Node ≥ 24.9 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-03 | T1 | Missing dsh + existing Harness profile | 已管理的 web Harness profile 存在；PATH 无 `dsh` 与 `node` | `tcamp dsh --no-launch` | exit 0；照常更新 `cordis.patch.yml`，不调用 `dsh`、不查 Node | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-04 | T1 | Provider patch | 已有 web Harness profile；默认或 `--base-url` | `tcamp dsh --no-launch`（首次与重复运行） | 写入 `llm-pi-ai`（`displayName: Tokencamp`、`api: openai-completions`、`baseURL: <root>/v1` 含规范化、`apiKeyEnv: TOKENCAMP_API_KEY`、provider 级 `reasoning: off`、三个路由级 `compat`、6 个模型及两个 DeepSeek 模型的 `reasoningEfforts` / `compat`）与 `agent-default-model`（默认 `deepseek/deepseek-v4.1-flash`）；patch 无 API key；相同 desired state 重复运行输出 `No changes.` 且不写不备份 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-05 | T1 | Models/flags | 6 个 Catalog model id；别名（如 `deepseek-v4.1-flash`）与非法值 | `tcamp dsh --no-launch --model ...` / `TOKENCAMP_MODEL=...` | 6 个 canonical id 均写入 `agent-default-model.config.model`；别名与非法值 usage exit 2、不写任何文件，hint 列出 6 个 id | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-06 | T1 | Unowned conflict | Harness profile 目录存在但 manifest 无该 target entry | `tcamp dsh --no-launch` | `config_conflict` exit 2；零改动不写；hint 说明 `--force` 会备份并 Adopt | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-07 | T1 | Force adopt (web) | unowned web Harness profile（`package.json` bundles 含 `@deepseek-ai/dsh-base` 与 `@deepseek-ai/dsh-web-app`），patch 含用户 entry 与注释 | `tcamp dsh --no-launch --force` | 先写 0600 备份，合并两条 Managed entry，用户 entry 与注释保留，manifest 记录 `adopted=true` | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-08 | T1 | Non-web reject | unowned Harness profile 且 `package.json` bundles 不含 `@deepseek-ai/dsh-web-app` | `tcamp dsh --no-launch --force` | 仍报 `config_conflict` exit 2（提示仅支持 web Harness profile 且列出 bundles）；零改动不写 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-09 | T1 | Semantic drift | 已管理 patch 被用户经 Web UI 改 `agent-default-model`，或在 `llm-pi-ai` 内自加 provider / 手写字面量 `apiKey` | `tcamp dsh --no-launch` | warning `config_drift`，先写备份再重写两条 Managed entry 为 desired state，其它用户 entry 与注释逐字节保留 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-10 | T1 | Decorative `name:` ignored | dsh config-editor 给 owned entry 补 `name:` 键，或在文件别处新增用户 entry / 注释 | `tcamp dsh --no-launch` | 不判定 Drift；无 warning、无重写、`No changes.`，用户 entry 与注释原样保留 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-11 | T1 | Layout fallback | 合法 YAML patch 但为 flow style 或 `id` 非首键，无法按 `id` 区间可靠定位 | `tcamp dsh --no-launch` | 先备份，整文件重生成并输出 warning `patch_reformatted`，两条 Managed entry 与其余 entry 语义完整 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-12 | T1 | Unreadable YAML | `cordis.patch.yml` 为非法 YAML 或顶层非数组 | `tcamp dsh --no-launch`（带或不带 `--force`） | `config_unreadable` exit 2；不写、不备份，`--force` 也不救 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-13 | T1 | Harness profile recreated | manifest 有 dsh entry 但 Harness profile 目录已被用户删除；fake `dsh` + fake `node` ≥ 24.9 | `tcamp dsh --no-launch` | 视同缺失重建骨架并写入 patch，输出 warning `profile_recreated` | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-14 | T1 | Backups | 多次重写 `cordis.patch.yml`（configure 更新 / Adopt / uninstall 重写） | 连续 4 次触发重写 | 每次重写前在 `backups/dsh/` 写 0600 时间戳备份、最多保留 3 份；4 个 generated files 不备份 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-15 | T1 | Lock & symlink | 并发运行 `tcamp dsh --no-launch`；symlink target 场景 | 并发执行与 symlink 测试 | 加锁 `dsh-cordis.patch.yml.lock`（不抢 dsh 的 `package.json.lock`）；symlink 沿用现有 `config` 引擎策略 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-16 | T1 | Dry-run | Harness profile 缺失与已存在两种状态；PATH 无 `dsh` / `node` | `tcamp dsh --dry-run` 与 `--dry-run --json` | 不起任何子进程、不联网、不写、不拿锁、不查 node / dsh；stdout unified diff，目录缺失时 stderr 打 `Harness profile: <path> (would be created by dsh)`；JSON 在 `changes[]` 机器可读标明骨架将由 dsh 创建 | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-17 | T1 | No template reset | Harness profile 目录已存在（owned / unowned，带或不带 `--force`）；fake `dsh` 记录 argv | `tcamp dsh` / `tcamp dsh --force` | fake `dsh` argv 记录中绝不出现 `--from-default-profile` | `tests/config_dsh.rs` | PR+rel |
| CFG-DSH-18 | T1 | Shadowing | `$DSH_HOME/.credentials.yaml` 含 `refs.TOKENCAMP_API_KEY`（内含假 secret）、旧扁平布局、无 ref、仅导出 `DEEPSEEK_API_KEY`、0644 权限、文件不可读/损坏、文件不存在 | `tcamp dsh`、`tcamp dsh --force`、`tcamp dsh --no-launch`、`tcamp dsh --dry-run` | 含 ref（含旧扁平布局）：Launch 报 `config_conflict` exit 2 且 `--force` 不绕过，`--no-launch` / `--dry-run` warning `shadowing_conflict` 继续；不可读/损坏：Launch `config_unreadable` exit 2，`--no-launch` / `--dry-run` warning `shadowing_unreadable`；无 ref / 不存在 / 0644 / `DEEPSEEK_API_KEY` 均不阻断；只读 key 名不改文件，假 secret 不出现在任何输出 | `tests/shadowing.rs` | PR+rel |

#### CLI — 命令树、交互、JSON、退出码

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CLI-01 | T1 | Command tree | clean | `tcamp`、`tcamp help`、`tcamp --help` | 含 claude/pi/kimi/login/logout/status/doctor/uninstall/help；无 codex/opencode/env；裸跑 help + 检测到的 harness，exit 0 | `tests/cli.rs` | PR+rel |
| CLI-02 | T1 | Flags/passthrough | 各命令 flags；`--` 前后参数 | `tcamp claude --json`；`tcamp pi -- --foo`；`tcamp pi --foo` | `--json` 与 launch 互斥 exit 2 hint `--no-launch`；`--` 后原样透传；`--` 前未知 flag exit 2 hint `--` | `tests/cli.rs` | PR+rel |
| CLI-03 | T1 | First run | TTY、无 key、无 `--json`；非 TTY；`--no-launch` | `tcamp <harness>` | TTY 隐藏输入→probe→`Write it? [Y/n]`→写→exec；非 TTY 无 key exit 2 `missing_key` + hint；`--no-launch` 不引导，缺 key exit 2 | `tests/cli_tty.rs` | PR+rel |
| CLI-04 | T1 | Daily/configured | 已有 key；配置无变化/有变化 | `tcamp <harness>` | 无变化 stderr `Launching <harness> ...`；有写入 `Configured <harness>: <path>`；已配置不再问写入；确认只发生在首次写入/login 覆盖/uninstall 计划 | `tests/cli.rs` | PR+rel |
| CLI-05 | T1 | JSON | `--json`；需要确认但无 `--yes/--force` | `tcamp <cmd> --json` | 不弹交互；需要确认时 exit 2；stdout 恰好一个 JSON 对象；warnings 在 `warnings[]`；stderr 只留致命 I/O | `tests/cli_json.rs` | PR+rel |
| CLI-06 | T1 | Streams/color | TTY / pipe；`NO_COLOR`/`--no-color`/`TERM=dumb` | 各命令 | 进度/提示/确认 stderr；结果 stdout；颜色只在 TTY；尊重禁用；无转圈/光标动画 | `tests/cli.rs` | PR+rel |
| CLI-07 | T1 | Exit codes | 成功；运行期失败；用法/缺 key/冲突/损坏；exec harness | 各命令 | 0 成功；1 网络/401/5xx/写失败；2 用法/缺 key/未安装/冲突/损坏/需确认不可交互；exec 后退出码/信号归 harness | `tests/cli.rs` | PR+rel |
| CLI-08 | T1 | JSON shape | 成功/失败/`--dry-run --json` | 各命令 | 成功 `{ok,base_url,key:{masked,source,verified,verified_at},harnesses,warnings}`；失败 `{ok:false,error:{code,message,hint,request_id?}}`；codes `missing_key`/`harness_not_found`/`config_conflict`/`config_unreadable`/`network`/`usage`；dry-run `changes[]` | `tests/cli_json.rs` | PR+rel |
| CLI-09 | T1 | Errors | 401/402/冲突/损坏/网络 | 各命令 | 人类模式 2–3 行 `error: <原因> [<code>]` + `hint:`；request_id 默认不打印，JSON/`-v` 才有；无栈/原始响应体/完整 key | `tests/cli.rs` | PR+rel |
| CLI-10 | T1 | Exec | fake harness；`--` 参数 | `tcamp <harness>` | 配置成功后 exec；stderr `Launching <harness> ...`；透传 `--` 后参数；不生成 wrapper | `tests/cli.rs` | PR+rel |
| CLI-11 | T1 | 402 | 运行期 402；`--verify --no-launch` 402 | launch/verify | 402 warning + 下一步（官方云账单/充值，自托管 workspace budget）；不阻断配置/启动；`--verify --no-launch` 写完配置 exit 0 带 warning | `tests/cli.rs` | PR+rel |
| CLI-12 | T1 | Missing harness | fake harness 不在 PATH；`--no-launch` | `tcamp <harness>` | 不带 `--no-launch` exit 2 给安装链接；`--no-launch` 即使缺失也写配置 exit 0；doctor 标 warn | `tests/cli.rs`、`tests/doctor.rs` | PR+rel |
| CLI-13 | T1 | Status/uninstall | 已配置多 harness；TTY/非 TTY；`--json`；`--harness`；`--dry-run`；`--force` | `tcamp status`；`tcamp uninstall ...` | status 只本地；uninstall 默认全部、先计划、TTY 确认、`--yes` 跳过；非 TTY/JSON 无 yes exit 2；`--harness` 过滤；dry-run 只打印；保留凭据/备份/二进制；force 才删改过条目；部分失败汇总 exit 1 | `tests/cli.rs` | PR+rel |
| CLI-14 | T1 | Language/version/help | `-V`；help；中文文档 | 各命令 | CLI/help 英文；`tcamp <semver>`；help 给 quickstart `tcamp login`→`tcamp <harness>`；文档中文、README 英文+zh-CN；无 i18n/`--lang` | `tests/cli.rs` | PR+rel |
| CLI-15 | T1 | dsh CLI & Launch | fake `dsh` + fake `node` ≥ 24.9；已登录 | `tcamp --help`；裸 `tcamp`；`tcamp codex`；`tcamp dsh --json`；`tcamp dsh -- --no-open --port 4000`；`tcamp dsh -- --profile x` / `--from-default-profile web`；`--base-url` | `after_help`、`Detected harnesses:` 与 `tcamp codex` hint 均列 `dsh (experimental)`；`--json` + Launch exit 2 hint `--no-launch --json` / `--dry-run --json`；`--` 后出现 `--profile` 或 `--from-default-profile` usage exit 2；Launch argv 恰为 `--profile tokencamp` + 透传参数（顺序不变、无隐式 flag），env 仅含 `TOKENCAMP_API_KEY`；stderr 先打版本 warning（若有）再打 `note: dsh support is experimental and verified with dsh {verified} only` 后 exec；`--base-url` 落入 `cordis.patch.yml` | `tests/cli.rs` | PR+rel |
| CLI-16 | T1 | dsh TTY first run | PTY 与非 TTY；无 key；无 `--json`；`--yes` | `tcamp dsh` | TTY 隐藏输入 → Auth probe → `Write it? [Y/n]`（拒绝不写不 Launch）→ 写 → Launch；`--yes` 跳过确认；非 TTY 无 key exit 2 `missing_key` + hint | `tests/cli_tty.rs`、`tests/config_tty.rs` | PR+rel |
| CLI-17 | T1 | dsh status | dsh 未安装/已安装；目录缺失、已配置、unowned、坏 YAML | `tcamp status` 与 `tcamp status --json` | dsh 行显示 target `$DSH_HOME/profiles/tokencamp/cordis.patch.yml`；`configured/conflict` 按四态判定（缺失 `no/no`、unowned `no/yes`、已配置 `yes/no`、坏 YAML `no/yes` + warning `config_unreadable`），不评估 Drift；人类表含 `Stability` 列（老三个 `stable`、dsh `experimental`）；JSON 每个 Harness 含 `"experimental": bool` | `tests/status.rs` | PR+rel |
| CLI-18 | T1 | dsh uninstall (default) | 已配置 dsh（含普通与 Adopted）；另有 entry 被改（语义 Drift）；`$DSH_HOME` 含 sessions / storages / logs / 凭据库与用户 entry | `tcamp uninstall --harness dsh --yes` 与不带 `--harness` | 默认按 `id` 文本拼接移除两条 Managed entry、改写前先备份、保留 patch / 4 个 generated files / 用户 entry 与注释、manifest 删 entry；Adopted 默认同样摘除；Drift entry `keep` + warning `config_drift`（`--force` 才动）；`$DSH_HOME` 根（sessions / storages / logs / 凭据库）逐字节不变；未配置时无 target | `tests/uninstall.rs` | PR+rel |
| CLI-19 | T1 | dsh uninstall (`--force` / plan / UX) | 纯 4 个 generated files 的 Harness profile；含用户文件 / `node_modules` / `pnpm-lock.yaml` 的 Harness profile；TTY 与非 TTY | `tcamp uninstall --harness dsh --force`、`--dry-run`、`--json` | 纯 generated files `--force` 删除整个 `profiles/tokencamp/` 目录；含任何其它条目拒绝 `config_conflict` exit 2、message 列出这些条目且零改动（连 entry 也不摘）；`--dry-run` 列出 `remove`/`keep`/`delete`/`none` 与原因，`--force` 删目录以 `action: delete` 出现；非 TTY / JSON 无 `--yes` exit 2，TTY 问 `Proceed with uninstall? [y/N]`；JSON 沿用 `harnesses.dsh.targets[]`；人类输出 `Sessions: … (kept)` 与未加 `--force` 时的 `Harness profile: … (kept; re-run with --force to delete it)` | `tests/uninstall.rs`、`tests/uninstall_tty.rs` | PR+rel |

#### DOCTOR — doctor 与 preflight

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DR-01 | T1 | Read-only | 任意状态；无 `--fix` | `tcamp doctor` | 只读；不写文件/不建目录/不拿锁/不交互；state board `pass/warn/fail/skip` + summary；无 `--fix` | `tests/doctor.rs` | PR+rel |
| DR-02 | T1 | credential.file | 文件缺失+env；目录非 0700；文件 0644；损坏/版本不支持；symlink | doctor | 缺失+env warn；目录权限 warn；文件权限/损坏/版本/symlink fail；密码不打印 | `tests/doctor.rs` | PR+rel |
| DR-03 | T1 | credential.key/base_url | 无 key；形状异常；env 覆盖；HTTPS；内网 HTTP；公网 HTTP；非法 URL | doctor | key 缺失 fail、形状 warn、env 覆盖 warn；base URL HTTPS/内网 HTTP pass、公网 HTTP/非法 fail | `tests/doctor.rs` | PR+rel |
| DR-04 | T1 | network.reachable/auth | 无 `--network`；有/无 key；mock 2xx/401/404 code/402/403/429/5xx/超时 | `doctor --network` | reachable skip/pass/fail；auth skip/pass/warn/fail 按 #12 表；无 key 全 skip | `tests/doctor_network.rs` | PR+rel |
| DR-05 | T1 | network.verify | `--verify`；mock 2xx/401/402/400/403/404/429/5xx/超时 | `doctor --verify` | 隐含 `--network`；整次最多一个真实请求、不重试、30s、`max_tokens:1`、`stream:false`、`model:"zhipu/glm-5.3"`；2xx pass；403/429 warn；401/402/400/404/5xx/网络 fail | `tests/doctor_network.rs` | PR+rel |
| DR-06 | T1 | Harness binary | 未选/未安装/低于地板/版本解析失败 | doctor | 未选 skip；未安装 warn；低于地板 warn；`--version` 失败/无法解析 fail；地板 Claude 2.1.304/Pi 1.4.0/Kimi 2.1.1 | `tests/doctor.rs` | PR+rel |
| DR-07 | T1 | Config/ownership/backups | 未配置；解析损坏；不可写；manifest 缺失/target 缺失/broken symlink；drift；备份缺失 | doctor | 未配置 skip；解析/不可写/target 缺失/symlink fail；manifest ok pass；drift/备份缺失/Claude marker 丢失 warn；manifest schema fail；unowned 冲突 fail | `tests/doctor.rs` | PR+rel |
| DR-08 | T1 | Shadowing/messages | Claude 可读冲突/managed 不可读；Pi auth；Kimi literal；Claude 默认/verify | doctor | Claude 冲突 fail、managed 不可读 warn；Pi `tokencamp`/损坏 fail；Kimi owned literal warn、unowned literal fail；Claude messages 默认 warn；verify 2xx pass、404 hint、401/402/400/404/5xx fail、403/429 warn | `tests/doctor.rs` | PR+rel |
| DR-09 | T1 | Models | 离线映射完整/缺槽/禁用值；联网全 200/任一 404/网络失败 | doctor / `--network` | 离线：完整且无禁用值 pass，缺槽/禁用值 fail；期望值由各 Harness 暴露表长度派生（Pi 6、Kimi 5、Claude 主模型+四 Slot），不写死；联网：全 200 pass，404/网络/超时 fail；检查 Claude 5 个去重 id、Pi 6 个 id、Kimi 5 个 id；`tokencamp/auto` 也查 | `tests/doctor.rs` | PR+rel |
| DR-10 | T1 | Exit/filter | fail 数 0/1；用法错误；`--harness` 合法/非法/重复 | doctor | 0 无 fail；1 有 fail；2 仅用法错误；`--harness` 只过滤 harness 块，connection/network 始终显示；非法/重复 exit 2 | `tests/doctor.rs` | PR+rel |
| DR-11 | T1 | JSON shape | 成功/失败报告；离网 | `doctor --json` | 恰好一个对象；`ok` 与 fail==0 同义；`key.verified` 离线 null；`checks[]` 含 id/scope/harness/status/message/hint/code/request_id；`warnings[]`；`summary` 只统计实际输出 | `tests/doctor_json.rs` | PR+rel |
| DR-12 | T1 | Preflight | 本地检查；模型 `/v1/models/{id}`；网络不可达；404；`--no-launch`；`--dry-run` | `tcamp <harness>` | preflight 只跑 credential/base URL/binary/config/ownership/conflict/shadowing + 本次相关模型存在性（并行，总预算 2s）；404 exit 2；网络 warn 继续；不跑 auth probe/verify/`--version`；`--no-launch` 跳过 binary/shadow 阻塞但 shadow 仍 warn；`--dry-run` 不联网/不写/不拿锁/不建目录，只查 credential/base URL/config/conflict，diff 后 exit 0/2 | `tests/preflight.rs` | PR+rel |
| DR-13 | T1 | dsh preflight | fake `dsh`（白名单内 / 外 / `--version` 垃圾）+ fake `node`（缺失 / 22.x / 23.x / ≥24.9）；Shadowing 凭据库；mock `/v1/models/{id}` 404 / 不可达；目录缺失与已存在 | `tcamp dsh`、`--no-launch`、`--dry-run` | binary 先于 Node；Node 缺失或 < 24.9.0 在任何写入前 `harness_not_found` exit 2；`--no-launch` + 有目录跳过 binary / Node / 版本；非 Verified version warning `harness_version` 继续，`--version` 垃圾不阻断；Shadowing Launch 阻断且 `--force` 不绕过、`--no-launch` 降 warning、凭据库不可读按模式报错/警告；模型 404 在骨架创建前 exit 2 且 fake `dsh` 未被调用，不可达 warning `model_check_failed` 继续；`--dry-run` 不查 node / dsh | `tests/preflight.rs` | PR+rel |
| DR-14 | T1 | dsh doctor (offline) | 覆盖 7 个 `harness.dsh.*` check 的 pass / warn / fail / skip 场景；未安装 dsh 机器；`--harness dsh` | `tcamp doctor`、`--harness dsh`、`--json` | 7 个 check 四态符合 Implementation Decisions §6 表（`binary` 白名单 / `node` 已配置 fail 未配置 warn / `config` 本地 YAML 解析不调 `--dump-config` / `ownership` 语义 Drift / `shadowing` / `models` 离线 `6 mapped model(s)` / `backups`）；未安装 dsh 仅多一条 `warn harness.dsh.binary` 且 exit 0；有 fail → exit 1；`--harness dsh` 只过滤 harness 块；board 头为 `dsh (experimental)`，JSON `checks[].harness="dsh"` 且不新增 `experimental` 字段；全程只读（目录/patch/manifest/锁逐字节不变） | `tests/doctor.rs`、`tests/doctor_json.rs` | PR+rel |
| DR-15 | T1 | dsh doctor (network/verify) | 已配置 dsh；mock `/v1/models/{id}` 全 200 / 任一 404 / 不可达；mock `/v1/chat/completions` | `tcamp doctor --network --harness dsh`、`tcamp doctor --verify --harness dsh` | `--network` 对 6 个 dsh 模型 id 逐个请求 `/v1/models/{id}`，全 200 pass、任一 404 或不可达 fail；`--verify` 隐含 `--network`，整次最多发一次 `POST /v1/chat/completions`（仅过滤 dsh 时 `model="deepseek/deepseek-v4.1-flash"`），无 dsh 专属 `/v1/messages` 类检查 | `tests/doctor_network.rs` | PR+rel |

#### MOD — 模型映射

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| MOD-01 | T1 | Static table | 三个 harness configure | 检查写入值 | Claude：主 `zhipu/glm-5.3`、opus `deepseek/deepseek-v4-pro`、sonnet `zhipu/glm-5.3`、haiku `zhipu/glm-5.3-flash`、fable `deepseek/deepseek-v4-pro`（Slot 与可选模型不变、不含 v4.1-flash）；Pi 6 个模型、Kimi 5 个模型；context/max output 按 #11 表 | `tests/models.rs` | PR+rel |
| MOD-02 | T1 | Claude slots | Claude configure | 检查 `env` | 四个 `ANTHROPIC_DEFAULT_*_MODEL` 必写；不用 `auto`/`@preset`/`~family-latest`；`CLAUDE_CODE_MAX_CONTEXT_TOKENS` 取本次主模型+槽位最小已知窗口，未知 200000；输出 32768 | `tests/config_claude.rs` | PR+rel |
| MOD-03 | T1 | Pi fields | Pi configure | 检查 provider/models | provider/compat 按 CFG-PI-02；models 含 id/name/input/contextWindow/maxTokens/compat，仅 v4.1-flash 加 `samplingParams`；不写 cost；default 仅缺失/为空 | `tests/config_pi.rs` | PR+rel |
| MOD-04 | T1 | Kimi fields | Kimi configure | 检查 provider/models | alias 5 个；canonical model；`max_output_size=8192`；default 仅缺失/为空 | `tests/config_kimi.rs` | PR+rel |
| MOD-05 | T1 | Precedence | `--model`、`TOKENCAMP_MODEL`、默认同时存在；env 空串 | launch | `--model` > env > 默认；只覆盖主/默认，不逐槽位；env 空视同未设置；`--model` 只影响本次启动，不改配置 | `tests/models.rs` | PR+rel |
| MOD-06 | T1 | Validation | Claude canonical / auto / preset / family；Pi 6 个/未暴露、Kimi 5 个/未暴露；`/v1/models/{id}` 404/网络失败 | launch/preflight | Claude 只接受 canonical，非法 exit 2 hint 可用 id；Pi 只接受 6 个、Kimi 只接受 5 个，非法 exit 2 hint；404 exit 2；网络 warn 继续；不静默回退 | `tests/models.rs` | PR+rel |
| MOD-07 | T1 | dsh models | dsh configure / `--model` / `TOKENCAMP_MODEL` | 检查写入 patch 与模型校验 | 复用 6 个共享 Catalog model 顺序与 contextWindow / maxTokens，默认 `deepseek/deepseek-v4.1-flash`；`--model` / `TOKENCAMP_MODEL` 只接受 6 个 canonical id（无 alias），非法 exit 2 不写文件并列出 6 个 id；选中模型写入 `agent-default-model.config.model`；provider 级 `reasoning: off`，仅两个 DeepSeek 模型写 `reasoningEfforts`（off / high / max）与 `thinkingFormat: deepseek` / `requiresReasoningContentOnAssistantMessages: true`；vision 模型显式 `input: [text, image]` | `tests/config_dsh.rs`、`tests/models.rs` | PR+rel |

#### PKG — 打包、分发、发布

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| PKG-01 | T1 | Crate | 仓库 | `cargo metadata`；检查 `Cargo.toml` | 单 package；`edition=2024`、`rust-version=1.85`、`license=Apache-2.0`、`[[bin]] name="tcamp"`；release `lto="thin"`、`strip="symbols"`、`codegen-units=1`；`.gitignore` 忽略 `/target`；提交 `Cargo.lock` | `tests/packaging.rs` | PR+rel |
| PKG-02 | T1 | Targets | CI matrix | 构建四个 target | `aarch64-apple-darwin`、`x86_64-apple-darwin`（`MACOSX_DEPLOYMENT_TARGET=11.0`）、`x86_64-unknown-linux-musl`、`aarch64-unknown-linux-musl`；Linux 只发 musl；各 target `tcamp --version` | `.github/workflows/*.yml` | PR+rel |
| PKG-03 | T1 | Assets | release build | 检查归档 | `tcamp-<version>-<target>.tar.gz`；根目录只有 `tcamp` 与 `LICENSE`；每个 `.sha256`；合并 `SHA256SUMS`（两空格）；只有 `.tar.gz` | `tests/packaging.rs` | PR+rel |
| PKG-04 | T1 | install.sh | 本地归档+校验和 | 执行 install.sh | POSIX `sh`；`TCAMP_INSTALL_DIR` 默认 `$HOME/.local/bin`；`TCAMP_VERSION`/`--version`；`TCAMP_RELEASES_URL`；平台检测；checksum；解包确认；原子替换；`--version` 比对；PATH hint；无 sudo/profile/quarantine/uninstall | `tests/install_sh.rs` | PR+rel |
| PKG-05 | T1 | install fail | 篡改 checksum；不支持平台；缺 sha 工具；已有安装 | install.sh | checksum 不匹配 exit 1 `refusing to install`；不支持/用法 exit 2；替换前失败不动已有安装；临时目录清理；`install-smoke` 正/负例；`shellcheck` + `sh -n` | `.github/workflows/*.yml`、`tests/install_sh.rs` | PR+rel |
| PKG-06 | T1 | Release workflow | push `v*` tag；缺 CHANGELOG 节；tag 非 main 祖先 | release.yml | `verify` fmt/clippy/test；`build` 四 target；`publish` 先 ancestor check；CHANGELOG 缺失失败；prerelease；`contents:write`；concurrency；资产齐全 | `.github/workflows/release.yml` | PR+rel |
| PKG-07 | T1 | CI/supply | PR / 周任务 | CI | PR 矩阵 `ubuntu-latest`+`macos-15`；MSRV job；`cargo-deny` 周更；Dependabot cargo/actions；最小 permissions；`--locked`；provenance；immutability；不发 crates.io/npm | `.github/workflows/*.yml` | PR+rel |
| PKG-08 | T1 | Docs/signing | 发布前 | 检查文档 | v1 不签名/不公证；`README.md` + `README.zh-CN.md` 作为 docs 入口：6 个 H2 中英文对齐、无 H3、无 Troubleshooting/Known limitations/Uninstall、只重复 7 项白名单（Implementation Decisions §8）与 Security 摘要，并按要求链 docs 三页（Install/Quickstart→Start，Configuration→Reference，Security→Security）；Gatekeeper、卸载、已知限制、ownership 细节只在 docs，`install.sh` 不自动去 quarantine；`SECURITY.md` 指向 Private Vulnerability Reporting；无 CONTRIBUTING/issue/PR 模板/逐文件 license header；无 updater | `tests/docs.rs`、`tests/release_workflow.rs`（SECURITY / CONTRIBUTING / license header） | PR+rel |
| PKG-09 | T1 | dsh release gates | `v0.3.0` 发布资产、门禁脚本与文档测试 | 检查 `scripts/check-release-gates.sh`、依赖与 README / CHANGELOG | 门禁脚本隔离环境含 `DSH_HOME` 并建目录；延迟（启动 p95 ≤ 100ms、离线 p95 ≤ 500ms）与体积（未压缩 ≤ 15 MiB / `tar.gz` ≤ 6 MiB）门槛不变，不新增“装了 dsh 的 doctor”门禁；YAML 依赖通过 `deny.toml`；README EN / ZH 与 CHANGELOG 通过文档测试改动项 D1–D6（含两语 experimental 标记） | `tests/packaging.rs`、`tests/perf.rs`、`tests/docs.rs` | PR+rel |

#### NFR — 非功能

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| NFR-01 | T1 | Startup latency | release build；warm FS；20 次 | `tcamp --version`/`--help`；离线 `status`/`doctor` | p95：`--version`/`--help` ≤100ms；`status`/`doctor` ≤500ms；release 硬门禁，PR 只记录 | `tests/perf.rs` | rel |
| NFR-02 | T1 | Binary size | release artifacts | 测量 | 未压缩 ≤15 MiB/target；`tar.gz` ≤6 MiB/target；release 硬门禁 | `.github/workflows/release.yml` | rel |
| NFR-03 | T1 | No telemetry | 离线命令；dead proxy；静态审计 | 运行命令 | 除 login/doctor `--network`/`--verify`/preflight 模型检查外，0 出站请求；无更新检查/分析；dead proxy 下离线命令正常 | `tests/nfr.rs` | PR+rel |
| NFR-04 | T1 | Redaction | sentinel key；全命令/JSON/diff/备份 | 扫描输出 | 完整 key 不出现在 stdout/stderr/JSON/diff；`tcamp` 生成的日志/错误/hint 同样不含 key；变更前备份按原文件字节保存（`0600`），可含用户预置的字面量 API key，但不含 `tcamp` 保存的 API key；掩码 `sk-…` + 后 4 位；request_id 仅 JSON/`-v` | `tests/redaction.rs` | PR+rel |

#### RED — 脱敏增项（dsh）

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| RED-01 | T1 | dsh key boundary | sentinel API key；fake `dsh`（含骨架失败向 stderr 输出敏感串的负例） | `tcamp dsh`、`--no-launch`、`--dry-run`、骨架失败 | sentinel key 不出现在 `cordis.patch.yml`、manifest、备份、锁文件、stdout / stderr / JSON；骨架生成失败时不透传 dsh 的 stderr | `tests/redaction.rs`、`tests/config_dsh.rs` | PR+rel |
| RED-02 | T1 | YAML literal `apiKey` | patch 中用户 entry 或 drifted entry 含 YAML 冒号形态字面量 `apiKey: sk-...` | `tcamp dsh --dry-run`、`--dry-run --json`、`tcamp uninstall --harness dsh --dry-run` | dry-run diff、JSON diff 与 uninstall 计划 / warning 中字面量 `apiKey: sk-...` 全部被打码，完整值永不出现 | `tests/redaction.rs` | PR+rel |
| RED-03 | T1 | Shadowing redaction | `$DSH_HOME/.credentials.yaml` 的 `TOKENCAMP_API_KEY` ref 放入假 secret 值 | `tcamp dsh`、`--no-launch`、`tcamp doctor --harness dsh` | 检测只读 key 名不读值；错误、warning 与 doctor 输出只提路径与 ref 名，假 secret 不出现在 stdout / stderr / JSON | `tests/shadowing.rs`、`tests/redaction.rs` | PR+rel |

#### NEG — 负向与范围边界

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| NEG-01 | T1 | Codex | clean HOME | `tcamp codex`；`doctor` | exit 2；不写任何 Codex 配置；错误提示 Codex 不在 v1 支持范围并指向 README；doctor 无 Codex 检查 | `tests/cli.rs` | PR+rel |
| NEG-02 | T1 | Removed commands | clean HOME | `tcamp opencode`；`tcamp env`；`--project`；`--fix`；`--lang` | OpenCode 不在命令树/exit 2 且不写配置；`tcamp env` 不存在；`--project`/`--fix`/`--lang` 不存在 | `tests/cli.rs` | PR+rel |
| NEG-03 | T1 | No proxy/wrapper | 任意 configure/launch | 检查文件/进程 | 不生成 shell wrapper；不转发流量；不改默认 provider/shell profile；不写项目级配置；不接 keyring；不支持热轮换 | `tests/config_common.rs` | PR+rel |
| NEG-04 | T1 | Platform/pro | 安装器/构建 | 检查 | Windows 无产物、install.sh exit 2；不修改 tokencamp-pro；无 GUI/用量面板/遥测 | `tests/packaging.rs` | PR+rel |

#### SMOKE — T2 真实 smoke

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SMOKE-01 | T2 | Pi | 干净临时 HOME/XDG/PI_CODING_AGENT_DIR；真实 key；Pi 1.4.0/current | login → `tcamp pi --no-launch` → `tcamp pi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` | exit 0；stdout 含 `TCAMP_SMOKE_OK`；stderr 无 `error:`；记录版本/掩码 key/request_id；单次 <$0.01 | `RELEASE-CHECKLIST.md#SMOKE-01` | rel |
| SMOKE-02 | T2 | Kimi | 干净临时 HOME/XDG/KIMI_CODE_HOME；真实 key；Kimi 2.1.1/current | login → `tcamp kimi --no-launch` → `tcamp kimi -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'` | exit 0；stdout 含 `TCAMP_SMOKE_OK`；stderr 无 `error:`；记录版本/掩码 key/request_id；单次 <$0.01 | `RELEASE-CHECKLIST.md#SMOKE-02` | rel |
| SMOKE-03 | T2 | Claude (deferred) | 无 anthropic deployment；若 ops 补了 `deepseek/deepseek-v4.1-flash` 或 `deepseek/deepseek-v4-pro` | 同流程 `claude -p` | 默认记录 `deferred`，触发条件“ops 添加 anthropic deployment”，owner 发布经理/ops；补测时 exit 0、stdout 含 `TCAMP_SMOKE_OK`、单次 <$0.01；未补测不算失败 | `RELEASE-CHECKLIST.md#SMOKE-03` | rel |
| SMOKE-04 | T2 | dsh (experimental) | COMPAT-05 通过的 Verified version；真实 tokencamp key；Node ≥ 24.9；可运行桌面 / 浏览器；干净临时 HOME / XDG / `DSH_HOME` | `tcamp login` → `tcamp dsh`（Web UI）跑流式对话、读文件 + 改文件 / 跑命令的一轮 thinking-disabled tool loop、`tcamp dsh --model deepseek/deepseek-v4-pro` 与 `--model tokencamp/auto` 切换；按 Implementation Decisions §8 检查非核心能力子项，并确认最终 patch（`reasoning: off`）下 High / Max 的可选性与 warn 行为 | 核心路径 / 非核心能力按 Implementation Decisions §8 判定（核心路径全过，任一 fail 即 dsh NO-GO；非核心 fail 判为条件 GO 并写入限制与重验触发条件）；**不允许 `accepted as blocked`**；记录日期、OS/arch、dsh 版本、Node 版本、key 掩码、request_id（原始截图/日志可引用 #42 证据资产） | `RELEASE-CHECKLIST.md#SMOKE-04` | rel |

#### COMPAT — T2 真实 harness 版本兼容

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COMPAT-01 | T2 | Claude | 真实 Claude 2.1.304 + 2.1.316；无 live request | `tcamp claude --no-launch`；launch | overlay 被真实 Claude 解析；`--settings` 生效；用户 settings 未被改；遮蔽检测正确；不要求 `/v1/messages` 成功 | `RELEASE-CHECKLIST.md#COMPAT-01` | rel |
| COMPAT-02 | T2 | Pi | 真实 Pi 1.4.0 + current | `tcamp pi --no-launch`；launch | models.json 被真实 Pi 解析；provider/model 可选；不写坏 JSONC | `RELEASE-CHECKLIST.md#COMPAT-02` | rel |
| COMPAT-03 | T2 | Kimi | 真实 Kimi 2.1.1 + current | `tcamp kimi --no-launch`；launch | config.toml 被真实 Kimi 解析；alias 可选；`max_output_size` 生效 | `RELEASE-CHECKLIST.md#COMPAT-03` | rel |
| COMPAT-04 | T2 | OS/paths | macOS + Linux（至少一个 x86_64 和一个 arm64） | 检查路径/权限/symlink/flock | 路径变量、0700/0600、symlink、flock 行为符合 CFG-C-01..05 | `RELEASE-CHECKLIST.md#COMPAT-04` | rel |
| COMPAT-05 | T2 | dsh (experimental) | 真实 `@deepseek-ai/dsh`（Verified version 白名单每个版本各跑一次）、Node ≥ 24.9、合成 key、隔离 `DSH_HOME` | `tcamp dsh --no-launch`；`dsh --profile tokencamp --dump-config`；`tcamp dsh -- --version`；`tcamp status` / `tcamp doctor` | 写出 4 个 generated files + 两条 Managed entry；`--dump-config` exit 0 且输出含 `providers.tokencamp` 与 6 个模型；`--version` 打印预期版本；`harness.dsh.binary` 与 `harness.dsh.node` pass；记录 Node 与 dsh 版本 | `RELEASE-CHECKLIST.md#COMPAT-05` | rel |

#### DOC — 文档验收

| ID | Tier | Area | Precondition / Fixture | Action | Expected | Evidence | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DOC-01 | T2 | Install | README EN/zh-CN + docs Start › Install | 审查 | README 只保留 canonical install 命令、一条 `TCAMP_VERSION` pin、OS 行、`not signed or notarized`、`no updater, re-run the installer` 并链 docs；docs 覆盖 curl 安装、版本锁定、校验和、支持平台、`TCAMP_INSTALL_DIR`、PATH、Gatekeeper 说明 | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-01` | rel |
| DOC-02 | T2 | Quickstart | README EN/zh-CN + docs Start › Log in and Configure and launch | 审查 | README 保留四行 quickstart 与一句 summary 并链 docs；docs 覆盖 `tcamp login` → `tcamp claude/pi/kimi`、首次引导/非 TTY、`--no-launch`；README 不重复这些细节 | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-02` | rel |
| DOC-03 | T2 | Configuration | README EN/zh-CN + docs Reference › Config targets | 审查 | README 保留一句 + 三行 Config target 表并链 docs；docs 覆盖目标路径、overlay、ownership、managed.toml、drift/冲突/`--force`、不落 key；README 不重复 ownership 细节 | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-03` | rel |
| DOC-04 | T2 | Troubleshooting | docs Security › Troubleshooting；README EN/zh-CN 无该章节 | 审查 | docs 覆盖无 key、401、402、网络、harness 未安装/版本过低、配置损坏、Claude 404/anthropic deployment；README 不保留 Troubleshooting | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-04` | rel |
| DOC-05 | T2 | Security/limits | README EN/zh-CN + docs Security + SECURITY.md | 审查 | README 保留安全摘要（`0600`/`0700`、原子写、拒绝 symlink、Launch 注入、字面量 API key（README 称 `literal key`）备份 caveat、运行中的 Harness 保留旧 key 直到重启、Portal 吊销、无 telemetry/更新检查）并链 docs 与 `SECURITY.md`；docs 覆盖凭据路径/`0600`、key 只在启动注入、Portal 吊销、uninstall 不删凭据、Known limitations（Codex、Claude live smoke、Windows、无 keyring/热轮换/项目级）；README 不保留 Known limitations | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-05` | rel |
| DOC-06 | T2 | Uninstall | docs Reference › Uninstall；README EN/zh-CN 无该章节 | 审查 | docs 覆盖 `tcamp uninstall` 清理配置、保留凭据/备份、提示 `rm "$(command -v tcamp)"`、不提供 updater；README 只保留白名单中的 `no updater, re-run the installer` 句，不保留卸载细节 | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-06` | rel |
| DOC-07 | T2 | Terminology/parity | README EN/zh-CN + docs + SPEC.md | 审查 | 全部使用 `GLOSSARY.md` 术语，不用禁用同义词；README 无 H3、语言切换与 `v0.1` / `[SPEC.md]` / `[GLOSSARY.md]` 链接存在，英文/中文 6 个 H2 对齐、docs 链接与白名单事实一致；docs 为唯一权威，README 只做入口、白名单重复与 Security 摘要；CLI 输出英文 | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-07` | rel |
| DOC-08 | T2 | dsh docs (hard gate) | `v0.3.0` 候选：README EN/zh-CN + tokencamp-www docs（Start / Reference / Troubleshooting / Security） | 审查并运行 `tests/docs.rs` | README EN / ZH 通过文档测试改动项 D1–D6（首段 `v0.3` 与 `DeepSeek Harness (experimental)`、pin `TCAMP_VERSION=v0.3.0` 恰好一次、五行 quickstart、四行 Config target 表、签名句 `Releases are not signed or notarized.`、两语标 experimental、CHANGELOG 含 `[0.2.0]` / `[0.3.0]`）且其余不动；docs 四页覆盖 #52 §14 全部 dsh 内容（Node 前提、遮蔽、`--force` Adopt、卸载死角、限制与毕业条件）；**硬门禁**：docs 无 dsh 页不发 `v0.3.0`（owner：release manager） | `tests/docs.rs`、`RELEASE-CHECKLIST.md#DOC-08` | rel |

### 6. 真实 smoke 操作定义（T2）

每个 harness 从**干净 home** 开始：

1. 创建临时 `HOME`、`XDG_CONFIG_HOME`、`XDG_STATE_HOME`、`CLAUDE_CONFIG_DIR`/`PI_CODING_AGENT_DIR`/`KIMI_CODE_HOME`；`PATH` 含 `tcamp` 与对应 harness。
2. `printf '%s' "$TOKENCAMP_API_KEY" | tcamp login --key-stdin`。
3. `tcamp <harness> --no-launch`。
4. `tcamp <harness> -- -p 'Reply with exactly TCAMP_SMOKE_OK and nothing else.'`（Pi 用 `pi -p`；Kimi 用 `kimi -p`；Claude 解除阻塞后用 `claude -p`）。
5. 断言 exit 0、stdout 含 `TCAMP_SMOKE_OK`、stderr 无 `error:`；在 `RELEASE-CHECKLIST.md` 记录 harness 版本、掩码 key、request_id（有的话）、成本。
6. Claude 默认 `deferred`；触发条件 = ops 在目标环境添加 `provider_type: anthropic` deployment（`deepseek/deepseek-v4.1-flash` 或 `deepseek/deepseek-v4-pro`，base URL `https://api.deepseek.com/anthropic`）；owner = 发布经理/ops。未补测不阻塞 v1。
7. 成本上限：每个 harness 单次 <$0.01，整个 v1 验收 <$0.03；用默认主模型 `zhipu/glm-5.3`，不用 `auto`/强模型。
8. **dsh（`SMOKE-04`，`v0.3.0`）**：从干净临时 `HOME`、`XDG_CONFIG_HOME`、`XDG_STATE_HOME`、`DSH_HOME` 开始，使用 COMPAT-05 通过的 Verified version、Node ≥ 24.9 与真实 tokencamp key；依次执行 `tcamp login` → `tcamp dsh`（Web UI），按 Implementation Decisions §8 的核心路径（流式对话、thinking-disabled tool loop、`--model` 切 `deepseek/deepseek-v4-pro` 与 `tokencamp/auto` 等）与非核心能力规则验收，并确认最终 patch（`reasoning: off`）下 High / Max 的可选性与 warn 行为。**SMOKE-04 不允许 `accepted as blocked`**。

### 7. 非功能门槛执行方式

- **二进制大小**：release workflow 按 target 硬门禁，超过 15 MiB（未压缩）或 6 MiB（tar.gz）直接失败。
- **启动延迟**：只在 release build 上测（20 次、warm FS、p95），发布时硬门禁；PR CI 记录但不因 runner 噪声失败。
- **无遥测 / 日志脱敏**：T1 硬门禁，每次 PR 跑。
- **文档**：T2 人工清单，发布时硬门禁。

### 8. Ticket → Matrix IDs

| Ticket | Matrix IDs |
| --- | --- |
| [Claude Code 适配器契约](https://github.com/0xnicholas/tokencamp-tools/issues/2) | CFG-CL-02、CFG-CL-08、MOD-02、DOC-04 |
| [OpenCode 适配器契约](https://github.com/0xnicholas/tokencamp-tools/issues/3) | NEG-02 |
| [Kimi Code 适配器契约](https://github.com/0xnicholas/tokencamp-tools/issues/4) | CFG-KIMI-01..07、MOD-04、SMOKE-02、COMPAT-03 |
| [Codex 兼容性与 tool loop 可行性](https://github.com/0xnicholas/tokencamp-tools/issues/5) | NEG-01、NEG-03、DOC-05 |
| [登录、key 存储与校验](https://github.com/0xnicholas/tokencamp-tools/issues/6) | AUTH-01..18、URL-01..04、CFG-C-08、CFG-C-12、CLI-05、CLI-13、NFR-04、DOC-05 |
| [配置所有权与安全策略](https://github.com/0xnicholas/tokencamp-tools/issues/7) | CFG-C-01..14、CFG-CL-01..05、CFG-PI-01..05、CFG-KIMI-01..05、CLI-13、DOC-03 |
| [CLI 命令树与终端体验](https://github.com/0xnicholas/tokencamp-tools/issues/8) | CLI-01..14、CFG-CL-06、CFG-PI-07、CFG-KIMI-06、NEG-02、DOC-02 |
| [打包、分发与发布](https://github.com/0xnicholas/tokencamp-tools/issues/9) | PKG-01..08、NFR-02、DOC-01、DOC-05、NEG-04 |
| [领域词汇与适配器术语](https://github.com/0xnicholas/tokencamp-tools/issues/10) | DOC-03、DOC-05、DOC-07、CLI-14 |
| [模型映射与默认值](https://github.com/0xnicholas/tokencamp-tools/issues/11) | MOD-01..06、CFG-CL-02、CFG-PI-03、CFG-KIMI-02、DOC-04、DOC-05 |
| [Doctor 与验证契约](https://github.com/0xnicholas/tokencamp-tools/issues/12) | DR-01..12、CFG-C-12、CFG-CL-05、CFG-CL-07、CFG-PI-06、CFG-KIMI-04 |
| [Pi 适配器契约](https://github.com/0xnicholas/tokencamp-tools/issues/14) | CFG-PI-01..08、MOD-03、SMOKE-01、COMPAT-02 |
| [确认 Anthropic deployment（Claude Code 前置）](https://github.com/0xnicholas/tokencamp-tools/issues/15) | CFG-CL-06、CFG-CL-07、SMOKE-03、COMPAT-01、DOC-04、DOC-05 |
| [Codex 的 v1 支持设计](https://github.com/0xnicholas/tokencamp-tools/issues/16) | NEG-01、DOC-05 |
| [Tokencamp 工具包 · 第一件工具：tcamp harness 配置器](https://github.com/0xnicholas/tokencamp-tools/issues/1) | NFR-03、NEG-03、NEG-04、DOC-06 |
| [dsh Adapter 契约](https://github.com/0xnicholas/tokencamp-tools/issues/38) | CFG-DSH-01..17、MOD-07、COMPAT-05 |
| [dsh CLI / 生命周期契约](https://github.com/0xnicholas/tokencamp-tools/issues/40) | CFG-DSH-01..18、CLI-15..19、DR-13..15、RED-01..03 |
| [dsh 文档、版本与 experimental 发布门禁](https://github.com/0xnicholas/tokencamp-tools/issues/41) | PKG-09、COMPAT-05、SMOKE-04、DOC-08 |
| [dsh 真实 E2E 与 thinking 兼容性](https://github.com/0xnicholas/tokencamp-tools/issues/42) / [#44](https://github.com/0xnicholas/tokencamp-tools/issues/44) / [#43](https://github.com/0xnicholas/tokencamp-tools/issues/43) | CFG-DSH-04、MOD-07、COMPAT-05、SMOKE-04 |
| [SPEC: tcamp dsh（experimental）支持与 deepseek-v4.1-flash catalog](https://github.com/0xnicholas/tokencamp-tools/issues/52) | CFG-DSH-01..18、CLI-15..19、DR-13..15、MOD-07、PKG-09、RED-01..03、COMPAT-05、SMOKE-04、DOC-08 |

### 9. Deferred / 明确不做

- **Claude live smoke**：deferred；触发条件 = ops 添加 anthropic deployment；owner = 发布经理/ops。未补测不阻塞 v1。
- **`SPEC.md`**：由实现 effort 第一步汇编；不是 wayfinder ticket，不阻塞 map 关闭。
- **T3 nightly**：可选，不设发布门槛。
- 其余边界沿用 map 的 **Out of scope**：不改 tokencamp-pro、不做代理/网关、不接 keyring、不做项目级配置、不支持 Windows/OpenCode/Codex、不做 GUI/用量/遥测。
- `RELEASE-CHECKLIST.md` 由实现 effort 创建，列：`ID | Date | OS/arch | Harness version | Key (masked) | Result | Request ID | Notes`。
- **`v0.3.0`（dsh）Deferred（owner + 触发条件，#52 §17）**：

| 项 | owner | 触发条件 |
| --- | --- | --- |
| tokencamp-pro 增加 `reasoning_content` 往返（`Message` / `Delta` + flatten `extra`；spec 见 #44 §9） | tokencamp-pro | 字段发布后新开 effort 重评 dsh thinking（High / Max 可转为“可用”） |
| Kimi 暴露 `deepseek/deepseek-v4.1-flash` | #46 的真实 key Smoke | Smoke 通过 |
| Pi 的 `deepseek-v4-pro` 存量 reasoning replay 缺陷 | 未来独立 effort | 本 effort 明确不修 |
| `tokencamp/auto` 本地 502 vs 主干的诊断 | 实现 effort backlog | 实现期顺手跑；主干坏则提 tokencamp-pro issue，docs 措辞不回调 |
| Verified version 白名单终值 | 实现 effort | tcamp 侧 COMPAT-05 + SMOKE-04 复核后 |
| dsh 后续 preview 的配置迁移策略 | 本仓库 | dsh 实际发布 breaking change 后 |
| experimental 毕业 | release manager | 实现决策 §8 的毕业条件（dsh 稳定版 + COMPAT-05 / SMOKE-04 + docs 同步） |

