# Configen UI 样式定制手册

> 适用版本:见根目录 [`VERSION`](./..) 文件.所有样式字段均为 **opt-in**:缺省即维持原有外观,新功能不会破坏老 schema.

本文档汇总 `schema.json` 中所有与"界面长什么样"相关的字段.阅读对象:
- **schema 作者**:想让自己配置文件在编辑器里更好看(分组 / 卡片 / 强调色条).
- **configen 维护者**:扩展样式能力时的字段语义参考.

> **版本同步约定**:本文档中出现的"vX.Y.Z"措辞与 `VERSION` 文件保持一致;新增字段或行为变更时需同步更新 `VERSION` / `Cargo.toml` 的 `[package].version` 以及本文档.详见 [`docs/development.md`](./development.md) 「版本同步」与 [`docs/decisions/` ADR 索引](./decisions/README.md).

## 目录

### 设计系统(§6–§13) — 推荐先读

- [6. 设计原则 (Philosophy)](#6-设计原则-philosophy) — 4 条贯穿全文的原则
- [7. 推荐调色板 (Palette)](#7-推荐调色板-palette) — 5 套即取即用配色
- [8. 字号梯度 (Type Scale)](#8-字号梯度-type-scale) — label / body / heading / caption
- [9. 间距栅格 (Spacing Scale)](#9-间距栅格-spacing-scale) — `spacing_scale` 字段
- [10. 暗色模式行为 (Dark Mode)](#10-暗色模式行为-dark-mode) — 三条铁律 + 切换示例
- [11. 动画原则 (Motion)](#11-动画原则-motion) — `motion` 字段 + 推荐时长
- [12. 可访问性 (Accessibility)](#12-可访问性-accessibility) — 焦点 / 键盘 / 对比度
- [13. 快速入门 (Quick Recipes)](#13-快速入门-quick-recipes) — 8 个最小可复制片段

### 字段与模式(§1–§5、§14–§35)

- [1. 字段分类速览](#1-字段分类速览) — 哪些字段控制 label / 容器 / 强调 / hover / 分隔线
- [2. 单字段样式 (`configs[].*`)](#2-单字段样式-configs) — `size` / `color` / `emphasis` / `accent` / `preset` 等
- [3. 分组容器 (`groups[].*`)](#3-分组容器-groups) — 折叠卡片 / items / 渲染顺序
- [4. 完整示例:模块化配置](#4-完整示例模块化配置) — 把所有新能力组合起来
- [5. 常见模式速查](#5-常见模式速查) — "重点字段"/"实验性字段"/"暂时屏蔽"等
- [14. Rust 程序化构造](#14-rust-程序化构造) — `with_*` 链式方法
- [15. 兼容性与迁移](#15-兼容性与迁移) — 老 schema 100% 向后兼容
- [16. 字段装饰(`description` / `prefix` / `suffix` / `divider`)](#16-字段装饰description--prefix--suffix--divider)
- [17. 增强 preset(`ghost` / `pill` / `outlined`)](#17-增强-presetghost--pill--outlined)
- [18. 完整字段参考表](#18-完整字段参考表) — 所有字段一表速查
- [19. 范围与格式验证(`min` / `max` / `step` / `placeholder` / `pattern`)](#19-范围与格式验证min--max--step--placeholder--pattern)
- [20. FAQ](#20-faq) — 常见问题
- [21. 性能与调试](#21-性能与调试) — `cargo test` 提示
- [22. 控件样式选择(`choices_style`)](#22-控件样式选择choices_style) — dropdown / radio / segmented
- [23. 多行 label(`multiline_label`)](#23-多行-labelmultiline_label)
- [24. 从老版本迁移](#24-从老版本迁移)
- [25. 色条位置(`accent_position`)](#25-色条位置accent_position)
- [26. hover 状态(`hover_background` / `hover_border_color`)](#26-hover-状态hover_background--hover_border_color)
- [27. 二级样式:`prefix` / `suffix` / `description` 独立颜色 + 字号](#27-二级样式prefix--suffix--description-独立颜色--字号)
- [28. 行间分隔线增强(`divider_style` / `divider_width` / `divider_color`)](#28-行间分隔线增强divider_style--divider_width--divider_color)
- [29. `actions` 按钮位置(`actions_align`)](#29-actions-按钮位置actions_align)
- [30. 空 group 占位提示(`empty_message`)](#30-空-group-占位提示empty_message)
- [31. 新 preset:`accented`](#31-新-presetaccented)
- [32. 数值字段显示格式(`format`)](#32-数值字段显示格式format)
- [33. 条件字段显示(`show_when`)](#33-条件字段显示show_when)
- [34. 数值字段控件类型(`number_widget`)](#34-数值字段控件类型number_widget) — drag / slider / stepper
- [35. Action 二次确认(`confirm`)](#35-action-二次确认confirm) — 防止误点危险操作
- [36. 命令串行执行(`serial`)](#36-命令串行执行serial) — 避免并发 rsync 等命令自相竞争
- [37. 命令阻塞执行(`blocking`)](#37-命令阻塞执行blocking) — 命令执行期间禁用整个界面
- [39. 布尔字段控件类型(`bool_widget`)](#39-布尔字段控件类型bool_widget) — checkbox / switch
- [附录 A:渲染性能 — `ItemResolvedView` 缓存(内部)](#附录-a渲染性能--itemresolvedview-缓存内部) — 内部优化

---

## 1. 字段分类速览

| 类别 | 字段 | 作用范围 | 缺省 |
|---|---|---|---|
| 文字(label) | `size` / `color` / `emphasis` / `tooltip` | label | 跟随主题 |
| 文字(辅助) | `description_color` / `description_size` / `prefix_color` / `prefix_size` / `suffix_color` / `suffix_size` | description / prefix / suffix | 跟随 label |
| 容器 | `background` / `border_color` / `border_width` / `radius` / `padding` / `margin` / `preset` | 整行 | 透明无框 |
| 强调 | `accent` / `accent_width` / `accent_position` | 行色条 | 不画 |
| hover | `hover_background` / `hover_border_color` | hover 时切换 | 不切换 |
| 分隔线 | `divider` + `divider_style` + `divider_width` + `divider_color` | 行间视觉分组 | 不画 |
| 布局 | `align` / `width` | 整行在容器内的位置 | 左对齐 / 占满 |
| 状态 | `hidden` / `disabled` | 控件是否可交互可见 | 都 false |
| 按钮 | `actions` + `actions_align` | 控件旁命令按钮 | 无按钮 / 右侧 |
| 组合 | `preset` | 一组样式预设 | 无 |
| group | `items` / `default_open` / `collapsible` / `empty_message` | 分组容器 | 看具体字段 |
| **设计 token** | `spacing_scale` | 工作区 padding / margin 归一化 | `md` (8 px) |
| **设计 token** | `motion` (struct) | 工作区 hover / focus / transition 时长 + 缓动 | 全部 None → 瞬切 |

> 颜色都支持 hex #RRGGBB / #RGB` /named 颜色(red / green / blue / yellow / orange / purple / gray / black / white).
> 大小 / 像素字段均按 egui 的 logical pixel 计.
> `spacing_scale` 与 `motion` 是 **工作区级**字段(只放 schema / manifest 顶层),详见 [§9](#9-间距栅格-spacing-scale) 与 [§11](#11-动画原则-motion).

---

## 2. 单字段样式 (`configs[].*`)

### 2.1 文字(`size` / `color` / `emphasis` / `tooltip`)

```json
{
  "key": "enable_logging",
  "label": "启用日志",
  "type": "boolean",
  "default": true,
  "size": 18.0,
  "color": "blue",
  "emphasis": "strong",
  "tooltip": "全局日志开关"
}
```

- `size`:`f32`(pt).缺省走主题 Body 字号(13.0).
- `color`:`hex` 或 named.
- `emphasis`:`"normal"`(默认) / `"strong"`(字号 × 1.10) / `"weak"`(字号 × 0.92).其他字符串静默当作 normal.
- `tooltip`:hover 提示文本.缺省 `"key: <key>"`.空字符串 `""` 关闭 hover.

### 2.2 容器外观(`background` / `border_color` / `border_width` / `radius` / `padding` / `margin`)

```json
{
  "key": "log_level",
  "label": "日志级别",
  "type": "string_enum",
  "default": "info",
  "options": ["debug", "info", "warn", "error"],
  "background": "#FFFFFF",
  "border_color": "#E0E0E0",
  "border_width": 1.0,
  "radius": 4.0,
  "padding": [12, 8, 12, 8],
  "margin": [4, 4]
}
```

- `background`:行背景色.缺省 / `null` = 透明(沿用父容器).
- `border_color` + `border_width`:必须同时给才会画边框;`border_width <= 0` 等同无边框.
- `radius`:圆角半径,像素.只在画边框或画背景时视觉可见.
- `padding`:`[left, right, top, bottom]`,`i8` 范围(像素).负值会与父容器重叠.
- `margin`:`[top, bottom]`,`i8` 范围.控制相邻字段之间的留白.

### 2.3 左侧色条(`accent` / `accent_width`)

```json
{
  "key": "timeout_secs",
  "label": "超时(秒)",
  "type": "number",
  "default": 30.5,
  "accent": "#E69500",
  "accent_width": 6.0
}
```

- `accent`:行最左侧的填充色条颜色.缺省不画.语义对齐 markdown 的"重点提示".
- `accent_width`:像素.缺省 4.0.

> 色条和主内容之间会保留 6 px 间隔,不会挤到 label.

### 2.4 整行对齐(`align` / `width`)

```json
{
  "key": "experimental.cache_size_mb",
  "label": "缓存大小",
  "type": "integer",
  "default": 67108864,
  "align": "right",
  "width": "fill"
}
```

- `align`:`"left"`(默认) / `"center"` / `"right"`.整行(label + 控件 + 按钮)在父容器里的位置.
- `width`:`"fill"`(默认,占满可用宽度) / `"auto"`(仅占实际内容).

### 2.5 状态(`hidden` / `disabled`)

```json
{
  "key": "deprecated_legacy_flag",
  "label": "[已弃用] 旧版兼容开关",
  "type": "boolean",
  "default": false,
  "hidden": true
}
```

- `hidden`:`true` 时该字段完全不渲染、不占布局.但 **state 仍用 default 初始化**,保证 schema 完整性.
- `disabled`:`true` 时控件仍渲染但用户不能改值.配合 `accent` 用灰条表示"维护中".

### 2.6 快速预设(`preset`)

```json
{
  "key": "max_connections",
  "label": "最大连接数",
  "type": "integer",
  "default": 100,
  "preset": "minimal"
}
```

支持 9 个预设,大小写不敏感(`padding` 列按 `[left, right, top, bottom]`、`margin` 列按
`[top, bottom]`,与 §2.2 同序):

| preset | background | border | radius | padding | margin |
|---|---|---|---|---|---|
| `"card"` | 主题 widget_bg | 1px 灰 | 4 | [12, 8, 12, 8] | [4, 4] |
| `"flat"` | 透明 | 无 | 0 | [6, 4, 6, 4] | [2, 2] |
| `"underlined"` | 透明 | 1px 底边线 | 0 | [2, 0, 6, 0] | [4, 6] |
| `"bordered"` | 透明 | 1px 灰 | 0 | [8, 4, 8, 4] | [2, 2] |
| `"minimal"` | 透明 | 无 | 0 | [0, 0, 0, 0] | [1, 1] |
| `"ghost"` | 透明 | 无 | 0 | [2, 4, 2, 4] | [0, 0] |
| `"pill"` | 透明 | 无 | 12 | [12, 8, 12, 8] | [4, 4] |
| `"outlined"` | 透明 | 2px 灰 | 4 | [10, 6, 10, 6] | [2, 2] |
| `"accented"` | 浅橙 `#FFFAEC` | 无 | 4 | [12, 8, 12, 8] | [6, 6] |

`ghost` 悬停时的背景由 UI 层自动注入主题的 `hovered.bg_fill`;`accented` 的左侧色条由
细粒度 `accent` 提供(默认 `#E69500`),写法见 [§31](#31-新-presetaccented).

> 这张表是 `ItemResolvedStyle::from_preset` 的镜像,数字对不上时以代码为准.
> `tests/docs_sync_test.rs` 的 `preset_table_matches_the_code` 会盯住「新增预设没进
> 这张表」和「表里有代码不认识的名字」,但盯不住数字 —— 改预设参数时请顺手核对这张表.
> 因此**别在别处再抄一遍这张表**:§17 曾经逐列抄过,`ghost` 改了参数之后就只剩它还是旧的.

**字段级细粒度属性覆盖 preset 的同名属性**,所以推荐写法:

```json
{
  "preset": "card",
  "background": "#FAFAFA",
  "border_color": "#888888",
  "border_width": 2.0
}
```

`background` / `border_color` / `border_width` / `radius` / `padding` / `margin` 都会覆盖 preset 默认值.未列出的属性仍用 preset 的.

非法 preset 字符串(未在表中)静默忽略,等同无 preset.

### 2.7 分组归属(`group`)

```json
{
  "key": "tls_strict_mode",
  "label": "严格校验模式",
  "type": "boolean",
  "default": false,
  "group": "tls"
}
```

- `group`:引用顶层 `groups[]` 的某项 `key`.
- **优先级**:`groups[].items[]` 是组内唯一来源.顶层 `configs` 中带 `group="tls"` 的项:
  - 如果已在某 group 的 `items` 中存在同名 key → 顶层 configs 中重复出现会被忽略;
  - 如果不在 → 在所有 groups 之后追加渲染(避免用户漏配 group.items).
- 推荐用法:**只在一个地方声明**(要么放进 `groups[].items`,要么放在顶层 `configs` 并附 `group` 字段),不要两边都写.

---

## 3. 分组容器 (`groups[].*`)

```json
{
  "groups": [
    {
      "key": "tls",
      "label": "TLS 安全选项",
      "description": "留空证书路径 = 不启用 TLS",
      "default_open": false,
      "collapsible": true,
      "items": [
        {"key": "network.tls.enabled", "label": "启用 TLS", "type": "boolean", "default": true},
        {"key": "network.tls.cert_path", "label": "证书路径", "type": "string", "default": ""}
      ],
      "preset": "card",
      "background": "#F8FBFF",
      "border_color": "#C8DCEC",
      "border_width": 1.0,
      "radius": 6.0,
      "padding": [12, 8, 12, 8],
      "margin": [6, 6],
      "accent": "#C83232",
      "accent_width": 4.0
    }
  ]
}
```

### 3.1 组元数据

- `key`(必填):组 id,在顶层 `configs[]` 的 `group` 字段里被引用.重复的 key 静默去重.
- `label`(必填):CollapsingHeader 标题.
- `description`:可选描述,展示在标题下方(折叠时仍可见).
- `default_open`:缺省 `true`.折叠 / 展开的初始状态.
- `collapsible`:缺省 `true`.设为 `false` 时 group 永远展开,等同一个 section.

### 3.2 组容器样式

与单字段样式字段**完全同义**:

- `background` / `border_color` / `border_width` / `radius` / `padding` / `margin` / `preset` —— 控制整个 group 容器的卡片外观.
- `accent` / `accent_width` —— 画在 group 标题左侧的色条.

> `align` / `width` / `emphasis` / `tooltip` / `disabled` / `hidden` 等字段对 group 容器**无效**(它们是单字段语义).

### 3.3 渲染顺序

解析阶段从 raw 文本扫描顶层 `configs` / `groups` 数组的相对出现顺序,生
成内部 `section_order: Vec<SectionKind>`(`#[serde(skip)]`,用户无需关心).

渲染阶段严格按 `section_order` 交错渲染顶层 `ConfigItem` 与整组
`ConfigGroup`.组内 items 仍由 `render_group` 内部按 `group.items` 数组顺序
渲染.

**fallback**:`section_order == None`(如 `default_schema()` / 程序构造 /
raw 解析失败)走既有 3 阶段渲染,完全等价今日行为:

```
1. 顶层 configs 中 group == None 的项(按文件顺序)
2. 顶层 groups(按数组顺序)
   └─ 每个 group 内:items(按数组顺序)
3. 顶层 configs 中 group == Some(k) 但未在任何 group.items 出现的项(按文件顺序)
```

### 3.4 为什么使用 source order

最常见的场景:**"组的父开关字段写在 group 之后"**.

```toml
[[groups]]
key = "experimental_block"
label = "实验性功能区"
show_when = { key = "enable_experimental", equals = true }
... (group.items)

[[configs]]
key = "enable_experimental"
label = "启用实验性功能"
type = "boolean"
default = false
```

- 老版本(无 `section_order`)会把 `enable_experimental` 渲染在
  `experimental_block` group **之前**(因为顶层 `configs` 永远在 groups
  之前渲染),阅读顺序与文件顺序相反.
- v0.5.1 起,渲染顺序与文件顺序对齐:整组在前、父开关在后,与"父→子"
  的视觉顺序一致.

**TOML**:天然顺序保留(`toml` crate 的 `[[a]]` 数组 + `preserve_order`
feature),多个 `[[groups]]` 块合并到同一个 `groups` 数组,内顺序仍按文件
出现先后.

**JSON**:由顶层 `configs` / `groups` 数组在 object 中的相对顺序决定
(`serde_json` 的 `preserve_order` feature 已开).用户把 `groups` 数组
写在 `configs` 之前即可让 groups 先出现.

---

## 4. 完整示例:模块化配置

下面是一个**组合使用所有新能力**的示例,摘自 `schema.example.json`:

```json
{
  "configs": [
    {
      "key": "enable_logging",
      "label": "启用日志",
      "type": "boolean",
      "default": true,
      "emphasis": "strong",
      "accent": "#4A90E2",
      "accent_width": 4.0,
      "size": 18.0,
      "color": "blue",
      "tooltip": "全局日志开关"
    },
    {
      "key": "log_level",
      "label": "日志级别",
      "type": "string_enum",
      "default": "info",
      "options": ["debug", "info", "warn", "error"],
      "accent": "#82B4E6",
      "preset": "card"
    },
    {
      "key": "maintenance_mode",
      "label": "维护模式(只读)",
      "type": "boolean",
      "default": false,
      "disabled": true,
      "accent": "#999999"
    }
  ],
  "groups": [
    {
      "key": "server",
      "label": "服务器连接",
      "description": "客户端与服务器之间的网络设置",
      "default_open": true,
      "collapsible": true,
      "preset": "card",
      "background": "#F8FBFF",
      "border_color": "#C8DCEC",
      "items": [
        {"key": "server.host", "label": "Host", "type": "string", "default": "127.0.0.1"},
        {"key": "server.port", "label": "Port", "type": "integer", "default": 8080, "accent": "#E69500"}
      ]
    },
    {
      "key": "experimental",
      "label": "实验性功能",
      "collapsible": false,
      "preset": "minimal",
      "items": [
        {"key": "experimental.cache_size_mb", "label": "缓存大小", "type": "integer", "default": 67108864}
      ]
    }
  ]
}
```

效果:
- `enable_logging`:蓝色加粗 label + 蓝色色条,一眼可见.
- `log_level`:卡片 + 蓝色色条.
- `maintenance_mode`:灰显 + 灰色色条,提示"只读".
- `server`:浅蓝卡片包裹,折叠展开可控.
- `experimental`:不可折叠的 section,无装饰,只把 margin 拉宽一点.

---

## 5. 常见模式速查

### 5.1 让某个字段在长 schema 中一眼可辨

```json
{ "key": "danger_zone", "label": "危险操作", "type": "boolean", "default": false,
  "accent": "#C83232", "emphasis": "strong" }
```

### 5.2 把一组相关字段圈起来

```json
{ "groups": [
    { "key": "network", "label": "网络", "preset": "card",
      "items": [
        {"key": "net.host", "label": "Host", "type": "string", "default": ""},
        {"key": "net.port", "label": "Port", "type": "integer", "default": 0}
      ]
    }
  ]
}
```

### 5.3 标记实验性字段

```json
{ "key": "experimental.cache_size", "label": "[实验] 缓存大小", "type": "integer",
  "default": 64, "preset": "minimal", "color": "gray", "emphasis": "weak" }
```

### 5.4 暂时屏蔽一个字段

```json
{ "key": "legacy.compat", "label": "旧版兼容", "type": "boolean", "default": false,
  "hidden": true }
```

### 5.5 强制用户重启才能切换

```json
{ "key": "maintenance_mode", "label": "维护模式(只读)", "type": "boolean",
  "default": false, "disabled": true,
  "tooltip": "需要重启进程才能切换" }
```

### 5.6 视觉画廊

完整样式参考见 [`examples/schema.style-gallery.toml`](../examples/schema.style-gallery.toml).
画廊覆盖:

- 9 种 `preset`:`card` / `flat` / `underlined` / `bordered` / `minimal` / `ghost` / `pill` / `outlined` / `accented`
- 4 种 `accent_position`:`left` / `right` / `top` / `bottom`
- 3 种 `emphasis` / 5 种 `divider_style`
- 完整 `actions`(单按钮 / `confirm` 二次确认 / 多按钮 / `actions_align` / shell 模式)
- `hover_background` / `hover_border_color` 状态视觉
- `description` / `prefix` / `suffix` 独立颜色 + 字号

启动方式:`cargo run -- edit examples/schema.style-gallery.toml`.改动任一样式字段后,用 `git diff` 即可视觉对照画廊效果.

---

## 6. 设计原则 (Philosophy)

这一章写的是贯穿本文档与 configen 样式系统设计的 4 条原则.读完它能帮你判断「某个样式决定是该由 configen 提供,还是留在 schema 里手写」.

### 6.1 Schema 即样式

configen 没有「主题 JSON / IDE 配置 / 二套样式系统」.一份 schema 文件管全部视觉.这意味着:

- 想给某个部署做品牌色?改 schema 的 `accent`.
- 想给实验性 schema 加警告色?再开一个 `accent`.
- 想给 dev / staging / prod 各自一套视觉?三份 schema 各自定义 `theme` 与 `palette`,互不污染.

反例:不要试图在 schema 之外再开一个 CSS 文件或主题文件,那样会和 schema 解析路径分叉,watcher 热重载覆盖不到.

### 6.2 向后兼容是底线

所有样式字段都是 **`Option<T>` + #[serdedefault)]`**,老 schema 反序列化零感知:

- 加字段 → 老 schema 完全不受影响,新字段读不到时走缺省.
- 改字段语义 → 必须做兼容层,允许老值仍工作(典型案例:`emphasis` 的非法字符串静默 → `normal`).
- 删字段 → 视为破坏性变更,必须先走 deprecation 警告,至少保留一个 minor 版本.

### 6.3 默认即好用

不设置任何样式字段时,configen 应该「长得跟 git push 之前一样」.我们禁止通过升级悄悄改动默认外观:

- 新增样式字段的默认值 = 关闭(off),不影响现有渲染.
- 新增预设(如 `accented`)不影响未指定 `preset` 的字段.
- 主题切换必须显式触发:`schema.theme = "dark"` 或 manifest `theme`,**不会**跟随系统设置.

### 6.4 懒哲学

不到用第二次的样式抽象不做,新依赖不引入:

- 用户已经在用 `padding` 写裸像素 → 不会强推 `spacing_scale` 改造现有 schema.
- egui 自带 `AnimationManager` 已经能算 0→1 进度 → 不引 tween 库.
- `ItemResolvedView` 缓存是为了消除每帧字符串解析 → 不会再加一层泛型抽象.

**判断标准**:如果一个抽象只服务一个调用点,先写裸的;等服务到第二个调用点再说.

---

## 7. 推荐调色板 (Palette)

configen 不强制你用哪套颜色.但如果你刚入门,推荐先从下面 5 套任选其一,再按需微调.

### 7.1 5 套预设调色板

每套 7 个语义槽位:`accent`(主色条) / `success`(成功提示) / `warning`(警告) / `error`(错误) / `info`(信息) / `surface`(行背景) / `on_surface`(文字).

#### Light Default(浅色默认 — 推荐入门)

| 槽位 | hex | 用途示例 |
|---|---|---|
| `accent` | #4A90E2 | 主色条、按钮 focus |
| `success` | #4FA85F | 已保存、成功 toast |
| `warning` | #E6A23C | 实验性字段 |
| `error` | #C83232 | 危险操作、二次确认 |
| `info` | #82B4E6 | 帮助信息、链接 |
| `surface` | #FFFFFF | 卡片背景 |
| `on_surface` | #1F1F1F | 主文字 |

#### Dark Default(深色默认)

| 槽位 | hex | 用途示例 |
|---|---|---|
| `accent` | #6BA6E8 | 主色条 |
| `success` | #5BC176 | 成功提示 |
| `warning` | #E8B65C | 警告 |
| `error` | #E66B6B | 错误 |
| `info` | #9CC2EC | 信息 |
| `surface` | #2A2A2C | 卡片背景 |
| `on_surface` | #E5E5E5 | 主文字 |

#### Solarized(类 Solarized 暖色调)

| 槽位 | hex |
|---|---|
| `accent` | #268BD2 |
| `success` | #859900 |
| `warning` | #B58900 |
| `error` | #DC322F |
| `info` | #2AA198 |
| `surface` | #FDF6E3 |
| `on_surface` | #586E75 |

#### Nord-ish(冷色调)

| 槽位 | hex |
|---|---|
| `accent` | #5E81AC |
| `success` | #A3BE8C |
| `warning` | #EBCB8B |
| `error` | #BF616A |
| `info` | #88C0D0 |
| `surface` | #ECEFF4 |
| `on_surface` | #2E3440 |

#### High-Contrast(高对比度 — 优先可访问性)

| 槽位 | hex |
|---|---|
| `accent` | #0050B3 |
| `success` | #006A2C |
| `warning` | #8A4500 |
| `error` | #8B0000 |
| `info` | #003E7E |
| `surface` | #FFFFFF |
| `on_surface` | #000000 |

### 7.2 使用方法

调色板只是「命名参考」.configen 当前**不提供**名为 `palette` 的 schema 字段.你可以直接 copy 上面表格的 hex 写到字段上:

```json
{ "key": "danger_zone", "label": "危险操作", "type": "boolean", "default": false,
  "accent": "#C83232", "emphasis": "strong" }
```

或者批量替换:`accent` 全部用 #4A90E2,`success` 全部用 #4FA85F.

### 7.3 命名色(命名空间)

除 hex 外,configen 还支持 9 个命名色,见 [§2.1](#2-单字段样式-configs) 的颜色字段说明:

`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `black` / `white`.

**何时用命名色 vs hex**:

- 命名色方便但不能微调(亮度 / 饱和度).适合快速原型.
- hex 精确可控,适合生产视觉.推荐入门后切到 hex.

**亮度不是均匀的**:`green` / `yellow` / `orange` 偏亮,当**文字**色用在浅色面板
(#F8F8F8)上只有 1.6~2.5:1;`black` / `white` 各自只在一个主题下成立.它们当
`accent`(色条)都没问题,当文字色 `validate` 会报出来 —— 详见
[§12.3](#123-对比度建议).

---

## 8. 字号梯度 (Type Scale)

configen 没有 `font_size` token 字段——但你已经有两条等价的「字号路径」,本节告诉你怎么选.

### 8.1 推荐字号梯度

| 角色 | 推荐 pt | 用途 |
|---|---|---|
| `label` | 13 | 普通字段 label(egui 默认) |
| `body` | 13 | 普通控件 |
| `heading` | 16 | group 标题(`emphasis = "strong"` 或 `size = 16.0` 等价) |
| `caption` | 11 | 辅助说明(`description_size = 11.0` 等价) |
| `strong` | × 1.10 | `emphasis = "strong"` 强调关键字段 |
| `weak` | × 0.92 | `emphasis = "weak"` 次要 / 已弃用字段 |

### 8.2 两条路径

#### 全局路径:`font.default_size`

```json
{ "font": { "default_size": 14.0 } }
```

一键改所有未指定 `size` 的字段.适合「公司标准字号 14pt」.

#### 字段级路径:`size` / `emphasis` / `description_size`

```json
{ "key": "volume", "label": "音量", "type": "integer", "default": 50,
  "size": 16.0, "emphasis": "strong" }
```

适合「个别字段需要特别大 / 小」.

### 8.3 行高 / 字间距

configen 当前不暴露 `line_height` / `letter_spacing` 字段.egui 默认行高对 CJK / 西文混排都已够用.如有需求,请提交 issue.

---

## 9. 间距栅格 (Spacing Scale)

字段级 `padding` / `margin` 是裸像素:你需要写 `[12, 8, 12, 8]` 这样的 4 元 / 2 元数组.改整套间距时容易遗漏字段.

`spacing_scale` 是 **工作区级 token**,一行开启整套间距.

### 9.1 取值

| 取值 | 像素 |
|---|---|
| `xs` | 2 |
| `sm` | 4 |
| `md`(默认) | 8 |
| `lg` | 12 |
| `xl` | 16 |

大小写不敏感(trim 后比较).非法值**视为未配置**:未显式写 padding / margin 的项回到各自基线(有 `preset` 的用 preset 自带值,没有的是 `[0,0,0,0]`,**不是** md),`--validate` 会把写错的档位逐个点名.**只放 schema 顶层**,字段 / 组层不暴露.

### 9.2 优先级

```
padding / margin 显式值 > spacing_scale 推导值 > 0
```

例子:

- 字段写了 `padding = [12,8,12,8]` → 用 12/8/12/8(显式优先)
- 字段没写 padding,schema 顶层 `spacing_scale = "lg"` → 推导为 `[12,12,12,12]`
- 都没写 → `[0,0,0,0]`(零间距,egui 默认)

`margin` 同理:`spacing_scale = "sm"` 时没写 margin 的项默认 `[4,4]`.

### 9.3 最小示例

```json
{
  "spacing_scale": "lg",
  "configs": [
    { "key": "host", "label": "Host", "type": "string", "default": "" },
    { "key": "port", "label": "Port", "type": "integer", "default": 8080 },
    { "key": "note", "label": "备注", "type": "string", "default": "",
      "padding": [16, 16, 16, 16] }
  ]
}
```

`host` / `port` 推导为 `[12,12,12,12]` padding + `[12,12]` margin;`note` 显式覆盖为 `[16,16,16,16]`.

### 9.4 与 9 种 preset 的关系

preset 自带 padding(如 `card` → `(12,8,12,8)`),只是起点.未显式写 padding / margin 的项,工作区级 `spacing_scale` 会用**统一方形档位**整组替换 preset 自带的值.三层从低到高:

```
preset 默认 padding(底层)< spacing_scale 推导(中层)< 字段显式 padding(顶层)
```

- `preset = "card"` 且未写 padding:设 `spacing_scale = "lg"` 后 padding 变 `[12,12,12,12]`(card 自带的 `12/8` 比例被档位抹平);
- 想保留 card 自身的比例,请显式写 `padding = [12,8,12,8]`(显式层压过 token);
- 没写 preset 的项,`spacing_scale` 就是它们的 padding 来源(§9.2).

---

## 10. 暗色模式行为 (Dark Mode)

configen 暗色模式是 **二元切换**(light / dark),由 `theme = "dark"` / `"night"` 触发.读这一章能避开 80% 的暗色模式踩坑.

> **硬边界**:现有 toast / 状态栏 / 错误历史 / 按钮 pending/success 背景色走 helper 函数(`src/app/notifications.rs` 等),**不响应 theme 切换**.本次及未来都不动这块.

### 10.1 三条铁律

#### 铁律 1:用户 hex 不自动反相

你在 light 模式写 `accent = "#1F1F1F"`,切到 dark 模式**仍然是 #1F1F1F**——configen 不会帮你反相.这是设计决策:避免「我明明写的是黑,系统给我变白」的可读性破坏.

正确做法:

- 让你的 accent / background 用**中等亮度**颜色(如 #82B4E6),在两种主题下都不刺眼.
- 或者写两份 schema,分别给 light / dark 用(配合 manifest 切换).
- **文字色能不写就不写**.`font.default_color` / `color` 留空就跟着主题走,两个主题
  下都读得清.写死一个(比如浅色面板上惯用的 `#333333`)等于赌用户不会换主题 ——
  而 manifest 的 `theme` 优先级在你之上.真要钉死,请**同时**钉死 `theme`.
  实测 `#333333` 对深色面板 `#1B1B1B` 只有 1.4:1,整屏字段标签会糊成一片.
  `validate` 会把这个报出来并点名是哪个主题(见 §12.3).

#### 铁律 2:toast / 状态栏 / 错误历史硬编码色不随主题切换

这些组件的 RGB 是直接硬编码(`src/app/notifications.rs` / `status_bar.rs` / `modals.rs`),保证信息颜色语义稳定(红色 = 错误,无论主题).视觉上可能在深色背景下略不协调,但语义清晰.

#### 铁律 3:整体切换靠 `theme` 字段

```json
{ "theme": "dark", "configs": [...] }
```

或 manifest 顶层:

```json
{ "title": "My App", "theme": "dark", "schemas": [...] }
```

优先级:manifest `theme` > schema `theme`.白名单 `"dark"` / `"night"` 是深色,其他字符串一律浅色.

### 10.2 最小示例

```json
{
  "theme": "dark",
  "configs": [
    { "key": "host", "label": "Host", "type": "string", "default": "" },
    { "key": "port", "label": "Port", "type": "integer", "default": 8080 }
  ]
}
```

启动后:菜单栏 / 控件底色 / 侧栏自动跟随深色;但 `host` / `port` 等用户字段颜色不变(若未显式写 `background`).

### 10.3 反例

```json
{
  "theme": "dark",
  "configs": [
    { "key": "bg_test", "label": "测试", "type": "string", "default": "",
      "background": "#FFFFFF" }
  ]
}
```

#FFFFFF 在 dark 模式下仍是纯白,会很刺眼.改用 `null`(透明)或中等亮度如 #2A2A2C.

### 10.4 三方系统颜色跟随

**configen 不跟随系统外观.主题由 `theme` 一处决定,切换必须显式.**

egui 自带 `ThemePreference::System`(跟系统深浅色走),configen 不用它 —— `apply_theme`
每次都把 `Options::theme_preference` 显式设成 `theme` 对应的那一档.

这条不只是"写清楚就行":egui 的 `set_visuals` 只写**当前**那个主题槽
(`style_mut_of(ctx.theme(), …)`),而 `ctx.theme()` 在 `System` 档下跟着系统跑.放着不管
的话,系统切一次深浅色,egui 就换去另一个槽 —— 那个槽里只有 egui 的默认配色,用户会看到
界面**自己变了样**,而 schema 里的 `theme` 纹丝没动.

窗口标题栏(原生窗口装饰)也归这条管:egui 0.36 起默认开启 `Options::sync_window_theme`,
它按 `theme_preference` 给窗口发 `ViewportCommand::SetTheme`(emilk/egui#8299).偏好钉住
之后,标题栏跟着 `theme` 走,同样不跟系统.

回归守卫见 `src/app/mod.rs` 的 `schema_theme_is_not_overridden_by_the_system_theme`.

---

## 11. 动画原则 (Motion)

`motion` 是 **工作区级 struct**,提供 hover / focus / transition 三个时长槽位与一个缓动函数.

> **版本提示(v0.5.0)**:v0.2.0 阶段仅消费 `hover_ms` + `easing`,`focus_ms` 与 `transition_ms` 仅写不消费.从 v0.5.0 起,`hover_ms` 已经经过 **`MotionConfig::hover_ms_seconds()` 桥接**(毫秒 → 秒),确保喂给 `animate_bool_with_time` 的单位与 egui 期望一致.
>
> **更新(v0.16.0)**:`transition_ms` 与 `focus_ms` 都已落地 —— 前者映射到 egui 的 `Style::animation_time`(group 折叠 / 侧边栏与面板收放 / 滚动条与浮层淡入),后者作用于侧边栏选中行的高亮过渡.三个时长现在全部有消费侧.

### 11.1 字段定义

| 子字段 | 含义 | 缺省 |
|---|---|---|
| `hover_ms` | hover 状态过渡时长 | 0 ms(瞬切) |
| `focus_ms` | 选中态过渡时长(侧边栏选中行高亮) | 0 ms(瞬切) |
| `transition_ms` | 容器展开 / 折叠 / 主题切换 / 条件字段显隐 / switch 滑动 | **不覆盖 egui 内置的 0.2 s**(见下) |
| `easing` | 缓动函数 | `linear` |

> **§11.1 字段消费范围**
> - **`hover_ms` + `easing`**:字段级 hover 颜色插值(`hover_background` / `hover_border_color`).内部通过 [`MotionConfig::hover_ms_seconds()`](../src/schema/motion.rs) 把毫秒转成 `f32` 秒喂给 egui.
> - **`transition_ms`**:写进 ctx 全局 `Style::animation_time`.egui 自己在四处读它:`CollapsingHeader` 展开折叠、`Panel` 收放、`ScrollArea` 滚动条淡入、`Area`(菜单 / 提示)淡入.此外 configen 也读同一份值:`show_when` 字段显隐的高度补间(见 [§33](#33-条件字段显示show_when))与 switch 开关圆点的滑动,两处都走 `Context::animate_bool_responsive`,拿的就是这个 `animation_time`. 所以 `transition_ms` 同时是两个**交互反馈**的时长,与 `hover_ms` / `focus_ms` 的分工在这里是重叠的 —— 那两处只有时长能注入(缓动写死 `cubic_out`).
> - **`focus_ms`**:侧边栏选中行高亮在 0 ms ↔ N ms 之间的插值.只作用于这一处.
>
> **`transition_ms` 的缺省不是 0,而是「不动」**:egui 内置 `animation_time` 是 0.2 s,只要没写 `transition_ms` 就原样保留.把「没写」当成 0 会让所有老 schema 的折叠动画从「有」变「无」,那是可见回归.想要瞬切请**显式**写 `"transition_ms": 0`.
>
> `focus_ms` 不需要这层区分:它此前从未被消费过,缺省瞬切**就是**既有观感.
>
> **`easing` 作用于 `hover_ms` / `focus_ms` / toast 淡入淡出,不作用于 `transition_ms`**:egui 的 `animate_bool_with_time` 内部是**线性**插值,不做缓动.这三处 configen 都是拿到进度后自己套一遍 `easing`,所以喂得进去;`transition_ms` 那条走 egui 内置路径(`CollapsingHeader` 用 `animate_bool_responsive`,固定 `cubic_out`),没有注入自定义缓动的口子.
>
> 注意「自己套一遍」这件事**必须三处都做**:只补 `hover_ms` 那一处时,`easing = "cubic"` 下字段的 hover 是 cubic、侧边栏选中行与 toast 的淡出却是线性的 —— 同一个配置项在三处观感不同,而单看任何一处都像是正常的. 这个坑踩过两次(侧边栏一次、toast 一次).



### 11.2 推荐值

| 角色 | 推荐 ms |
|---|---|
| hover 颜色过渡 | 100-500 ms |
| 焦点环过渡 | 80 ms |
| 容器展开 / 折叠 | 200 ms |
| 全局主题切换 | 250 ms |

缓动建议:`ease_out`(开始快,结尾慢)用于 hover;`ease_in_out`(对称)用于展开 / 折叠;`cubic`(平滑 step)用于精细反馈.

### 11.3 缓动函数

| 取值 | 曲线 | 典型用途 |
|---|---|---|
| `linear` | 匀速 | 系统 / 加载条 |
| `ease_in` | 慢开始,快结束 | 退场 |
| `ease_out` | 快开始,慢结束 | hover / focus |
| `ease_in_out` | 两端慢 | 容器展开 |
| `cubic` | smoothstep,近似 cubic-bezier(0.4, 0, 0.2, 1) | Material Design 风格 |

### 11.4 最小示例

```json
{
  "motion": { "hover_ms": 500, "easing": "ease_out" },
  "configs": [
    {
      "key": "host",
      "label": "Host",
      "type": "string",
      "default": "",
      "hover_background": "#FFF4E0"
    }
  ]
}
```

效果:鼠标悬停到 `host` 行时,`hover_background` 在 500 ms 内用 ease_out 渐入.松开时同样渐出.

> **§11.4 必读陷阱**:`motion` 只对**显式写了 `hover_background` 或 `hover_border_color` 的字段**生效——参见 `src/ui.rs` 的 `hover_target = is_hovered && (has_hover_bg || has_hover_border)`.
> 不写 hover_* 的话,即使 `motion.hover_ms > 0`,鼠标悬停也不会有任何视觉变化(motion 字段零开销).这个坑在 v0.1.x 反复出现,文档以前 §11.4 漏配 `hover_background` 让示例看起来"无效",现已修正.
>
> **§11.4 单位陷阱(v0.2.0 历史 bug → v0.5.0 修复)**:`motion.hover_ms` 的单位是**毫秒**,而 egui `animate_bool_with_time` 第三个参数单位是**秒**.旧实现直接把毫秒当成秒喂给 egui,导致 hover 动画在视觉上从 0→1 的进度被压缩到几乎瞬切.现在 `src/ui.rs` 调用处先除以 `1000.0` 桥接为秒,详见 [`MotionConfig::hover_ms_seconds()` 单元测试](../src/schema/motion.rs)(`hover_ms_seconds_converts_ms_to_seconds_for_egui`)— 这是 motion_ms → egui_s 的唯一回归守卫.

### 11.5 与 `repaint_interval_ms` 的区别

- `repaint_interval_ms`:全局心跳(活动时钟 / loading 旋转),即使无输入也按 N ms 唤醒.
- `motion.hover_ms`:一次性动画时长,只在 hover 状态切换时启用过渡.

两者正交,可以并存.

### 11.6 限制

三个时长都已消费,但各自有边界:

**`transition_ms`**
1. 它落在 **ctx 全局 style** 上,所以是**按 active tab** 生效的 —— 切到另一个 schema 会换成那个 schema 的值.多 tab 下这是唯一合理的语义(全局 style 只能有一个值).
2. **不经过 `easing`** —— 走 egui 内置的 `animate_bool_responsive`,固定 `cubic_out`.

**`focus_ms`**
1. 只作用于**侧边栏选中行高亮** —— 那是 configen 自己绘制的高亮,能拿到 0→1 的中间态,也正因为如此它**走 `motion.easing`**(与 `transition_ms` 那条相反,见上).
2. 顶部 tab 条那处用的是 egui 内置的 `selectable_label`,它的选中态是**瞬切**的,configen 没有注入口子(同 `transition_ms` 拿不到自定义缓动是一个性质).
3. 同样是**按 active tab** 取值:侧边栏高亮是工作区级的单选,只能有一个时长.
4. 某个 id 第一次出现时 egui 走快路径直接返回终值,所以**启动时已经激活的那一行不会「淡入」**;只有切换时才看得到过渡.

零配置的 hover 行为不受影响:`hover_ms = 0` 时 `animate_bool_with_time` 瞬切,与历史行为一致;不写 `transition_ms` 时 egui 的 0.2 s 原样保留;不写 `focus_ms` 时侧边栏选中态瞬切(该字段此前从未生效,所以这正是既有观感).

显式启用 hover 动画的两个**必备**条件(否则 motion 字段零开销):
1. `motion.hover_ms > 0`(否则 `animate_bool_with_time` 走瞬切路径)
2. 字段上写了 `hover_background` 或 `hover_border_color`(否则 `hover_target` 永远 false)

详见 §11.4 最小示例.

---

## 12. 可访问性 (Accessibility)

本节是 **设计建议**,不是 schema 校验规则.读完后能用键盘 + 屏幕阅读器顺畅使用 configen 渲染的表单.

### 12.1 焦点顺序

egui 的 Tab 焦点顺序 = schema 声明顺序.所以:

- 把「最重要的字段」放 schema 前面(Tab 第一下就到).
- 把「实验性 / 危险字段」放最后(避免误 Tab 触发).
- group 内的 fields 在 group 展开状态下按 `items` 顺序 Tab;折叠时跳过整个 group.

### 12.2 键盘导航

- **Tab / Shift+Tab**:字段间切换.
- **Space / Enter**:激活 checkbox / button.
- **方向键**:`string_enum` 的 `segmented` 控件左右切选项;`radio` 控件上下切.
- **Esc**:关闭当前 modal / 取消 toast.
- **Cmd+Z / Cmd+Shift+Z**(macOS)或 **Ctrl+Z / Ctrl+Shift+Z**(其他):撤销 / 重做.

`disabled = true` 的字段 Tab 会跳过.完全 `hidden = true` 的字段不会出现在 Tab 序列里.

### 12.3 对比度建议

文本对背景的对比度推荐 ≥ **4.5:1**(WCAG AA 正文标准):

| 文本 | 背景 | 对比度 |
|---|---|---|
| #1F1F1F | #FFFFFF | 16.10 ✓ |
| #1F1F1F | #82B4E6 | 7.91 ✓ |
| #82B4E6 | #FFFFFF | 2.41 ✗(避免) |
| #999999 | #FFFFFF | 2.85 ✗(避免) |

「避免」行典型场景:浅蓝文字配白底看不清、深灰文字配白底对比度不足.推荐要么加深文字颜色,要么加深背景.

#### 底线:3:1,由 `validate` 自动查

上面 4.5:1 是**推荐值**(你按它调色最好);`validate` 拦截的**底线**是 **3:1**.
两者不是一回事 —— 校验器只在"真的看不清"时才出声,一条在正常配色上也会响的检查
等于是噪音.所以:

| 对比度 | 后果 |
|---|---|
| ≥ 4.5:1 | 推荐.正文级可读性. |
| 3:1 ~ 4.5:1 | 能读,但偏淡.校验器**不报**. |
| < 3:1 | `validate` 报警告,并点名是**哪个主题**下出问题. |

被查的是**文字**色(`font.default_color` 与 `color` / `description_color` /
`prefix_color` / `suffix_color`),基准是**两个主题各自的面板底色**(浅色 `#F8F8F8` /
深色 `#1B1B1B`).装饰色(`accent` / `background` / `border_color` / `divider_color` 等)
不按这个尺子量 —— `divider_color = "#E0E0E0"` 配浅色面板正是画细分隔线的手法.
它们只在**跟面板底色完全一样**时被点名(那个颜色等于没写).

> **写了 `background` 时,基准换成那块 `background`**.同一个配置项上的
> label / description / prefix / suffix 是画在它自己的行背景上的,不是画在面板上:
>
> ```toml
> background = "#1E1E2E"   # 深色卡片
> color      = "#CDD6F4"   # 卡片上的浅字,对 #1E1E2E 是 12:1,清清楚楚
> ```
>
> 修之前这对配色在浅色主题下会被报成「与面板底色 `#F8F8F8` 的对比度只有 1.4:1
> —— 几乎看不见」,作者照提示把字改暗,卡片上的字才是真的看不见了.现在它按
> `#1E1E2E` 算,一声不吭;反过来 `color` 跟 `background` 写成同一个值则会点名,
> 而且会指明是 `background` 而不是面板.
>
> **preset 自带的背景也算一种"底"**.`preset = "accented"` 会带一块浅橙底
> `#FFFAEC`,而它不在字段级的 `background` 里.所以底按这个优先级找:
> **字段级 `background` > preset 自带的背景 > 面板**.告警会指名道姓地说是在
> `preset "accented" 自带的背景` 上,而不是笼统地指面板 —— 作者按后者去改面板,
> 卡片上的字一点没动.
>
> 半透明的 `background`(`#RRGGBBAA`)退回按面板算:它的最终颜色取决于叠在什么上,
> 拿那个值本身当底算出来的对比度是错的 —— 宁可漏报也不报一个算不准的假警告.
> 注意这时退回的是**面板**而不是 preset 的底:半透明的字段级背景已经把 preset
> 的底盖掉了.

> **按钮与 `blocking` 遮罩层另有一条更轻的配对检查:文字与它自己的底完全同色**.
> 上面那张表是逐字段查的,字段之间的搭配它看不见 —— `background` 和 `color` 各自
> 跟面板都不同色,两个都放行,而按钮上的字其实画在那个 `background` 上.力度卡在
> "一模一样"这一档,不按 3:1:`background = "#E69500"` 配白字是常见按钮样式
> (对橙底 2.2:1),拿 3:1 去量会满屏假警告.适用范围:`[actions.x]` 的
> `button` 与 `blocking`、以及旧写法 `[[configs.actions]]` 的按钮.

> **为什么连另一个主题也查**:manifest 顶层的 `theme` 会**覆盖** schema 自己的
> `theme`(见 §10.1 铁律 3).你按浅色面板挑的 `#333333`,用户写一句 `theme = "dark"`
> 就掉到 1.4:1 —— 实测深色模式下整屏字段标签会糊成一片.钉死文字色的前提是同时
> 钉死 `theme`.

> **不写 `description_color` 时拿到的那个颜色,也受这条规矩管**.界面自己画
> description / 状态栏那几行时用的是次级文字色 —— 它此前取 egui 默认的
> `weak_text_color()`,实测浅色 2.89:1 / 深色 2.70:1,**比上面那条 3:1 的底线还低**.
> 也就是说:显式写 `description_color = "#939393"` 会被校验器拦下,不写反而拿到同款颜色.
> 现在这个颜色改为按 **4.0:1** 反推(见 `schema::contrast`),两个主题下都是 `#7A7A7A`
> —— 仍然弱于字段标签,但读得清.你要改 description 的颜色,直接写 `description_color`
> 就覆盖了,不必迁就这个默认值.

> **界面自己画的那个灰方块不归这条规矩管**.未交互控件的填充(checkbox 的方框、
> 单选圈、滑块轨道)取的是 egui 默认的 `widgets.*.bg_fill` —— 静止态浅色 `#E6E6E6`
> 对面板只有 1.18:1,远低于 3:1,但**保持原样**.
>
> 曾经按 3:1 反推把三档都改过(浅色 `#909090` / `#828282` / `#777777`),
> **已撤销**:3:1 是**文字**的门口槛,拿它卡一块填充色,浅色下得到的就是一排深灰
> 方块,像是被禁用 / 被按下了 —— 比原来那个浅灰难看得多.
>
> 它当初想解决的「看不出那里有个能点的方框」另有成因:`bg_stroke` 是
> `Stroke::default()`,也就是**没有描边**.该补的是描边,不是把填充刷深.
>
> 所以这条 3:1 只卡**你手写的**颜色.`description_color` 那条默认值(4:1)不受影响.

#### 具名颜色的坑

`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `black` / `white`
(§7.3)是 configen 内置的色表.其中 **`green` / `yellow` / `orange` 偏亮**,
当**文字**色用在浅色面板上只有 1.6~2.5:1 —— 会如实被 `validate` 报出来.
它们当 `accent`(色条)没问题,当文字色建议改用 hex 自己挑一个深一档的.

`black` / `white` 各自只在一个主题下成立(纯黑对深色面板 1.2:1,纯白对浅色面板
1.1:1),这是它们的定义使然,不是缺陷 —— 同样会被报出来,**如果**你打算让同一份
schema 在两个主题下都能用,就别拿它们当文字色.

### 12.4 屏幕阅读器

egui 屏幕阅读器支持仍在演进(0.36 仍走 AccessKit).当前 configen:

- 所有控件都有可读的 `key` / `label`(用 `tooltip` 字段补全语义).
- `description` / `prefix` / `suffix` 字段会被读屏软件一并念出.
- `aria-label` 当前未手动设置,默认行为由 egui 决定.

如果你重度依赖读屏,建议给每个字段写 `tooltip` 字段,作为冗余语义层.

---

## 13. 快速入门 (Quick Recipes)

8 个最小可复制片段,每个覆盖一个常见场景.复制到 schema 顶部或对应字段即可.

> **硬边界提醒**:现有 toast / 状态栏 / 错误历史 / 按钮 pending/success 背景色不响应 theme 切换(详见 [§10](#10-暗色模式行为-dark-mode)).本节示例都不涉及这些组件.

### 13.1 卡片分组

```json
{ "groups": [
  { "key": "server", "label": "服务器连接", "preset": "card",
    "background": "#F8FBFF", "border_color": "#C8DCEC",
    "items": [
      { "key": "host", "label": "Host", "type": "string", "default": "" },
      { "key": "port", "label": "Port", "type": "integer", "default": 8080 }
    ]
  }
] }
```

### 13.2 实验性字段标记

```json
{ "key": "experimental.cache_size", "label": "[实验] 缓存大小", "type": "integer",
  "default": 64, "preset": "minimal", "color": "gray", "emphasis": "weak" }
```

### 13.3 危险操作二次确认

```json
{ "key": "wipe_data", "label": "清空数据", "type": "boolean", "default": false,
  "accent": "#C83232", "emphasis": "strong",
  "actions": [
    { "key": "wipe", "label": "立即清空", "color": "#FFFFFF",
      "background": "#C83232",
      "confirm": true, "confirm_message": "确认清空全部数据?该操作不可恢复.",
      "commands": ["rm -rf ${output_path}"] }
  ] }
```

### 13.4 暗色模式开关

顶层 `theme` 字段:

```json
{ "theme": "dark", "configs": [...] }
```

或 manifest 顶层:

```json
{ "title": "My App", "theme": "dark", "schemas": [...] }
```

### 13.5 自定义色条强调

```json
{ "key": "timeout_secs", "label": "超时(秒)", "type": "number", "default": 30.5,
  "accent": "#E69500", "accent_width": 6.0 }
```

### 13.6 主音量滑块

数字字段用 `number_widget = "slider"` + `min` / `max` / `step`:

```json
{ "key": "master_volume", "label": "主音量", "type": "integer", "default": 50,
  "min": 0, "max": 100, "step": 5,
  "number_widget": "slider",
  "format": "percentage" }
```

### 13.7 一行设定整套间距

```json
{ "spacing_scale": "lg", "configs": [
  { "key": "host", "label": "Host", "type": "string", "default": "" },
  { "key": "port", "label": "Port", "type": "integer", "default": 8080 }
] }
```

### 13.8 一行开启 hover 平滑过渡

```json
{ "motion": { "hover_ms": 120, "easing": "ease_out" }, "configs": [
  { "key": "enable_log", "label": "启用日志", "type": "boolean", "default": true,
    "hover_background": "#F0F8FF" }
] }
```

---

## 14. Rust 程序化构造

如果用 Rust 代码生成 schema,所有样式字段都提供链式方法:

```rust
use configen::schema::{ConfigGroup, ConfigItem, ConfigType};
use serde_json::json;

let item = ConfigItem::new("enable_logging", "启用日志", ConfigType::Boolean, json!(true))
    .with_size(18.0)
    .with_color("blue")
    .with_emphasis("strong")
    .with_accent("#4A90E2")
    .with_accent_width(4.0)
    .with_preset("card")
    .with_tooltip("全局日志开关");

let group = ConfigGroup::new("tls", "TLS 设置", vec![item])
    .with_default_open(true)
    .with_collapsible(true)
    .with_preset("card")
    .with_background("#F8FBFF")
    .with_border_color("#C8DCEC");
```

完整方法列表见 `src/schema/mod.rs::ConfigItem` 和 `ConfigGroup` impl 块.

---

## 15. 兼容性与迁移

- 所有新字段都 #[serdedefault)]`,旧 schema 文件继续按原行为渲染,无需修改.
- preset 字符串为非法值时静默忽略(等同 None),不会破坏启动.
- emphasis / align / width 等字符串字段同理(非法值 → 默认).
- groups 是可选顶层字段;未配置时所有 items 走老的纯 configs 渲染路径.
- 老的 `size` / `color` / `text_width` / `multiline_rows` / `actions` 行为**完全不变**.

---

## 16. 字段装饰(`description` / `prefix` / `suffix` / `divider`)

### 16.1 `description` — 控件下方的辅助说明

```json
{
  "key": "experimental.cache_size_mb",
  "label": "缓存大小",
  "type": "integer",
  "default": 67108864,
  "description": "较大的缓存能减少 I/O,但会占用更多内存;建议 32-256 MB."
}
```

- 显示在控件下方,小字号灰色,可长可多行.
- 空字符串等同 `None`(不渲染).
- 控件被 `disabled` 时 description 一同灰显.

### 16.2 `prefix` / `suffix` — label 前后装饰

```json
{
  "key": "maintenance_mode",
  "label": "维护模式",
  "type": "boolean",
  "default": false,
  "prefix": "[!]",
  "suffix": "(重启生效)"
}
```

- `prefix`:label 前装饰(如 `[!]` / `[实验]` / `🔒`),与 label 之间留 1 空格.
- `suffix`:label 后装饰(如 `(只读)` / `(重启生效)`).
- 只 trim 后非空的 prefix/suffix 会被拼接;纯空白视为未设置.
- 渲染时 `composed_label()` 输出 `"prefix label suffix"` 的拼接结果.

### 16.3 `divider` — 行间分隔线

```json
{
  "key": "experimental.cache_size_mb",
  "label": "缓存大小",
  "type": "integer",
  "default": 67108864,
  "divider": "above"
}
```

支持四种写法(宽容反序列化):

| 写法 | 含义 |
|---|---|
| `"divider": true` | 在字段**上方**画分隔线 |
| `"divider": "above"` | 同上 |
| `"divider": "below"` | 在字段**下方**画分隔线 |
| `"divider": false` / 省略 | 不画 |

- 颜色 / 宽度走主题默认;若需统一调整,可扩展为 `divider_color` / `divider_width` 字段.
- "Above" 在 frame.show 之后画,"Below" 由 app/mod.rs 在两次 render_item 之间画.
- group.items 内 item 的 divider 也生效.

---

## 17. 增强 preset(`ghost` / `pill` / `outlined`)

在原有 `card` / `flat` / `underlined` / `bordered` / `minimal` 基础上新增三种:

| preset | 适用场景 |
|---|---|
| `"ghost"` | 提示行 / 占位项 |
| `"pill"` | 开关 / 单选按钮 |
| `"outlined"` | 厚重边框强调 |

**背景 / 边框 / 圆角 / padding / margin 的具体数值见 [§2.6](#26-快速预设preset)** ——
这里只列各自适合用在哪.这张表原先逐列抄了一遍 §2.6 的数字,`ghost` 后来在 preset
视觉优化里从 `[0, 0, 0, 0]` / `[1, 1]` 改成了 `[2, 4, 2, 4]` / `[0, 0]`,§2.6 改了、
这里没改 —— 同一组数字写两份,就一定会有一份是旧的.

完整字段级覆盖仍然有效.

---

## 18. 完整字段参考表

| 字段 | 必填 | 缺省 | 类型 / 取值 |
|---|---|---|---|
| `key` | 是 | — | string(非空) |
| `label` | 是 | — | string |
| `type` | 是 | — | `boolean` / `string_enum` / `number` / `integer` / `string` / `color` / `path` / `multi_enum` / `string_list` / `key_value` / `combo` / `date`(见 [§ 38](#38-新增字段类型0100)) |
| `default` | 是 | — | JSON 值(匹配 type) |
| `options` | `string_enum` / `multi_enum` 必填 | `null` | string array(非空且无重复);`combo` 用它当**建议**(不校验);`string_list` **不需要**.写在其余类型上会被 `validate` 报出来 |
| `option_values` | 否 | `null` | `string_enum` 可选:label → value 的 inline table;keys 须与 `options` 严格相等;value 可为任意 JSON scalar(number/string/bool/null).**只对 `string_enum` 生效**,写在别的类型上会被 `validate` 报出来 |
| **`choices_style`** | 否 | `"dropdown"` | `"dropdown"` / `"radio"` / `"segmented"`.`string_enum` / `multi_enum` 生效;大小写不敏感,未知值静默回退 `dropdown`(见 [§22](#22-控件样式选择choices_style)) |
| `size` | 否 | `null` | number(pt) |
| `color` | 否 | `null` | hex / named color |
| **`alpha`** | 否 | `null` | bool.`type: "color"` 专用:取色器带 alpha 滑块,落盘写成 `#RRGGBBAA`;缺省只编辑 RGB,落盘 `#RRGGBB` |
| `text_width` | 否 | `null` | number(像素) |
| **`placeholder`** | 否 | `null` | string.`string` / `path` / `string_list` / `combo` / `key_value` 生效;空串等同未设置(见 [§19.2](#192-placeholder--string-字段占位提示)) |
| **`pattern`** | 否 | `null` | string(正则).**子串匹配**,要整串匹配请自己写 `^...$`;**空值不校验**,**不阻断保存**(见 [§19.3](#193-pattern--string-字段格式提示)) |
| **`path_kind`** | 否 | `"file"` | `"file"` / `"directory"` / `"save_file"`.`path` / `string_list` 生效;非法值静默回退 `file` |
| **`path_filter`** | 否 | `null` | string(逗号分隔扩展名,如 `"json,toml"`).`path` / `string_list` 生效;目录选择器忽略它 |
| `multiline_rows` | 否 | `null` | integer.仅 `type: "string"` 的多行分支读它 |
| **`multiline_label`** | 否 | `false` | bool.label 换行显示,长 label 不撑宽整行(见 [§23](#23-多行-labelmultiline_label)) |
| **`monospace`** | 否 | `null` | bool.`string` / `string_list` 生效:等宽字体渲染文本框内容,落盘格式不变 |
| **`secret`** | 否 | `null` | bool.`type: "string"` 专用:掩码显示 + 「显示 / 隐藏」切换.**只影响显示**,落盘仍是明文 |
| **`min`** | 否 | `null` | number.仅 `number` / `integer` 生效,取值下限(见 [§19.1](#191-min--max--step--数字字段范围)) |
| **`max`** | 否 | `null` | number.仅 `number` / `integer` 生效,取值上限;`default` 越界时启动自动 clamp 回区间 |
| **`step`** | 否 | `null` | number(须 > 0).仅 `number` / `integer` 生效,作为 `DragValue` 的 speed |
| `actions` | 否 | `null` | array |
| `emphasis` | 否 | `null` | `"normal"` / `"strong"` / `"weak"` |
| `accent` | 否 | `null` | hex / named color |
| `accent_width` | 否 | `null` | number(像素,默认 4.0) |
| `background` | 否 | `null` | hex / named color |
| `border_color` | 否 | `null` | hex / named color |
| `border_width` | 否 | `null` | number(像素) |
| `radius` | 否 | `null` | number(像素) |
| `padding` | 否 | `null` | `[L, R, T, B]` int array |
| `margin` | 否 | `null` | `[T, B]` int array |
| `align` | 否 | `"left"` | `"left"` / `"center"` / `"right"` |
| `width` | 否 | `"fill"` | `"fill"` / `"auto"` |
| `preset` | 否 | `null` | `card` / `flat` / `underlined` / `bordered` / `minimal` / `ghost` / `pill` / `outlined` / `accented` |
| `accent_position` | 否 | `"left"` | `"left"` / `"right"` / `"top"` / `"bottom"` |
| `hover_background` | 否 | `null` | hex / named color |
| `hover_border_color` | 否 | `null` | hex / named color |
| `description` | 否 | `null` | string |
| `description_color` | 否 | `null` | hex / named color |
| `description_size` | 否 | `null` | number(pt) |
| `prefix` | 否 | `null` | string |
| `prefix_color` | 否 | `null` | hex / named color |
| `prefix_size` | 否 | `null` | number(pt) |
| `suffix` | 否 | `null` | string |
| `suffix_color` | 否 | `null` | hex / named color |
| `suffix_size` | 否 | `null` | number(pt) |
| `divider` | 否 | `null` | bool / `"above"` / `"below"` |
| `divider_style` | 否 | `"solid"` | `"solid"` / `"dashed"` / `"thick"` / `"double"` / `"dotted"` |
| `divider_width` | 否 | `null` | number(像素) |
| `divider_color` | 否 | `null` | hex / named color |
| `actions_align` | 否 | `"right"` | `"left"` / `"right"` |
| **`format`**(v0.0.12 新增) | 否 | `"raw"` | `"raw"` / `"hex"` / `"bytes"` / `"si_bytes"` / `"duration_seconds"` / `"duration_ms"` / `"percentage"` / `"seconds"` |
| **`number_widget`**(v0.0.14 新增) | 否 | `"drag"` | `"drag"` / `"slider"` / `"stepper"` |
| **`bool_widget`**(v0.17.0 新增) | 否 | `"checkbox"` | `"checkbox"` / `"switch"`(别名 `"toggle"`) |
| `tooltip` | 否 | `"key: <key>"` | string(空串关闭) |
| **`disabled_tooltip`** | 否 | `null` | string.字段灰显时 hover 显示的说明,空串关闭这条 hover.**只在 `disabled = true` 时出现** |
| `disabled` | 否 | `false` | bool |
| `hidden` | 否 | `false` | bool |
| **`show_when`**(v0.0.13 新增) | 否 | `null` | 单条件 `{key,equals}` 或 复合 `{all:[...]}` / `{any:[...]}` |
| `group` | 否 | `null` | string(引用顶层 `groups[].key`) |

> 所有 `null` / 缺失 / 非法值的字段都静默回退到主题默认或被忽略,**不会阻断启动**.

#### ConfigGroup(v0.0.11 新增 `empty_message`)

| 字段 | 必填 | 缺省 | 类型 / 取值 |
|---|---|---|---|
| `key` | 是 | — | string |
| `label` | 是 | — | string |
| `description` | 否 | `null` | string |
| `default_open` | 否 | `true` | bool |
| `collapsible` | 否 | `true` | bool |
| `hidden` | 否 | `false` | bool |
| **`show_when`**(本次新增) | 否 | `null` | 单条件 `{key,equals}` 或 复合 `{all:[...]}` / `{any:[...]}` |
| `items` | 否 | `[]` | ConfigItem array |
| **`empty_message`**(v0.0.11 新增) | 否 | `null` | string(空组时显示的占位提示) |
| `background` / `border_*` / `radius` / `padding` / `margin` / `width` / `preset` / `accent` / `accent_width` | 否 | `null` | 同 ConfigItem 同名字段 |

---

## 19. 范围与格式验证(`min` / `max` / `step` / `placeholder` / `pattern`)

### 19.1 `min` / `max` / `step` — 数字字段范围

```json
{
  "key": "max_connections",
  "label": "最大连接数",
  "type": "integer",
  "default": 100,
  "min": 1,
  "max": 10000,
  "step": 10
}
```

- 仅对 `number` / `integer` 类型生效.
- `min` <= `max` 必须成立(否则 `validate_item` 拒绝该项).
- `step` 必须 > 0(否则拒绝).
- 启动时若 `default` 越界,自动 clamp 到 `[min, max]`,并在日志中记录(用户无感).
- 渲染时 `DragValue` 用 `range(min..=max)` + `speed(step)`,用户输入被限制.

### 19.2 `placeholder` — string 字段占位提示

```json
{
  "key": "api_token",
  "label": "API Token",
  "type": "string",
  "default": "",
  "placeholder": "sk-xxxxxxxxxxxxxxxx"
}
```

- 用 `egui::TextEdit::hint_text` 实现:灰色占位符,聚焦时消失.
- 多行 string 也支持(`multiline_rows > 0` 时).
- 空字符串等同未设置(不显示).

### 19.3 `pattern` — string 字段格式提示

```json
{
  "key": "api_token",
  "label": "API Token",
  "type": "string",
  "default": "",
  "placeholder": "sk-xxxxxxxxxxxxxxxx",
  "pattern": "^sk-[A-Za-z0-9_-]+$"
}
```

- 现在会**真正编译并校验**:`正则: <pattern>` 作为常驻提示显示在 description 旁,
  字段值不匹配时额外多一行红字.
- 匹配是**子串匹配**(同 `Regex::is_match`),要整串匹配请自己写 `^...$`.
- **空值不校验**.上面这个 `default = ""` 的例子在修好之前是错的:空串不匹配任何
  要内容的正则,于是打开 schema 第一屏,字段下面就直接挂着一条红字「与格式不符」,
  而用户什么都还没做 —— 上面那个 `sk-xxxxxxxxxxxxxxxx` 是 `placeholder`,不是值.
  空是「还没填」,不是「填错了」;作者写 `pattern` 的本意是提示**填了之后**该长什么样.
  (真需要"必填"应该另加 `required`,别让 `pattern` 兼职 —— 那会让每个可选字段在
  填之前都显示成错误.)
- **不阻断保存** —— 与 `min`/`max` 只夹紧、`theme` 非法回退浅色同属「提示但不阻断」
  的契约.想阻止落盘请在 action 里自己加校验脚本.
- 正则本身非法会让**该配置项被丢弃**(与 `min > max` 等的处理一致),`validate`
  可以提前发现.

### 19.4 `description` + `pattern` 拼接

`render_description` 调用 `ConfigItem::full_hint()` 把两个字段合并:

- 都有:`<description>\n正则: <pattern>`
- 仅 description:返回 description
- 仅 pattern:返回 `正则: <pattern>`
- 都缺省:不渲染

---

## 20. FAQ

### Q1: 一个字段想用 `card` preset,但要改 padding,怎么办?

```json
{
  "preset": "card",
  "padding": [20, 16, 20, 16]
}
```

字段级属性会覆盖 preset 默认值.只要改你想改的部分,其他仍走 preset 默认.

### Q2: group.items 内 item 与顶层 configs 重复声明,会渲染几次?

只渲染**一次**.规则:
- `groups[].items[]` 是组内唯一来源.
- 顶层 `configs` 中带 `group="k"` 的项,如果其 key 已出现在某 group.items 中,**顶层重复项会被忽略**.
- 顶层 `configs` 中带 `group="k"` 但 key 不在任何 group.items 中,会在所有 groups 之后追加渲染.

**推荐:** 在一个地方声明,不要两边都写.

### Q3: 怎么调试某个字段为什么没渲染?

1. 确认 `hidden` 不是 `true`.
2. 确认 `group` 字段引用的 group 存在(否则被当作"无 group"在顶层渲染).
3. 看 `validate_item` 是否拒绝了该项(启动日志会有"丢弃非法配置项"记录).
4. 看 `parse_schema_with_warnings` 是否产生了 `SchemaLoadWarning`(UI 状态栏会显示).

### Q4: 怎么让字段看起来像 markdown 的"重点"?

组合 `emphasis: "strong"` + `accent` + `preset: "card"`:

```json
{
  "key": "important_setting",
  "label": "重要设置",
  "type": "boolean",
  "default": true,
  "emphasis": "strong",
  "accent": "#C83232",
  "accent_width": 6.0,
  "preset": "card"
}
```

效果:加粗 label + 红色左侧色条 + 卡片背景.

### Q5: 怎么让某些字段"折叠 / 默认隐藏"?

把它们放进一个 `default_open: false` 的 group 里:

```json
{
  "groups": [
    {
      "key": "advanced",
      "label": "高级选项",
      "default_open": false,
      "items": [/* ... */]
    }
  ]
}
```

或者用 `hidden: true` 让单字段完全不渲染.

### Q6: 数字字段超出范围会发生什么?

启动时 `parse_schema_with_warnings` 会自动 clamp:

- `default=200, max=100` → 加载后 `default` 被改为 100.
- 日志中会出现 "默认 schema 中 default 越界" 信息.
- DragValue 在 UI 上始终把输入限制在 `[min, max]` 内.

### Q7: `disabled` 和 `hidden` 有什么区别?

| | `disabled` | `hidden` |
|---|---|---|
| 渲染 | 控件灰显 | 完全不渲染 |
| state 中有值 | 是 | 是(由 default 填充) |
| 用户可改 | 否 | 否(因为看不到) |
| 占布局空间 | 是 | 否 |
| 适用于 | "暂时锁住的字段" | "按环境切换的字段" |

### Q8: 颜色字段为什么有时候不生效?

`color` 接受 hex 和 named color.其他格式会被静默忽略,走主题默认.
支持的 named:`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `grey` / `black` / `white`.

---

## 21. 性能与调试

### 21.1 性能注意事项

- `padding` / `margin` 是 `i8`,范围 -128..127.负数会被 egui 解释为"与父容器重叠",
  可能让滚动条行为异常 — 一般建议非负.
- 大量 `groups`(> 50)会让首次打开变慢,因为每个 group 都创建 `CollapsingState`.
  实测 50 个 group 内 5 个 item,首帧 < 50ms.
- `description` 太长(> 200 字符)会被自动换行,但不会换性能.
  推荐每字段 description 在 1-2 行内.

### 21.2 调试技巧

- 启动日志看 "丢弃非法配置项" 列表 → 找到非法字段 key.
- UI 状态栏点告警图标 → 看 schema 加载警告.
- `parse_schema_with_warnings(raw, None)` 返回 `(schema, warnings)`,直接传入测试用 raw 字符串验证.
- `cargo test schema::style_tests` / `schema::style_extension_tests` / `schema::validation_extension_tests` 各有 50+ 个测试,可作为行为参考.

### 21.3 schema 热重载

修改 `schema.json` 后,Configen 会自动重新加载(5s 内),无需重启.若修改导致 schema 非法,
UI 会回到内置默认并弹告警.

---

## 22. 控件样式选择(`choices_style`)

### 22.1 string_enum 三种控件样式

`choices_style` 字段决定 string_enum 的渲染方式:

| 值 | 控件 | 适用场景 |
|---|---|---|
| `"dropdown"` (默认) | ComboBox 下拉框 | 选项 >= 5 个,或节省纵向空间 |
| `"radio"` | RadioButton 单选按钮组 | 选项 <= 4 个,需要全展示 |
| `"segmented"` | SelectableLabel 分段按钮 | 选项 2-5 个,视觉强调 |

`multi_enum` 也用这个字段,但只区分两种版式:`"radio"` → 纵向 checkbox 列表,
其余值(含缺省)→ 横向 toggle 标签行.

```json
{
  "key": "log_level",
  "label": "日志级别",
  "type": "string_enum",
  "default": "info",
  "options": ["debug", "info", "warn", "error"],
  "choices_style": "radio"
}
```

- 字符串大小写不敏感:`"RADIO"` / `"Radio"` 都识别.
- 非法字符串(未在表中)静默回退 `"dropdown"`.
- 三种样式都支持整行右键(任意位置)的"重置为默认"菜单.

### 22.2 选择建议

- 选项数 = 1: 没必要 enum,改用 boolean
- 选项数 2-4: `radio` 或 `segmented` 全展示更直观
- 选项数 5-10: `dropdown` 节省空间
- 选项数 > 10: `dropdown` 是唯一合理选择

### 22.3 选项映射(`option_values`)

`string_enum` 默认把 UI 标签直接写入 output.当 label 是人可读文本(如 "灰色")但下游消费者需要
机器可读值(如数字 1)时,用 `option_values` 建立 label → value 的映射:

```json
{
  "key": "part_number.color",
  "label": "料号颜色",
  "type": "string_enum",
  "default": "灰色",
  "options": ["灰色", "蓝色", "绿色"],
  "option_values": { "灰色": 1, "蓝色": 4, "绿色": 3 },
  "choices_style": "segmented"
}
```

**语义**:
- UI 仍渲染 `options` 中的 label("灰色 / 蓝色 / 绿色"),用户感知不到映射存在
- 落盘到 output 文件的是 `option_values[label]`(数字 1 / 4 / 3)
- 重启加载时,反查 `option_values` 把数字映回 label,UI 仍正确显示选中状态
- 右键"重置为默认"会把 default label 转成对应 mapped value 后写入

**约束**:
- `option_values` 的 keys 必须与 `options` 严格相等(校验阶段拦截 drift,不允许缺失或多出 key)
- value 类型可为任意 JSON scalar:number / string / bool / null
- 不写 `option_values` 时完全不影响行为(向后兼容)

**适用场景**:
- 下游脚本按数字约定对齐(如 SN 解析器期望颜色字段为 `1`/`4`/`3`)
- 老 schema 已用汉字/英文作为 enum 值,新接入方要求数字
- 同一枚举在 UI 与 API 之间语义不同(避免破坏既有 schema)

**与 `default` 的关系**:`default` 始终是 label 字符串(如 `"灰色"`),不能直接写为 mapped value(如 `1`),
否则会被 TypeMismatch 拒绝.落盘时通过 `effective_default_value()` 自动转换.

---

## 23. 多行 label(`multiline_label`)

`multiline_label=true` 让 label 按可用宽度自动换行(默认 false,超长 label 被截断为 `...`).

```json
{
  "key": "maintenance_mode",
  "label": "维护模式(只读):开启后所有用户操作都将暂停,直至重启进程",
  "type": "boolean",
  "default": false,
  "multiline_label": true
}
```

**适用:**
- 中文长 label(中文常 5-15 字符就截断)
- 含空格的长描述
- 需要给 label 加详细说明的"重要字段"

**注意:**
- 仅影响 label 渲染,不影响控件(控件不受 label 高度影响).
- 行间距由 `margin` 控制,不会因 label 变高自动加大间距 — 如果想让 label 占两行的行间距更大,可同时设置 `margin: [4, 4]`.

---

## 24. 从老版本迁移

> 本节是**给老用户的迁移指引**,不是当前版本的新增功能列表.新增字段散落在 §16–§23,本节只给出"如何无脑升级 + 逐步启用新能力"的最小路径.

所有新字段都是 `#[serde(default)]`,所以**老 schema 完全不动,继续按原行为渲染**.当前 Configen 在样式系统上的累计能力(以 [`VERSION`](../VERSION) 为准):

- 字段级:`emphasis` / `accent` / `accent_position` / `preset`(9 种)/ `background` / `border_color` / `hover_background` / `hover_border_color` / `padding` / `margin` / `divider_style` 等详见 §1 字段速查表.
- 工作区级:`spacing_scale`(xs/sm/md/lg/xl)+ `motion`(hover_ms + easing + focus_ms + transition_ms).
- 字段级增强:`description` / `prefix` / `suffix` 独立配色与字号、`show_when` 条件显示、`format` 数值显示格式、`number_widget` 拖拽控件切换、`confirm` 按钮二次确认.
- 分组:`groups[]` 折叠卡片 + `empty_message` 占位提示.

### 如果你想启用新能力,逐步推荐:

**Step 1**: 让关键字段更醒目

```jsonc
{
  "key": "important_setting",
  "label": "重要设置",
  "type": "boolean",
  "default": true,
  "emphasis": "strong",
  "accent": "#C83232"
}
```

**Step 2**: 把相关字段分组

```jsonc
{
  "groups": [
    {
      "key": "network",
      "label": "网络配置",
      "default_open": true,
      "items": [
        {"key": "net.host", ...},
        {"key": "net.port", ...}
      ]
    }
  ]
}
```

**Step 3**: 用 preset 统一视觉风格

```jsonc
{
  "preset": "card",
  "background": "#FAFAFA"
}
```

**Step 4**: 加数字范围校验

```jsonc
{
  "key": "max_connections",
  "type": "integer",
  "default": 100,
  "min": 1,
  "max": 10000,
  "step": 10
}
```

### 兼容性承诺

- 任何 v0.0.8 及之前版本的 schema,在 v0.0.9 上加载行为**完全不变**.
- 不引入新依赖,二进制大小不变.
- 不破坏现有 CLI / manifest / output 行为.

## 25. 色条位置(`accent_position`)

> 新增于 v0.0.10,延续左侧色条的能力.

色条 (`accent` + `accent_width`) 默认在字段左侧,适合"水平扫描长 schema 时一眼可辨"的场景.
`accent_position` 让色条出现在其他方向,适合:

- 顶部色条:字段像 banner(顶部高亮条)
- 底部色条:字段像 footer 收尾
- 右侧色条:从右往左读(RTL 风格),或与左侧其他色条成对

```jsonc
{
  "key": "experimental.flutter_bypass",
  "label": "跳过 Flutter 缓存",
  "type": "boolean",
  "default": false,
  "accent": "#E69500",
  "accent_width": 3.0,
  "accent_position": "top"   // left / right / top / bottom
}
```

合法值:

| 值 | 描述 |
|---|---|
| `"left"` | 默认. 左侧竖条. |
| `"right"` | 右侧竖条. |
| `"top"` | 顶部横条(撑满字段宽度). |
| `"bottom"` | 底部横条(撑满字段宽度). |

大小写不敏感;非法值会触发 serde 错误(因为非 `Option<...>` 默认值的字段必须严格合法).
`accent` 未设置时,`accent_position` 不生效(无色条).

## 26. hover 状态(`hover_background` / `hover_border_color`)

> 新增于 v0.0.10.

鼠标悬停到字段时切换背景 / 边框颜色,松开后还原.给"卡片"类样式一种"被注意到"的视觉反馈.

```jsonc
{
  "key": "danger_zone.delete_local_cache",
  "label": "删除本地缓存",
  "type": "boolean",
  "default": false,
  "accent": "#C83232",
  "accent_position": "left",
  "background": "#FFFFFF",
  "hover_background": "#FFF0F0",
  "hover_border_color": "#C83232",
  "border_width": 1.0,
  "border_color": "#E0E0E0",
  "padding": [8, 12, 8, 12],
  "radius": 6.0
}
```

- `hover_background`:hover 时的背景色(替换 `background`).
- `hover_border_color`:hover 时的边框颜色(替换 `border_color`).
- 都可缺省;不设置 = 不切换.
- hover 检测区域 = 字段整个 frame rect(包含 description 行).

组合建议:把 `accent` 与 `hover_background` 一起用,让用户在悬停时同时得到"色条颜色"的强提示.

---

## 27. 二级样式:`prefix` / `suffix` / `description` 独立颜色 + 字号

> 新增于 v0.0.11.

之前 `prefix` / `suffix` / `description` 只是固定文本,颜色与字号全跟 label.现在可以把它们的视觉权重完全独立出来.

### 27.1 `description_color` / `description_size`

```json
{
  "key": "experimental.advanced_format",
  "label": "高级输出格式",
  "type": "string_enum",
  "default": "json",
  "options": ["json", "yaml", "toml", "msgpack"],
  "description": "切换后下次保存生效.可在 description 上独立设置颜色和字号.",
  "description_color": "#336699",
  "description_size": 11.0
}
```

- `description_color`:`hex` / `named color`.设色后会**丢掉**默认的 `.weak()` 自动弱化;若想保留弱化色但只想调字号,只设 `description_size` 也行.
- `description_size`:`pt` 数字.缺省 → 沿用主题 `Small` 字号.

### 27.2 `prefix_color` / `prefix_size` / `suffix_color` / `suffix_size`

```json
{
  "key": "experimental.advanced_format",
  "label": "高级输出格式",
  "type": "string_enum",
  "default": "json",
  "prefix": "[!]",
  "prefix_color": "#E69500",
  "prefix_size": 11.0,
  "suffix": "(实验)",
  "suffix_color": "#888888",
  "suffix_size": 11.0
}
```

- `prefix_color` / `suffix_color`:若不设置,继承 label 的 `color`.
- `prefix_size` / `suffix_size`:`pt` 数字.若不设置,继承 label 的 `size`.
- prefix / label / suffix 通过 `ui.horizontal` 并排渲染(顺序固定),三者中间各留 4 px 空白;只有 label 部分参与 `multiline_label` 自动换行.

---

## 28. 行间分隔线增强(`divider_style` / `divider_width` / `divider_color`)

> 新增于 v0.0.11.

之前 `divider` 只能控制"画在哪 + 主题默认样式".现在可以单独选样式 + 颜色 + 宽度.

### 28.1 `divider_style`

`string` 取值:

| 值 | 效果 |
|---|---|
| `solid`(默认) | 实线,1 px |
| `dashed` | 虚线(4 px 实 + 4 px 空交替) |
| `thick` | 加粗实线,3 px |
| `double` | 双线(两条 1 px 实线,中间 2 px 间隔) |
| `dotted` | 点线(2 px 实 + 5 px 空) |

非法值静默回退到 `solid`.

### 28.2 `divider_width` / `divider_color`

```json
{
  "key": "log_level",
  "label": "日志级别",
  "type": "string_enum",
  "default": "info",
  "options": ["debug", "info", "warn", "error"],
  "divider_style": "thick",
  "divider_width": 2.0,
  "divider_color": "#E69500"
}
```

- `divider_width`:`pt` 数字.未指定时,由 `divider_style` 推导(见上表).设 0 / 负数等效于"未指定".
- `divider_color`:`hex` / `named color`.缺省 → 主题 separator 颜色.

---

## 29. `actions` 按钮位置(`actions_align`)

> 新增于 v0.0.11.

之前 `actions` 命令按钮默认排在控件右侧.现在可以改到控件左侧(在 label 与控件之间),让 label / 控件 / actions 的顺序符合阅读习惯.

```json
{
  "key": "build.target",
  "label": "目标平台",
  "type": "string_enum",
  "default": "release",
  "options": ["debug", "release", "dist"],
  "actions": [
    {"label": "build", "commands": [{"command": "echo build"}]}
  ],
  "actions_align": "left"
}
```

- `actions_align`:`"right"`(默认,与历史行为一致)/ `"left"`.非法值静默回退到 `right`.
- 这是**字段级**属性:[Action 参考](./actions.md)的 `[actions.x]` **没有** `align` 字段 —— egui 的一行布局没法让同一字段上的按钮各自左右分开,对齐永远由所在字段决定.

---

## 30. 空 group 占位提示(`empty_message`)

> 新增于 v0.0.11.

`ConfigGroup.items` 为空时,如果你想让用户看到"该模块暂无配置项"之类的提示,可以配置 `empty_message`.

```json
{
  "groups": [
    {
      "key": "experimental",
      "label": "实验性功能",
      "items": [],
      "empty_message": "该模块暂无配置项"
    }
  ]
}
```

- `empty_message`:`string`.缺省 / 空字符串 → 不显示占位(沿用空白).
- 仅当 `items.len() == 0` 时渲染;`items` 有内容时不管.
- 居中 + 灰色斜体,可与 theme 弱化色配合.

---

## 31. 新 preset:`accented`

> 新增于 v0.0.11.

`accented` = 浅橙卡片 + 圆角 + 较宽的内外边距.语义对齐 "重点提示"——视觉上一次就被人注意到.
具体数值(底色 hex / 圆角 / padding / margin)同样见 [§2.6](#26-快速预设preset),此处不再抄一遍.

```json
{
  "key": "experimental.accent_demo",
  "label": "重点字段示例",
  "type": "boolean",
  "default": true,
  "preset": "accented",
  "accent": "#E69500"
}
```

- 只想一行就拿到"卡片 + 色条"效果:把 `preset="accented"` + `accent="#E69500"` 一起用.
- 想换成其他强调色,只要把 `accent` 改成你自己的 hex 即可.
- 不需要色条?用 `preset="card"`(只有浅色背景 + 边框).

---

## 32. 数值字段显示格式(`format`)

> 新增于 v0.0.12.

之前 `number` / `integer` 只能按原值拖动.现在可以指定 `format` 让 UI 在 DragValue 后面追加人类可读 hint(灰色小字),输出文件**仍然是原值**(不影响 `output.json`).

### 32.1 取值与示例

```json
{
  "key": "cache_size_bytes",
  "label": "缓存大小(字节)",
  "type": "integer",
  "default": 1048576,
  "format": "bytes",
  "min": 0,
  "max": 1073741824
}
```

| `format` 值 | `5242880` 显示为 | 适用 |
|---|---|---|
| `"raw"`(默认) | `5242880` | 不需要格式提示 |
| `"hex"` | `0x500000` | 端口 / 标志位 / 颜色通道 |
| `"bytes"` | `5 MB` | 二进制 KB/MB/GB(`1024^n`),适合文件大小 |
| `"si_bytes"` | `1.50 MB` | 十进制 KB/MB/GB(`1000^n`),适合网络速度 |
| `"duration_seconds"` | `1h30m15s` | 整数值是秒数 |
| `"duration_ms"` | `1.500s` | 整数值是毫秒 |
| `"percentage"` | `50%` | 0-100 的百分比值 |
| `"seconds"` | `1:30:45` | 整数秒格式化"时分秒" |

### 32.2 设计要点

- hint 是**独立 Label**,不响应交互,不抢焦点,不影响 DragValue 的拖动 / 编辑行为.
- `format` 改变**只**显示,不改变保存到 output 的值.
- `percentage` 下,DragValue 的滑块步长是 `0.1`(单位 1%);`duration_*` 等无步长强制.
- 非法值静默回退到 `"raw"`.

### 32.3 智能精度

字节类自动按数量级切分 + 智能精度:
- `< 1024` → `B`,整数 → 0 位小数,浮点 2 位
- `< MB` → `KB`,0 / 1 / 2 位小数看大小
- `< GB` → `MB`,...
- ≥ `TB` → `TB`

异常值(`NaN` / `±Inf`)显示为 `n/a`.

---

## 33. 条件字段显示(`show_when`)

> 新增于 v0.0.13.

有些字段只在其它字段被设置为特定值时才相关(例如 `cache_size_mb` 只在 `enable_cache` 为 true 时才显示).`show_when` 让 schema 作者声明这种依赖,字段会在条件不满足时整段消失(不占布局空间),条件再次满足时再出现.

**显隐本身是补间的**:条件翻转时字段的高度在 `motion.transition_ms`(缺省 0.2 s)内长出来 / 收回去,同时淡入淡出,而不是让下面所有字段瞬间跳一格.这不只是好看 —— 瞬跳意味着条件字段出现的那一瞬间,它下面每一项都凭空下移一整行,而用户的鼠标还停在原来的坐标上,正要点的那一项已经被换成了别的.

写 `"motion": { "transition_ms": 0 }` 就回到瞬切(与折叠动画同一个开关).

### 33.1 取值与语法

字段值是单条件 `ShowWhenClause` 或复合 `ShowWhenCompound`:

```jsonc
// 单条件简写
"show_when": { "key": "enable_advanced", "equals": true }

// AND(全部满足才显示)
"show_when": {
  "all": [
    { "key": "mode",            "equals": "advanced" },
    { "key": "use_experimental","equals": true }
  ]
}

// OR(任一满足即显示)
"show_when": {
  "any": [
    { "key": "env",  "equals": "dev" },
    { "key": "env",  "equals": "staging" }
  ]
}
```

### 33.2 与 `hidden` 的关系

- `hidden = true` 永远不渲染(无论 `show_when` 是什么)
- `hidden = false` + `show_when` None → 永远显示
- `hidden = false` + `show_when = {满足}` → 显示
- `hidden = false` + `show_when = {不满足}` → 不显示

### 33.3 状态保留

即使字段因为 `show_when` 不满足而被隐藏,**state 中该 key 的值仍保留**;切换可见性时不会被重置.这是有意的 — 用户在父开关变化期间保留子选择.

### 33.4 比较规则

- `equals` 支持任意 JSON 值(`bool` / `number` / `string` / `null` / `array` / `object`).
- 比较是**严格值匹配**,不做隐式转换(字符串 `"1"` 不等于数字 `1`).
- 数字按**数值**比:同一个数写成 `1` 还是 `1.0` 都算相等.数字控件写回 state 的一律是
  浮点,不这么比的话,`show_when` 依赖某个数字字段的字段会在用户碰一下控件之后整块消失.
- `state` 中不存在的 key 视为 JSON `Null`;只有当 `equals` 也是 `null` 时匹配.

  > **拼错 key 不会有任何提示,只会少一个字段** —— `equals = true` 的 `show_when`
  > 指向一个不存在的 key 时,那个字段**永远不显示**,而界面上看不出为什么.
  > `configen validate` 会把这类 key 逐个点名(字段 / 分组 / 动作的 `when.state` /
  > 每条命令的 `when.state` 四处都查).写 schema 时带上它,尤其是复制粘贴改 key 之后.

### 33.5 Group 级别的 `show_when`

`ConfigGroup` 也支持 `show_when` / `hidden`,**与 `ConfigItem` 完全同义**:

- `hidden = true` → 整组永远不渲染
- `hidden = false` + `show_when` 不满足 → 整组不渲染(header / accent / `description` / items / `empty_message` 全部跳过)
- `hidden = false` + `show_when` 满足 → 正常渲染

组内 item 的 `show_when` 与 group 的 `show_when` 各自独立判断:即使 group 显示,内部 item 仍按各自条件决定;group 隐藏时 item 不会被遍历到.

```toml
[[groups]]
key = "experimental"
label = "实验性功能"
show_when = { key = "enable_experimental", equals = true }

[[groups.items]]
key = "experimental.timeout_ms"
label = "超时"
type = "integer"
default = 5000
```

state 中各 item 的值与 group 是否显示无关,output 仍写入全部 item.group 顶层误用 item 专属字段(如 `divider` / `format` / `number_widget` / `type`)时,解析日志会发 `info!` 警告,提示该字段只对 ConfigItem 生效.

---

## 34. 数值字段控件类型(`number_widget`)

> 新增于 v0.0.14.

之前 `number` / `integer` 只能渲染成 DragValue 数字框 + 拖动.现在可以切换三种控件类型,针对不同场景选最合适的.

### 34.1 三种取值

| 值 | 行为 | 适用 |
|---|---|---|
| `drag`(默认) | DragValue 数字框 + 拖动(历史行为) | 通用 / 大量字段 |
| `slider` | 横向 slider 滑块 | 范围明确,值在 min/max 之间(音量、亮度等) |
| `stepper` | `[-] 数字 [+]` 三段 stepper 按钮 | 触屏 / 键盘场景 / 步长固定的离散值 |

### 34.2 示例

```json
{
  "key": "volume",
  "label": "音量",
  "type": "integer",
  "default": 50,
  "min": 0,
  "max": 100,
  "number_widget": "slider"
}
```

```json
{
  "key": "log_level_index",
  "label": "日志级别",
  "type": "integer",
  "default": 2,
  "min": 0,
  "max": 4,
  "step": 1,
  "number_widget": "stepper"
}
```

### 34.3 行为细节

- `slider` **要求** `min` + `max` 都设置;否则静默回退到 `drag` 并保留 range 信息.
- `slider` 整数类型默认 `step_by(1.0)`;float 类型走用户指定的 `step` 或默认连续.
- `stepper` 的 `+` / `-` 按钮按 `step` 调整;缺省 `step` → 1.0.
- `integer` 字段的 stepper 会把小数 `step` 圆整到 ≥1(`step = 0.5` 按 1 走) ——
  否则 `value + step` 会被整数截断回原值,按钮看起来点了没反应.
- `stepper` 按钮在 min/max 范围内自动 clamp,不会越界.
- 任意 widget 切换都不影响 output 文件的值;只影响 UI.

非法值(未知字符串)静默回退到 `drag`.


---

## 35. Action 二次确认(`confirm`)

> 新增于 v0.0.15.

删除、重置、部署等命令不应因误点立即执行.为对应的 `actions[]` 项设置 `confirm: true` 后,首次点击只会打开确认弹窗;用户点击「确认执行」才会运行 `commands`,点击「取消」、关闭弹窗则不会执行.

```json
{
  "label": "重置",
  "confirm": true,
  "confirm_message": "确认重置全部设置吗？未保存的修改将丢失。",
  "commands": [
    { "command": "./reset.sh" }
  ]
}
```

- `confirm` 默认 `false`,旧 schema 仍保持点击后立即执行.
- `confirm_message` 可省略;省略时显示 `确认要执行: <label> 吗?`.
- 建议提示文本明确说明操作后果,而不只是重复询问「是否确认」.
- 同一帧产生的多条确认请求使用独立窗口 ID,不会因 action 同名而冲突.

**等价的新写法**([Action 参考](./actions.md),v0.6.0 起):

```toml
[actions.reset]
trigger = "click"
item = "log_level"                  # 按钮挂在哪个字段上
label = "重置"
confirm = true
confirm_message = "确认重置全部设置吗？未保存的修改将丢失。"

[[actions.reset.commands]]
command = "./reset.sh"
```

两者可以混用(注册表是同一本).差别只在日志 / 错误历史里的来源标签:旧写法是
`action:<字段 key>.<按钮文字>`,新写法具名 action 是 `action:<name>`;带 `item` 的
click action 仍沿用旧标签格式,保证老用户的日志样式不变.

---

## 36. 命令串行执行(`serial`)

> 新增于 v0.5.2(向后兼容新增字段).

`post_save.commands` 与 `actions[].commands` 共用的 `ShellCommand` 类型
新增可选字段 `serial: bool`,默认 `false`(并发执行,与历史行为一致).

```toml
[post_save]
enabled = true

[[post_save.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
serial = true   # 多次触发会串行执行,避免快速切换时并发 rsync 互相竞争
```

**适用场景**:同一命令的多次并发执行会与自身产生 race condition 时,
例如 `rsync` 同步同一文件 — 多个 rsync 进程并发跑同一文件时,远端可能拿到
不一致的快照(`stat` 与 `open` 之间的 rename 错位 + `is uptodate` 误判).

**语义**:

- `serial: true` 时,该命令的多次触发(无论来自 `auto_save` / `manual_save` /
  ItemAction 点击 / 外部 reload 引起的 post_save)按**到达顺序**通过一个共享
  的后台 worker 串行执行,**保证同一时刻只有一个该命令的实例在运行**.
- 同一 `command` 字符串的所有 `serial: true` 命令共享一个 worker
  (跨 `post_save.commands` 与 `actions[].commands` 也算).
- 同一列表里其他 `serial: false` 的命令仍按 fire-and-forget 并发执行.
- 进程退出时由 OS 回收 worker 线程,空闲时不消耗 CPU.

**与 `parallel` 互斥**:[Action 参考](./actions.md)的
`[actions.x] parallel = true` 让这批命令**同时在各自线程里跑**.任一条命令
`serial = true` 时,`parallel` 会在 parse 阶段被强制回 `false` 并写一行 info 日志 ——
serial 的整批 job 已经在一个专用 worker 里顺序消费,批内再并行会与「同一命令
同一时刻只有一个实例」的承诺冲突.两者同时写不报错,以 `serial` 为准.

```toml
# 新写法:具名 action,来源标签是 action:sync(而不是 post_save)
[actions.sync]
trigger = "save"
timeout_ms = 120000

[[actions.sync.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
serial = true
```

**典型用法**:把会自动保存并远程同步的命令(写盘 → rsync)中的
`rsync` 标记为 `serial = true`,即可彻底避免快速切换 string_enum / 多次
保存时的远端不一致问题.

```toml
# 错误示范(默认值):快速切换会触发 4 个并发 rsync
[[post_save.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
# serial = false  ← 隐式默认,并发

# 正确做法:标记为串行
[[post_save.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
serial = true   # 4 次触发会按顺序串行跑,远端最终值 = 第 4 次保存的内容
```

---

## 37. 命令阻塞执行(`blocking`)

> 新增于 v0.5.2(向后兼容新增字段).

`PostSaveConfig` 新增可选字段 `blocking: bool`,默认 `false`
(异步 fire-and-forget,界面不阻塞).

```toml
[post_save]
enabled = true
timeout_ms = 30000
stop_on_error = true
blocking = true   # 命令执行期间禁用整个界面,直到执行完毕
# blocking 提示样式(可选,缺省用默认):
blocking_text = "正在同步配置…"
blocking_background = "#1E1E2E"
blocking_color = "#CDD6F4"
blocking_size = 18

[[post_save.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
```

**语义**:

- `blocking: true` 时,保存成功触发 post_save 后,整个界面(菜单栏 / 表单控件)
  被禁用并显示居中提示「正在执行保存后命令…」,直到所有命令执行完毕
  (成功或失败)才自动解锁.
- 命令仍在后台线程执行,不卡死事件循环;`blocking` 只控制界面是否锁定.
- 与 `commands[].serial` 正交,两者可组合使用(serial 保证命令之间不并发,
  blocking 保证界面等待执行完毕).
- 只有 **save 触发**有 blocking 概念;`trigger = "click"` 的按钮始终异步执行、不锁界面.
- 居中提示的文案与样式可通过 `blocking_text` / `blocking_background` /
  `blocking_color` / `blocking_size` 自定义(背景 / 文字颜色支持 hex 或命名色,
  字号单位为 px);全部缺省时保持默认外观,向后兼容.

**等价的新写法**([Action 参考](./actions.md),v0.6.0 起):
`blocking` 从 5 个平铺字段变成一个**子表**,子表**存在即生效**(不需要 `blocking = true`):

```toml
[actions.sync]
trigger = "save"
timeout_ms = 30000
stop_on_error = true

[actions.sync.blocking]
text = "正在同步配置…"      # 缺省 "正在执行保存后命令…"
background = "#1E1E2E"     # 缺省无背景
color = "#CDD6F4"          # 缺省主题前景色
size = 18                  # 缺省主题字号(px)

[[actions.sync.commands]]
command = "~/bin/sync-to-remote.sh"
shell = true
```

两种写法等价(parse 阶段归一成同一个 `ActionSpec.blocking`),但**新写法缺省不再是
`blocking = false`**:只要写了 `[actions.x.blocking]` 这张表就锁界面,哪怕它是空的.

---

## 附录 A:渲染性能 — `ItemResolvedView` 缓存(内部)

> 新增于 v0.0.16.**这是内部性能机制,不暴露 schema 字段**,用户无需修改 schema 即可获得优化.

`render_item` / `render_group` 每帧每项都要从 `ConfigItem` / `ConfigGroup`
派生若干视觉决策字段(`emphasis` / `align` / `width` / `preset` /
`accent_color` / `hover_*_color` 等),原始 schema 字段都是 `Option<String>`
+ `parse_color`,每帧每项会做十几字符串 trim + lowercase + match 与
多次 `parse_color` 字符串分配.

新增 `schema::ItemResolvedView`(`Copy`,~80 字节)把这些派生字段
**一次性**算好;在 `SchemaSession` 上按 item.key / group.key 缓存为
`HashMap<String, ItemResolvedView>`.渲染期间从 cache 取出后,UI 直接
消费 `Copy` 的 view,不再走字符串解析.

**对用户透明**:

- schema 完全不变 — 新字段是 internal.
- 性能优化对所有 schema 自动生效;无需开关或配置项.
- 既有的 `*_kind()` / `parse_color` 等 public API 不变,内部继续走同样
  的 `trim` + `lowercase` + `match` 逻辑,语义零差异.

**新增公开 API**(给库使用者 / 测试):

- `schema::ItemResolvedView::for_item(&item) -> ItemResolvedView`
- `schema::ItemResolvedView::for_group(&group) -> ItemResolvedView`
- `app::compute_item_views(&schema) -> HashMap<String, ItemResolvedView>`
- `app::compute_group_views(&schema) -> HashMap<String, ItemResolvedView>`
- `SchemaSession::refresh_views(&mut self)`

**Enum 默认值新增**(为 `ItemResolvedView::default()` 提供):

- `Emphasis::default() = Normal`
- `AlignKind::default() = Left`
- `ActionAlignKind::default() = Right`
- `WidthStrategy::default() = Fill`
- `ChoicesStyle::default() = Dropdown`
- `PresetKind::default() = None`

非法字符串在 `*_kind()` 内仍静默回退到以上默认值,语义不变.

**新增测试**:

- `schema::resolved_view_tests`(6 个)覆盖 view 字段语义.
- `ui_test::resolved_view_cache_tests`(2 个)覆盖 lazy 与 cache 两条
  路径产生相同的 UI 行为.

---

## 38. 新增字段类型(0.10.0)

0.10.0 起把字段类型从 5 种扩到 11 种,v0.14.0 加入 `date` 到 12 种.完整说明
(含取舍理由与坑)在 [Schema 参考的「字段类型」](./schema.md#5-字段类型),
这里只给速查表 —— **同一份内容写两遍就是漂移的开始**,细节以 Schema 参考为准.

| `type` | `default` | 控件 | 关键字段 |
|---|---|---|---|
| `color` | string(`#RRGGBB` / `#RGB` / 颜色名) | 色块按钮(点开取色器)+ hex 输入框 | `alpha = true` → 落盘 `#RRGGBBAA` |
| `path` | string | 文本框 + 系统原生「选择…」按钮 | `path_kind` = `file` / `directory` / `save_file`;`path_filter` 限定扩展名 |
| `path` 的**行级形态** | — | 同上,但用在 `string_list` 上 | 在 `string_list` 上写 `path_kind`,每行尾部各长出一个「选择…」按钮 |
| `multi_enum` | string array | toggle 标签行 / checkbox 列表 | `options` 必填;落盘顺序恒与 `options` 一致 |
| `string_list` | string array | 每行一个输入框 + ↑ / ↓ / 删除,底部添加 | 不需要 `options`;`text_width` 控行宽 |
| `key_value` | JSON object | 每行一对 `[键] = [值]` + ↑ / ↓ / 删除,底部添加 | 键与值都须是字符串;键非空且唯一;键序即落盘顺序 |
| `combo` | string | 文本框(输入时按前缀补全)+ 「候选」下拉 | `options` 只是建议,不校验;无 `options` 时退化成长文本框 |
| `date` | string(`YYYY-MM-DD`) | 日期按钮 + 日历弹窗 | 无附加字段;严格解析 + 真实日历校验,见 §5.8 |

另有 `string` 上的 `secret: true`:渲染成掩码输入框 + 「显示 / 隐藏」切换.
**只防肩窥,不保密** —— 落盘仍是明文.

另有 `monospace: true`:让 `string` / `string_list` 用等宽字体渲染(代码、路径、正则
这类「按字符对齐才有用」的内容).只改字体,不改内容与落盘格式.

`validate` 会报出这些字段写在错误类型上的情况(`alpha` 仅 `color`、`secret` 仅
`string`、`monospace` 仅 `string` / `string_list`、`path_kind` / `path_filter` 仅
`path` / `string_list`、`option_values` 仅 `string_enum`、`options` 仅 `string_enum` /
`multi_enum` / `combo`、`format` / `number_widget` 仅 `number` / `integer`、
`bool_widget` 仅 `boolean`、
`choices_style` 仅 `string_enum` / `multi_enum`),以及 `path_kind` 值无法识别、
`path_filter` 用在目录选择器上.

**值写错**是另一类:字符串枚举(本文件里那些「非法值静默 → 缺省」的字段,以及
`theme` / `spacing_scale` / `output.reload_policy`)拼错时一律回退缺省值,界面上完全
看不出来 —— 所以 `validate` 会把每个写错的字段点名、说明回退成什么、并列出合法值.
覆盖范围见 [docs/cli.md 的 validate 一节](cli.md#validate),不在本文件里再抄一份.

---

## 39. 布尔字段控件类型(`bool_widget`)

> 新增于 v0.17.0.

之前 `boolean` 只能渲染成 Checkbox.现在可以换成 iOS 风格的滑动开关.

### 39.1 两种取值

| 值 | 行为 | 适用 |
|---|---|---|
| `checkbox`(默认) | egui 的 Checkbox(历史行为) | 成组并列的开关项;纵向空间紧张时更省地方 |
| `switch`(别名 `toggle`) | iOS 风格滑动开关,点击切换、圆点滑动过渡 | `enabled` / `auto_save` 这类"整个功能开不开"的总闸 |

两种控件落盘的都是同一个 JSON bool,**只改外观**.开关的圆点在左侧时表示关、
在右侧时表示开,隔着一列也能一眼分辨 —— 一列 Checkbox 得逐行去数勾没勾.

### 39.2 示例

```json
{
  "key": "auto_save",
  "label": "自动保存",
  "type": "boolean",
  "default": true,
  "bool_widget": "switch"
}
```

### 39.3 行为细节

- 圆点的滑动时长走 egui 的 `Style::animation_time`,也就是本 schema 的
  `motion.transition_ms`(见 §11);不写 `transition_ms` 时沿用 egui 内置的 0.2 s.
- 开状态的配色取自主题的 `selection` 色,与已勾选的 Checkbox 同源 ——
  换主题(`dark` / `light` / `night`)时两处一起变,不需要单独配.
- `disabled` / `show_when` / 右键"重置为默认" / 修改标记 `*`(受 `ui.show_modified_marker`
  控制,缺省关闭) 与 Checkbox 完全一致:它们是 `render_item` 那一层的能力,与用哪个控件无关.
- 非法值(未知字符串)静默回退到 `checkbox`.

---

## 40. 全局字体配置(`font`)

`schema` 或 `manifest` 顶层可以声明 `font` 对象,作为**所有字段的全局默认字体**.字段级
`size` / `color` 仍可单独覆盖,语义与 [§2.1 文字](#21-文字size--color--emphasis--tooltip) 一致.

### 40.1 字段

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `family` | string | 无 | 系统字体家族名;**支持逗号分隔的 fallback 链**,如 `"Helvetica Neue, Helvetica, sans-serif"`.font-kit 按顺序尝试,全部找不到时按 warn + 自动 fallback 处理,不阻断启动. |
| `style` | string | `normal` | `normal` / `italic` / `oblique`. |
| `weight` | integer | 缺省 | CSS font-weight 数字,`100..=900`.缺省由 family 自身 face 决定. |
| `path` | string | 无 | 本地 .ttf/.otf 绝对路径;提供时优先级高于 `family`. |
| `default_size` | number | 缺省 | 全局 label 默认字号(pt).会同时按比例缩放 `spacing`,避免按钮过高或过低. |
| `default_color` | string | 缺省 | 全局 label 默认颜色(hex / named color).字段级 `color` 仍可覆盖. |
| `face` | string | 无 | family 内的精确 face,关键字模糊匹配("Bold" / "Bold Italic" / "Light").失败回退到 weight/style best_match. |

### 40.2 优先级

`manifest.font` > 首个 active session 的 `schema.font` > egui 内置字体(缺字形由系统字体兜底).

- manifest 模式下:`manifest.font` 存在则直接生效,无视所有 schema 的 `font`.
- legacy 模式或 manifest 未声明 `font`:取首个加载的 schema 的 `schema.font`.
- 都没有:使用 egui 内置字体(无需任何改动).

### 40.3 示例

`schema.json` 中:

```json
{
  "title": "我的配置",
  "font": {
    "family": "PingFang SC, Helvetica Neue, sans-serif",
    "style": "normal",
    "weight": 400,
    "default_size": 14.0,
    "default_color": "#333333"
  },
  "configs": []
}
```

`manifest.json` 中:

```json
{
  "version": 1,
  "schemas": [],
  "font": {
    "family": "PingFang SC, Helvetica Neue, Helvetica, Arial, sans-serif"
  }
}
```

### 40.4 Fallback 链

`family` 支持**逗号分隔**的多个字体名,font-kit 按顺序尝试,直到命中:

```json
{
  "font": {
    "family": "Helvetica Neue, Helvetica, Arial, sans-serif"
  }
}
```

- 解析时按 `,` 拆分、trim 空白、跳过空段
- 用户声明顺序即尝试顺序;前面的字体优先
- 链中所有 family 都找不到时,等同于单 family 找不到 → 自动回落到系统字体兜底,不阻断启动
- 含空格的字体名无需额外引号(JSON 字符串已在外层引用):

```json
{ "family": "Helvetica Neue, Helvetica" }
```

### 40.5 经典系统字体 family 示例

下表汇总各平台常用、好用的系统字体,可以直接拷贝对应的 `family` 字符串填进去.font-kit 会按
声明顺序尝试,链中任一命中即用,全部找不到时自动回落到系统字体兜底.

| 场景 | family 链 |
|---|---|
| macOS 中文优先(优雅) | `"PingFang SC, Hiragino Sans, Helvetica Neue, Helvetica, sans-serif"` |
| macOS 英文优先(SF 风格) | `"SF Pro Text, Helvetica Neue, Helvetica, sans-serif"` |
| Windows 中文优先 | `"Microsoft YaHei, 微软雅黑, Segoe UI, Arial, sans-serif"` |
| Windows 英文优先 | `"Segoe UI, Arial, sans-serif"` |
| Linux 跨发行版 | `"Noto Sans CJK SC, Noto Sans, DejaVu Sans, Liberation Sans, sans-serif"` |
| 等宽(代码 / 终端风) | `"SF Mono, Menlo, Consolas, Liberation Mono, DejaVu Sans Mono, monospace"` |
| 全平台英文兜底 | `"Helvetica, Arial, sans-serif"` |
| 中文优先跨平台 | `"PingFang SC, Microsoft YaHei, Noto Sans CJK SC, WenQuanYi Micro Hei, sans-serif"` |

**关键约定:**

- `sans-serif` / `serif` / `monospace` 是 CSS 通用家族,font-kit 内部映射到平台默认字体,**始终放链尾**作为最后兜底
- 含空格的字体名不需要额外引号(JSON 字符串已在外层引用),直接写 `"Helvetica Neue"`
- Linux 上若系统未安装 `Noto Sans CJK SC`,建议显式加 `"WenQuanYi Micro Hei"` 或 `"文泉驿微米黑"` 等常用替代
- 想要"中文用苹方,英文用 Helvetica"的效果,直接写 `"PingFang SC, Helvetica Neue, sans-serif"` — 中文走 PingFang,ASCII 字符由 Helvetica 渲染(egui 会按字符逐个查询 fallback)

### 40.6 精确 face 选择(`face` 字段)

如果 family 下有多个 face(Bold / Light / Italic 等),而 `weight` + `style` 的 best_match 选不到
你想要的(比如想强制用 `Bold Italic`),可以用 `face` 字段:

```json
{
  "font": {
    "family": "Maple Mono NF CN",
    "face": "Bold"
  }
}
```

支持的关键字(不区分大小写,空格分隔即 AND):

| 关键字 | 匹配 |
|---|---|
| `thin` / `extralight` / `light` / `regular` / `medium` / `semibold` / `bold` / `extrabold` / `black` | weight 100..=900(按 CSS 字体权重规范分桶) |
| `italic` / `oblique` | font-kit `Style` 字段 |

**多关键字按 AND 语义**:`"Bold Italic"` 要求 weight=700 + style=Italic 同时命中.

**算法**:对每个候选 face 推导 keyword 集合(基于其 `weight` + `style` Properties),与用户输入做
子串匹配;全部命中时按 (命中数, keyword 集大小) 取最优.

**失败行为**:`face` 模糊匹配找不到时,**自动回退到 `weight` + `style` best_match**,不阻断启动.
例如用户写 `"Bold Italic"` 而字体没这个 face,仍会返回一个最接近的 face.

**路径优先级**:`path` 字段存在时,`face` 字段被忽略(path 直接读文件,无法区分内部 face).

**示例:Maple Mono NF CN 的 7 种 weight 全部可选**:

```json
{ "family": "Maple Mono NF CN", "face": "Light" }       // 命中 weight=300
{ "family": "Maple Mono NF CN", "face": "Regular" }     // 命中 weight=400
{ "family": "Maple Mono NF CN", "face": "Medium" }      // 命中 weight=500
{ "family": "Maple Mono NF CN", "face": "Bold" }        // 命中 weight=700
{ "family": "Maple Mono NF CN", "face": "ExtraBold" }   // 命中 weight=800
{ "family": "Maple Mono NF CN", "face": "Black" }       // 命中 weight=900
{ "family": "Maple Mono NF CN", "face": "Bold Italic" } // 命中 weight=700 + Italic
```

**局限性**:字体光栅化是**一次性**的,运行时不能再调 weight/width;`face` 只在加载时选一次.
egui 的 `FontTweak.coords` 能覆盖可变字体的轴(egui 0.36 起),但 configen 没有把它接到 schema 字段上 ——
要运行时切 axes 得自己改 `build_font_definitions`.

### 40.7 找不到字体时的行为

按 Configen 既有契约:

- 启动期日志打 warn(不阻断启动).
- 自动回落:保留 egui 内置字体,不额外安装用户字体.
- 中文 / emoji 等缺字形仍能正常显示(由 egui 的系统字体 provider 在渲染时兜底).

### 40.8 字段级覆盖仍然生效

```json
{
  "font": { "default_size": 14.0, "default_color": "#333" },
  "configs": [
    { "key": "host", "label": "Host", "type": "string", "default": "localhost" },
    { "key": "port", "label": "Port", "type": "integer", "default": 8080, "size": 18, "color": "red" }
  ]
}
```

- `host` 字号 14,颜色 `#333` —— 来自全局 `font`.
- `port` 字号 18,颜色 red —— 字段级覆盖.
