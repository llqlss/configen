# Changelog

本文件记录 Configen 的所有重要变更.格式基于 [Keep a Changelog](https://keepachangelog.com/),
版本遵循 [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added (新功能)

#### output TOML 可靠性与结构抛光

- output 格式与 `.json` / `.toml` 扩展名不一致时产生非阻断告警，实际格式仍以 `output.format` 为准。
- TOML 预检递归定位嵌套 `null` 与异构数组的完整 key；数组表位于 schema footprint 外时完整保留。
- `OutputWriteError` 统一中文诊断并提供稳定的类型判断；output IO 拆分为 manifest、output、TOML 转换和原子写盘模块。
- 降低 macOS 系统字体测试对本机字体元数据的依赖，补充非法 TOML、重复写盘、数组表与数字类型回归测试。

#### output 文件 TOML 支持(Phase 2 · preserve-on-rewrite)

- `OutputConfig` 新增 `format` 字段(`"json"` / `"toml"`),缺省 `"json"` 完全向后兼容,既有 schema 反序列化零感知。
- `format = "toml"` 时写盘走 `toml_edit::DocumentMut` 的 read-modify-write 路径,语义与 manifest / schema 的 TOML 输入一致:
  - **保留**:用户手写的注释、`# TODO` 一类空行、key 的原始顺序。
  - **保留** schema footprint 外的自定义表(例如 `[user_added_table]`、`[post_save_meta]`)。
  - **覆盖**:schema 声明的 leaf 永远是当前 state 值(等同 JSON 全量 overwrite 在 leaf 层)。
  - **清理**:schema-managed table 内、不在 schema leaf 集合内的 stale key 会被清除(JSON-equivalent overwrite 语义)。
- 写盘前预检:**拒绝 `null` 字段与 heterogeneous `Array`**,失败时返回 `OutputWriteError::UnsupportedType { key, reason }`,原文件不动。第一个非法 key 立即报错。
- `read_output` 签名加 `format: OutputFormat`,内部 dispatch 到 `read_output_json` / `read_output_toml`,读端与写端格式必须一致。
- 新增公开错误枚举 `OutputWriteError`(`Io` / `Parse` / `UnsupportedType`),与 `ManifestError` 风格一致。
- UI:顶部 `schema: <path>` 行末尾追加 `(format: json)` / `(format: toml)` 标签,始终显示当前生效的格式便于确认。
- `schema_footprint` + `prune_schema_scope` 内部 helpers,负责清理 schema-managed 范围内的 stale leaves,同时保留范围外的内容。
- `schema.rs` 新增 `take_at_path_toml` 用于 TOML 读端的 dotted-path 解析。
- `OutputFormat::default() = Json`,旧 schema 100% 零行为变化。

#### 示例

- 新增 `examples/schema.example.output-toml.toml`:最小 `format = "toml"` demo schema,作为"如何切换"的复制模板。
- 新增 `examples/output-with-comments.example.toml`:手写带注释 + 自定义表 + stale leaf 的 output 文件,用来演示保留语义。
- `examples/parse_only.rs` 同步按 path 扩展名调 `parse_schema_with_warnings`,错误信息中文化。

#### Dependencies

- **新增** `toml_edit = "0.25"`(当前 0.25.x,与 `toml` 1.1 spec 对齐;由 ordian / epage 维护)
- 其它依赖 Phase 2 **不**做升级,留待独立 "deps refresh" PR

#### manifest / schema 支持 TOML(Phase 1)

- manifest 与 schema 文件现在既能是 JSON 也能是 TOML:`.toml` 扩展名触发 TOML 解析,`.json` / 其它走 JSON。**JSON 优先** 与既存用户行为不变。
- 自动发现层(`default_manifest_paths` / `locate_legacy_schema`)在每级查找同时 push `.json` 与 `.toml`,JSON 排在前。
- 显式 `CONFIGEN_MANIFEST=...toml` / `CONFIGEN_SCHEMA=...toml` 环境变量按其自身扩展名解析。
- 新增 `src/io.rs::ConfigenFormat` 枚举 + `detect_format(path)` 辅助函数,Phase 2 扩展可直接复用。
- 新增示例:`examples/manifest.example.toml` 与 `examples/schema.example.toml`(与 JSON 版完全等价,展示注释 / `[table]` 风格优势)。

#### Dependencies

- **新增** `toml = "1.1"`(1.x 当前稳定 1.1.4;1.x 在本计划用到的 `toml::from_str` / `toml::to_string_pretty` 与 0.8 API 兼容)
- 其它依赖 Phase 1 **不**做升级,留待独立 "deps refresh" PR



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
- **新增** v0.0.11:`description_color` / `description_size` (description 文本可独立配色与字号)
- **新增** v0.0.11:`prefix_color` / `prefix_size` / `suffix_color` / `suffix_size` (label 装饰文本独立样式)
- **新增** v0.0.11:`divider_style` (`solid` / `dashed` / `thick` / `double` / `dotted`) + `divider_width` + `divider_color` (行间分隔线完全可定制)
- **新增** v0.0.11:`actions_align` (`left` / `right`) 命令按钮可排在控件左侧或右侧
- **新增** v0.0.11:`ConfigGroup.empty_message` 空 group 占位提示
- **新增** v0.0.11:`accented` preset (浅色卡片 + 圆角 + 宽 padding,搭配 `accent` 一行拿到视觉强调)
- **新增** v0.0.12:数值字段 `format` (`raw` / `hex` / `bytes` / `si_bytes` / `duration_seconds` / `duration_ms` / `percentage` / `seconds`),UI 上 DragValue 旁边显示人类可读 hint(如 `5 MB`、`1h30m15s`),**不影响输出文件的值**
- **新增** v0.0.13:`ConfigItem.show_when` 条件显示字段.语法支持单条件 `{key,equals}` / AND `{all:[..]}` / OR `{any:[..]}`.条件不满足时整段消失(state 中值仍保留).
- **新增** v0.0.14:数值字段 `number_widget` (`drag` / `slider` / `stepper`).`slider` 走 egui::Slider 需配 min/max;`stepper` 是 `[-] 数字 [+]` 自定义三段;`drag` 是历史默认 DragValue.
- **新增** v0.0.15:`ItemAction.confirm` / `confirm_message` 危险命令二次确认。点击后先显示居中确认弹窗，只有用户明确确认后才执行；默认关闭，保持旧 schema 行为。

- **9 种 preset** 快速样式:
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

#### 字体自定义(`font` 顶层字段)

- **新增 `font.face` 字段**:family 内精确 face 选择,关键字模糊匹配(`"Bold"` / `"Bold Italic"` / `"Light"` 等).算法基于 weight + style 推导的关键词集合(不读 PostScript name,跨厂商命名差异不影响匹配).失败回退 weight/style best_match.
- **用户自定义字体**:schema 和 manifest 顶层新增 `font` 字段,支持配置
  全局默认字体(`family` / `style` / `weight` / `path`)和 label 默认字号(`default_size`)/颜色(`default_color`)。
  `family` 支持**逗号分隔的多字体 fallback 链**(如 `"Helvetica Neue, Helvetica, sans-serif"`),
  font-kit 按顺序尝试。
  优先级:`manifest.font` > 首个 schema 的 `schema.font` > 现有默认 CJK fallback。
  找不到字体时按 warn + 自动 fallback,不阻断启动。
- **重构 `fonts` 模块**:`CjkFontLoader` 重命名为 `FontLoader`,
  `build_cjk_font_definitions` 升级为 `build_font_definitions(user_cfg)`,
  新增 `apply_default_size(ctx, size)` 用于把 `default_size` 写入所有 `TextStyle.size`
  并按比例缩放 spacing。
- 新增 `schema::FontConfig` / `FontStyle` 公共类型,字段级 `size` / `color` 仍可覆盖全局默认。

#### 兼容性

- 旧 schema/manifest 文件无需任何改动,所有字段都是 `Option`,缺省时走原行为。
- `FontLoader::spawn(None)` 与旧的 `CjkFontLoader::spawn()` 等价;`install_cjk` / `build_cjk_font_definitions`
  保留为 deprecated 兼容函数。

### Fixed (修复)

- **Stepper 按钮 BUG**:`number_widget: "stepper"` 的 `+` / `-` 按钮只修改了局部值，却因错误依赖中间 `DragValue` 的 `Response.changed()` 而未写回 `AppState`。现已显式合并按钮与数字框的变化状态，点击后按 `step` 正确更新并进入 undo 历史。

- **UI BUG1**:鼠标悬停带 `hover_background` / `hover_border_color` 的字段时,整个
  字段被暖黄色覆盖,内部 label / checkbox / description 等控件完全看不清。
  根因:`render_item` 之前用 `painter_at(...)` 在 frame **之外** 重画一层
  `rect_filled` / `rect_stroke`,刚好覆盖在所有内部 widget 之上。
  修复:改用 egui 0.35 `Frame::begin` / `Frame::end` 模式,hover 时在 frame
  闭包内修改 `prepared.frame.fill` / `prepared.frame.stroke`,由 frame 自身绘制。
  这样 hover 背景/边框作为 frame 的一部分,不覆盖内部 widget。
- **UI BUG2**:每个字段的 label 文本在 UI 中出现两次(如 "启用日志 启用日志")。
  根因:`render_item` 在 `accent_position` 改造时新增了一次 `labelled_with_key`
  调用,但 `render_bool` / `render_enum` / `render_number` / `render_integer`
  / `render_string` 内部本来就已经画了 label,造成重复绘制。
  修复:删除 `render_item` 内两处 `labelled_with_key` 调用(label 由 `render_*`
  函数统一负责)。
- 新增 2 个回归测试 `render_item_does_not_render_label_twice` /
  `render_item_with_hover_paints_via_frame_not_painter_at` 防止 BUG 再次出现。

## [0.0.8] - 2026-07-30

### Added

- CJK 字体后台加载

## [0.0.7] - 2026-07-24

### Added

- 嵌套路径处理 — O(n²) → O(n log n) + clone → take 优化

## [0.0.6] - 2026-07-23

### Added

- 点号路径嵌套 JSON 与路径冲突校验
