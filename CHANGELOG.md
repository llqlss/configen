# Changelog

所有变更记录于此。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。

## [Unreleased]

### Added
- 启动期 schema 解析/读取失败时，在 UI 弹窗显示错误详情 + 文件路径，点 OK 关闭（不影响使用，fallback 内置默认 schema）。新增 `SchemaLoadWarning` / `SchemaLoadWarningKind` 类型 + `load_schema_with_warning` / `parse_schema_with_warnings` 函数。
- **双架构 universal .app / .dmg 构建**：
  - `make app-universal`：自动编译 `aarch64-apple-darwin` + `x86_64-apple-darwin` 两个 target，`lipo -create` 合成胖二进制，手动拼 .app 结构（含 Info.plist / icon）并 ad-hoc 签名（`codesign --force --deep --sign -`），输出到 `target/universal/bundle/osx/Configen.app`。**一个 .app 同时支持 Apple Silicon（M 系列）和 Intel Mac，原生运行，无 Rosetta**。
  - `make dmg-universal`：在 universal .app 基础上用 `hdiutil` 出 UDZO 压缩 .dmg，输出到 `target/universal/bundle/dmg/Configen.dmg`（约 7.9 MB）。
  - `make release`（= `make release-universal`）：一键发布 = universal .app + .dmg。
  - `make release-arm64` / `make release-x86_64`：分架构一键发布（只发 arm64-only 或 x86_64-only 安装包）。
  - 子步骤：`make build-arm64` / `make build-x86_64` / `make build-universal` / `make run-universal` / `make clean-universal`。
  - `scripts/write_info_plist.py`：从 `BUNDLE_NAME` / `BUNDLE_ID` / `BUNDLE_VERSION` / `BUNDLE_BUILD` / `OSX_MIN_VERSION` / `COPYRIGHT` 环境变量用 python `plistlib` 生成保证合法的 XML plist（绕开 Makefile heredoc / echo 转义陷阱）。
  - 跨编译到 x86_64 走 rustup target，无 C 依赖时纯 Rust 链（eframe / egui / serde / rfd / font-kit / time 等皆为 Rust + 系统 framework 绑定），首次 ~1m20s，增量几秒。
- **Per-arch .app / .dmg 独立打包**（除 universal 之外，三种 `make` 路径自由组合）：
  - `make app-arm64` / `dmg-arm64`：仅 arm64 架构的产物，输出到 `target/aarch64-apple-darwin/bundle/{osx,dmg}/`（约 3.8 MB .dmg）。
  - `make app-x86_64` / `dmg-x86_64`：仅 x86_64 架构的产物，输出到 `target/x86_64-apple-darwin/bundle/{osx,dmg}/`（约 4.3 MB .dmg）。
  - `make run-arm64` / `run-x86_64` / `run-universal`：build + open 对应 .app。
  - 内部把 .app 和 .dmg 的构造 recipe 抽成 `build_app_recipe` / `build_dmg_recipe` 两个 `define` 宏，三个架构（arm64 / x86_64 / universal）共用一份代码。新增 phony 别名 = 复用 file rule，所以 `make dmg-x86_64` 等链路自动按需 build $(X86_BIN) → $(X86_APP) → $(X86_DMG)。
  - `make clean-arm64` / `clean-x86_64` / `clean-universal`：各自清自己的产物；`make clean-cross` 一并清 arm64 + x86_64（保留 universal）。
- `make help`：列出全部目标（单 / 双架构两条路径 + 开发循环）。

## [0.2.0] - 2026-07-05

### Added
- 撤销/重做（Cmd+Z / Cmd+Shift+Z，容量 50 步）
- 右键菜单「重置为默认」单字段
- 外部编辑 `schema.json` 自动重载（5s 检测 mtime）
- 快捷键帮助 modal（按 `?` 弹）
- 状态栏：保存状态 + undo/redo 可用性
- 亮/暗主题切换（状态栏按钮）
- 「重置全部」按钮 + Cmd+Shift+R 快捷键
- `CONFIGEN_QUIET=1` 环境变量抑制启动期日志
- 单元测试加固（schema 29→52, state 13→21）
- `string` 类型支持 `multiline` 字段（多行编辑框）
- 顶部菜单栏 File / Edit / View（macOS 风格）
- 控件 label hover 显示字段 key（方便复制给代码引用）
- main.rs 启动期输出总耗时（实测 dev ~2ms）
- 打包成 macOS .app（`make app`）
- GitHub Actions CI（test + bundle）

### Changed
- README 重写中文版，反映新功能
- 内置默认 schema 扩到 5 项 + title/window/output（与 `schema.example.json` 对齐）

### Fixed
- 写盘失败时 `dirty` 错误清零 → 改为保留 dirty 自动重试（CRITICAL：一次性失败会丢所有用户修改）
- 顶部 schema/output 字体放大（去掉 `.small()`）
- `string` 控件空内容时不再显示重复 hint_text

## [0.1.0] - 2026-07-04

### Added
- 5 种 ConfigType：`boolean` / `string_enum` / `integer` / `number` / `string`
- 4 级 schema 查找回退（env / cwd / exe 同目录 / `~/configen`）
- 实时保存（150ms debounce）
- 「open」按钮 + 「Show in Finder」
- 自定义窗口尺寸（在 schema 里 `window.width/height`）
- CJK 字体加载（macOS STHeiti Medium.ttc 快速路径 + font-kit fallback）
- 65+ 个单元测试（schema 29 + state 13 + io 9 + fonts 14）

[Unreleased]: https://github.com/llq-emoji/configen/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/llq-emoji/configen/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/llq-emoji/configen/releases/tag/v0.1.0
