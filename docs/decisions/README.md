# 决策记录(ADR)

本目录存放 Configen 的重要设计决策(Architecture Decision Records).

每个 ADR 是一份独立的小文档,记录一项决策的:

- 背景与问题
- 决策内容
- 考虑过的替代方案与权衡
- 实施后果

读法:代码只说"现在是什么样",这里说"为什么不是另一种做法".改动被某份 ADR
覆盖的行为前先读它,能避开当时已经踩过、写下来的坑.

## 索引

| 编号 | 主题 | 状态 | 日期 | 修订 |
|---|---|---|---|---|
| [0001](./0001-schema-dotted-path-keys.md) | Schema key 支持点号路径产生嵌套 JSON output | Accepted | 2026-07-23 | — |
| [0002](./0002-toml-preserve-on-rewrite.md) | TOML output 走 preserve-on-rewrite 而非全量重建 | Accepted | 2026-08-04 | — |
| [0003](./0003-spacing-scale-and-motion.md) | 顶层样式 token 字段 `spacing_scale` / `motion` | Accepted | 2026-08-17 | v0.16.0 |
| [0004](./0004-window-extensions.md) | `window` 顶层扩展(最小尺寸 / 可缩放 / 置顶 / 启动位置) | Accepted | 2026-08-18 | v0.16.0 |
| [0005](./0005-remember-window-geometry.md) | 原生窗口几何的跨启动保留(schema 没写 `window` 段时) | Accepted | 2026-10-28 | — |
| [0006](./0006-relative-output-paths.md) | CLI/GUI 的相对 `output.path` 按 schema 目录解析 | Accepted | 2026-11-09 | — |

## 写作约定

- 文件名:`NNNN-<kebab-case-title>.md`,NNNN 四位自增.缺号会让读者以为丢了文件,
  由 `tests/docs_sync_test.rs` 的 `adr_numbers_are_contiguous_and_indexed` 拦.
- 状态:Proposed / Accepted / Deprecated / Superseded.
- 正文(不含文首修订块)不超过 250 行;长背景/数据放附件或链接到 PR.
- **Accepted 之后不重写正文.** 决策后来被补正时,在文首加一块
  `> **修订(vX.Y.Z)**:…`,写清"原判断为什么不够".正文原样保留 —— 它的价值
  就在于记录当时的理解,改了就看不出来决策是怎么演进的.
- 修订块的版本号写**当时的发布版本字面**(如 `v0.16.0`),**不要用
  `{{VERSION}}`**:占位符渲染的是*当前*版本,每 bump 一次都会把历史修订改写成
  "最新版发生的".当前版本只在 [`README.md`](../../README.md) 声明一次.
  这条由 `historical_version_anchors_use_literal_version` 拦.
- 「实施」「后果」里登记的具体条目(测试条数、示例文件名、文档章节号、当时依赖的
  上游版本)只对**当时**成立,后续重构会漂移;要确认现状请看代码与 CHANGELOG,
  别以 ADR 为据 —— 正文冻结,这些描述不会跟着改.
- 引用其他 ADR 时使用相对路径(`[ADR 0001](./0001-schema-dotted-path-keys.md)`).
