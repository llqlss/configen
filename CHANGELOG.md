# Changelog

本文件记录 Configen 的所有重要变更.格式基于 [Keep a Changelog](https://keepachangelog.com/),
版本遵循 [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added (新功能)

#### UI 样式定制(详细见 [`docs/style-guide.md`](docs/style-guide.md))

- **ConfigItem 新增 20 个可选样式字段**(全部向后兼容):
  - 文字类:`emphasis` (strong/normal/weak) / `tooltip` (自定义 hover,空串关闭)
  - 容器类:`background` / `border_color` / `border_width` / `radius` / `padding` / `margin` / `preset` / `align` (left/center/right) / `width` (fill/auto)
  - 强调类:`accent` (行左侧色条) / `accent_width`
  - 装饰类:`description` (控件下方辅助说明) / `prefix` / `suffix` (label 前后装饰) / `divider` (行间分隔线:above/below)
  - 校验类:`min` / `max` / `step` (数字字段范围 + 步长) / `placeholder` (string hint_text) / `pattern` (格式提示)
  - 状态类:`disabled` / `hidden` (原有)
  - 归属类:`group` (引用顶层 groups[] 项)
  - 控件类:`choices_style` (string_enum 控件样式:dropdown/radio/segmented)
  - 排版类:`multiline_label` (超长 label 自动换行)
  - **新增** v0.0.10:`accent_position` (色条位置: left/right/top/bottom)
  - **新增** v0.0.10:`hover_background` / `hover_border_color` (hover 状态视觉反馈)

- **8 种 preset** 快速样式:
  - `card` / `flat` / `underlined` / `bordered` / `minimal`
  - `ghost` (透明无边框) / `pill` (大圆角胶囊) / `outlined` (2px 粗边框)

- **ConfigGroup 分组容器** + 顶层 `groups[]` 数组:
  - 内嵌 items + 独立容器样式
  - `default_open` / `collapsible` / `description` 配置
  - 独立的 `accent` 色条 / `preset` / `background` / `border_*` / `radius` / `padding` / `margin`
  - 渲染顺序:无 group 的顶层 configs → groups(按数组顺序)→ 带 group 字段但未被引用的项

#### 校验与解析

- `parse_schema_with_warnings` 新增 default 越界自动 clamp:
  - `default < min` 或 `default > max` → 静默修正到边界值,日志记录
- `validate_item` 新增 3 个错误类型:
  - `InvalidRange { min, max }`: min > max
  - `InvalidStep { step }`: step <= 0
  - `InvalidPattern { detail }`: trim 后空字符串
- `min` / `max` 在非数字类型上被忽略(不阻断启动)
- `pattern` 不引入 regex-lite 依赖,只校验非空;严格 regex 留待后续扩展

#### 文档

- 新增 [`docs/style-guide.md`](docs/style-guide.md) (692 行):
  - §1 字段分类速览
  - §2 单字段样式详解
  - §3 分组容器
  - §4 完整组合示例
  - §5 常见模式速查
  - §6 Rust 链式 API
  - §7 兼容性与迁移
  - §8 字段装饰
  - §9 增强 preset 表格
  - §10 完整字段参考表
  - §11 范围与格式
  - §12 FAQ (8 个常见问题)
  - §13 性能与调试
- README.md 字段表格扩展为 35 行,覆盖所有新字段

### Changed (变更)

- `schema.rs` 中 `ConfigItem` 加 PartialEq 派生(用于 ConfigGroup 等的 PartialEq)
- `ItemAction` / `ShellCommand` 加 PartialEq 派生
- `ui.rs` 重构 render_item,加入 frame 包裹 / accent 色条 / emphasis / disabled / hidden / divider 等
- 新增 `render_group` / `render_post_divider` 公开函数
- `apply_size_to_style` 保留原行为,字号缩放逻辑搬到 frame.show 闭包内

### Test Coverage (测试覆盖)

- 新增 **70+ 个测试**:
  - `schema::style_tests` (21 个): preset / emphasis / align / tooltip / serdes
  - `schema::style_extension_tests` (13 个): composed_label / divider 4 种输入 / preset 8 种 roundtrip
  - `schema::validation_extension_tests` (16 个): min/max/step/pattern 校验 / clamped_default / full_hint
  - `schema::choices_style_tests` (7 个): dropdown/radio/segmented / multiline_label
  - `ui_test` (16 个新增): hidden / disabled / preset / accent / group / prefix-suffix / divider / choices_style / multiline_label / range / placeholder 渲染
- 总测试数: **498+** (lib 94 + 7 个集成测试套件)
- `cargo clippy --all-targets -- -D warnings` ✓
- `cargo fmt --check` ✓

## [0.0.8] - 2026-07-30

### Added

- CJK 字体后台加载
- 用户自定义全局字体 + 重构 fonts 模块

## [0.0.7] - 2026-07-24

### Added

- 嵌套路径处理 — O(n²) → O(n log n) + clone → take 优化

## [0.0.6] - 2026-07-23

### Added

- 点号路径嵌套 JSON 与路径冲突校验
