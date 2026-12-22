# Configen

[![CI](https://github.com/llqlss/configen/actions/workflows/ci.yml/badge.svg)](https://github.com/llqlss/configen/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE)

Configen 是一个 macOS 桌面配置编辑器:给它一份 JSON Schema,就能生成可用的设置界面,不用自己写 UI.改完以后,它把配置写回 schema 指定的 JSON 或 TOML 文件.全部在本机运行,不收集也不上传数据.

![Configen 配置界面示例](docs/assets/screenshot.png)

<sub>示例界面:用 `examples/schema.scenario-gallery.toml` 生成的设置界面.</sub>

[安装](#安装) · [快速开始](#快速开始) · [文档导航](#文档导航) · [参与贡献](#参与贡献)

## 功能

- 12 种字段类型:`boolean` / `string_enum` / `integer` / `number` / `string` / `color` / `path` / `multi_enum` / `string_list` / `key_value` / `combo` / `date`.另有 `secret` 掩码输入与 `monospace` 等宽显示;`path` 字段输入时自动补全;也支持点号 key、`show_when`、`extends`、分组容器、`profiles` 与 `recipes`.
- 三种保存方式:`auto` 改动后自动保存、`on_blur` 失焦保存、`manual` 手动 Apply.支持撤销 / 重做、生成结果预览,以及 schema 文件变化后的自动重载.
- 外观可定制:字段级 `emphasis` / `accent` / `preset` 样式、`spacing_scale` / `motion` 设计 token 与 `groups[]` 分组.完整说明见 [UI 样式定制](docs/style-guide.md).
- 一份 manifest 可以注册多份 schema:左侧栏点选切换,各 session 的 output、撤销栈和后台任务相互隔离.见 [多 Schema 管理](docs/manifest.md).
- `[actions.<name>]` 可以响应按钮点击、保存后和加载后三种触发:支持 `when` 条件、重试、占位符、超时与并行.旧的 `[[configs.actions]]` 与 `[post_save]` 仍兼容.
- `validate`、`check`、`dump`、`set`、`diff`、`doctor` 等子命令可用于脚本和 CI;另有只读 MCP server.

## 安装

从 [GitHub Releases](https://github.com/llqlss/configen/releases) 下载 `Configen_V<版本>_universal.zip`(附 `SHA256SUMS.txt`),解压后把 `Configen.app` 拖入「应用程序」.首次打开若被 Gatekeeper 拦截,在「系统设置 → 隐私与安全性」里放行.

要在终端使用 `configen`:打开 App,在「文件」菜单点「安装命令行工具…」,它会把 App 内的二进制链接到 `/usr/local/bin/configen`.

不发布到 crates.io.也可以用 [`Makefile`](./Makefile) 的 `make app-{arm64,x86_64,universal}` 在本地生成 `.app` + `.dmg`(ad-hoc codesign,无需 Apple Developer ID).`make app-universal` 会合成 arm64 + x86_64 的胖二进制,一份产物覆盖 Apple Silicon 与 Intel Mac.

## 快速开始

从[安装](#安装)拿到 App 后,先准备一份 `schema.json`:

- 已有配置文件:运行 `configen init 配置文件` 从它反推 schema(默认写到配置文件旁的 `schema.json`,输入本身叫 `schema.json` 时则是 `schema.schema.json`,可用 `--output` 指定),再按它打印的「下一步」运行 `configen edit <schema 文件>`.
- 只想试一下:把 [examples/schema.example.json](examples/schema.example.json) 复制到下面任一查找位置,改名为 `schema.json`,然后打开 Configen(或运行 `configen edit schema.json`).

### Schema 查找顺序

1. `$CONFIGEN_SCHEMA` 指定的文件.
2. 工作目录下的 `schema.json`.
3. 可执行文件同目录下的 `schema.json`.
4. `~/configen/schema.json`.

### Schema 找不到 / 解析失败时的行为

- 4 个位置全部没有 `schema.json` / `schema.toml`:弹窗说明「未找到 schema 文件」并列出查找过的目录,关掉后顶部仍有常驻警示条.程序用内置示例 schema 继续运行,但启动时不写盘.
- 找到 `schema.json` 但读盘失败(权限 / IO):状态栏告警并列出错误详情,用内置默认配置继续运行.
- 读出来了但 JSON 解析失败 / 关键字段缺失:同上,用内置默认配置继续运行;非法项被丢弃,合法项继续加载.

无论哪种情况都不会因 schema 问题拒绝启动.

### 从源码运行

本地开发需要 Rust stable(最低 1.100)与 macOS;源码编译和打包都需要 Xcode Command Line Tools(clang 经 lld 链接).仓库的 [`.cargo/config.toml`](./.cargo/config.toml) 默认用 sccache 缓存编译,并让 Darwin 目标经 clang 调 lld 链接,所以先 `brew install sccache lld`.完整环境说明见[开发指南](docs/development.md#环境).

```bash
brew install sccache lld
cp examples/schema.example.json schema.json
cargo run
```

应用会根据 `schema.json` 生成表单,并把配置写入 `output.path`.

> 示例里的 `output.path` 指向 `~/.config/configen/…` 下的真实路径.直接对着 `examples/` 跑 `edit` / `form` 会写这些文件.想拿示例试手,先 `cp` 一份,把 `output.path` 改成临时位置再跑.

### 命令行

```bash
configen                      # 打开编辑器(等同 configen edit)
configen edit [schema]        # 显式子命令;可给 schema 路径
configen form <schema>        # 一次性表单:填完提交,结果写到 stdout
configen validate <path>...   # 只校验 schema / manifest,不开窗口
configen completion <shell>   # 生成补全脚本
configen keys <schema>        # 列出字段 key / 类型 / 默认值(TSV / --json)
configen dump <schema>        # 输出合并后的完整配置(默认值 + output 文件)
configen set <schema> k=v...  # 无头写入一个字段(--set-json / --dry-run / --check)
configen check <schema> [--strict]  # 检查配置文件里哪些键 / 值不会生效
configen test <schema> --cases configen.cases.toml  # 跑 schema 案例
configen init <config>        # 从现有配置反推 schema(--output / --force / --defaults type|current)
configen meta-schema          # 输出 schema 的 JSON Schema 2020-12(--write <path> [--force])
configen history <schema>     # 列出 output 的历史备份;--restore <path> 先备份再恢复
configen merge <schema> <left> <right> --prefer mine|theirs  # 按字段合并
configen mcp [--schema <path>]  # 只读 MCP stdio server
configen doctor [schema]      # 诊断 schema / manifest / output / action
configen diff <schema> <left> <right>  # 对比两份配置(只读)
configen install-cli          # 把当前 App 的二进制链接到 /usr/local/bin/configen
configen version              # 打印版本号
```

无子命令等同 `configen edit`.全局 `-v` / `--version` 与 `configen version` 打印版本号;`-q` / `--quiet` 只作用于 `edit` / `form`(含默认启动).

常用示例:

```bash
configen validate --strict schema.json
configen check schema.json --strict
configen dump schema.json --format json | jq .server
configen set schema.json server.port=9090 --dry-run
name=$(configen form ./profile.toml --json | jq -r .name)
```

完整选项、退出码与 `validate` 的 JSON 输出见 [docs/cli.md](docs/cli.md).


### 环境变量

| 变量 | 作用 |
|---|---|
| `CONFIGEN_SCHEMA` | 指定 schema 文件路径(manifest 不存在时生效) |
| `CONFIGEN_MANIFEST` | 指定 manifest 文件路径(最高优先级) |
| `CONFIGEN_TRUST_ACTIONS=1` | 信任隐式发现的 load/save action(与 `--trust-actions` 等价) |
| `CONFIGEN_QUIET=1` | 隐藏启动诊断日志 |

## 多 Schema 管理(manifest 模式)

一个实例里管多份配置:写一份 `manifest.json` 注册所有 schema,左侧栏点选切换,各 session 的 output / 撤销栈 / 后台任务完全隔离.手动保存模式下,有未应用修改的 tab(以及侧边栏那一行)带黄色圆点,上次写盘失败的带红点 —— 不必切过去就知道哪份配置没落盘、哪个出错了.

```json
{
  "version": 1,
  "schemas": [
    { "id": "app-main", "name": "主配置", "path": "~/configen/schema.json" },
    { "id": "app-quick", "name": "快速开关", "path": "~/configen/quick_toggle.json" }
  ]
}
```

完整字段(含 `title` / `theme` / `font` / `ui` 等覆盖、`log` 与 `lock_edits`)、启动查找顺序与 `validate` 能提前查出什么,见 [多 Schema 管理](docs/manifest.md).

## 支持的格式

| 文件 | 支持的输入格式 | 支持的输出格式 | 默认 |
|---|---|---|---|
| `manifest`(含 `manifest.json` / `manifest.toml`) | JSON, TOML | JSON, TOML | 按扩展名 |
| `schema`(含 `schema.json` / `schema.toml`) | JSON, TOML | 不写盘 | 按扩展名 |
| `output`(用户编辑的配置文件) | JSON, TOML | JSON, TOML(preserve-on-rewrite) | 由 `output.format` 决定,缺省 JSON |

- 同目录下同名的 `manifest.json` 与 `manifest.toml`(或 `schema.json` 与 `schema.toml`)同时存在时,JSON 胜出.显式 `CONFIGEN_MANIFEST` / `CONFIGEN_SCHEMA` 按其自身的扩展名解析,不参与 JSON 优先回退.无法识别或缺扩展名的路径按 JSON 处理.
- `output.format: "toml"` 时写盘走 `toml_edit::DocumentMut` 的 read-modify-write:保留用户注释、空行、原始键序、顶层 key 和 schema 不知道的表(如 `[extra_module]`);在 schema 管理的表内,schema 声明的 key 始终写当前 state 值,不在 schema leaf 集合内的 key 会被清理;行内表形状不变.遇到 `null` 或混合类型数组,在动盘前报 `OutputWriteError::UnsupportedType`.
- 示例入口见 [examples/README.md](examples/README.md);`examples/schema.example.json` 是通用 schema 示例.

## Schema 示例

```json
{
  "title": "应用配置",
  "output": {
    "path": "~/.config/my-app/config.json",
    "save_mode": "auto"
  },
  "configs": [
    {
      "key": "enable_logging",
      "label": "启用日志",
      "type": "boolean",
      "default": true
    },
    {
      "key": "log_level",
      "label": "日志级别",
      "type": "string_enum",
      "default": "info",
      "options": ["debug", "info", "warn", "error"]
    },
    {
      "key": "server.port",
      "label": "服务器端口",
      "type": "integer",
      "default": 8080
    }
  ]
}
```

完整示例见 [examples/schema.example.json](examples/schema.example.json),字段说明见 [docs/schema.md](docs/schema.md).

## 文档导航

完整文档入口见 [docs/index.md](docs/index.md).

| 想查什么 | 去哪 |
|---|---|
| schema 顶层字段、`configs[]`、12 种字段类型、点号路径、过滤字段 | [Schema 编写参考](docs/schema.md) |
| 所有 `configs[].*` / `groups[].*` 样式字段、`ConfigItem` 61 个键的完整字段参考表、设计系统、全局字体 | [UI 样式定制](docs/style-guide.md) |
| Action 三种触发时机、完整字段表与旧写法迁移 | [Action 参考](docs/actions.md) |
| 多 Schema 管理与工作区级覆盖 | [多 Schema 管理](docs/manifest.md) |
| 命令行完整参考:选项、退出码、`validate` 输出 | [docs/cli.md](docs/cli.md) |
| 示例索引与阅读路线 | [examples/README.md](examples/README.md) |
| 模块边界、数据流、设计约束 | [架构说明](docs/architecture.md) |
| 开发环境、验证顺序、本地构建与发布 | [开发指南](docs/development.md) |
| 重要设计决策与权衡(ADR) | [决策记录](docs/decisions/) |

## 保存与交互

完整说明见 [保存与交互参考](docs/interaction.md).

`output.save_mode` 可选 `auto` / `on_blur` / `manual`:

- `auto`:字段变化后按 `auto_save_interval_ms` 合并频繁写入.状态栏显示保存时间或失败原因;临时 IO 错误会保留 dirty 状态,下一次更新继续尝试写盘.带 `blocking` 的 save action 会把自动保存推迟到输入框失焦后,避免禁用界面时清掉输入焦点;没有 blocking 时仍按 150ms 实时落盘.
- `on_blur`:文本输入框失焦时保存,同一个输入框里连续打字不写盘;勾选框、下拉框、滑块仍按 `auto_save_interval_ms`.带 `blocking` 的 save action 在离开所有输入框后合并执行一次.
- `manual`:字段变化只更新内存和未保存状态;点状态栏右下角的 Apply 或按 `Cmd/Ctrl+S` 才写入文件.

schema 里没写 `output.path` 时改动不会落盘,状态栏会直接提示.

启动时 `output.path` 指向的已有文件读不出来(JSON / TOML 语法坏了、顶层不是对象、路径是目录……),Configen 不会用 schema 默认值顶上:状态栏显示 `读取 <输出路径> 失败:<原因>;自动保存已暂停`,并弹一条错误 toast.修好文件后点「↻ 重新读取」;也可以直接编辑并显式保存(Apply / Cmd+S),用当前界面值重建文件.

### 状态栏上的 schema 诊断

schema 文件有毛病时(键名拼错、值认不得、颜色在某个主题下看不见……),状态栏左端显示 `⚠ schema: 1 项错误 / 2 项警告`.点开「检查 schema」看完整报告:它与 `configen validate` 是同一套检查,结论逐字相同;只有警告时用灰不用红.数字来自最近一次加载 / 重载,点开窗口时是现查的,两者可能不一致.

### 生成结果预览

Edit →「预览生成结果」显示当前配置会写成什么:目标文件路径、语法高亮的 JSON / TOML 正文,与真正落盘的字节逐字节一致.字段有未保存修改时正文上方会多一行「(含未保存的修改)」.渲染失败时窗口会红字写「这份配置写不出去:」和具体原因.没有 `output` 段的 schema 也能开,按 JSON 展示当前值并说明不会写文件.

### 搜索、缩放与撤销

- `Cmd/Ctrl+F` 搜索字段:按字段 label 或 key 匹配,大小写不敏感;命中的字段 label 带下划线,命中在折叠的分组里时会自动展开该组并滚到第一条.没有匹配时显示「没有匹配的字段」.
- 界面缩放:`Cmd/Ctrl` + `+` / `-` / `0`,步长 0.1,范围 0.2 ~ 5.0,不写进 schema.
- 撤销栈最多保留 50 步(全局);同一字段 800ms 内的连续改动并成一步.

### 快捷键

| 快捷键 | 动作 |
|---|---|
| `Cmd/Ctrl+Z` | 撤销一个字段的改动 |
| `Cmd/Ctrl+Shift+Z` | 重做 |
| `Cmd/Ctrl+Shift+R` | 全部重置为默认 |
| `Cmd/Ctrl+S` / `Cmd/Ctrl+Enter` | manual 模式立即 Apply;auto 模式立刻把待写的改动落盘 |
| `Cmd/Ctrl+F` | 搜索字段 |
| `Cmd/Ctrl+C` | 没有选中文字且焦点不在输入框时,复制当前配置 |
| `Cmd/Ctrl+W` | 关闭当前 tab |
| `Cmd/Ctrl+1…9` | 切到第 n 个 tab |
| `?` | 打开 / 关闭帮助 |
| `Cmd/Ctrl+Plus` / `+Minus` / `+0` | 放大 / 缩小 / 重置界面缩放 |
| `ESC` | 关闭最上层错误 / 帮助 / 预览窗口 |

## 开发

| 场景 | 命令 |
|---|---|
| 快速编译检查 | `cargo check` |
| 运行应用 | `cargo run` |
| 解析 schema,不启动 GUI | `cargo run -- validate schema.json` |
| 格式化 | `cargo fmt` |
| 运行测试 | `cargo test` |
| 完整开发检查 | `make dev` |
| 构建并打开单架构 app | `make run-$(uname -m)` |
| 查看全部 Makefile 目标 | `make help` |
| 版本号一致性校验 | `make check-version-sync` |

环境要求与 `sccache` / `lld` 安装见[快速开始](#快速开始).完整环境说明、验证顺序与修改同步要求见 [docs/development.md](docs/development.md).

### 本地构建与发布

[`Makefile`](./Makefile) 的 `make app-{arch}` 一站式产 `.app` + `.dmg`;`make build-{arch}` 只产二进制,`make app-bundle-{arch}` 只产 `.app`,`make run-{arch}` 构建后启动.四系列 × 三架构 = 12 个核心命令.

```bash
make app-arm64        # Apple Silicon
make app-x86_64       # Intel Mac
make app-universal    # 同时支持 Apple Silicon 与 Intel 的发布产物
make run-universal    # 构建后启动
```

`make app-*` 自动做 ad-hoc codesign,无需 Apple Developer ID 账号.打包时用 `CONFIGEN_MANIFEST=~/configen/manifest.json` 可以把 manifest 路径烘进 `.app/Contents/Info.plist` 的 `LSEnvironment`;改了 `CONFIGEN_MANIFEST` 没生效时用 `make repack-{arch}` 重打.

发布前:改 [`VERSION`](./VERSION) 并同步 [`Cargo.toml`](./Cargo.toml) 的 `[package].version`,依次跑 `make check-version-sync`、`make ci`、`make app-universal`.产物在 `target/universal/bundle/osx/Configen.app` 和 `target/universal/bundle/dmg/`.对外分发走 [GitHub Releases](https://github.com/llqlss/configen/releases).详细流程与验收清单见 [docs/development.md](docs/development.md#本地构建与发布makefile).

## 参与贡献

欢迎反馈问题、改进文档、补测试或直接提交代码:

- [CONTRIBUTING.md](./CONTRIBUTING.md):问题反馈、本地开发与提交改动的约定
- [CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md):社区行为准则
- [SECURITY.md](./SECURITY.md):私下报告安全漏洞(请勿公开 issue)

## 许可

Configen 采用 MIT 或 Apache License 2.0 双许可,任选其一:

- [LICENSE](./LICENSE):双许可摘要
- [LICENSE-MIT](./LICENSE-MIT)
- [LICENSE-APACHE](./LICENSE-APACHE)

除非另有说明,提交贡献即表示同意按上述双许可发布.

## 当前版本

当前版本以根目录 [`VERSION`](./VERSION) 为准;历史变更见 [`CHANGELOG.md`](./CHANGELOG.md).

| 位置 | 值 | 谁负责同步 |
|---|---|---|
| [`VERSION`](./VERSION) | 版本号唯一来源 | 手动修改的唯一入口 |
| [`Cargo.toml` `[package].version`](./Cargo.toml) | 与 `VERSION` 一致 | `make check-version-sync` 强制校验 |
| [`Makefile` `BUNDLE_VERSION`](./Makefile) | 从 `VERSION` 读取 | 自动跟随,无需手动 |
| `.app/Info.plist` 的 `CFBundleShortVersionString` | 来自 `BUNDLE_VERSION` | `make app-{arch}` 写入 |

版本号同步规则(详见 [docs/development.md](docs/development.md#版本号同步)):

1. 改 [`VERSION`](./VERSION) → 同步 [`Cargo.toml`](./Cargo.toml) 的 `[package].version`;不要在文档里写死当前版本号.
2. 跑 `make check-version-sync`(已并入 `make ci`):校验 `VERSION` ↔ `Cargo.toml` 一致.
3. 遵循 [Semantic Versioning 2.0.0](https://semver.org/):不兼容 API → MAJOR,新功能(向后兼容) → MINOR,Bug 修复 → PATCH.

安装包见 [安装](#安装),本地构建见 [开发](#开发).
