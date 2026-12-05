> 附录 B of `dsh-cli-lifecycle.md`（#40）。dsh 侧事实底稿，由子代理在隔离 `DSH_HOME` 中对 `@deepseek-ai/dsh@0.2.2-rc.1` 实测提取；仅事实，不含设计。真实 `~/.dsh` 只看过目录名，未读任何内容。

# dsh 侧事实：profile 生命周期（configure / status / doctor / uninstall 所需）

基线：`@deepseek-ai/dsh@0.2.2-rc.1`，仅本地安装到临时目录 `T=/tmp/tcamp-dsh-probe-MsuCCS`（`npm install --prefix $T/pkg @deepseek-ai/dsh@0.2.2-rc.1` → added 652 packages，exit 0，wall 247s）。Node v26.2.0 / npm 11.13.0。下文 `NM/` = `$T/pkg/node_modules/`，`DSH=` `NM/@deepseek-ai/dsh/lib/`，`AB=` `NM/@deepseek-ai/dsh-app-boot/lib/index.js`，`PB=` `DSH/profile-boot-e2mS45fC.js`。
macOS 没有 `timeout`/`gtimeout`，也未安装 coreutils；按硬规则 (e) 在 `$T/bin/timeout` 放了一个 Node 写的等价 shim（超时 SIGTERM→SIGKILL，exit 124），仅在探针命令内临时加入 PATH，随临时目录一起删除。

## 1. 安装足迹

- `dsh-base` 与 `dsh-web-app` 随 `npm install @deepseek-ai/dsh` 一起到达包自身的 node_modules：`NM/@deepseek-ai/dsh-base/package.json` 与 `NM/@deepseek-ai/dsh-web-app/package.json` 均为 0.2.2-rc.1（npm 扁平 hoist 布局，`dsh/` 下没有嵌套 node_modules）；`NM/@deepseek-ai/dsh/package.json` dependencies 直接声明 `"@deepseek-ai/dsh-base": "0.2.2-rc.1"`、`"@deepseek-ai/dsh-web-app": "0.2.2-rc.1"`。`dsh-llm-pi-ai`、`dsh-credentials-local`、`dsh-agent-default-model` 同样在树内。
- 运行时 bundle 解析是“两锚点、安装优先”：先从 dsh 安装锚点（dsh 自己的 package.json）解析，再从 profile 目录；`AB:1777-1784` `resolveBundleDir`，`AB:1316-1320` 模块注释。因此 base/web profile 不需要任何单独的依赖安装。
- bin：`NM/.bin/dsh -> ../@deepseek-ai/dsh/lib/bin.js`；`package.json` `bin: {dsh: "lib/bin.js"}`；shebang `#!/usr/bin/env node`（`DSH/bin.js:1`）→ 运行 dsh 的是**调用时 PATH 上第一个 `node`**，与执行 npm install 的 Node 无关。`engines: {node: ">=24.9.0"}`，`type: "module"`。

## 2. `dsh --help` 与 flag 面

`timeout 20 dsh --help`（exit 0）全文：

```
Usage: dsh [--profile] <name> [options] [app-args...]
       dsh plugin --profile <name> <pnpm-args...>

dsh: boot a DeepSeek Harness profile — an ordered stack of plugin-bundle patch
layers under your own overrides.

Arguments:
  args                           arguments for the booted profile's app (see:
                                 dsh --profile <name> --help)

Options:
  -V, --version                  output the version number
  --profile <name>               the profile under $DSH_HOME/profiles to boot
  --from-default-profile <name>  replace a custom profile with a fresh copy of a
                                 shipped profile template
  --patch <path>                 extra patch-list overlay applied after the
                                 profile layer (repeatable)
  --dump-config                  print the composed profile tree and exit
  --dump-config-schema           print JSON Schema for profile entries and
                                 patches without mounting
  --dump-default-config          print the profile tree without its user layer
                                 or --patch overlays and exit

Examples:
  dsh web                                   boot the web profile (same as: dsh --profile web)
  dsh rescue --from-default-profile web
                                            recreate rescue from the shipped web template, then boot it
  dsh headless "run the tests"              answer one task, print the result, and exit
  dsh tui --patch ./extra.yml               boot a custom profile with one extra overlay
  dsh tui --resume <session>                arguments after the launcher flags reach the app
  dsh web --help                            the web app's own flags and help
  dsh plugin --profile tui add <package>    install a plugin into the tui profile
```

- Launcher 级 flag 全集（`DSH/bin.js:105-108`）：`-V, --version`、`--profile <name>`（只能给一次，`selectProfile` :33-36）、`--from-default-profile <name>`、`--patch <path>`（可重复）、`--dump-config`、`--dump-config-schema`、`--dump-default-config`（三者互斥 :60-72；dump 不接受 app 参数 :65）。`helpOption(false).helpCommand(false).allowUnknownOption().passThroughOptions()`（:105）：第一个不认识的 token 起全部交给 app；`dsh <name>` 等价 `dsh --profile <name>`（:119）。无 `--profile` 时 `-h/--help` 打印 launcher 帮助（:110-112）；有 `--profile` 时 `--help` 归 app。
- App 级（web app，`NM/@deepseek-ai/dsh-web-app/lib/startup.js:25`）：`--host <host>`、`--no-open`、`--port <port>`、`--public-url <url>`、`--trusted-host <authority...>`、`--tls-cert <file>`、`--tls-key <file>`、`-h, --help`。实测 `dsh --profile tokencamp --help` exit 0 打印 "Usage: dsh --profile web [options]"，wall 13s（挂载整棵树）。
- 子命令只有一个：`dsh plugin --profile <name> <pnpm-args...>`（`DSH/bin.js:116-125`，转发 pnpm）；DSH 自有子命令 `allow-version` / `revoke-version` / `version-exemptions`（`DSH/plugin-DscIHF4k.js:15-57`）。**没有** doctor、config、profiles 列表类子命令；最接近的是 `--dump-config`（合成树）与 `--dump-config-schema`（JSON Schema）。
- `dsh --version` 与 `dsh -V` 均输出 `0.2.2-rc.1`，exit 0，纯字符串、无 JSON/其他机器可读 flag。版本来源：`getDshRuntimeVersion()` 读 app-boot 自己的 package.json（`AB:1089-1093`）。
- profile 名 `desktop` 被拒绝（`DSH/bin.js:37-39`）；名含 `/`、`\`、为 `.`/`..`/`node_modules` 抛 `invalid profile name`（`AB:1364-1367`）。

## 3. 创建 profile

- `DSH_HOME=$T/home dsh --profile tokencamp --from-default-profile web --dump-config`：exit 0，wall 0.48s，stdout 44818 B / 1243 行（YAML 合成树，`# == @deepseek-ai/dsh-base` 等分隔注释），stderr 空。
- `$T/home` 递归只有 4 个文件（目录 `profiles/tokencamp/`，文件均 0644）：`package.json` 213 B（`name: dsh-profile-tokencamp, private: true, dependencies: {}, dsh.profile.bundles: [@deepseek-ai/dsh-base, @deepseek-ai/dsh-web-app]`）、`cordis.patch.yml` 217 B（注释 + `[]`）、`cordis.yml` 223 B（注释 + `[]`）、`pnpm-workspace.yaml` 61 B（`packages: [-.]`、`nodeLinker: hoisted`、`autoInstallPeers: false`）。**没有** `profiles/node_modules`、`pnpm-lock.yaml`、`.pnpm`、`package-lock.json`、`.npmrc`。
- 网络：未抓包（网络层未验证）；源码层该路径无网络/子进程调用：`runDumpConfig`→`prepareProfile`→`initProfile`（纯 fs 写，`AB:1391-1404`）→`loadProfile`→`renderConfigDump`（`DSH/dump-config-D97dwXdd.js:24-28`，`PB:217-223`）。0.48s 完成且无 lockfile/node_modules，与“没有发生安装”一致。
- 注意：`--dump-config` 与每次 boot 都会**无条件重写** `profiles/<name>/cordis.yml`（`PB:221`、`PB:239`；boot 后 mtime 变化已观察到）。
- 共享 `profiles/node_modules`：rc.1 的所有包里**没有任何代码在磁盘上创建或填充**它。仅有只读/虚拟用途：`AB:2109-2119` `computeProfileLayer` 把 `<profileParent>/node_modules` 作为进程内模块解析的“拦截层”；`AB:1436-1460` `linkedProfileRoots` 把 `<profiles>/node_modules` 当排除树；`AB:1405-1420` `removeLinkProjections` 只删除 `<profile>/.dsh-module-fallback`（0.1.5 清理）。`NM/@deepseek-ai/dsh-app-boot/README.md:140`：“Runtime resolution creates no links; runtime resolution entries occupy their package names at `$DSH_HOME/profiles/node_modules`”——是解析器里的虚拟名字，不是目录。pnpm 只在 `<profile>` 目录为 cwd 运行（`NM/@deepseek-ai/dsh-plugin-manager/lib/types/operations.js:396-397`），产物是 `<profile>/node_modules` + `<profile>/pnpm-lock.yaml`，不会落到父级。真实机器上 `~/.dsh/profiles/node_modules`（288 项）的来源：**未验证**（不是 rc.1 launcher/创建路径生成的；可能来自手工 pnpm/npm 或其它版本/Desktop，未查）。
- 触发时机：profile 创建只写上述 4 个文件（`PB:161` 在 `initializeProfileFromDefault` 内调 `initProfile`）；node_modules 只在 `dsh plugin ... add`（pnpm）时出现，app boot 不会（`runProfile`→`composeProfile`→`createRuntimeResolution`，不建链接，README:140）。

## 4. 缺失 profile

- 全新 `DSH_HOME` 下 `timeout 20 dsh --profile tokencamp --dump-config`：exit 1，stdout 0 B，stderr 为未捕获异常 + 完整 Node 堆栈：`Error: dsh: profile "tokencamp" does not exist; create it with 'dsh plugin --profile tokencamp add <package>'`（尾行 `Node.js v26.2.0`）。`timeout 20 dsh --profile tokencamp --no-open`：exit 1，同一消息。**拒绝，不自动创建**；DSH_HOME 内不产生任何文件（无 `logs/`）。
- 源码：`AB:1846-1856` `loadProfile`——`profiles/<name>/package.json` 不存在时，若名字是 shipped 模板则自动 `initProfile`，否则 :1850 抛错。这不是 `StartupError`，boot 路径不捕获（`DSH/bin.js:213-227` 只接 `StartupError`），所以没有 startup log。
- 对照：shipped 名（`acp`、`headless`、`sdk`、`sdk-minimal`、`web`，`NM/@deepseek-ai/dsh-official-bundles/lib/index.js:4-10`）**会按需自动创建**：全新 home 下 `--profile web --dump-config` exit 0，生成 `profiles/web/` 同样 4 个文件。

## 5. 坏 patch

- 垃圾 YAML（`this is: [not\n  valid: yaml`）→ exit 1，stdout 0 B，未捕获 `Error: dsh: failed to parse overlay <path>/cordis.patch.yml: YAMLException: missed comma between flow collection entries (2:8)` + js-yaml 片段 + 堆栈（`AB:4745`；profile patch 也用 `loadOverlayPatches` 读，:1823，所以标签是 "overlay"）。
- 顶层不是数组（mapping）→ exit 1：`dsh: overlay <path> must be a top-level YAML array of loader patch entries`（`AB:4748`）。
- 语法合法但 `- id: does-not-exist` / `config: {}` → **exit 0**，stdout 为完整合成树（44818 B，与基线相同），stderr 仅一行 `dsh: [<path>/cordis.patch.yml] patch: entry "does-not-exist" not found`（`AB:542` warn）。未知 id 是警告，不是失败。
- 同一 mapping 内重复 key（`id` 两次）→ exit 1 `YAMLException: duplicated mapping key (2:3)`：js-yaml 4.3.2 默认拒绝重复 key。
- 未知字段：patch 条目顶层 `bogusField: 123` → exit 0，字段原样进入合成树（dump 可见，`AB:551` `target[key] = value`）；`config` 内未知字段（`providers.tokencamp.bogus: 1`）→ exit 0 原样透传。`--dump-config` **不做插件 config schema 校验**（只检查 YAML 语法与顶层数组/条目为 mapping，`AB:4740-4756`）。这修正了既有研究 “invalid provider config fails nonzero” 在 dump 路径上的说法。
- JSON：profile 目录里的 `cordis.patch.json` 被忽略（dump 仍为默认 `provider: deepseek-official`）；文件名固定 `PROFILE_PATCH_FILENAME = "cordis.patch.yml"`（`AB:1325`、`AB:1822-1823`）。但 `--patch overlay.json` 可用（exit 0 且生效，因为按 YAML 解析）。
- YAML 库：**解析**用 `js-yaml` 4.3.2（`NM/js-yaml/package.json`；`AB:7-8`、`AB:4743`，schema `userPatchesSchema = yaml.JSON_SCHEMA.extend(!!js)` `AB:680/4513`）；**回写**用 `yaml`（eemeli）2.9.1（`NM/yaml/package.json`；`NM/@deepseek-ai/dsh-config-editor/lib/index.js:10`，`parseDocument`/`visit` 保注释）。

## 6. dsh 对 `profiles/<name>/` 的运行时写入

- `cordis.yml`：每次 dump/boot 重写（`PB:221,239`，内容固定 `PROFILE_ROOT_CONFIG` :122-126）。
- `cordis.patch.yml`：`dsh-config-editor` 保存配置时改写——目标 `profileContext.patchPath`（`dsh-config-editor/lib/index.js:24-26`），原子写 `mode: 384`（0600，:122），在 `package.json.lock` 锁内（:72）；新建行会写成 `{id, name, config}`（:105-109，即补上 `name:`），只替换的值之外保留注释（README:41）。`agent-default-model.saveSelection()`→`editor.edit(...)`（`dsh-agent-default-model/lib/index.js:53-66`）：Web UI 里改默认模型会改写 tcamp 的 patch 文件。真实机器 `~/.dsh/profiles/web/cordis.patch.yml` 为 0600（仅名字/权限）与此一致。
- `package.json`：丢弃 retired bundle 时回写（`AB:1739-1747`，`writeProfileManifest` :1701）、shipped profile bundle 元组规范化时回写（:1725-1733）、`dsh plugin add/remove` 与 `plugin allow-version`（`DSH/plugin-DscIHF4k.js:42,48`）、缺失时 `initProfile` 创建（:1393-1400）。
- `pnpm-lock.yaml`、`node_modules/`、`.npmrc`：仅经 `dsh plugin`（pnpm，`operations.js:334,396-397`）。
- `created-plugins/<id>/`：`NM/@deepseek-ai/dsh-creation-recommendations/lib/index.js:424`（包在树内但未被 dsh-base/web-app patch 挂载 → tokencamp profile 不激活；运行时未验证）。
- 瞬态：`package.json.lock`（`NM/@deepseek-ai/dsh-atomic-write/lib/index.js:12`）、`.<name>.staging-*`（`PB:157`）。
- 删除：`.dsh-module-fallback`（`AB:1405-1420`）；`--from-default-profile` 整体替换（`PB:147-201`）——实测放入的 `user-notes.txt`、`extra-dir/`、改过的 patch 内容全部消失，exit 0 无任何警告。
- sessions/storages/logs/attachments/credentials 全部在 `$DSH_HOME` 级、跨 profile 共享，**无按 profile 目录**：`sessions` ← `dshHomePath('sessions')`（`NM/@deepseek-ai/dsh-base/cordis.patch.yml:141`）；`storages` ← `dshHomePath('storages')`（:185）；attachments ← `$DSH_HOME/attachments/v1` + `$DSH_HOME/cache/attachments`（`NM/@deepseek-ai/dsh-attachment-local/lib/index.js:1000-1001`）；logs ← `$DSH_HOME/logs/startup-*.log`（`DSH/bin.js:178`）；`.credentials.yaml`、`.anonymous-user-id`（`NM/@deepseek-ai/dsh-anonymous-user-id/lib/index.js:24`）。20s boot 后实际新增：`.anonymous-user-id`（0644, 37 B）、`.credentials.yaml`（0600, 161 B）、`storages/workspace.json`（0600）；`sessions/`、`logs/`、`attachments/` 未创建。

## 7. 凭据（仅源码/README）

- 文件 schema（`NM/@deepseek-ai/dsh-credentials-local/lib/index.js:139-159`；README "The credential file"）：`version: 1`（非空文档必需；无 version 的扁平旧布局在 boot 时原地迁移，:163-193、:669-684）；`refs:` 为 `NAME → 非空字符串`（:196-205；key 语法 `REF_PATTERN = /^[A-Za-z_][A-Za-z0-9_]*$/`，`NM/@deepseek-ai/dsh-credentials/lib/index.js:13`）；`records:` 为 `<owner>/<id> → {kind: api-key, key?, env?} | {kind: grant, payload}`（:207-262）；未知顶层 key 保留并警告（:158、:734）；重复 key 拒绝（`uniqueKeys: true` :141）；空值拒绝（:201）。
- 权限：创建/替换 0600（`mode: 384` :565,:588,:623,:678；目录 0700 `448`）；group/other 可读则拒绝加载：`credentials-local: <file> is readable beyond its owner (mode 0644); run "chmod 600 <file>" before starting again`（:92-105）。
- 优先级（:14-20；resolve :480-495）：文件 `refs` > 启动环境快照（"process"） > `<cwd>/.env`（"project-env"） > `$DSH_HOME/.env`（"user-env"）（:431-443）。
- 仅凭 key 名检测 `refs.TOKENCAMP_API_KEY`：可行——用 `yaml` 2.9.1 `parse()` 或 `js-yaml` 4.3.2 `load()` 后 `Object.keys(doc.refs)`，只输出名字不输出值（在合成文件、dummy 值上实测）。需同时处理扁平旧布局（顶层名字去掉 `version`/`records`）。
- 是否打印已解析的值：在 `dsh-credentials-local`、`dsh-credentials`、`dsh-llm-pi-ai` grep `logger.*/console.*` 含 apiKey/secret/token/credential：只有 ref 名/文件路径，没有值。YAML 诊断只带错误码与行列（`describeYamlError` :117-122）。`MISSING_CREDENTIAL` 消息只含 ref 名（`NM/@deepseek-ai/dsh-llm-pi-ai/lib/index.js:2940`）。例外：启动失败报告 `$DSH_HOME/logs/startup-*.log` 明确警告可能含配置/凭据值（`DSH/bin.js:146,163`）。

## 8. 非 TTY 启动

- stdout 为管道（`[ -t 1 ]` 否）时 `timeout 20 dsh --profile tokencamp --no-open --port 0`：stdout 唯一一行 `dsh web: http://127.0.0.1:<port>/?token=<每次启动随机 token>`（`console.log`，`NM/@deepseek-ai/dsh-web-app/lib/index.js:162`），进程持续运行，20s 后被 kill（exit 124），stderr 空。冷缓存第一次 20s 内未打印任何内容；`--help` 需 13s——本机模块加载慢，启动到打印 URL 的精确耗时未验证。
- 浏览器：`handoffBrowser = config.openBrowser && !launchedThroughSsh(env)`（`dsh-web-app/lib/index.js:144`）；`launchedThroughSsh` = 启动环境快照中 `SSH_CONNECTION` 或 `SSH_TTY` 非空（`NM/@deepseek-ai/dsh-launch-environment/lib/index.js:70-77`）。开浏览器**不检查 TTY**；`--no-open` 置 `openBrowser:false`（`startup.js:25,61`）。SSH/非 TTY 下是否真会开浏览器：仅源码结论，**未做运行时验证**（规则 e：不带 `--no-open` 的启动未执行）。
- 默认 `host: 127.0.0.1`、`port: 3080`（`NM/@deepseek-ai/dsh-web-app/cordis.patch.yml:179-180`；合成 dump 489-490 行）。`--host` 通配地址被拒、`--port` 必须是数字（`startup.js:48-49`），`--port 0` 由 OS 选端口。
- 不需要 TTY 即可启动并服务（全部探针均为管道 stdio）。是否读 stdin：未验证。

## 9. 版本漂移（有界）

- `npm view @deepseek-ai/dsh@0.2.2-rc.5 version engines` → `0.2.2-rc.5`，`engines.node >=24.9.0`（未变）。dist-tags：latest=next=0.2.2-rc.5，alpha=0.2.3-alpha.3。发布时间：rc.1 2026-11-04，rc.5 2026-11-18，alpha.3 2026-11-28。
- tarball 对比（`npm pack` 仅下载、不安装）：rc.5 `lib/bin.js` 变为 1182 B 的 "installed-bin" 壳，转发到 `bin-CwxESKe-.js`；`parseDshArgs`、`resolveBoot` 与 rc.1 逐字节相同 → launcher flag 与 `--from-default-profile`/`--dump-config` 参数处理未变。app-boot rc.5：`PROFILE_PATCH_TEMPLATE`、`PROFILE_PNPM_WORKSPACE`、`initProfile`、`loadProfile`、`parsePatchList` 与 rc.1 相同 → profile 文件集未变；`dump-config-CKGOvlAq.js` 除 import 分块名外相同。`profile-boot` rc.5 新增 `userAgentProfile` 并在 `runProfile` 设 `process.env.DSH_USER_AGENT_SUFFIX = dsh-profile/<name>`（`profile-boot-QhDEDXsF.js:172-176`），其余相同。js-yaml 依赖仍 `^4.3.2`。
- 未检查：rc.5 的运行时行为（未安装/未运行）、README 变化、dsh-web-app / dsh-credentials-local 等其它包的 rc.1→rc.5 差异、0.2.3-alpha.3 全部。

## 10. Node 版本探测

- 没有 `--print-node-version` 之类 flag（全集见 `DSH/bin.js:105-108`）；`dsh --version` 只给 dsh 版本（来自 app-boot package.json，`AB:1089-1093`）。
- 外部工具可行路径（事实）：从 `dsh` 可执行文件解析包目录（`.bin/dsh -> ../@deepseek-ai/dsh/lib/bin.js`，package.json 在 lib 的上一级）读 `engines.node`；用 `#!/usr/bin/env node` 会选中的那个 `node`（启动时 `command -v node`）执行 `--version`。启动失败报告含 `nodeVersion: process.version`，但仅在 StartupError 时（`DSH/bin.js:163`）。
- 运行时 engines 检查：**没有**。所有 dsh-* lib（非 client）grep `engines.node`/`process.version`：只有插件 `engines.dsh` 兼容检查（`AB:1070-1127`）与上述报告字段。实测：Node v22.23.2（低于 `>=24.9.0`）下 `--version` 输出 `0.2.2-rc.1` exit 0，`--dump-config` exit 0 输出 44818 B，无任何警告；Node v23.11.1 下 `--version` 与 `--dump-config` **什么都不打印、exit 0**（静默空跑），原因是 `DSH/bin.js:252` `if (import.meta.main) await runCli();`，而 `import.meta.main` 在 v23.11.1 为 `undefined`（v22.23.2/v26.2.0 为 true，已实测）。“Node 太旧”没有 dsh 自己的提示，只有 npm 安装时的 EBADENGINE 警告。

## 过程披露

- 第 5 项第一轮两次 `--dump-config` 因漏导出 `DSH_HOME` 而解析到真实 `~/.dsh`：dsh 在 `loadProfile`（`AB:1848`）只做 `existsSync` 后即抛 “profile tokencamp does not exist”，未写任何文件。事后用名字/mtime 列表核对：`~/.dsh/profiles` 无 `tokencamp`、无 `logs/`、所有 mtime 与初始一致；未到达凭据文件。未读取 `~/.dsh` 下任何文件内容。
- 对既有研究的两点事实修正（非设计建议）：(a) `--dump-config` 不校验插件 config，未知 patch id 为警告且 exit 0；(b) rc.1 的 `profiles/node_modules` 是解析器虚拟拦截层，launcher 不在磁盘创建它。

## Cleanup

- 临时目录 `/tmp/tcamp-dsh-probe-MsuCCS`（934M，含 `pkg/`、`home/`、`home4/`、`rc5/` tarball、`bin/timeout` shim）已 `rm -rf` 并确认不存在；`ls -d /tmp/tcamp-dsh-probe-*` 为 0 项；指针文件 `/tmp/tcamp-dsh-probe-current` 已删除。
- 真实 `~/.dsh` 复核（仅名字/mtime）：与初始列表一致（若干 profile 与 `node_modules`；顶层 mtime 不变），未新增目录。未做任何全局安装、PATH/shell profile 变更；nvm 下其它 Node 版本仅以绝对路径直接调用。
