# Changelog

## [Unreleased]

### 新增
- **`font.face` 字段**:family 内精确 face 选择,关键字模糊匹配(`"Bold"` / `"Bold Italic"` / `"Light"` 等).算法基于 weight + style 推导的关键词集合(不读 PostScript name,跨厂商命名差异不影响匹配).失败回退 weight/style best_match.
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

### 兼容性
- 旧 schema/manifest 文件无需任何改动,所有字段都是 `Option`,缺省时走原行为。
- `FontLoader::spawn(None)` 与旧的 `CjkFontLoader::spawn()` 等价;`install_cjk` / `build_cjk_font_definitions`
  保留为 deprecated 兼容函数。
