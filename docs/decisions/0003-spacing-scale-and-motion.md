# ADR 0003: 顶层样式 token 字段 (`spacing_scale` / `motion`)

## 状态

Accepted (2026-08-17).

> **修订(v0.16.0)**:`transition_ms` 与 `focus_ms` 的消费侧都已落地 —— 前者映射到
> egui `Style::animation_time`(`ConfigApp::apply_theme`),后者作用于侧边栏选中行
> 高亮(`sidebar::selected_row_fill`).下文「v0.2.0 仅读不消费」与
> 「为什么 `motion.transition_ms` v0.2.0 不消费?」都是**当时**的记录,保留不改,
> 它们解释的是 v0.2.0 为什么先只暴露字段.
>
> 落地时补了一条当时没考虑到的约束:**`transition_ms` 的「没写」不能等同于「写了 0」**.
> egui 内置 `animation_time` 是 0.2 s,老 schema 一直吃的是这个值;若把 `None`
> 解释成 0,所有既有配置的折叠动画会集体从「有」变「无」.所以
> `transition_ms_seconds()` 返回 `Option<f32>`,`None` 时不动这个值.
> `focus_ms` 没有这个包袱(此前从未被消费),`focus_ms_seconds()` 直接返回 `f32`.
> 详见 `docs/style-guide.md` §11.

## 背景

字段级样式字段已经覆盖 30+ 个 (`size` / `color` / `padding` / `margin` /
`accent` / `preset` 等),用户可以做单字段精细控制.但日常工作中反复出现两类
「一行开启整套风格」的需求:

1. **整套间距**:目前要改整套 padding / margin 必须逐字段复制 4 元 / 2 元
   数组,容易遗漏某个字段,跨 schema 不一致.
2. **hover 过渡**:目前 hover 颜色瞬切,想给一个全局动画入口却无 schema 字段.
   egui 0.35 自带 `AnimationManager`,但 configen 之前没暴露任何 hook 让用户
   启用颜色插值动画.

## 决策

新增两个 **工作区级**(`ConfigSchema` / `Manifest` 顶层)样式 token 字段:

### `spacing_scale`(enum string)

```json
{ "spacing_scale": "lg", "configs": [...] }
```

| 取值 | 像素 |
|---|---|
| `xs` | 2 |
| `sm` | 4 |
| `md` (默认) | 8 |
| `lg` | 12 |
| `xl` | 16 |

- 大小写不敏感 + trim
- **未配置 / 非法字符串一律视为未配置**:保持 `[0,0,0,0]` 历史行为,避免
  零配置用户的默认渲染被意外撑开.
- 字段显式 `padding` / `margin` 优先级最高.
- 只在 `ConfigSchema` 顶层暴露,**不放字段 / 组层**(避免三层 token 体系过度抽象).

### `motion`(struct,4 字段)

```json
{ "motion": { "hover_ms": 150, "easing": "ease_out" }, "configs": [...] }
```

| 子字段 | 含义 | 缺省 |
|---|---|---|
| `hover_ms` | hover 颜色过渡时长 | None → 0 ms 瞬切 |
| `focus_ms` | 焦点环过渡时长 | None → 0 ms 瞬切 |
| `transition_ms` | 容器展开 / 主题切换 | None → 0 ms(v0.2.0 仅读不消费) |
| `easing` | `linear` / `ease_in` / `ease_out` / `ease_in_out` / `cubic` | `linear` |

- 不引入新依赖:egui 0.35 自带 `AnimationManager` 已够用,5 行 lerp 即可.
- 与 `repaint_interval_ms` 正交(心跳 vs 一次性动画).

## 权衡

- **为什么不放在 `font` 子结构下?** `spacing_scale` 与字体无关,`motion`
  也与字体无关.强行嵌套会让未来新增动画 / 间距字段时被迫走 `font.*`,
  语义错位.
- **为什么不暴露给字段 / 组层?** 字段级覆盖已经够细(`padding` / `margin`),
  再加 token 反而让「preset 默认 vs 工作区 token vs 字段显式」三层优先级难讲.
  用户要逐字段差异化就显式写;要整套风格就用顶层 token.
- **为什么 `motion.transition_ms` v0.2.0 不消费?** group 折叠 / 主题切换动画
  需要扩 egui 的 `CollapsingHeader` / `set_visuals` 路径,工作量与本次 PR
  不成比例.字段先暴露,后续 PR 单独落地消费侧.
- **为什么解析非法字符串为 `None` 而不是 `Md`?** 老 schema 零感知是底线.
  把「未设置」与「非法值」一视同仁,避免 typo 撑开用户界面.

## 后果

### 正面

- schema 作者多两个「一行开启整套风格」的开关,降低调样式的边际成本.
- 二次开发者需要在 `ItemResolvedView` 增加 1 个 `Copy` 字段(`SpacingScale`),
  `merge_item` / `merge_item_with_spacing` / `for_item` / `for_item_in_schema`
  形成清晰的双路径 API.
- 文档从 28 章扩到 35 章 + 附录 A + 设计系统 8 章(§6–§13).

### 风险

- 新字段可能让「preset 默认 vs spacing_scale 推导 vs 字段显式」三层优先级混淆,
  已在 `docs/style-guide.md` §9 表格里明确列出.
- `motion` 落地会触发 hover 帧的 `animate_*` 调用,渲染热路径多一次 id 查找.
  实测 `for_item_is_not_slower_than_separate_calls` 测试在 ±10% 内通过.
- 文档章节重排导致外部 anchor 链接可能失效,CHANGELOG 已注明 §6–§28 → §14–§35.

## 实施

- `src/schema/spacing.rs`(新):`SpacingScale` enum + `as_px` / `padding` / `margin`
- `src/schema/motion.rs`(后续 PR,已落地):`MotionConfig` struct + `EasingKind` enum + `apply`
- `src/schema/style.rs`:`ItemResolvedView` 加 `spacing_scale` 字段 + `for_item_in_schema` /
  `for_group_in_schema` 重载 + `merge_item_with_spacing` / `merge_group_with_spacing`
- `src/app/mod.rs`:`compute_item_views` / `compute_group_views` 接收 schema 并按
  `parse_spacing_scale` 决策是否应用工作区级 token
- 测试:12 个新单元测试覆盖 5 取值 / 大小写 / 缺省 / 显式覆盖 / TOML roundtrip /
  compute_views 透传,以及 2 个 `gallery_*_parses_without_warnings` 守护示例文件
- 文档:`docs/style-guide.md` §6–§13 新增 8 章设计系统 + §1 表新增两行 + §9 详细
  说明 spacing_scale + §11 详细说明 motion(v0.2.0 部分消费)
- ADR:本文件

## 决策时刻

- 触发问题:`spacing_scale` 字段的用户反馈来自 schema 作者群组(2026-07);
  `motion` 字段来自 hover 动画调参的内部分歧.
- 讨论记录:见本仓库 commits 与 [GitHub Issues](https://github.com/llqlss/configen/issues).
- 实施者:`@configen-dev` (2026-08-17, feat/style-design-system 分支).
