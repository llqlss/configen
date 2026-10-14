# Configen 开发指南

本文说明当前开发环境 / 验证顺序 / 常见修改的同步要求和**版本同步**规则.

## 版本号同步

版本号单一来源是仓库根目录 [`VERSION`](../VERSION) 文件.任何"vX.Y.Z 起 / 适用版本 / 本文档对应"的位置 **不写死字符串**,而以 `VERSION` 文件 + Makefile 的自动校验为准.

**变更流程**:

1. 修改 [`VERSION`](../VERSION) **(手动唯一入口)**.
2. 同步 [`Cargo.toml`](../Cargo.toml) 的 `[package].version`.`Makefile` 通过 `check-version-sync` 目标强制校验一致性,任何 `make ci` / `make app-*` / `make test` / `make lint` 都会隐式依赖.
3. (可选) 跑一次 `make docs-render` 重新渲染文档占位符.
4. 跑 `make ci` 全套验证.
5. 在 [CHANGELOG.md](../CHANGELOG.md) 增/改对应版本小节.

> **「写死 X.Y.Z」反模式 — 引以为戒**:早期版本在 4-5 个文档中都重复了"当前版本:0.5.1"的字符串,每次 bump 都要全文替换.当前规则是 README.md 顶部[「当前版本」段](../README.md#当前版本)为**唯一显式声明**,其他文档以"见 `VERSION`"或相对链接替代.例外:`src/app/mod.rs` / `docs/style-guide.md §11` 等历史 anchor 描述特定版本引入行为,作为历史标记保留.

版本号遵循 [Semantic Versioning 2.0.0](https://semver.org/):

| 变更类型 | 版本段 | 例 |
|---|---|---|
| 不兼容 API 变更 | MAJOR | `0.4.0 → 1.0.0` |
| 新功能(向后兼容) | MINOR | `0.4.0 → 0.5.0` |
| Bug 修复 / 内部重构(向后兼容) | PATCH | `0.5.0 → 0.5.1` |

> **本项目当前 MAJOR 仍是 0** — 任何 schema 字段的兼容变更视为 MINOR,新增未声明行为的字段同样按 MINOR 处理;只有 schema 字段语义被改窄(老 schema 行为改变)时才考虑 MAJOR bump.

## 环境

- Rust stable.
- macOS 10.15 或更高版本(arm64 + x86_64 双架构均支持;universal binary 一份覆盖两平台).
- sccache,用于缓存 rustc 结果.
- lld,用于缩短 Darwin 链接时间.
- `codesign` + `hdiutil` + `lipo`,系统自带,无需额外安装.

```bash
brew install sccache lld
```

> **不再需要 `cargo-bundle`**:早期版本依赖 `cargo install cargo-bundle` 做 host 架构打包,现已被本仓库 [`Makefile`](../Makefile) 的 `make app-{arm64,x86_64,universal}` 完全替代(走自写的 `scripts/write_info_plist.py` + `hdiutil`,可控 + 跨架构统一).本项目**仅离线打包**,不发布到 crates.io / 公网包仓库.

## 日常命令

```bash
# 自动格式化
cargo fmt

# 快速类型检查
cargo check

# Clippy
cargo clippy --all-targets -- -D warnings

# 测试(并行)
cargo test

# 运行
cargo run
```

`make dev` 顺序执行 fmt / lint 和 test(clippy 已含 `cargo check`,不重复跑).`make help` 可查看构建与打包目标.

### 命令「莫名变慢」时先跑 `make doctor`

`make dev` 慢下来时,**先排除环境因素再怀疑代码**。2026-09-21 那次 `make dev` 涨到
11 分钟,真凶不是代码也不是测试写法,而是 `target/debug/deps/` 里累积的 46 万个
`.rcgu.o`(增量编译漏出来的):macOS 的 `CFBundleGetMainBundle` 会在每次 notify
`unwatch` 时 `readdir` 扫一遍整个目录,47 万条目下一条本该 0.01s 的测试要跑 5.9s。

`make doctor` 几秒内报出每个 `target/*/deps` 的条目数、增量编译是否被打开、磁盘余量;
超阈值时直接给出清理命令。阈值可用 `make doctor DEPS_WARN_THRESHOLD=20000` 覆盖。

## 多任务并行:什么时候开 worktree

两个会话同时改这个仓库会互相踩:`git checkout` 动到对方的文件、`git status` 里冒出不属于
自己的改动、编译产物互相覆盖。`git worktree` 给每个会话一份独立 checkout,而 Claude Code
进入 worktree 后**强制**拦住一切指向主 checkout 的编辑、Bash 工作目录与 git 重定向 ——
共享工作区下"不要 `reset --hard`"这条本该靠自觉的规矩,在那里变成机器强制。

**但它是隔离工具,不是提速工具。** 实测(2026-10-14,10 核机器):

| 场景 | 耗时 |
|---|---|
| 新 worktree,debug 档,从零到能跑测试 | **30 秒** |
| 新 worktree,release-dev 档,从零到能跑测试 | 4:48 |
| 主工作区,debug 档,改一个文件到能跑测试 | 9 秒 |
| 主工作区,release-dev 档,改一个文件到能跑测试 | 4:42 |

入场费就是一次完整编译,之后每次迭代的成本与主工作区**完全一样**;磁盘每个约 2G(靠
sccache 全局共享才压到这个数)。所以别指望它提速,唯一该问的是:

**这两个任务是否必须同时改这个仓库?**

- 开:一个会话在长任务上,同时要插紧急修复;多个独立特性同时推进。
- 不开:单轮小改、调研读代码、写文档、两个任务能排队串行做完。

同时最多 2 个构建 —— 单次编译吃 6~8 核,10 核机器上第 3 个只会互相等。

### 用法

```bash
# 新会话直接进:建在 .claude/worktrees/<name>/,新分支 worktree-<name>
claude --worktree fix-xxx

# 手工:需要基于某个特定分支时用它。Claude Code 的自动清理不会碰手工建的 worktree
git worktree add -b fix/xxx .claude/worktrees/xxx main
```

会话中途进:让 Claude "work in a worktree"(走 `EnterWorktree`)。子 agent 隔离:在
`.claude/agents/<name>.md` 的 frontmatter 写 `isolation: worktree`,每个子 agent 自动拿一个
临时 worktree,干完自动清。

`.claude/worktrees/` 已在 `.git/info/exclude`,不会污染 `git status`。

### worktree 不保护用户数据

`Makefile` 里 `CONFIGEN_MANIFEST` 默认指向 `~/Library/SampleApp/.../manifest.toml`,这个
**真实路径会被烘进 `.app/Contents/Info.plist` —— worktree 隔离不了它。** 多个会话同时
`make app-*` 并启动,会同时读写同一份真实 manifest 与 output。

GUI 验收仍然走既有的无头手法(见下面「无头验弹窗」,或离屏渲染出图),**不要因为"在
worktree 里"就以为安全了**。

## 离线打包(Makefile)

本项目不联网发布,**所有分发产物通过 [`Makefile`](../Makefile) 在本地构建**.`make app-{arch}` 一站式产 `.app`(自写 `scripts/write_info_plist.py`)+ `.dmg`(`hdiutil` 拖拽安装器)+ ad-hoc codesign.

### 三架构 × 三系列 = 9 个核心目标

| 目标 | 行为 |
|---|---|
| `make build-{arch}` | 只编译二进制,无 `.app` / `.dmg` |
| `make app-{arch}` | `.app` + `.dmg` 一站式产出(隐式依赖 `check-version-sync`) |
| `make run-{arch}` | build + 关闭旧实例 + 启动对应 `.app` |
| `make repack-{arch}` | 显式重打 `.app` + `.dmg`(改 `CONFIGEN_MANIFEST` 后用) |
| `make clean-{arch}` | 删 `target/{arch}/` 整目录 |
| `make clean-all` | 清空整个 `target/` |
| `make install-tools` | 一次性装 `lld` + `sccache` |

### 通用打包流程

```bash
# 1. 同步版本号(改 VERSION 后必做)
make check-version-sync

# 2. 跑全套 CI 等价验证(fmt + lint + test)
make ci

# 3. 产出 universal .app + .dmg(双架构一站式,推荐发布产物)
make app-universal

# 产物路径:
#   target/universal/bundle/osx/Configen.app
#   target/universal/bundle/dmg/Configen_V<VERSION>_universal.dmg
```

### 版本号注入路径

```
VERSION ──► Makefile BUNDLE_VERSION ──► .app/Contents/Info.plist (CFBundleShortVersionString)
                                  └─► .dmg 文件名
Cargo.toml [package].version   ──► cargo 内嵌 --version 输出 + rustc 编译期可见
```

`check-version-sync` 保证 `VERSION` 与 `Cargo.toml` 完全一致;`Makefile` 与 `Info.plist` / `.dmg` 文件名均从 `VERSION` 自动派生,无需手动同步.

## 修改 Schema 模型

增加或调整 schema 字段时,同步检查:

1. `src/schema/mod.rs` 的 serde 结构和 `src/schema/validate.rs` 的校验.
2. `examples/schema.example.json` **与** `examples/schema.example.toml` 的完整示例.
3. [`docs/schema.md`](./schema.md) 的字段表和示例.
4. `src/schema/mod.rs` 的 `default_schema()`,如果字段影响默认界面.
5. `tests/schema_test.rs` 的合法 / 非法输入覆盖.
6. `src/app/` / `src/ui.rs` 的运行时行为.

内置默认 schema 和示例 schema 的 title/window/output/theme/ui 以及核心 configs 由测试约束为一致.

## 新增一个字段类型

0.10.0 那一轮连加了 5 次,流程固定成下面 10 步.顺序无所谓,但**漏掉任何一步
`make ci` 都会红** —— 这正是把它写下来的理由:不靠记忆.

1. **枚举**:`src/schema/mod.rs` 的 `ConfigType` 加变体(serde 自动 snake_case)。
2. **类型校验**:`src/schema/validate.rs`
   - `validate_item` 的 `match` 加分支。有专属规则就写 `validate_xxx`(如
     `validate_multi_enum`),否则并入通用分支。
   - `matches_type` 加 `(ConfigType::X, <期望的 JSON 形状>)`。这条决定「从 output
     文件读回存量值时,类型不匹配就回退 `default`」,漏了会让脏数据进 state。
3. **专属字段**(若有):`ConfigItem` 加 `Option<...>` + `#[serde(default)]`;
   `config_item/core.rs` 的 `new()` 初始化 + `with_xxx()`;
   `config_item/enums.rs` 加 `xxx_enabled()` / `xxx_kind()` 访问器。
4. **渲染**:`src/ui.rs` 的 `render_item_body` 加 `match` 分支 + `render_xxx`。
   ⚠️ **body 的 ui 是 left_to_right 布局** —— 一个控件必须是**单个子 ui**
   (`ui.horizontal` / `ui.vertical` / 单个 widget)。连排多个兄弟控件会顺着同一行
   流出屏幕,egui 只按 `clip_rect` 裁掉,不 panic 也不警告。见 `render_string_list`
   的注释与 `tests/ui_test.rs` 的 `assert_painted_inside_screen`。
5. **`--validate`**:若该字段「只对某些类型生效」,往 `src/cli.rs` 的
   `TYPE_GATED_FIELDS` 加一行。凡是 serde 收得下、渲染路径却读不到的字段都要加 ——
   这类「写了等于没写」正是 `--validate` 存在的理由。
6. **`type_name`**:`src/cli.rs` 的 `type_name` 加分支(漏了编译不过,会提醒)。
7. **三份示例必须同步**:`default_schema()`(`src/schema/mod.rs`)、
   `examples/schema.example.json`、`examples/schema.example.toml`。
   由 `default_schema_configs_match_example` 强制逐项一致;
   `tests/schema_test.rs` 里 `default_schema_is_valid` 的项数也要跟着改。
8. **测试**:schema 层(合法 + 各类非法 default)、纯函数(free function 抽出来测)、
   UI 层至少一条 `assert_painted_inside_screen`。能注入指针 / 键盘事件走真实交互更好,
   见 `clicking_a_multi_enum_chip_adds_it` 与 `typing_into_a_key_field_*`。
9. **文档**:[`docs/schema.md`](./schema.md) 的字段类型表 + 专门小节;[`docs/style-guide.md`](./style-guide.md) §38 速查表,以及 §18「完整字段参考表」—— 后者一个字段占一行,由守卫盯着.
   **细节只写一处,别处指向它** —— 同一份内容写两处就是漂移的开始.
10. **CHANGELOG**:`[Unreleased]` 的 `Added` 加一条。

> 实际漏得最多的是第 7 步(三份示例不同步,`default_schema_configs_match_example`
> 会当场抓住)和第 5 步(新增字段忘了进门控表,只有人肉 review 能抓)。

## 修改保存逻辑

保存相关修改需要分别考虑:

- auto debounce.
- manual Apply.
- 启动同步.
- 启动期决定 output 路径(`output.path` / `--output`),运行期不可变 ——
  File 菜单的 `Open` 已移除,别再假设存在"用户刚换了路径"这个时刻.
- 写盘失败后的 dirty 保留.
- 保存成功后的 action 派发(`TriggerSource::Save`,见 [修改 Action 执行](#修改-action-执行)).

`write_output` 应继续按 schema 顺序构造新 object,避免使用旧 output 作为写入基础.

## 修改 Action 执行

「调用外部脚本」只有**一条**运行时路径:

```
TriggerSource → SchemaSession::trigger_action → ActionSpec::plan() → io::spawn_plan → run_plan
```

DSL 的三种来源(`[actions.<name>]` 新写法、`[post_save]`、`[[configs.actions]]` 旧写法)
在 parse 阶段全部归一进 `ConfigSchema.actions`(`ActionBook`),运行时**只查这本注册表** ——
`ItemAction` 退化成纯粹的按钮渲染描述。加触发时机 = 加一个 `TriggerSource` 变体 +
在 `trigger_action` 里派发,**不要**再写第二条调度路径。

规范文档在 [Action 参考](./actions.md);本节只讲改动约束。

执行层包含进程管理/线程通信/错误展示和日志写入.修改时保持以下约束:

- UI 线程不得等待子进程.
- 超时后必须 kill 并回收子进程.
- shell=false 时 args 保持独立参数.
- shell=true 时 args 被忽略.
- `${...}` 在正确的执行字段中替换(`ShellCommand::shell` 决定替换 `command` 还是 `args`).
- 占位符解析只有 `ActionContext::resolve` 一个入口,**不要**再写按 token 名字做 `str::replace` 的私有函数.
- 完整 stderr / stdout 同时进入错误列表和日志文件.
- 执行失败不得改变 output 保存成功状态.
- `[actions.<name>]` 执行成功后仍要回一条 `PostSaveSummary`(`ActionPlan::empty` 的用途)—— 少回一条会让 `blocking = true` 的 session 永久锁死.

参数与停止策略优先用「断言 `ActionSpec::plan` 的产物」来验证 —— `plan.commands`
就是执行器最终看到的命令,不必真跑子进程(`tests/io_test.rs::plan_of_cfg` 是入口).
shell 解析行为、并发、重试等需要真实进程的语义放在 `tests/io_action_test.rs`.
触发时机与新旧写法等价性放在 `tests/action_trigger_test.rs`;DSL 解析 / 归一化放在
`tests/schema_action_test.rs`。

### 串行 worker 模式(`serial: true`)

`ShellCommand.serial: bool`(v0.5.2 起)把命令标记为「串行执行」:

- `spawn_plan` 检测到任意一条 `serial: true` 命令后,会按 `command`
  字符串哈希到全局 `SERIAL_WORKERS: LazyLock<Mutex<HashMap<String, Sender>>>` 表,
  把 job 发给对应 worker 的 mpsc channel. 同一 `command` 字符串共享一个 worker.
- `serial_worker_loop` 永久阻塞 `recv`,逐个跑 `run_plan`.
  空闲不消耗 CPU;进程退出时由 OS 回收.
- `serial: false`(默认)仍走原始 `thread::spawn` fire-and-forget 路径,行为与
  0.5.1 完全一致.
- 测试守护位于 `tests/io_test.rs::serial_commands_with_same_command_share_worker`
  / `serial_commands_with_different_command_run_in_parallel` /
  `serial_false_command_still_runs_concurrently_as_before`.

修改这块时要保持的不变量:

- 串行路径与并发路径的 `PostSaveSummary` 输出**必须完全一致**(复用 `run_plan`,
  不要在两条路径上各自实现汇总逻辑).
- `SERIAL_WORKERS` 是单进程全局静态,**不要**带 schema 生命周期.
- worker key 仅用 `command` 字符串,**不要**把 `args` / `shell` 加入 key
  (语义是"同一 shell 命令的多次触发天然串行",跨 args 也要串行).
- `cfg` 中第一条 `serial: true` 命令的 `command` 字符串作为该 job 的 worker key.
  若列表含多条 `serial: true` 且 `command` 不同,行为未定义(plan 阶段决策是
  取第一条;后续若要支持多条不同,扩展成"每个 serial 命令独占 worker").

## 运行期日志

`info!`(`src/log.rs`)默认只写 stderr,**落盘是 opt-in 的**:

1. **开关**:`--log <路径>` > `CONFIGEN_LOG` > 关闭。`CONFIGEN_LOG` 取哨兵值
   `1` / `true`(忽略大小写)时走默认路径,取其它值则原样当路径。默认不设时
   不建目录、不开文件、不碰磁盘。
2. **落点**:默认 `~/.configen/logs/configen.log`,与 post_save 日志
   (`~/.configen/logs/post_save/`)同级同源 —— 项目在 `dirs` / `font-kit` /
   `notify` 上已选跨平台一致路线,不走 `~/Library/Logs/`。
3. **格式**:`YYYY-MM-DD HH:MM:SS [configen] <正文>`,一行一条。**同步写、无缓冲**:
   release profile 是 `panic = "abort"`,缓冲里没 flush 的日志会在崩溃时全丢 ——
   而崩溃前那几行恰恰最值钱。stderr 那一路仍然是原来的 `[configen] <正文>`,
   不加时间戳(1400+ 条 headless 断言依赖这个格式)。
4. **归档**:超过 1 MiB 时在**下次启动**轮转成 `.1`,保留 3 份。跨天不切换文件
   (同一份文件按时间顺序追加),所以不存在"写到一半换文件"的问题。
5. **与 `CONFIGEN_QUIET` 正交**:后者只压 stderr,不影响文件。`CONFIGEN_QUIET=1`
   + 开日志 = 终端安静、文件有内容;`init` 成功后那一行「日志写入 `<路径>`」
   就是给这种情况自报家门的。
6. **绝不成为故障源**:目录建不了 / 文件开不了 / 写失败 / 锁拿不到全部静默降级,
   锁一律 `try_lock`(日志锁是所有线程都会碰的那把,阻塞在这里就是给死锁留门)。

`--log` 与 `--validate` 互斥(`CliCommand::Validate` 不带 `opts`,支持它只能靠
静默忽略)。日志的**内容**由 `src/log.rs` 的 `write_line_to` 单元测试兜底,
端到端只验证"文件被创建"(`tests/cli_e2e_test.rs`)。

## 修改 Item Actions

`ItemAction` 现在只是**按钮渲染描述**:执行期一律读 `ActionSpec`.新增能力
(env / cwd / stdin / retry / when / parallel)一律加在 `ActionSpec` 上,**不要**
加在 `ItemAction` / `PostSaveConfig` / `ShellCommand` 上 —— 后三者只作为旧写法别名
存在,parse 之后就没人再读它们,而且它们在测试里有上百处 struct 字面量.

需要额外注意:

- `ItemAction` 不含 `enabled` 字段:点击本身就是启用.校验时不要硬塞冗余开关.
- 校验函数 `validate_actions` 静默丢弃空 label / 空 commands,保证单条按钮配置错误不影响整个 item.
- 按钮点击通过 `egui::Memory` 临时槽传给 app 层 (`ACTION_CLICK_KEY`),不要改 `render_item` 签名.
- 新增 origin 字段后,`PostSaveError` / `PostSaveSummary` / 日志正文都要携带来源标签.
- toast 文案根据 origin 分支:`"post_save"` 显示为 `post_save:...`,其他显示完整 origin(例如 `action:product_config.upload:...`).
- 按钮的**水平对齐是字段级** `actions_align`;**不要**给 `ActionSpec` 加 per-action 的 `align` ——
  egui 的一行布局没法让同一字段上的按钮各自左右分开,加了也只会是个解析了没人读的字段.

修改涉及 schema / io / ui / app 四层时,按 `tests/schema_test.rs` -> `tests/io_test.rs` -> `tests/ui_test.rs` 顺序验证.

## 修改 UI

egui 是 immediate mode UI,每帧都会重新执行渲染代码.注释应解释借用边界/样式恢复/popup id 和线程限制,不要记录开发过程.

字段 `size` 同时影响文字和控件 spacing.任何临时 style 必须在闭包结束后恢复.ComboBox popup 延迟渲染,需要单独应用 `StyleModifier`.

所有可关闭的临时窗口应支持标题栏 `X` 和 `ESC`.persistent toast 不自动过期,避免用户错过错误.

**弹窗高度要跟着内容走,别写 `default_height`.** `egui::Window` 默认是可缩放的(即使
没写 `.resizable(true)`),而它的 `Resize` 对可缩放窗口取

```
size[高] = desired_size[高] = 默认高度.max(内容高度)
```

这个 `desired_size` 还会跨帧留存在 `Memory` 里.于是 `default_height(N)` 的实际效果是
"**永远至少 N 点高**" —— 只有两行内容也是一块 N 点高的空板.`Window::new` 自带的
`resize.default_size` 是 `[340, 420]`,所以连不写尺寸的窗口也有这个下限.

要按内容收缩就**只设上限**(`.max_height(..)`),并且把里面 `ScrollArea` 的
`auto_shrink` 高度那项写成 `true` —— 写成 `false` 会让滚动区撑满可用高度,把
"不设默认高度"整个抵消掉,两处必须一起改(踩过两次:「检查 schema」和「错误历史」).

写回归测试时注意:**走提前 `return` 的空内容不算数**.那两个窗口在"报告为空 / 没有错误"
时都不经过 `ScrollArea`,而起作用的就是它 —— 拿空内容测,改不改都是绿的.用一条真实
条目测,并断言窗口外框高度(内容的包围盒里没有那块空白,量它永远量不出来).

## 无头验弹窗:两个现成手法

弹窗要点击才出现,而这台机器上 macOS 辅助功能权限挡住了 CGEvent 注入 —— 但**无头测试
里注入事件是通的**.这两件事容易混为一谈,所以记下来.

**量窗口的外框 / 画面上的文字**用 `test_support::paint_two_frames`:

```rust
let (texts, rect) = paint_two_frames(|ctx| render_xxx_window(&mut app, ctx));
```

它跑**两帧**(`Window` 第一帧只量尺寸,一帧几乎什么都量不到),把文字交给
`rendered_texts` / `shows`,外框用 `window_height_of(rect, "窗口名")` 换算成高度.
要求窗口**居中锚定** —— 探针问的是"屏幕正中这块归哪个窗口",改了锚点就探不到了.

**点某个按钮**用同一套事件注入(见 `tests/ui_test.rs` 的 `click_at`),关键是坐标不要
写死:

```rust
let (_, _) = /* 先跑两帧 */;
let at = center_of_label(&rendered_text_rects(&out.shapes), "清空").expect("没找到按钮");
let btn = |pressed| egui::Event::PointerButton { pos: at, /* Primary */ pressed, .. };
// PointerMoved + 按下 + 抬起,三件事在同一帧里
```

座位从**上一帧画出来的按钮文字外接矩形**取 —— 窗口宽度随文案变,写死的坐标下文案
一改就点到别处去了,而那种失败表现为"测试红了但代码没改",很难查.

该断言**状态变了**,不是"按钮画出来了":按钮画着、点了没反应,是这类代码最典型的
坏法,而按文字断言完全看不出来(标签照样画着).

## 修改样式系统

新增顶层样式字段(如 `spacing_scale` / `motion`)时,按以下 5 步走:

1. 在 `src/schema/mod.rs` 的 `ConfigSchema` 加 `Option<...>` + `#[serde(default)]`.100% 向后兼容的硬约束.
2. 在 `src/schema/style.rs` 的 `ItemResolvedView` 加对应 `Copy` 字段(保持热路径零分配).
3. `for_item` / `for_group` 内部委托到 `for_item_in_schema(item, schema_ctx)` 重载,旧签名调用点零变化.
4. `compute_item_views` / `compute_group_views` 在 `src/app/mod.rs` 接收 `Option<&ConfigSchema>` 并透传.
5. 单元测试 + 至少 1 个 `tests/ui_test.rs` 回归覆盖 + `docs/style-guide.md` 新增专门小节 + `examples/schema.style-gallery.toml`(单一特性)或 `examples/schema.example.toml`(组合用法)加最小示例 + `CHANGELOG.md` `[Unreleased]` 加一行.

**硬规则**:`spacing_scale` / `motion` 不应该影响 toast / 状态栏 / 错误历史.这三块走硬编码色,本次及未来都不动.如发现需要联动,先开 issue 讨论,不要在样式字段里偷偷加 hook.

## 注释和文档规范

- 注释说明当前约束/原因和收益.
- 不记录版本编号/修复经过或被替换的实现.
- 可以比较同时存在的方案,例如 direct exec 与 shell mode.
- 对代码直接表达清楚的操作不添加重复注释.
- 中文说明使用英文标点,保持源码展示一致.
- README 面向"从零跑起来",[`docs/schema.md`](./schema.md) / [`docs/style-guide.md`](./style-guide.md) / [`docs/actions.md`](./actions.md) / [`docs/manifest.md`](./manifest.md) 面向按字段查阅,architecture 面向模块边界,development 面向维护流程.内容该放哪份文档,判据见 [文档导航](./index.md#内容该放哪份文档).

## 验证顺序

文档或示例修改:

```bash
python3 -m json.tool schema.example.json >/dev/null
cargo fmt --check
```

源码注释修改通常不需要 release 构建.涉及行为时按以下顺序验证:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

(clippy 跑的是同一个 rustc 前端 + 额外 lint,是 `cargo check` 的严格超集,
能过 clippy 就必然能过 check,所以不必再单独跑一遍 `cargo check`.)

只有准备分发包时才运行 release 或 universal 打包目标.
