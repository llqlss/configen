# Configen 开发指南

本文说明当前开发环境 / 验证顺序 / 常见修改的同步要求和**版本同步**规则.

## 版本号同步

版本号单一来源是仓库根目录 [`VERSION`](../VERSION) 文件.

**变更流程**:

1. 修改 [`VERSION`](../VERSION) **(手动唯一入口)**.
2. 同步 [`Cargo.toml`](../Cargo.toml) 的 `[package].version`.`Makefile` 通过 `check-version-sync` 目标强制校验一致性,任何 `make ci` / `make app-*` / `make test` / `make lint` 都会隐式依赖.
3. 跑 `make ci` 全套验证.
4. 在 [CHANGELOG.md](../CHANGELOG.md) 增/改对应版本小节.

**不写死当前版本号** 是硬规则,分两种写法:

| 指向 | 写法 | 为什么 |
|---|---|---|
| **当前**版本(README 的「当前版本」、`.dmg` 产物名) | 只链接 [`VERSION`](../VERSION);正文不写具体号码 | 当前版本只有一个来源,bump 后不必全文替换 |
| **当时**版本(「v0.14.0 起支持」「新增于 v0.17.0」、ADR 修订块) | **字面** `vX.Y.Z` | 这是历史事实,不应随当前版本变化 |

`make check-version-sync` 除了比对 `VERSION` 与 `Cargo.toml`,还经 `check-docs-rendered` 扫描
`README.md` 与 `docs/` 的核心文档,出现**当前 VERSION 的字面值**即失败.所以当前版本一律引用
[`VERSION`](../VERSION),不要照抄它的值;历史版本仍写当时的字面 `vX.Y.Z`.

`make docs-render` 仍保留,但只是兼容工具:它把遗留的 `{{VERSION}}` 占位符渲染到 stdout /
`target/docs-rendered/`(不改源文件).新文档不需要再用占位符.

版本号遵循 [Semantic Versioning 2.0.0](https://semver.org/):

| 变更类型 | 版本段 | 例 |
|---|---|---|
| 不兼容 API 变更 | MAJOR | `0.4.0 → 1.0.0` |
| 新功能(向后兼容) | MINOR | `0.4.0 → 0.5.0` |
| Bug 修复 / 内部重构(向后兼容) | PATCH | `0.5.0 → 0.5.1` |

> **本项目当前 MAJOR 仍是 0** — 任何 schema 字段的兼容变更视为 MINOR,新增未声明行为的字段同样按 MINOR 处理;只有 schema 字段语义被改窄(老 schema 行为改变)时才考虑 MAJOR bump.

## 环境

- Rust stable(最低 1.100,`Cargo.toml` 的 `rust-version` 写着).
- macOS 10.15 或更高版本(arm64 + x86_64 双架构均支持;universal binary 一份覆盖两平台).
- 源码编译和构建安装包都需要 Xcode Command Line Tools(`clang`,`codesign` + `hdiutil` + `lipo`,系统自带).
- sccache / lld:仓库的 [`.cargo/config.toml`](../.cargo/config.toml) 把 `rustc-wrapper` 设为 `sccache`,并为两个 Darwin target 指定 clang + lld 链接,本地构建(含 `make app-*` 打包)默认需要:

```bash
brew install sccache lld
```

- `scripts/create-dmg/`,已 vendor 进仓库([create-dmg](https://github.com/create-dmg/create-dmg) v1.3.0,MIT),无需 `brew install`.
- CI 在 workflow 环境里用 `RUSTC_WRAPPER: ""` 覆盖 sccache,不要求 runner 安装;本地不设 `RUSTFLAGS` 时按 `.cargo/config.toml` 走 clang + lld.工具链设置以 [`.cargo/config.toml`](../.cargo/config.toml) 为准.

> **不再需要 `cargo-bundle`**:早期版本依赖 `cargo install cargo-bundle` 做 host 架构打包,现已被本仓库 [`Makefile`](../Makefile) 的 `make app-{arm64,x86_64,universal}` 完全替代(走自写的 `scripts/write_info_plist.py` + vendored `scripts/create-dmg`,可控 + 跨架构统一).项目在本地构建产物,对外发布走 [GitHub Releases](https://github.com/llqlss/configen/releases).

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

改公开 API 或发版前跑一次 `make check-rustdoc`:它用 `-D warnings` 生成文档,能抓住
intra-doc 断链和 doc 注释里未转义的 `<tag>`.不并入 `make ci` —— 要重编一遍文档,
日常改代码时没必要.

### 让 agent 驱动运行中的 app(`make dev-inspect`)

`make dev-inspect` 用 egui 0.37 自带的 inspection 协议打开 app:app 在 `127.0.0.1:5719`
监听,配对的外部 MCP server(`egui-mcp`,仓库根的 `.mcp.json` 已登记)就能读 AccessKit 树、
对着控件点击/输入/滚动、要一张 **app 自己 framebuffer 出的 PNG**.比"截图 + 像素坐标"那条
老路省掉三样东西:不依赖屏幕录制权限、AccessKit 边界与截图都按**逻辑点**给(不必再把窗口
坐标换算一遍)、窗口不在前台也照读照点.

```bash
cargo install egui_mcp --locked   # 一次性,装出 egui-mcp
make dev-inspect                  # 起 app(等价于 EGUI_INSPECTION=1 + eframe/inspection)
make dev-inspect ARGS="form examples/schema.example.json"   # ARGS 原样透传给 configen
```

两条红线:

- **这个 feature 只走 `make dev-inspect` 一个入口.**`app-*` / `build-*` 打包目标一律不带它
  —— 它是一条能往进程里注入输入的本地通道,而本项目的 action 能执行 shell,发布物里不该有.
- **默认绑 `127.0.0.1`,不要改成 `0.0.0.0`.**协议握手只有 magic + 版本号,**没有鉴权**,
  绑到通配地址等于把输入注入开给整个网络.

已知边界(**窗口必须真的在画**):窗口不在前台、只要还可见,读树 / 注入输入 / `screenshot` 实测
全部照常,而且截图是活帧(后台点一下控件,前后两张 PNG 的 md5 不同).反过来,app 一旦停止出帧
整条通道就死掉 —— 实测确认的是**隐藏(Cmd+H)**这一档:5 个调用全失败,连 `attach` 都失败并报
`request timed out — the app is not painting`(app 侧 20s 超时,`plugin.rs` 的 `REQUEST_TIMEOUT`).

2026-11-04 又实测到一个更细的分界:**窗口可见但被遮挡 / 不在前台时,读树和点击是可用的,
`screenshot` 会超时**.那次点 File → 检查配置文件…,菜单项与弹窗内容(`「prot」不在 schema 里`)
都是靠 `query_tree` 读到的,元素坐标也对;随后 `screenshot` 报
`the app is not painting`.原因不是"被遮挡就不能用",而是 **egui 按需重绘**:空闲窗口不产生新帧,
而 `screenshot` 要的是新帧;读树 / 点击读的是最近一帧的合成结果,所以还能用.
**别为了截图去把窗口调到前台** —— 验收菜单 / 弹窗内容读 AccessKit 树就够了.
所以"把窗口藏起来悄悄验收"这件事仍然归离屏渲染(`tests/offscreen_render_test.rs`)那条路.

### 命令「莫名变慢」时先跑 `make doctor`

`make dev` 慢下来时,**先排除环境因素再怀疑代码**.2026-09-21 那次 `make dev` 涨到
11 分钟,真凶不是代码也不是测试写法,而是 `target/debug/deps/` 里累积的 46 万个
`.rcgu.o`(增量编译漏出来的):macOS 的 `CFBundleGetMainBundle` 会在每次 notify
`unwatch` 时 `readdir` 扫一遍整个目录,47 万条目下一条本该 0.01s 的测试要跑 5.9s.

Rust 1.100 起 Cargo 换了 build 目录布局:中间产物不再平铺在 `target/<profile>/deps/`,
而在 `target/<profile>/build/<crate>/<hash>/out/`(最终二进制仍在 `target/<profile>/configen`).
`make doctor` 按新布局扫所有 `target/*/build/*/*/out`,几秒内报出 out 目录数、条目数、
最坏目录、增量编译是否被打开、磁盘余量;超阈值时直接给出清理命令.
阈值可用 `make doctor DEPS_WARN_THRESHOLD=20000` 覆盖.

### CLI 子命令的耗时基线

「`configen` 怎么这么慢」十个里有九个是拿了 **debug** 构建在跑.2000 个字段的 schema
(2026-11-04 实测,本机):

| 命令 | debug | release |
|---|---|---|
| `validate`(只 lint) | ~200 ms | ~30 ms |
| `keys`(lint + 再解析一次) | ~350 ms | ~45 ms |

两处值得记住:

- `keys` / `dump` / `check` 比 `validate` 多出来的那截是**第二次解析**(`load_schema`
  先 lint 再 `parse_schema_with_warnings`).这两次解析**不是**重复劳动:lint 走的是
  严格 serde,parse 那一侧还会做归一化,合并会改变结论 —— 所以别为了这点时间把它们并成一个.
- 同一份 schema 在 release 下只要几十毫秒,凡是将近一秒的「卡顿」先确认跑的是哪个构建.

## 多任务并行:git worktree

两个任务必须同时改这个仓库时,可用 `git worktree` 各拿一份独立 checkout:

```bash
git worktree add -b fix/xxx ../configen-xxx main
```

它只是隔离工具,不是提速工具:新 worktree 第一次构建要付一次完整编译的成本.单轮小改、只读调研、写文档,或能排队串行做完的活不必开;同时最多保留 2 个并行构建.

worktree 不隔离运行时数据:给 `.app` 烘了 `CONFIGEN_MANIFEST`(会同时写入 `CONFIGEN_TRUST_ACTIONS=1`)的话,多个实例仍可能读写同一份真实 manifest / output.验收请指向临时 manifest(`--manifest <tmp>`),不要把真实路径烘进 `.app`.

## 本地构建与发布(Makefile)

**所有分发产物通过 [`Makefile`](../Makefile) 在本地构建,对外发布走 [GitHub Releases](https://github.com/llqlss/configen/releases).**`make app-{arch}` 一站式产 `.app`(自写 `scripts/write_info_plist.py`)+ `.dmg`(vendored `scripts/create-dmg`:窗口尺寸 / 图标坐标 / 背景图 / Applications 快捷方式)+ ad-hoc codesign.

`.dmg` 的窗口布局由 `Makefile` 里的 `build_dmg_recipe` 决定,背景图是 `icon/dmg-background.png`(逻辑 660x400 内容区,文件按 2x 存 1320x800,箭头终点对准 `x=495`).`--window-size` 的值包含 28pt 标题栏,所以写的是 `660 428`,少算标题栏会把背景底部裁掉.改布局时三处要一起改:背景图尺寸、`--window-size`、`--icon` / `--app-drop-link` 坐标.这些参数靠 AppleScript 驱动 Finder 写进 `.DS_Store`,**所以 `make app-{arch}` 产 `.dmg` 需要 GUI 会话**:纯 SSH / 无头环境跑不了(`--skip-jenkins` 能出图,但布局全丢).只产 `.app` 可用 `make app-bundle-{arch}`(不调 create-dmg / Finder,headless-safe).

### 三架构 × 四系列 = 12 个核心目标

| 目标 | 行为 |
|---|---|
| `make build-{arch}` | 只编译二进制,无 `.app` / `.dmg` |
| `make app-{arch}` | `.app` + `.dmg` 一站式产出(隐式依赖 `check-version-sync`) |
| `make app-bundle-{arch}` | 只产 `.app`(无 `.dmg`);headless-safe,不调 Finder,CI / release workflow 用 |
| `make run-{arch}` | build + 关闭旧实例 + 启动对应 `.app` |
| `make repack-{arch}` | 显式重打 `.app` + `.dmg`(改 `CONFIGEN_MANIFEST` 后用) |
| `make clean-{arch}` | 删 `target/{arch}/` 整目录 |
| `make clean-all` | 清空整个 `target/` |
| `make install-tools` | 一次性装 `lld` + `sccache` |

### 通用打包流程

```bash
# 1. 同步版本号(改 VERSION 后必做)
make check-version-sync

# 2. 跑本地主检查(fmt + lint + test;CI 还会做 --locked 构建与 .app 打包)
make ci

# 3. 产出 universal .app + .dmg(双架构一站式,推荐发布产物)
make app-universal

# 产物路径:
#   target/universal/bundle/osx/Configen.app
#   target/universal/bundle/dmg/Configen_V<VERSION>_universal.dmg
```

### 发布(GitHub Releases)

对外发布通过 [GitHub Releases](https://github.com/llqlss/configen/releases) 分发:release workflow 在推送 `V*` / `v*` tag(或手动 `workflow_dispatch`)后,校验 tag 与 [`VERSION`](../VERSION) 一致,构建 universal `.app`,并上传 zip 与 `SHA256SUMS.txt`.具体触发条件与资产名以 `.github/workflows/release.yml` 为准.

**发布顺序**:先 push main,等 CI 的 `Test (macOS / stable)` job 通过,再 push `V*` / `v*` tag.同一次 push 同时触发 main CI 与 tag Release 时,曾遇到后到的 Release job 在拿到 runner 前被 GitHub 取消(`conclusion=cancelled`、`runner_name` 为空、`steps` 为 0).遇到这种情况用 `gh run rerun <run-id>` 重跑即可,不是构建失败.

本地验收 `.app` 时跑 `make app-bundle-universal`(与 release workflow 同一目标);需要 `.dmg` 再跑 `make app-universal`.

### 版本号注入路径

```
VERSION ──► Makefile BUNDLE_VERSION ──► .app/Contents/Info.plist (CFBundleShortVersionString)
                                  └─► .dmg 文件名
Cargo.toml [package].version   ──► cargo 内嵌 --version 输出 + rustc 编译期可见
```

`check-version-sync` 保证 `VERSION` 与 `Cargo.toml` 完全一致;`Makefile` 与 `Info.plist` / `.dmg` 文件名均从 `VERSION` 自动派生,无需手动同步.

### 打包产物验收清单

`make app-universal` 之后**看退出码再验产物**.2026-11-04 实测过一次:`recipe` 收尾的
`@echo "✓ $(UNIVERSAL_DMG)` 少一个右引号,`/bin/sh` 报 `unexpected EOF`,**产物全都建出来了**
但 make 以 `Error 2` 结束 —— 脚本里 `make app-universal || exit` 会把一次成功的打包判成失败.

```bash
make app-universal                       # 退出码必须是 0

lipo -info target/Configen-universal      # 必须同时含 x86_64 与 arm64
/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" \
  target/universal/bundle/osx/Configen.app/Contents/Info.plist   # 必须等于 VERSION
codesign -dv --verbose=2 target/universal/bundle/osx/Configen.app 2>&1 | grep Signature
                                          # 必须是 Signature=adhoc
target/universal/bundle/osx/Configen.app/Contents/MacOS/Configen --version
                                          # 必须打出同一版本号(产物不是空壳)

hdiutil attach -nobrowse -readonly target/universal/bundle/dmg/Configen_V<VERSION>_universal.dmg
ls /Volumes/Configen                      # 必须有 Configen.app 与 Applications 软链
hdiutil detach /Volumes/Configen
```

挂载这一步验的是用户真正拿到手的那一层:`.dmg` 是 Finder 布局 + HFS 镜像,`create-dmg`
出过事的情况下前面几项都还是绿的.整个过程不打开窗口,不打扰正在用机的人.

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

1. **枚举**:`src/schema/mod.rs` 的 `ConfigType` 加变体(serde 自动 snake_case).
2. **类型校验**:`src/schema/validate.rs`
   - `validate_item` 的 `match` 加分支.有专属规则就写 `validate_xxx`(如
     `validate_multi_enum`),否则并入通用分支.
   - `matches_type` 加 `(ConfigType::X, <期望的 JSON 形状>)`.这条决定「从 output
     文件读回存量值时,类型不匹配就回退 `default`」,漏了会让脏数据进 state.
3. **专属字段**(若有):`ConfigItem` 加 `Option<...>` + `#[serde(default)]`;
   `config_item/core.rs` 的 `new()` 初始化 + `with_xxx()`;
   `config_item/enums.rs` 加 `xxx_enabled()` / `xxx_kind()` 访问器.
4. **渲染**:`src/ui.rs` 的 `render_item_body` 加 `match` 分支 + `render_xxx`.
   ⚠️ **body 的 ui 是 left_to_right 布局** —— 一个控件必须是**单个子 ui**
   (`ui.horizontal` / `ui.vertical` / 单个 widget).连排多个兄弟控件会顺着同一行
   流出屏幕,egui 只按 `clip_rect` 裁掉,不 panic 也不警告.见 `render_string_list`
   的注释与 `tests/ui_test.rs` 的 `assert_painted_inside_screen`.
5. **`validate`**:若该字段「只对某些类型生效」,往 `src/cli/mod.rs` 的
   `TYPE_GATED_FIELDS` 加一行.凡是 serde 收得下、渲染路径却读不到的字段都要加 ——
   这类「写了等于没写」正是 `validate` 存在的理由.
6. **`type_name`**:`src/cli/mod.rs` 的 `type_name` 加分支(漏了编译不过,会提醒).
7. **三份示例必须同步**:`default_schema()`(`src/schema/mod.rs`)、
   `examples/schema.example.json`、`examples/schema.example.toml`.
   由 `default_schema_configs_match_example` 强制逐项一致;
   `tests/schema_test.rs` 里 `default_schema_is_valid` 的项数也要跟着改.
8. **测试**:schema 层(合法 + 各类非法 default)、纯函数(free function 抽出来测)、
   UI 层至少一条 `assert_painted_inside_screen`.能注入指针 / 键盘事件走真实交互更好,
   见 `clicking_a_multi_enum_chip_adds_it` 与 `typing_into_a_key_field_*`.
9. **文档**:[`docs/schema.md`](./schema.md) 的字段类型表 + 专门小节;[`docs/style-guide.md`](./style-guide.md) §38 速查表,以及 §18「完整字段参考表」—— 后者一个字段占一行,由守卫盯着.
   **细节只写一处,别处指向它** —— 同一份内容写两处就是漂移的开始.
10. **CHANGELOG**:`[Unreleased]` 的 `Added` 加一条.

> 实际漏得最多的是第 7 步(三份示例不同步,`default_schema_configs_match_example`
> 会当场抓住)和第 5 步(新增字段忘了进门控表,只有人肉 review 能抓).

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
`ItemAction` 退化成纯粹的按钮渲染描述.加触发时机 = 加一个 `TriggerSource` 变体 +
在 `trigger_action` 里派发,**不要**再写第二条调度路径.

规范文档在 [Action 参考](./actions.md);本节只讲改动约束.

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
`tests/schema_action_test.rs`.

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

1. **开关**:`manifest.log.system` > 关闭;`--log <路径>` 覆盖路径并强制开启
   (其余参数照常从 manifest 合并).`CONFIGEN_LOG` 环境变量已在 `v0.31.0` 移除,
   设置它不再有任何效果.默认不设时不建目录、不开文件、不碰磁盘.
2. **为什么配置只在 manifest、不在 schema**:sink 开得越早能落的日志越多.manifest 模式
   下顺序是「读 manifest → **开 sink** → 加载 schema」,所以 schema 解析告警
   (全部 `info!` 里最大的一类)能落盘;配置放 schema 里就必须等首个 session 读完才知道
   开不开,那一整类诊断全丢.代价是 manifest 自身的加载期日志落不了盘 —— 逻辑必然,
   `--log` 可以兜住.
3. **落点**:默认 `~/.configen/logs/configen.log`,与 post_save 日志
   (`~/.configen/logs/post_save/`)同级同源 —— 项目在 `dirs` / `font-kit` /
   `notify` 上已选跨平台一致路线,不走 `~/Library/Logs/`.
4. **格式**:`YYYY-MM-DD HH:MM:SS.mmm+ZZ:ZZ [<线程名>] <正文>`,一行一条.
   带时区偏移是有意的:取不到本地时区时会回退 UTC,那时偏移是 `+00:00` —— 一眼看得出来,
   不会与本地时间的行混在一个文件里无从分辨.线程名让交错的多线程输出能认领
   (后台线程名见 `current_log_tag` 的注释;主线程在 rustc 1.96 上叫 `main`,
   日志里统一显示 `configen`,与 stderr 那一路的前缀对齐).
   **同步写、无缓冲**:release profile 是 `panic = "abort"`,缓冲里没 flush 的日志会在
   崩溃时全丢 —— 而崩溃前那几行恰恰最值钱.stderr 那一路仍是 `[configen] <正文>`,
   **不加**时间和线程名(1400+ 条 headless 断言依赖这个格式).
5. **归档**:系统日志超过 `max_size_kb`(默认 1 MiB)轮转成 `.1`,保留 `keep_archives`
   份(默认 3).检查点由 `rotate_on_write`(默认 true)决定:false 时只在启动查一次
   (旧行为),true 时每次写之前也查 —— 兜住"某个 bug 在长跑期间刷屏",那正是启动检查
   覆盖不到的窗口.post_save 日志是另一套:写完后按 mtime 清理目录,保留
   `keep_archives` 份(默认 200),单份正文超过 `max_size_kb` 时按 UTF-8 字符边界截断.
   文件名 `<日期>_<时分秒>_<命令 basename+参数>_<ok|fail>.log`,同秒撞名追加 `-N`;
   失败与成功共用目录与上限,成功那一路由 `log_on_success`(默认 false)控制.
6. **与 `CONFIGEN_QUIET` 正交**:后者只压 stderr,不影响文件.`CONFIGEN_QUIET=1`
   + 开日志 = 终端安静、文件有内容;`report_active_sink` 那行「日志写入 `<路径>`
   (来源: --log / manifest.log.system)」就是给这种情况自报家门的 —— 来源必须带上,
   因为用户可能两处都配了路径,只有这行能告诉他谁赢了.
7. **绝不成为故障源**:目录建不了 / 文件开不了 / 写失败 / 锁拿不到全部静默降级,
   锁一律 `try_lock`(日志锁是所有线程都会碰的那把,阻塞在这里就是给死锁留门).

**并行日志的顺序靠线程名读,不靠时间戳** —— 毫秒只到 3 位,同一毫秒里多线程的先后
是真实的执行顺序里排不出来的.

### 改这块时的两个坑

- **`LOG_SINK` 那把锁必须惰性创建**(`lock_sink()` 用 `get_or_init`),不能只在 `init`
  里 `set`.不经过 `main.rs` 的入口(测试直接调 `ConfigApp::new_with`、将来别的宿主)
  从没跑过 `init`,那时 `get()` 是 `None`,`configure` 会静默什么都不做 —— sink 一个
  字节都不写,而所有调用点看起来都正常.这个坑实际发生过.
- **`OpenLog.written` 的计数必须用 `write_line_to` 的返回值累加**,不要自己按输入长度
  算:时间戳取不到时那一行短一截,算多了会提前轮换、算少了会涨过上限不轮换.

`--log` 只属于 `edit` / `form`;`validate` 在 clap 参数层就不接受它.`resolve_system` / `resolve_post_save` 是纯函数内核(外部输入全是参数),
单测直接注入参数即可,不碰进程环境 —— 改动**进程级 sink** 的端到端验证独占
`tests/log_config_e2e_test.rs` / `tests/log_config_cli_test.rs`(两个文件,因为
`LOG_SINK` 只能开一次,两条测试放一起会抢那个单例).

## UI 状态落盘(`eframe/persistence`)

`Cargo.toml` 给 eframe 开了 `persistence`,于是 `egui::Memory` 整份跨启动保留:
侧边栏宽度、分组折叠、各 `ScrollArea` 的滚动位置、内部窗口(预览 / 错误历史 / 帮助)
的尺寸与位置.落点是 `eframe::storage_dir` 下的 `app.ron` —— macOS
`~/Library/Application Support/Configen/`,Linux `$XDG_DATA_HOME/configen/`.这是本
应用**第二个**用户目录副作用,只放 UI 状态;配置 / output / 日志仍在原处
(`~/.configen/logs/`、manifest 声明的路径).

**它是 opt-in 的**:`ConfigApp::persist_egui_memory` 只认 `[ui] remember_ui_state`
(`manifest.ui > schema.ui`,缺省 false).理由是这个开关一开,应用就开始往用户目录
写文件 —— 那该由工作区作者明说,而不是由框架的默认值替所有人决定.多 session 模式下
它取**当前活动 session** 的 schema,要全工作区统一就写在 `manifest.ui` 里.

两条语义边界都是 eframe 的形状,不是我们能调的:

- **它只管写,读回不受控**.`load_egui_memory` 在 `winit_integration` 构造 `Context`
  时就跑了,那时 app 还不存在,eframe 无从问 `persist_egui_memory`.所以关掉开关后,
  已存在的那份 `app.ron` 仍会被读回,只是不再被覆写;要"从零开始"就得删文件.
- **存储按 app_id 共享,不按 manifest**.`run_native("Configen", …)` 的名字是固定的,
  同一台机器上的多个工作区共用同一份界面状态.

**`persist_window: false` 是必须的配对项**(`src/main.rs`).`persist_window` 默认
true:只要 `app.ron` 里有上次会话的窗口几何,eframe 就会拿它去
`initialize_viewport_builder`,**压过** `NativeOptions.viewport` 里的
`with_inner_size` / `with_position`.而本项目的窗口尺寸/位置是 schema 驱动的
(`window.width/height/x/y`,ADR 0004)—— 不关这个开关,第二次启动起 schema 里那几行
就再也不生效.

注意 0.36.2 里这个开关**只 gate 写**(`epi_integration::save` 那一处),**读是无条件
的**:`create_window` 里的 `load_window_settings` 不看 `persist_window`,`app.ron` 里
只要有 `window` 键,窗口就会在 app 构造之前被它摆好,谁也没机会拒绝.所以现在没人写
那个键(eframe 写不了、我们自己写的是另一个键),但别指望"按条件打开
`persist_window`"能解决问题 —— 那种方案能让某个 schema 决定要不要写,却管不住下一个
工作区读回它.

### 原生窗口的尺寸与位置

`schema` **没写 `window` 段**时,窗口几何(内框尺寸 + 外框位置)跟着
`remember_ui_state` 一起存进 `configen.window` 这个键,下次启动首帧恢复.写了
`window` 段(哪怕只写一个 `resizable`)就整段归 schema,存档里那份不参与.

这是 `Option<WindowConfig>` 而非 `Some(validate_window(..))` 的原因:解析阶段一归一化,
"没写"就永远和"写了默认值"分不开了.需要缺省尺寸的消费方自己
`validate_window(None)`.

两处约束写在 `src/app/window_geometry.rs`:

- **位置要收进显示器**.存档记的是屏幕坐标,上次在副屏上的窗口拔了副屏就落在屏幕外,
  而用户没有任何办法把它拖回来.首帧拿到 `available_monitors()` 之后,尺寸缩到最大
  那块屏、位置夹进交集最大的那个显示器;与所有显示器都不相交时只恢复尺寸、位置交给
  默认摆放.
- **单位是逻辑点**,与 `ViewportCommand::{InnerSize, OuterPosition}` 一致,读回原样
  发回去,不做缩放换算.

另外两条与 UI 状态共用:按 app_id 全局一份(不按 manifest 分),且**只在写盘那一刻
正常退出 / 30 s 自动存档**时才存 —— `kill` 或终端被关掉时,这一轮改动丢失.

两个容易走偏的点:

- **只有 `insert_persisted` 的数据会落盘**.`insert_temp` 那份带不上 `serialize_fn`
  (egui `IdTypeMap`),`Memory` 序列化时整批跳过 —— 所以 key_value 的编辑缓冲、日期
  选择器的展开态这类临时数据不会跟着上次会话回来.
- 开 `egui/persistence` 会同时给 egui_extras 的 `insert_persisted` 调用加上可序列化
  要求,而它只在 `serde` feature 里 derive(`Cargo.toml` 里那两个 feature 是配套的,
  少了哪个都编不过).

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

**内部弹窗的尺寸统一走 `app::dialog`.** 错误历史 / 帮助 / 检查 schema 三个窗口共用
`dialog::layout`,不再各写各的 `default_width` / `max_height`:

- 一律 `.resizable(false)`.`egui::Window` 默认是**可缩放**的(即使没写 `.resizable(true)`),
  `Resize` 对可缩放窗口取 `desired_size = 默认高度.max(内容高度)` 且跨帧存进 `Memory`
  —— 窗口只会变大、不会随内容或屏幕缩小,最后顶出屏幕.钉死尺寸后,窗口只由屏幕与内容决定.
- **宽度**:调用方给期望宽度,`layout` 钳到「屏幕宽 - 两侧各 24 点 - frame」,再用
  `ui.set_width` 把窗口和 `ScrollArea` 钉成同一个宽度.只设 `set_max_width` 不够:
  窗口仍可能由持久化的 `desired_size` 说了算,而滚动区按内容宽收窄,滚动条就会缩到
  内容右缘、离窗口右缘几十点.
- **高度**:`ScrollArea` 只设 `max_height`,并让 `auto_shrink` 的高度项为 `true`.
  最小体量用 `ui.set_min_height` 写在滚动区**内容**上 —— `ScrollArea::min_scrolled_height`
  会被 `auto_shrink` 的纵向收窄盖掉(实测两行报告仍只有 166 点).
- **横向** `auto_shrink` 必须为 `false`,滚动条才会落在窗口右缘.

写回归测试时注意两点:用一条真实条目测(空内容也要走同一个 `ScrollArea`,别在窗口
顶层提前 `return`),并且断言**窗口外框**而不是内容的包围盒 —— 留白正好在内容之外,
量内容永远量不出来.滚动条位置用 `test_support::vertical_scrollbar_rects` 量.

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
python3 -m json.tool examples/schema.example.json >/dev/null
cargo fmt --check
cargo test --test docs_sync_test   # 链接 / 锚点 / 字段表 / ADR 索引
```

源码注释修改通常不需要 release 构建.涉及行为时按以下顺序验证:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

(clippy 跑的是同一个 rustc 前端 + 额外 lint,是 `cargo check` 的严格超集,
能过 clippy 就必然能过 check,所以不必再单独跑一遍 `cargo check`.)

只有准备分发包时才运行 release 或 universal 打包目标.

**`cargo test --release` 是可选的一档**,不进 `make ci`:2026-11-04 实测全量
1593 passed / 4 ignored(debug 是 1595 —— 少的那 2 条是 `#[cfg(debug_assertions)]`
的检查器用例),但它要为几十个测试目标各做一次 LTO,**编译约 20 分钟、跑完 12 秒**.
所以它只在"改动了可能受优化影响的东西"(溢出、`debug_assert!` 之外的假设、
`unsafe`、浮点)时手动跑一次.`[profile.release]` 里的 `panic = "abort"` 不挡测试 ——
cargo 对测试目标自动改用 unwind,不必为此单独开 profile.
