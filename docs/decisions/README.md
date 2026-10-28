# 决策记录(ADR)

本目录存放 Configen 的重要设计决策(Architecture Decision Records).

每个 ADR 是一份独立的小文档,记录一项决策的:

- 背景与问题
- 决策内容
- 考虑过的替代方案与权衡
- 实施后果

## 索引

| 编号 | 主题 | 状态 | 日期 |
|---|---|---|---|
| [0001](./0001-schema-dotted-path-keys.md) | Schema key 支持点号路径产生嵌套 JSON output | Accepted | 2026-07-23 |
| [0002](./0002-toml-preserve-on-rewrite.md) | TOML output 走 preserve-on-rewrite 而非全量重建 | Accepted | 2026-08-04 |
| [0003](./0003-spacing-scale-and-motion.md) | 顶层样式 token 字段 `spacing_scale` / `motion` | Accepted | 2026-08-17 |
| [0004](./0004-window-extensions.md) | `window` 顶层扩展(最小尺寸 / 可缩放 / 置顶 / 启动位置) | Accepted | 2026-08-18 |
| [0005](./0005-remember-window-geometry.md) | 原生窗口几何的跨启动保留(schema 没写 `window` 段时) | Accepted | 2026-10-28 |

## 写作约定

- 文件名:`NNNN-<kebab-case-title>.md`,NNNN 四位自增.
- 状态:Proposed / Accepted / Deprecated / Superseded.
- 每份 ADR 不超过 200 行;长背景/数据放附件或链接到 PR.
- ADR 一旦 Accepted 不可修改(只能写新 ADR 引用旧的).
- 引用其他 ADR 时使用相对路径(`[ADR 0001](./0001-schema-dotted-path-keys.md)`).
