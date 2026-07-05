# Changelog

所有变更记录于此。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)。

## [Unreleased]

### Added
- 启动期 schema 解析/读取失败时，在 UI 弹窗显示错误详情 + 文件路径，点 OK 关闭（不影响使用，fallback 内置默认 schema）。新增 `SchemaLoadWarning` / `SchemaLoadWarningKind` 类型 + `load_schema_with_warning` / `parse_schema_with_warnings` 函数。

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
