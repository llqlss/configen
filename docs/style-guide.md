# Configen UI 样式定制手册

> 适用版本:`configen 0.0.8` 起,所有样式字段均为 **opt-in**:缺省即维持原有外观,新功能不会破坏老 schema.

本文档汇总 `schema.json` 中所有与"界面长什么样"相关的字段.阅读对象:
- **schema 作者**:想让自己配置文件在编辑器里更好看(分组 / 卡片 / 强调色条).
- **configen 维护者**:扩展样式能力时的字段语义参考.

## 目录

- [1. 字段分类速览](#1-字段分类速览) — 哪些字段控制 label / 容器 / 强调 / hover / 分隔线
- [2. 单字段样式 (`configs[].*`)](#2-单字段样式-configs) — `size` / `color` / `emphasis` / `accent` / `preset` 等
- [3. 分组容器 (`groups[].*`)](#3-分组容器-groups) — 折叠卡片 / items / 渲染顺序
- [4. 完整示例:模块化配置](#4-完整示例模块化配置) — 把所有新能力组合起来
- [5. 常见模式速查](#5-常见模式速查) — "重点字段"/"实验性字段"/"暂时屏蔽"等
- [6. Rust 程序化构造](#6-rust-程序化构造) — `with_*` 链式方法
- [7. 兼容性与迁移](#7-兼容性与迁移) — 老 schema 100% 向后兼容
- [8. 字段装饰(`description` / `prefix` / `suffix` / `divider`)](#8-字段装饰description-prefix-suffix-divider)
- [9. 增强 preset(`ghost` / `pill` / `outlined`)](#9-增强-presetghost-pill-outlined)
- [10. 完整字段参考表](#10-完整字段参考表) — 所有字段一表速查
- [11. 范围与格式验证(`min` / `max` / `step` / `placeholder` / `pattern`)](#11-范围与格式验证min-max-step-placeholder-pattern)
- [12. FAQ](#12-faq) — 常见问题
- [13. 性能与调试](#13-性能与调试) — `cargo test` 提示
- [14. 控件样式选择(`choices_style`)](#14-控件样式选择choices_style) — dropdown / radio / segmented
- [15. 多行 label(`multiline_label`)](#15-多行-labelmultiline_label)
- [16. 从老版本迁移到 v0.0.9(本文档版本)](#16-从老版本迁移到-v009本文档版本)
- [17. 色条位置(`accent_position`)](#17-色条位置accent_position)
- [18. hover 状态(`hover_background` / `hover_border_color`)](#18-hover-状态hover_background-hover_border_color)
- [19. 二级样式:`prefix` / `suffix` / `description` 独立颜色 + 字号](#19-二级样式prefix-suffix-description-独立颜色-字号)
- [20. 行间分隔线增强(`divider_style` / `divider_width` / `divider_color`)](#20-行间分隔线增强divider_style-divider_width-divider_color)
- [21. `actions` 按钮位置(`actions_align`)](#21-actions-按钮位置actions_align)
- [22. 空 group 占位提示(`empty_message`)](#22-空-group-占位提示empty_message)
- [23. 新 preset:`accented`](#23-新-presetaccented)
- [24. 数值字段显示格式(`format`)](#24-数值字段显示格式format)
- [25. 条件字段显示(`show_when`)](#25-条件字段显示show_when)
- [26. 数值字段控件类型(`number_widget`)](#26-数值字段控件类型number_widget) — drag / slider / stepper
- [27. Action 二次确认(`confirm`)](#27-action-二次确认confirm) — 防止误点危险操作
- [28. 渲染性能 — `ItemResolvedView` 缓存(内部)](#28-渲染性能-itemresolvedview-缓存内部) — 内部优化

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

> 颜色都支持 hex `#RRGGBB` / `#RGB` / named 颜色(red / green / blue / yellow / orange / purple / gray / black / white).
> 大小 / 像素字段均按 egui 的 logical pixel 计.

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
  "label": "缓存大小(MB)",
  "type": "integer",
  "default": 64,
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

支持 5 个预设,大小写不敏感:

| preset | background | border | radius | padding | margin |
|---|---|---|---|---|---|
| `"card"` | 主题 widget_bg | 1px 灰 | 4 | [12, 8, 12, 8] | [4, 4] |
| `"flat"` | 透明 | 无 | 0 | [8, 4, 8, 4] | [0, 0] |
| `"underlined"` | 透明 | 1px 底边线 | 0 | [0, 0, 4, 0] | [2, 6] |
| `"bordered"` | 透明 | 1px 灰 | 4 | [8, 4, 8, 4] | [2, 2] |
| `"minimal"` | 透明 | 无 | 0 | [0, 0, 0, 0] | [2, 2] |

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

```
1. 顶层 configs 中 group == None 的项(按文件顺序)
2. 顶层 groups(按数组顺序)
   └─ 每个 group 内:items(按数组顺序)
3. 顶层 configs 中 group == Some(k) 但未在任何 group.items 出现的项(按文件顺序)
```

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
        {"key": "experimental.cache_size_mb", "label": "缓存大小(MB)", "type": "integer", "default": 64}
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

---

## 6. Rust 程序化构造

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

完整方法列表见 `src/schema.rs::ConfigItem` 和 `ConfigGroup` impl 块.

---

## 7. 兼容性与迁移

- 所有新字段都 `#[serde(default)]`,旧 schema 文件继续按原行为渲染,无需修改.
- preset 字符串为非法值时静默忽略(等同 None),不会破坏启动.
- emphasis / align / width 等字符串字段同理(非法值 → 默认).
- groups 是可选顶层字段;未配置时所有 items 走老的纯 configs 渲染路径.
- 老的 `size` / `color` / `text_width` / `multiline_rows` / `actions` 行为**完全不变**.

---

## 8. 字段装饰(`description` / `prefix` / `suffix` / `divider`)

### 8.1 `description` — 控件下方的辅助说明

```json
{
  "key": "experimental.cache_size_mb",
  "label": "缓存大小(MB)",
  "type": "integer",
  "default": 64,
  "description": "较大的缓存能减少 I/O,但会占用更多内存;建议 32-256 MB."
}
```

- 显示在控件下方,小字号灰色,可长可多行.
- 空字符串等同 `None`(不渲染).
- 控件被 `disabled` 时 description 一同灰显.

### 8.2 `prefix` / `suffix` — label 前后装饰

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

### 8.3 `divider` — 行间分隔线

```json
{
  "key": "experimental.cache_size_mb",
  "label": "缓存大小(MB)",
  "type": "integer",
  "default": 64,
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

## 9. 增强 preset(`ghost` / `pill` / `outlined`)

在原有 `card` / `flat` / `underlined` / `bordered` / `minimal` 基础上新增三种:

| preset | background | border | radius | padding | margin | 适用场景 |
|---|---|---|---|---|---|---|
| `"ghost"` | 透明 | 无 | 0 | [0, 0, 0, 0] | [1, 1] | 提示行 / 占位项 |
| `"pill"` | 透明 | 无 | 12 | [12, 8, 12, 8] | [4, 4] | 开关 / 单选按钮 |
| `"outlined"` | 透明 | 2px 灰 | 4 | [10, 6, 10, 6] | [2, 2] | 厚重边框强调 |

完整字段级覆盖仍然有效.

---

## 10. 完整字段参考表

| 字段 | 必填 | 缺省 | 类型 / 取值 |
|---|---|---|---|
| `key` | 是 | — | string(非空) |
| `label` | 是 | — | string |
| `type` | 是 | — | `boolean` / `string_enum` / `number` / `integer` / `string` |
| `default` | 是 | — | JSON 值(匹配 type) |
| `options` | `string_enum` 必填 | `null` | string array(非空且无重复) |
| `size` | 否 | `null` | number(pt) |
| `color` | 否 | `null` | hex / named color |
| `text_width` | 否 | `null` | number(像素) |
| `multiline_rows` | 否 | `null` | integer |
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
| `tooltip` | 否 | `"key: <key>"` | string(空串关闭) |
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
| `items` | 否 | `[]` | ConfigItem array |
| **`empty_message`**(v0.0.11 新增) | 否 | `null` | string(空组时显示的占位提示) |
| `background` / `border_*` / `radius` / `padding` / `margin` / `width` / `preset` / `accent` / `accent_width` | 否 | `null` | 同 ConfigItem 同名字段 |

---

## 11. 范围与格式验证(`min` / `max` / `step` / `placeholder` / `pattern`)

### 11.1 `min` / `max` / `step` — 数字字段范围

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

### 11.2 `placeholder` — string 字段占位提示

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

### 11.3 `pattern` — string 字段格式提示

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

- 当前实现:作为辅助说明显示在 description 旁(`格式: <pattern>`),
  让用户知道合法格式.
- egui 不支持实时 regex 校验,且为避免引入正则引擎依赖,**当前不做强制匹配**;
  想严格校验可以扩展引入 `regex-lite` 依赖.

### 11.4 `description` + `pattern` 拼接

`render_description` 调用 `ConfigItem::full_hint()` 把两个字段合并:

- 都有:`<description>\n格式: <pattern>`
- 仅 description:返回 description
- 仅 pattern:返回 `格式: <pattern>`
- 都缺省:不渲染

---

## 12. FAQ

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

## 13. 性能与调试

### 13.1 性能注意事项

- `padding` / `margin` 是 `i8`,范围 -128..127.负数会被 egui 解释为"与父容器重叠",
  可能让滚动条行为异常 — 一般建议非负.
- 大量 `groups`(> 50)会让首次打开变慢,因为每个 group 都创建 `CollapsingState`.
  实测 50 个 group 内 5 个 item,首帧 < 50ms.
- `description` 太长(> 200 字符)会被自动换行,但不会换性能.
  推荐每字段 description 在 1-2 行内.

### 13.2 调试技巧

- 启动日志看 "丢弃非法配置项" 列表 → 找到非法字段 key.
- UI 状态栏点告警图标 → 看 schema 加载警告.
- `parse_schema_with_warnings(raw, None)` 返回 `(schema, warnings)`,直接传入测试用 raw 字符串验证.
- `cargo test schema::style_tests` / `schema::style_extension_tests` / `schema::validation_extension_tests` 各有 50+ 个测试,可作为行为参考.

### 13.3 schema 热重载

修改 `schema.json` 后,Configen 会自动重新加载(5s 内),无需重启.若修改导致 schema 非法,
UI 会回到内置默认并弹告警.

---

## 14. 控件样式选择(`choices_style`)

### 14.1 string_enum 三种控件样式

`choices_style` 字段决定 string_enum 的渲染方式:

| 值 | 控件 | 适用场景 |
|---|---|---|
| `"dropdown"` (默认) | ComboBox 下拉框 | 选项 >= 5 个,或节省纵向空间 |
| `"radio"` | RadioButton 单选按钮组 | 选项 <= 4 个,需要全展示 |
| `"segmented"` | SelectableLabel 分段按钮 | 选项 2-5 个,视觉强调 |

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
- 三种样式都支持右键"重置为默认"菜单.

### 14.2 选择建议

- 选项数 = 1: 没必要 enum,改用 boolean
- 选项数 2-4: `radio` 或 `segmented` 全展示更直观
- 选项数 5-10: `dropdown` 节省空间
- 选项数 > 10: `dropdown` 是唯一合理选择

---

## 15. 多行 label(`multiline_label`)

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

## 16. 从老版本迁移到 v0.0.9(本文档版本)

所有新字段都是 `#[serde(default)]`,所以**老 schema 完全不动,继续按原行为渲染**.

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

## 17. 色条位置(`accent_position`)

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

## 18. hover 状态(`hover_background` / `hover_border_color`)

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

## 19. 二级样式:`prefix` / `suffix` / `description` 独立颜色 + 字号

> 新增于 v0.0.11.

之前 `prefix` / `suffix` / `description` 只是固定文本,颜色与字号全跟 label.现在可以把它们的视觉权重完全独立出来.

### 19.1 `description_color` / `description_size`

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

### 19.2 `prefix_color` / `prefix_size` / `suffix_color` / `suffix_size`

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

## 20. 行间分隔线增强(`divider_style` / `divider_width` / `divider_color`)

> 新增于 v0.0.11.

之前 `divider` 只能控制"画在哪 + 主题默认样式".现在可以单独选样式 + 颜色 + 宽度.

### 20.1 `divider_style`

`string` 取值:

| 值 | 效果 |
|---|---|
| `solid`(默认) | 实线,1 px |
| `dashed` | 虚线(4 px 实 + 4 px 空交替) |
| `thick` | 加粗实线,3 px |
| `double` | 双线(两条 1 px 实线,中间 2 px 间隔) |
| `dotted` | 点线(2 px 实 + 5 px 空) |

非法值静默回退到 `solid`.

### 20.2 `divider_width` / `divider_color`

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

## 21. `actions` 按钮位置(`actions_align`)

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

---

## 22. 空 group 占位提示(`empty_message`)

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

## 23. 新 preset:`accented`

> 新增于 v0.0.11.

`accented` = 浅橙卡片 + 圆角 4 + 宽 padding(12/8/12/8) + 大 margin(6/6).语义对齐 "重点提示"——视觉上一次就被人注意到.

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

## 24. 数值字段显示格式(`format`)

> 新增于 v0.0.12.

之前 `number` / `integer` 只能按原值拖动.现在可以指定 `format` 让 UI 在 DragValue 后面追加人类可读 hint(灰色小字),输出文件**仍然是原值**(不影响 `output.json`).

### 24.1 取值与示例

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

### 24.2 设计要点

- hint 是**独立 Label**,不响应交互,不抢焦点,不影响 DragValue 的拖动 / 编辑行为.
- `format` 改变**只**显示,不改变保存到 output 的值.
- `percentage` 下,DragValue 的滑块步长是 `0.1`(单位 1%);`duration_*` 等无步长强制.
- 非法值静默回退到 `"raw"`.

### 24.3 智能精度

字节类自动按数量级切分 + 智能精度:
- `< 1024` → `B`,整数 → 0 位小数,浮点 2 位
- `< MB` → `KB`,0 / 1 / 2 位小数看大小
- `< GB` → `MB`,...
- ≥ `TB` → `TB`

异常值(`NaN` / `±Inf`)显示为 `n/a`.

---

## 25. 条件字段显示(`show_when`)

> 新增于 v0.0.13.

有些字段只在其它字段被设置为特定值时才相关(例如 `cache_size_mb` 只在 `enable_cache` 为 true 时才显示).`show_when` 让 schema 作者声明这种依赖,字段会在条件不满足时整段消失(不占布局空间),条件再次满足时再出现.

### 25.1 取值与语法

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

### 25.2 与 `hidden` 的关系

- `hidden = true` 永远不渲染(无论 `show_when` 是什么)
- `hidden = false` + `show_when` None → 永远显示
- `hidden = false` + `show_when = {满足}` → 显示
- `hidden = false` + `show_when = {不满足}` → 不显示

### 25.3 状态保留

即使字段因为 `show_when` 不满足而被隐藏,**state 中该 key 的值仍保留**;切换可见性时不会被重置.这是有意的 — 用户在父开关变化期间保留子选择.

### 25.4 比较规则

- `equals` 支持任意 JSON 值(`bool` / `number` / `string` / `null` / `array` / `object`).
- 比较用 `serde_json::Value::eq`:**严格匹配**,不做隐式转换.
- `state` 中不存在的 key 视为 JSON `Null`;只有当 `equals` 也是 `null` 时匹配.

---

## 26. 数值字段控件类型(`number_widget`)

> 新增于 v0.0.14.

之前 `number` / `integer` 只能渲染成 DragValue 数字框 + 拖动.现在可以切换三种控件类型,针对不同场景选最合适的.

### 26.1 三种取值

| 值 | 行为 | 适用 |
|---|---|---|
| `drag`(默认) | DragValue 数字框 + 拖动(历史行为) | 通用 / 大量字段 |
| `slider` | 横向 slider 滑块 | 范围明确,值在 min/max 之间(音量、亮度等) |
| `stepper` | `[-] 数字 [+]` 三段 stepper 按钮 | 触屏 / 键盘场景 / 步长固定的离散值 |

### 26.2 示例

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

### 26.3 行为细节

- `slider` **要求** `min` + `max` 都设置;否则静默回退到 `drag` 并保留 range 信息.
- `slider` 整数类型默认 `step_by(1.0)`;float 类型走用户指定的 `step` 或默认连续.
- `stepper` 的 `+` / `-` 按钮按 `step` 调整;缺省 `step` → 1.0.
- `stepper` 按钮在 min/max 范围内自动 clamp,不会越界.
- 任意 widget 切换都不影响 output 文件的值;只影响 UI.

非法值(未知字符串)静默回退到 `drag`.


---

## 27. Action 二次确认（`confirm`）

> 新增于 v0.0.15。

删除、重置、部署等命令不应因误点立即执行。为对应的 `actions[]` 项设置 `confirm: true` 后，首次点击只会打开确认弹窗；用户点击“确认执行”才会运行 `commands`，点击“取消”、关闭弹窗则不会执行。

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

- `confirm` 默认 `false`，旧 schema 仍保持点击后立即执行。
- `confirm_message` 可省略；省略时显示 `确认要执行: <label> 吗?`。
- 建议提示文本明确说明操作后果，而不只是重复询问“是否确认”。
- 同一帧产生的多条确认请求使用独立窗口 ID，不会因 action 同名而冲突。

---

## 28. 渲染性能 — `ItemResolvedView` 缓存（内部）

> 新增于 v0.0.16。**这是内部性能机制,不暴露 schema 字段**,用户无需修改 schema 即可获得优化.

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
