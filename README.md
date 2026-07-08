# Configen

JSON 驱动的桌面配置编辑器（Rust + egui）。读取 `schema.json` 动态生成表单，**实时**写入 output 文件。

## 特性

- **实时保存**（auto 模式，默认）：控件变化 → 自动写 output 文件（150ms debounce，可通过 `output.auto_save_interval_ms` 调整）
- **手动保存**（manual 模式）：控件变化 → 状态栏显示"unsaved"；点 Apply（菜单/状态栏）才写盘
- **撤销/重做**：Cmd+Z / Cmd+Shift+Z（Windows 用 Ctrl+Z / Ctrl+Y），每字段最多 50 步
- **右键菜单**：单字段「重置为默认」
- **自动重载**：外部编辑器改 `schema.json` 后 UI 自动刷新（5s 检测一次）
- **快捷键帮助**：按 `?` 弹出
- **状态栏**：底部 `mode: auto/manual (Xms)` + 保存状态（`● saved at HH:MM:SS` / `● unsaved changes` / `● save failed`）+ manual 模式 Apply 按钮
- **保存模式**：schema `output.save_mode` = `auto`（默认，实时写盘）/ `manual`（点 Apply 才写盘）
- **CJK 字体**：启动时后台加载 STHeiti Medium.ttc（fast path ~10ms）
- **5 种类型**：`boolean` / `string_enum` / `integer` / `number` / `string`
- **自定义窗口尺寸**：在 schema 里指定
- **string 多行编辑**：`"multiline_rows": <N>`（N>0）开启多行 TextEdit 并指定默认显示行数
- **string 控件宽度**：`"text_width": <像素>` 控制 TextEdit 宽度（缺省占满行内剩余空间）
- **菜单栏**：顶部 File / Edit / View 三个下拉（macOS 风格）
- **主题由 schema 决定**：`"theme": "dark"` 启用暗色，缺省亮色
- **hover key 提示**：鼠标悬停 label 显示 `key: xxx`（方便复制给代码）
- **CONFIGEN_QUIET=1**：抑制启动期日志（适合 .app 静默启动）
- **打包成 .app**：`make app` → 同时输出 .app（4 MB）和 .dmg（2 MB）
- **保存后钩子**：在 schema 里声明 `post_save.commands`，每次成功保存后在后台线程顺序执行若干 shell 命令（支持多参数、`${output_path}` 占位符、超时、stop_on_error）

## 快捷键

| 键 | 动作 |
|---|---|
| Cmd+Z / Ctrl+Z | 撤销 |
| Cmd+Shift+Z / Ctrl+Y | 重做 |
| Cmd+Shift+R / Ctrl+Shift+R | 重置全部为默认 |
| Apply（菜单/状态栏） | manual 模式下应用未保存的修改 |
| 右键控件 | 重置该字段为默认 |

## 运行

推荐用 `make run-app`(host arch 一键 .app + open,走 sccache 缓存);
手动 `cargo run` 也走 sccache——所有 cargo 子命令自动享受编译缓存。

启动时按下列顺序查找 `schema.json`：

1. `$CONFIGEN_SCHEMA` 环境变量
2. 当前工作目录下的 `schema.json`
3. 可执行文件同目录的 `schema.json`
4. `~/configen/schema.json`

全部未找到或解析失败 → 使用内置默认 schema（与 `schema.example.json` 模版一致：5 种类型 + 自定义窗口 + output 路径）。

## 常用工作流

所有命令都走 sccache 编译缓存(配置在 `.cargo/config.toml` 的 `[build].rustc-wrapper`),
**手动 `cargo` 和 `make` 同样享受缓存**;sccache 未装时 cargo 自动降级,不会卡构建。

| 场景 | 命令 | 说明 |
|------|------|------|
| 日常开发 | `make dev` | fmt + check + lint + test(提交前跑一次) |
| 跑应用(host arch)| `make run-app` | 编译 + cargo-bundle + open,最快路径 |
| 跑应用(开发模式)| `cargo run` | 手动 `cargo`,**也走 sccache** |
| 测体积/性能 | `cargo build --release` | 走 `[profile.release]`(size-first, ~7 MB) |
| 单 arch 打包 | `make app-arm64` / `make app-x86_64` | 仅本地测试用 |
| 发布(推荐)| `make release` | = `make release-universal`,胖二进制 .app + .dmg |
| 清空构建 | `make clean-all` | 删 target/,下次重建走 sccache 秒过 |
| 全部 help | `make help` | 列出所有 make 目标 |

完整发布流程、双架构 lipo 合成、.dmg 打包等见 [打包成 macOS APP](#打包成-macos-app) 一节。

## Schema 格式

```json
{
  "title": "我的应用配置",
  "window": { "width": 600, "height": 500 },
  "output": {
    "path": "./config.json",
    "create_parents": true,
    "save_mode": "auto",
    "auto_save_interval_ms": 200
  },
  "configs": [
    { "key": "启用日志",   "label": "是否开启",  "type": "boolean",     "default": true },
    { "key": "日志级别",   "label": "输出级别",  "type": "string_enum", "default": "info",
      "options": ["debug", "info", "warn", "error"] },
    { "key": "最大连接数", "label": "上限",     "type": "integer",     "default": 100 },
    { "key": "超时秒数",   "label": "秒",       "type": "number",      "default": 30.5 },
    { "key": "API Token",  "label": "鉴权",     "type": "string",      "default": "", "text_width": 500 },
    { "key": "自定义模板", "label": "多行内容",  "type": "string",      "default": "", "text_width": 600, "multiline_rows": 8 }
  ],
  "post_save": {
    "enabled": false,
    "timeout_ms": 30000,
    "stop_on_error": false,
    "commands": [
      { "command": "echo",                     "args": ["saved to ${output_path}"] },
      { "command": "osascript",                "args": ["-e", "display notification \"Config saved\""] },
      { "command": "echo config-saved >> ~/Desktop/cfg.log", "shell": true }
    ]
  }
}
```

注：`key` 字段支持任意 Unicode（不只是 ASCII）。上面示例用中文 key 是合法的，output.json 会写出 `{"启用日志": true, ...}`。

| 字段 | 说明 |
|------|------|
| `title` | 可选；窗口标题栏显示（缺省 "Configen"） |
| `window` | 可选；width/height 范围 [320, 8000] |
| `output.path` | 可选；output 文件路径（绝对、相对、或 `~/...` 都会被展开） |
| `output.create_parents` | 可选，默认 true；自动创建父目录 |
| `output.save_mode` | 可选，`auto`（默认，控件变化自动写盘）/ `manual`（点 Apply 才写盘） |
| `output.auto_save_interval_ms` | 可选，auto 模式下两次写盘最小间隔毫秒（1-60000，缺省 150） |
| `post_save` | 可选；保存成功后要执行的 shell 命令集合（见下）。None 或 `enabled:false` → 不执行 |
| `configs` | 配置项列表 |

支持的 `type`：`boolean` / `string_enum` / `number` / `integer` / `string`。
`string_enum` 必须有非空 `options`，且 `default` 必须在其中。
`string` 可加 `"text_width": 500`（像素）控制 TextEdit 宽度；缺省时占满行内剩余空间（响应式跟随窗口）。
`string` 可加 `"multiline_rows": N` 控制多行 TextEdit 默认显示行数（合并自原 `multiline: true`）：
  - 未设置（None）→ 单行（TextEdit::singleline）
  - `0` → 单行（同未设置）
  - `1` → 多行，TextEdit 默认显示 1 行（可随用户输入扩展）
  - `N > 1` → 多行，TextEdit 默认显示 N 行

`post_save` 子字段：

| 字段 | 说明 |
|------|------|
| `enabled` | 可选，默认 `false`。`false` / 缺省 → 不执行任何命令 |
每条命令支持两种模式（用 `shell` 切换）：

- **普通模式（`shell: false`，默认）**：`command` 是可执行路径，`args` 是参数数组。
  优点：参数安全（不会被 shell 解析）、跨平台行为一致。
- **shell 模式（`shell: true`）**：把 `command` 整串交给 `/bin/sh -c`（Unix）/ `cmd /C`（Windows）执行。
  `args` 字段被忽略。能用 `>` / `|` / `&&` / `~` / `*` 等 shell 功能，但参数需要自己写引号转义。

| 字段 | 说明 |
|------|------|
| `command` | 普通模式：可执行路径或 `$PATH` 中的命令；shell 模式：要执行的 shell 命令字符串 |
| `args` | 普通模式：参数数组，支持任意 Unicode；shell 模式：忽略 |
| `shell` | 可选，默认 `false`。`true` → 把 `command` 交给 shell 解释（用于 `>` 重定向、`|` 管道等） |
| `timeout_ms` | 可选，单条命令最大执行时间；None / 0 → 30000；范围 [1, 600000]，超出 → 静默回退默认 |
| `stop_on_error` | 可选，默认 `false`。`true` 时遇到失败立即停止后续命令 |

`args` 里的 `${output_path}` 会被替换成当前 output 文件的绝对路径字符串（多次出现都替换；不区分大小写）。
命令在后台线程顺序执行，所以 UI 不会被阻塞；失败的命令会用一个红色 toast 汇报首条错误（仍不影响"已保存"的事实——output 文件已落盘）。

非法项会被丢弃并打印警告到 stderr；其余项继续加载。

## 启动行为

1. 加载 schema，读取 `output.path` 作为默认输出路径
2. 立即写入一次（创建文件 + 应用 schema 中的 default 值）
3. 打开窗口，显示配置项
4. 控件变化：
   - **auto** 模式 → 150ms（`auto_save_interval_ms`）debounce 后自动写盘
   - **manual** 模式 → 状态栏显示 "unsaved changes"；点 Apply（菜单 / 状态栏按钮）才写盘
5. 外部编辑 `schema.json` → 5s 内自动重载 UI
6. 点 `open` → rfd 文件对话框选新路径 → 立即写一次到新路径

## 错误处理

- schema 找不到 → 回退内置默认，控制台打印原因（首次运行正常路径，**不**弹窗）
- schema 解析/读取失败 → 回退内置默认 + **弹窗提示**（含错误详情和文件路径，点 OK 关闭，不影响使用）
- 非法项 → 跳过 + stderr 警告
- 自动保存失败 → toast 红色提示 + **不**清 dirty（下次 debounce 后自动重试）+ 控制台打印 anyhow 错误链

## 打包成 macOS APP

提供两条构建路径，**推荐用 universal（双架构）做正式发布**：

### 单架构（host arch，最快，开发用）

```bash
make app         # cargo bundle --release → 单 arch .app（host arch）
make run-app     # 构建 + 启动 .app
open target/release/bundle/osx/Configen.app
```

输出位置（cargo-bundle 默认）：
- `target/release/bundle/osx/Configen.app`（约 7.9 MB，arm64 only）
- `target/release/bundle/dmg/Configen.dmg`（约 2.0 MB，压缩后）

只构建当前 host 架构；本机是 M 系列 → 出 arm64 only .app，**Intel Mac 上无法运行**。

### 按架构灵活构建

每个架构都支持独立打包 `.app` 或 `.dmg`；universal = 两个架构合一个胖二进制。**推荐发布走 `make release-universal`（或简写 `make release`）**。

| `make` 目标 | 产物 | 输出位置 |
|---|---|---|
| `make app-arm64` | arm64-only `.app` | `target/aarch64-apple-darwin/bundle/osx/Configen.app` |
| `make dmg-arm64` | arm64-only `.dmg` | `target/aarch64-apple-darwin/bundle/dmg/Configen.dmg` |
| `make app-x86_64` | x86_64-only `.app` | `target/x86_64-apple-darwin/bundle/osx/Configen.app` |
| `make dmg-x86_64` | x86_64-only `.dmg` | `target/x86_64-apple-darwin/bundle/dmg/Configen.dmg` |
| `make app-universal` | 胖二进制 `.app`（两种 Mac 都原生跑） | `target/universal/bundle/osx/Configen.app` |
| `make dmg-universal` | 胖二进制 `.dmg`（通用安装器） | `target/universal/bundle/dmg/Configen.dmg` |
| `make build-universal` | 只合成胖二进制（不打包） | `target/Configen-universal` |
| `make release-arm64` | 一键：arm64 .app + .dmg | (上面两路径) |
| `make release-x86_64` | 一键：x86_64 .app + .dmg | (上面两路径) |
| `make release-universal` | 一键：universal .app + .dmg（**默认 release**） | (上面两路径) |
| `make release` | = `make release-universal` | (同上) |
| `make clean-arm64` / `clean-x86_64` / `clean-universal` / `clean-cross` | 清对应架构产物 | — |

**用法示例：**

```bash
# 只给 Intel Mac 发布：
make release-x86_64
# → 产出 target/x86_64-apple-darwin/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 只给 M 系列发布：
make release-arm64
# → 产出 target/aarch64-apple-darwin/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 同时给两种 Mac 发布（一个 .app + 一个 .dmg 都支持）：
make release
# → 产出 target/universal/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 顺手本地试跑：
make run-arm64        # 仅本机 M 系列用
make run-x86_64       # 在 M 系列上用 Rosetta 跑（验证 .app 在 Intel Mac 上也能起）
make run-universal    # 通用起
```

**universal 选择建议**：

| 场景 | 推荐 |
|---|---|
| 本机 / 私用 | `release-universal`（一个 .app 跨所有 Mac） |
| 公开网盘分发 | `release-universal`（一个 .dmg 覆盖所有 Mac） |
| 只在自己 M 系列 Mac 跑 | `release-arm64`（体积小 ~3.8 MB .dmg） |
| 只在自己 Intel Mac 跑 | `release-x86_64`（体积小 ~4.3 MB .dmg） |
| App Store / Developer ID 正式分发 | 在 `universal` 上加 Developer ID 签名（后续 TODO） |

**前提**：rustup 已装两个 target std（用户本机已 OK）：

```bash
rustup target list --installed    # 应能看到 aarch64-apple-darwin 和 x86_64-apple-darwin
```

没装的话：

```bash
rustup target add aarch64-apple-darwin
rustup target add x86_64-apple-darwin
```

跑 `make build-x86_64` 时会提示 missing linker；本项目无 C 依赖（eframe / egui / serde / font-kit / rfd / time 等都是纯 Rust + 系统 framework 自动绑定），跨编译 ≈45s～1m20s（首次），增量编译几秒。其它无 C 依赖的 Rust 项目同理。

### 为什么不用 cargo-bundle 出 universal？

[cargo-bundle](https://github.com/burrowers/cargo-bundle) 没有 first-class 双架构支持，只能为 host arch 出单 .app。本项目用 `lipo` 合成胖二进制 + 手动拼 .app 结构（`scripts/write_info_plist.py` 从环境变量读 metadata，python 的 plistlib 出**保证合法**的 XML plist），**不依赖 cargo-bundle**。

构造完成会自动 `codesign --force --deep --sign -` 做 **ad-hoc 签名**（Apple Silicon 上无障碍启动必备），个人/本机/小范围分发够用；要正式分发到别处再加 Developer ID 签名。

`Cargo.toml` 里已配 `[profile.release]` 体积优化（codegen-units=1 + lto=thin + opt-level=s + panic=abort + strip=symbols）和 `[package.metadata.bundle]`（macOS .app 元数据）。

## 项目结构

```
src/
├─ main.rs    # eframe::run_native 入口
├─ app.rs     # ConfigApp + eframe::App（auto/manual 保存 + open 按钮 + 撤销/重做 + 状态栏 + schema 自动重载 + 快捷键帮助）
├─ schema.rs  # ConfigSchema / ConfigItem / ConfigType / WindowConfig / OutputConfig + 校验 + 默认 schema
├─ state.rs   # AppState（HashMap<String, Value>） + UndoStack
├─ io.rs      # load_schema / write_output / read_mtime / reveal_in_file_manager
├─ fonts.rs   # STHeiti Medium.ttc 快速路径（macOS）+ font-kit fallback
└─ ui.rs      # 控件渲染分发 + 右键重置菜单

tests/         # 集成测试（29 schema + 13 state + 9 io + 14 fonts = 65 个）
scripts/
└─ write_info_plist.py   # 给 universal .app 生成 Info.plist（Makefile 调用）
```

## 示例

仓库自带 `schema.example.json`：

```bash
cp schema.example.json schema.json
cargo run --release
# 启动后立即在当前目录看到 config.json
```

## 架构（简化）

```mermaid
flowchart TB
    A[main.rs] -->|load| B[ConfigApp::new]
    B -->|load_schema| C[io::load_schema]
    C -->|4级回退| D[schema.json]
    C -->|失败| E[default_schema]
    B -->|spawn| F[CjkFontLoader 后台]
    F -->|9.5ms warm| G[STHeiti fast path]
    B -->|State| H[AppState + UndoStack]
    
    A -->|run_native| I[eframe loop]
    I -->|update 每帧| J[中央面板]
    J -->|menu| K[File/Edit/View]
    J -->|status bar| L[模式+状态+时间]
    J -->|config items| M[render_item]
    M -->|boolean/enum/number/integer/string| N[widget]
    N -->|change| H
    H -->|set_with_undo| H
    I -->|150ms debounce| O[io::write_output]
    I -->|5s check| P[schema mtime]
    P -->|变了| C
```
