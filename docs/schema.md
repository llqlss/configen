# Configen Schema 编写参考

本文是写 `schema.json` / `schema.toml` 时的字段参考:schema 顶层有哪些字段、`configs[]` 里
每一项能写什么、12 种字段类型各自的语义.

> **第一次写 schema?** 有现成配置文件时,先运行 `configen init <配置文件>` 生成一份 schema(默认写在配置文件旁的 schema.json,输入本身叫 schema.json 时则是 schema.schema.json,可用 --output 指定),再按它打印的「下一步」运行 `configen edit <schema 文件>`.只想试一下,把 [`examples/schema.example.json`](../examples/schema.example.json) 复制成当前目录的 `schema.json` 后运行 `configen edit schema.json`;最小示例见 [README 的 Schema 示例](../README.md#schema-示例).

- 想要**完整可复制的例子**:见 [`examples/`](../examples/).
- 想知道**每个样式字段长什么样**:见 [UI 样式定制手册](./style-guide.md).
- 想**执行外部命令**:见 [Action 参考](./actions.md).
- 想**一个进程管多份配置**:见 [多 Schema 管理](./manifest.md).

---

## 1. 顶层字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `title` | string | `Configen` | 窗口标题 |
| `theme` | string | `light` | `light` / `dark` / `night`(后两个都是深色);认不出的字符串一律按浅色,不报错.这一处**同时决定窗口标题栏**的深浅 —— configen 不跟随系统外观,见 [样式手册 §10.4](./style-guide.md#104-三方系统颜色跟随) |
| `window` | object | `560 x 460` | 窗口尺寸 / 可缩放 / 置顶 / 启动位置,见 [`window`](#12-window) |
| `ui` | object | 全部显示 | UI 显隐开关,见 [`ui`](#11-ui) |
| `font` | object | 无 | 全局默认字体(可被字段级 `size` / `color` 覆盖),见 [样式手册 §40](./style-guide.md#40-全局字体配置font) |
| `output` | object | 无 | 输出路径与保存策略,见 [`output`](#13-output) |
| `configs` | array | `[]` | 配置项列表,按数组顺序渲染和输出 |
| `groups` | array | `[]` | 分组容器,把若干配置项包成可折叠的卡片,见 [样式手册 §3](./style-guide.md#3-分组容器-groups) |
| `extends` | string | 无 | 基础 schema 路径;子 schema 的 configs/groups/profiles/recipes 按 key 覆盖基础,相对路径按当前 schema 目录解析,支持 `~` |
| `recipes` | table | `{}` | 命名 recipe:`ops` 支持 `set` / `reset` / `toggle` / `copy`,整体校验后应用为一个操作;View → Recipes 触发 |
| `profiles` | table | `{}` | 命名预设值组:`[profiles.<name>.values]` 指定要覆盖的字段,`label` 为菜单显示名;通过 View → Profiles 应用 |
| `post_save` | object | 禁用 | 保存成功后的命令列表(旧写法),见 [Action 参考的迁移对照](./actions.md#12-旧写法迁移) |
| `actions` | table | 无 | 统一 Action 表,见 [Action 参考](./actions.md) |
| `repaint_interval_ms` | integer | 禁用 | 固定重绘间隔(ms);`0` / 缺省 = 不做固定周期重绘,见 [`repaint_interval_ms`](#14-repaint_interval_ms) |
| `spacing_scale` | table | 无 | 工作区级间距梯度(`xs` / `sm` / `md` / `lg` / `xl`),见 [样式手册 §9](./style-guide.md#9-间距栅格-spacing-scale) |
| `motion` | table | 无 | 工作区级动画 token(`hover_ms` / `focus_ms` / `transition_ms` / `easing`),见 [样式手册 §11](./style-guide.md#11-动画原则-motion) |

> **日志配置不在 schema 里,在 manifest 的 `log` 段**(见 [多 Schema 管理](./manifest.md#6-log--日志落盘)).
> schema 顶层写 `log` 不会被读取,启动时会有一条「schema 顶层键 `[...]` 不会被读取」的
> 告警点名它 —— 这是刻意的:sink 开得越早能落的日志越多,而配置只能等 schema 读完才知道
> 的话,schema 解析告警(日志里最大的一类)反而落不了盘.

### 1.1 `ui`

UI 开关集合.`hide_*` 缺省 `false` 是"显示",而 `show_modified_marker` 缺省 `false`
是"不显示" —— **方向相反**,别照 `hide_*` 类推.`remember_ui_state` 又是另一个方向:
它不控制显隐,`false` 是"界面状态不落盘".`language` 是这里唯一的字符串字段,且
**只在 manifest 里生效** —— 见本节末尾.

```json
{
  "ui": {
    "hide_schema_path": false,
    "hide_output_path": false,
    "hide_menu_bar": false,
    "hide_tab_bar": false,
    "show_modified_marker": false,
    "remember_ui_state": false,
    "language": "zh"
  }
}
```

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `hide_open_button` | boolean | `false` | **已废弃** — 它控制的 File 菜单 "Open" 按钮(运行期另选一个 output 路径)已整条移除,output 路径改为启动期从 `output.path` / `--output` 读一次,该键不再有任何效果.保留只是为了让老 schema 不撞上"未知键"那条 error;`v0.28.0` 起 `validate` 会就此报一条 warning |
| `hide_schema_path` | boolean | `false` | 隐藏中央面板顶部的 `schema: <path>` 源码来源行 |
| `hide_output_path` | boolean | `false` | 隐藏中央面板顶部的 `output: <path>` 路径行 |
| `hide_show_in_finder_button` | boolean | `false` | **已废弃** — 它控制的 "Show in Finder" 按钮已移除,路径改用「双击复制 / `⌘` 双击在文件管理器中定位」,该键不再有任何效果.保留只是为了让老 schema 不撞上"未知键"那条 error;`v0.28.0` 起 `validate` 会就此报一条 warning |
| `hide_menu_bar` | boolean | `false` | 隐藏整个顶部菜单栏(File / Edit / View).**快捷键仍然可用**(`Cmd+Z` 撤销、`Cmd+Shift+R` 重置全部、`Esc` 关闭弹窗等) |
| `hide_tab_bar` | boolean | `false` | 隐藏顶部 tab 标签栏(仅 manifest 多 session 模式有效;legacy 模式本来就不渲染 tab bar) |
| `show_modified_marker` | boolean | `false` | 值 ≠ `default` 的字段,label 末尾追加 `*`.缺省**关闭**;打开后悬停仍提示"已修改:右键可重置为默认" |
| `remember_ui_state` | boolean | `false` | 界面状态(各滚动位置 / 分组折叠 / 内部窗口的尺寸与位置 / 界面缩放)落盘,下次启动恢复.缺省**不落盘**;打开后应用会往 `~/Library/Application Support/Configen/app.ron` 写这份状态.它只管**写** —— 已存在的那份仍会被读回(eframe 在 app 构造之前就加载了 Memory),要从零开始就删掉那个文件.**原生窗口**的尺寸与位置也归它管,但**只在 schema 没写 `window` 段时**:写了就整段归 schema(见 [窗口扩展](./decisions/0004-window-extensions.md)),存档里那份不参与 |
| `language` | string | 无(中文) | 界面语言:`"zh"` / `"en"`,也认 `zh-CN` / `en-US` 这类带地区码的写法(大小写不敏感).**只在 manifest 的 `[ui]` 段生效** —— 写在 schema 里不会有任何效果,`validate` 会就此报一条 warning,见下方说明 |

各字段独立判断,可任意组合.

`hide_schema_path` / `hide_output_path` 控制的那两行路径,连同侧边栏每行与顶部的
`manifest:` 行,都支持同一组手势:**双击**复制路径到剪贴板,**`⌘` 双击**在文件管理器
中定位(行被隐藏了,自然也就没有可双击的地方).

典型用法:

- 制作"普通用户"版 schema:把 `hide_schema_path` / `hide_output_path`
  设为 `true`,只留表单 + 状态栏;
- 制作"只读终端"版 schema:再加 `hide_menu_bar = true`,用户只能通过键盘和弹窗交互.

同样的 `ui` 也可以写在 **manifest 顶层**,一次覆盖所有 session —— 优先级 **manifest > schema**;
冲突时整个 `ui` 段由 manifest 那份接管,不做逐字段合并(每个 session 的 schema 里写的 `ui`
整段被忽略).见 [多 Schema 管理](./manifest.md).

**一个例外:`language` 只认 manifest 那一份.** 即便 manifest 没写 `ui` 段,schema 里写的
`language` 也不会被读 —— 它不是"被 manifest 盖住",而是压根不参与.

理由:界面语言是**读者的偏好**,不是配置文件的属性.而具体到实现上,菜单栏不属于任何
session、同一时刻只有一条;若各 schema 各自声明语言,切换 tab 时整条菜单栏会跟着跳变,
那是比"全局统一"更怪的观感.`hide_*` 那几个没有这个问题 —— 它们只影响各自 session
内部画什么.

### 1.2 `window`

控制窗口初始尺寸、最小尺寸、是否可缩放、是否置顶以及启动位置.9 个字段全部可选,缺失或非法时按默认值静默生效.

**整段不写**是另一回事:那表示"窗口几何不归 schema 管" —— 开了 `ui.remember_ui_state`
的话,应用沿用上次会话的尺寸与位置;没开就是 `560×460` 居中.只写了一个字段(比如只有
`resizable`)也算写了,整段归 schema,存档里那份不参与.

```json
{
  "window": {
    "width": 720,
    "height": 560,
    "min_width": 480,
    "min_height": 360,
    "resizable": true,
    "always_on_top": false,
    "position": "topright",
    "x": null,
    "y": null
  }
}
```

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `width` | number | `560` | 窗口初始宽度(像素).必须 ∈ `[320, 8000]` 的有限数,无效 → 整段回退 `560×460` |
| `height` | number | `460` | 窗口初始高度(像素).同 `width` |
| `min_width` | number | `200` | 用户拖拽时允许的最小宽度.范围 `[200, width]`,越界 → 默认 200 |
| `min_height` | number | `150` | 用户拖拽时允许的最小高度.范围 `[150, height]`,越界 → 默认 150 |
| `resizable` | boolean | `true` | 用户能否通过拖拽窗口边缘/角改变大小.`false` 时窗口固定为初始尺寸;最大化按钮由 OS 决定 |
| `always_on_top` | boolean | `false` | 窗口是否始终置顶.启动期生效 |
| `position` | string \| null | `"center"` | 预设位置字符串(`topleft` / `left` / `bottomleft` / `top` / `center` / `centre` / `bottom` / `topright` / `right` / `bottomright`),**全小写无分隔** —— 写成 `top_right` 这类不报错,但也不生效.不认识的串会被整句忽略:`validate` 会列出来运行时只打日志.与 `x` / `y` 同时给出时以本字段为准,`x` / `y` 被忽略 |
| `x` | number \| null | `null` | 启动期窗口左上角 X 屏幕坐标(像素).负数或非有限值视为非法,自动改为 `null`.仅在 `position` 为 `null` 时生效 |
| `y` | number \| null | `null` | 启动期窗口左上角 Y 屏幕坐标(像素).同 `x` |

> **多 session 模式**(manifest 注册了多个 schema)下,`window` 同时控制切换行为:在侧栏或顶部
> tab 切到对应 schema 后,应用窗口会自动 resize 到该尺寸.手动拖拽窗口边界不会触发回弹.
>
> **`resizable=false` 时的细节**:egui 0.37 中 `ViewportCommand::Resizable(false)` 只控制
> "用户拖拽边缘缩放",OS 自带的最大化按钮、最小化按钮、菜单栏拉伸行为由系统决定,不在本字段
> 控制范围内.
>
> **预设位置与屏幕坐标怎么选**:二选一,`position` 优先.
>
> - 只写 `position`(或不写)→ 按预设摆放;启动期要等第一帧拿到显示器尺寸才发位置命令.
> - 只写 `x` / `y` → 直接按屏幕坐标摆放,`NativeOptions` 阶段就发,不需要等.
> - 两个都写 → 以 `position` 为准,`x` / `y` 被忽略.`configen validate` 会提示这一点
>   ——**前提是 `position` 写对了**:串要是不认识,`position` 会被当成没写,反倒轮到
>   `x` / `y` 生效,`validate` 报的是这一条.
>
> ```json
> { "window": { "width": 720, "height": 560, "x": 120, "y": 120 } }
> ```
>
> 上面这份会把窗口摆在离屏幕左上角 (120, 120) 处.注意**不要**顺手写上 `"position": "center"` —— 那会让 `x` / `y` 失效.

### 1.3 `output`

```json
{
  "output": {
    "path": "~/.config/my-app/config.json",
    "create_parents": true,
    "save_mode": "auto",
    "auto_save_interval_ms": 150,
    "reload_policy": "on_change",
    "history": true,
    "history_limit": 20
  }
}
```

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `path` | string | 必填 | 绝对路径/相对 schema 所在目录的路径或 `~/...` |
| `create_parents` | boolean | `true` | 写入前创建缺失的父目录 |
| `save_mode` | string | `auto` | `auto` 实时保存;`manual` 由 Apply 触发;`on_blur` 文本输入框失焦时保存 |
| `auto_save_interval_ms` | integer | `150` | auto 模式的最小写盘间隔,范围 `1..=60000` |
| `reload_policy` | string | `none` | 反向 watch 外部对 output 文件的修改:`none` 完全不监听(opt-in);`on_change` 启用 FS 事件监听;未知字符串一律视作 `none` |
| `history` | boolean | `false` | 每次写盘前把旧 output 备份到同目录 `.configen-history/`(opt-in;secret 会多留副本;新建目录为 `0700`,权限过宽时 `configen doctor` 会警告;备份失败会取消本次写盘,避免无备份覆盖) |
| `history_limit` | integer | `20` | 保留备份份数,范围 `1..=1000`;超出回退 `20` |

`path` 为空时整段 output 配置无效.`auto_save_interval_ms` 为 `0`/缺失或超过上限时使用 `150`.

配了带 `blocking` 的 save action 时,自动保存会在输入框持有焦点期间**推迟**,失焦后补写
—— 否则每次写盘触发的 blocking 遮罩会清掉输入框焦点.

`on_blur` 与 `auto` 的区别只在文本输入:同一个输入框里连续打字不写盘,焦点离开
(换字段 / 点按钮 / 窗口失活)立刻写.带 `blocking` 的 save action 在输入框持有焦点
期间攒住,离开后合并执行一次.`Cmd/Ctrl+S` 与关窗仍立即写盘并执行全部 action.

#### `reload_policy` — 监听外部对 output 文件的修改

应用写入 output 文件后,其他软件(脚本 / 同步工具 / 运维)可能也会改同一份文件.把
`reload_policy` 设成 `"on_change"` 后,Configen 会用 [notify](https://docs.rs/notify)
(平台原生 FS 事件)自动把外部改动反映到 UI,延迟在百毫秒级:

- 输出文件无未保存编辑 → 直接 reseed 内存 state,UI 控件值即时更新;
- 输出文件改动发生时本地有未保存编辑 → 排队到 `pending_external_changes`,状态栏出现
  "↻ 从磁盘重载" 按钮,由用户点确认后覆盖本地编辑(避免静默丢失输入).

`reload_policy` 是 **opt-in**:缺省 `"none"` 时,所有原有行为完全保留,零侵入.存量 schema
文件无需任何改动即可继续工作.

兜底:即便 `notify` 在 sandbox / 网络 FS / 启动竞态下漏事件,Configen 仍保留 5s mtime 轮询 +
markdown 文件(隐含的 last-resort)同步覆盖 schema 与 output 两端,所以极端环境下也不会永久
错失事件.

程序按 schema 顺序输出 key,使用 2 空格缩进,并只写入 schema 声明的字段.这样可保持稳定
diff,也不会把已移除字段重新写入文件.

### 1.4 `repaint_interval_ms`

egui 默认只在收到输入事件时才重绘.但有些 UI(状态栏时钟、轮询某个外部文件、loading 旋转)
在用户不动鼠标时也需要刷新.开启 `repaint_interval_ms` 后,应用会按固定间隔强制唤醒一帧.

```json
{
  "repaint_interval_ms": 1000
}
```

| 取值 | 含义 |
|------|------|
| `0` 或字段缺失 | 禁用固定重绘(默认).UI 完全依赖输入事件和后台任务唤醒 |
| `1..=3600000` | 每 N 毫秒唤醒一帧,与 toast / 自动保存 / schema 检查等其他时间信号取最早 |
| 越界 (> 3600000) | 静默回退到禁用,不报错 |

固定间隔被显式唤醒后,从"本次实际绘制时间"重新开始计时,所以即便长时间高强度操作也不会堆积.
被后台任务 / 输入事件抢占唤醒时,同样重置起点,行为与"上次实际绘制"对齐.

---

## 2. 配置项 key 的点号路径(嵌套 JSON)

`configs[].key` 默认是 output 顶层的字段名.从 Configen 0.4 开始,**key 中出现 `.` 时会被解释为
JSON 层级分隔符** —— 这让一份扁平 schema 直接产出有结构的嵌套 output,不必为每个层级写一份
schema.

```json
{
  "configs": [
    { "key": "host",            "label": "Host",   "type": "string",  "default": "localhost" },
    { "key": "server.host",     "label": "地址",   "type": "string",  "default": "127.0.0.1" },
    { "key": "server.port",     "label": "端口",   "type": "integer", "default": 8080 },
    { "key": "network.tls.enabled", "label": "TLS", "type": "boolean", "default": true },
    { "key": "network.tls.cert_path", "label": "证书", "type": "string", "default": "" }
  ]
}
```

写盘后 output 形如:

```json
{
  "host": "localhost",
  "server": {
    "host": "127.0.0.1",
    "port": 8080
  },
  "network": {
    "tls": {
      "enabled": true,
      "cert_path": ""
    }
  }
}
```

### 2.1 行为细节

- **UI 仍按扁平 key 处理**:label 旁悬停提示显示完整 key(如 `server.host`),撤销栈 / 自动保存
  计时器 / 字段搜索 / 单字段重置等内部数据结构都不感知层级.也就是说"嵌套"只在 output 序列化时
  发生,UX 上零额外成本.
- **顺序按 schema 声明**:同一父对象内的兄弟字段按 `configs` 数组顺序写入,所以即便 schema 中
  `server.port` 排在 `server.host` 之前,output 也保留这个顺序.
- **读取对称**:启动时从 output.json 读回已有值时,`read_output` 沿路径取叶子;中间节点不是
  object、叶子类型不匹配、或路径缺失 → 该 key 不出现在结果中,UI 回退到 `default`.
- **支持任意深度**:`a.b.c.d` 这样的多层 key 同样合法,产出 `{a:{b:{c:{d:...}}}}`.
- **不影响顶层字段**:顶层 schema 字段(`title` / `output` / `post_save` 等)不使用点号路径语义,
  行为不变.

### 2.2 路径冲突校验

为了让点号路径语义清晰可推断,Configen 启动时**对整组 key 做路径结构校验**.任何冲突都视为整个
schema 结构非法,程序回退到内置默认 schema 并在启动告警弹窗中提示"schema 配置路径冲突",不会
静默保留一部分.

| 情形 | 示例 | 判定 |
|---|---|---|
| 完整路径重复 | `host` 出现两次 | 非法 — 提示 `"host" 重复声明` |
| 叶子与对象冲突(顺序无关) | 同时声明 `server` 和 `server.host` | 非法 — 提示 `'server' 不能同时作为配置值和对象(与 'server.host' 冲突)` |
| 空路径段 | `.host` / `server.` / `server..host` | 非法 — 提示对应的原始 key 含空段 |
| 兄弟字段共享父对象 | `server.host` + `server.port` | 合法 |
| 任意深度的兄弟嵌套 | `a.b.c` + `a.b.d` | 合法 |

校验失败的 schema 不会进入 UI 渲染;但程序仍会正常启动,使用内置默认配置继续运行,修复文件后
通过 `File → 重载 schema` 重试即可.

> 这是**整体 schema 级别**的拒绝,与单个 `configs` 元素的字段类型/范围校验不同(后者是单项
> 静默丢弃,前者直接回退默认 + 告警).

---

## 3. 配置项字段

每个 `configs` 元素包含以下字段:

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `key` | string | 是 | output 中的 JSON key,必须非空 |
| `label` | string | 是 | UI 显示名称 |
| `type` | string | 是 | 控件类型 |
| `default` | JSON value | 是 | 默认值,类型必须匹配 `type` |
| `options` | string array | `string_enum` / `multi_enum` 必填 | 枚举候选项;`combo` 用它当**建议**(不校验),`string_list` / `key_value` 不需要.写在其余类型上会被 `validate` 报出来 |
| `option_values` | JSON object | 否 | `string_enum` 可选:label → 落盘值的映射表,keys 须与 `options` 严格相等;value 可为任意 JSON scalar.**只对 `string_enum` 生效** |
| `size` / `color` | number / string | 否 | label 和控件字号 / 颜色 |
| `text_width` / `multiline_rows` | number / integer | 否 | 编辑器宽度 / 多行行数(含义随类型变化,见下).`text_width` 只对有输入框的六种类型生效,`multiline_rows` 只对 `string` 的多行分支生效 |
| `actions` | array | 否 | 字段旁的命令按钮列表,适用所有字段类型([旧写法](./actions.md#configsactions-字段命令按钮)) |
| 样式定制(详细见 [UI 样式定制手册](./style-guide.md)) ||||
| `emphasis` / `accent` / `accent_width` | string / string / number | 否 | label 强调(`strong`/`normal`/`weak`)/ 左侧色条 + 宽度 |
| `background` / `border_color` / `border_width` / `radius` | string / string / number / number | 否 | 容器背景 / 边框色 / 边框宽 / 圆角 |
| `padding` / `margin` | int[4] / int[2] | 否 | 行内 [L,R,T,B] / 行外 [T,B] 间距 |
| `align` / `width` | string / string | 否 | `left`/`center`/`right` / `fill`/`auto` |
| `preset` | string | 否 | 快速预设:`card`/`flat`/`underlined`/`bordered`/`minimal`/`ghost`/`pill`/`outlined`/`accented` |
| `description` / `prefix` / `suffix` | string / string / string | 否 | 控件下方辅助说明 / label 前后装饰文本 |
| `divider` | bool / string | 否 | `true` 画线 / `"above"` 标题上方 / `"below"` 字段下方 |
| `tooltip` | string | 否 | 自定义 hover 文本(空串关闭) |
| `disabled` / `hidden` | bool / bool | 否 | 控件灰显 / 不渲染 |
| `disabled_tooltip` | string | 否 | 灰显时 hover 显示的说明;缺省「此字段已锁定,不可编辑」,空串关闭 |
| `group` | string | 否 | 引用顶层 `groups[]` 的归属 |
| 范围 / 提示 / 校验 ||||
| `min` / `max` / `step` | number / number / number | 否 | clamp 范围 + 步长.**只对 `number` / `integer` 生效** —— 给 `string` 配 `min` 不会限长度,输入框一个字符都不拦 |
| `placeholder` | string | 否 | 灰色 hint_text(聚焦时消失).**只对 `string` / `path` / `string_list` / `combo` / `key_value` 生效**(这五种类型才有输入框) |
| `secret` | bool | 否 | `string` 字段渲染成掩码输入框 + 「显示 / 隐藏」切换(见下) |
| `monospace` | bool | 否 | `string` / `string_list` 用等宽字体渲染(代码、路径、正则) |
| `pattern` | string | 否 | string 字段的正则校验(**子串匹配**,要整串匹配请自己写 `^...$`).不匹配时字段下方标红,**只提示、不阻断保存**;值为**空串时不校验** —— 空是"还没填",不是"填错了" |

> 带 `**只对 X 生效**` 的字段写在别的类型上:字段被忽略,`validate` 会告警.完整的
> 「哪个字段吃哪种 type」清单由 `cli.rs` 的 `TYPE_GATED_FIELDS` 定义,也是 `validate` 的判据.

`text_width` 的含义随类型变化,都是像素:

| 类型 | `text_width` 作用 |
|---|---|
| `string` | 输入框宽度;缺省 `f32::INFINITY`(占满行内剩余空间) |
| `path` | 文本框宽度,右侧还要给「选择…」按钮留位置;缺省自动扣掉按钮宽度 |
| `string_list` | **每一行**输入框的宽度;声明了 `path_kind` 时同样要扣掉行尾按钮 |
| `key_value` | **键**输入框的宽度,剩下的给值;缺省按键值 38 : 62 分 |

`pattern` 是一个正则,加载时编译一次.有几点要注意:

- **匹配是子串匹配**,与 `Regex::is_match` 一致.要整串匹配请自己写 `^...$` ——
  否则 `\d+` 会放过 `a1b`.
- **不匹配不阻断保存**:项目对非法值的统一契约是「提示但不阻断」(`min`/`max` 只夹紧、
  `theme` 非法回退浅色、`window` 非法回退默认).想阻止落盘请在 action 里自己加校验脚本.
- 正则本身写错(如 `((`)会让**该配置项被丢弃**并记入日志,与 `min`/`max` 非法的处理
  一致;`validate` 能直接报出来.
- 提示文本显示为 `正则: <pattern>`,与 `description` 一起出现在字段下方.

鼠标悬停 label 会显示字段 key(或自定义 `tooltip`).

字段值不同于 `default` 时,label 末尾会追加一个 `*`,悬停时提示"已修改:右键可重置为默认",
右键控件即可重置.长表单里"我改过哪些"是最常问的问题,而这个能力此前完全藏在右键菜单里,
没有任何视觉线索指向它.

> 数值按**数值**比,不看写法:同一个数写成 `1` 还是 `1.0` 都算没改 —— `number` 的
> `default` 常写成整数,而数字控件提交的却是浮点,两者判成"不同"会让字段停在默认值上
> 就顶着 `*`.

**这个标记缺省关闭**,要 `[ui] show_modified_marker = true` 才打开 —— 每个改过的字段
尾巴都挂一个字符,长表单里读起来碍事.关掉只影响这个 `*`:悬停提示与右键"重置为默认"
照常,下面的「只看非默认值」过滤也不受影响.

> 用 ASCII 的 `*` 而不是 `●` / `•`:后者依赖字体里有没有该字形,缺了会画成豆腐块,
> 而 headless 测试看不出来(galley 里仍是原文,宽度也非零).

## 4. 过滤字段

长表单里靠滚动找字段很累,有两个过滤条件,都在**同一条过滤条**上:

- **搜索**(`Cmd/Ctrl+F`):按 label / key / 字段说明(`description`、`tooltip`)过滤,大小写不敏感.
  被 `hidden` / `show_when` 藏起来的字段与分组不参与 —— 它们本来就不渲染,算进
  「命中 N 个字段」只会让那个数字和眼前的正文对不上.
- **只看非默认值**:只留下值不等于 `default` 的字段,从 `View → 只看非默认值字段` 打开.
  (名字说的是"值 ≠ `default`",不是"我这次改过的一批" —— 一份本来就有非默认值的配置加载进来,
  那些字段一开始就在这个结果里.与搜索一样,被 `hidden` / `show_when` 藏起来的项不参与.)

两者可同时生效(「搜索命中的 ∩ 已修改的」).过滤粒度是「顶层字段 + 整组」:组内任一
字段命中就让整组照常渲染,不做组内逐项过滤 —— 但命中的那条 label 会带下划线,所以整组
显示出来也一眼看得出是哪个.

**为什么"只看非默认值"不是独立开关**:它和搜索一样会让字段凭空消失.打开它时过滤条一定
会出现,`×` 和 `Esc` 也一定把两个条件一起关掉 —— 否则会出现「字段不见了,但控制它的
控件也已经跟着消失」这种用户无从恢复的状态.

**过滤条件一变,命中所在的分组会被展开,并滚到第一条命中**.不做展开的话搜索会静默地
少给结果:组内字段命中就让整组照常渲染,但分组若正折叠着,命中的那条根本不画出来 ——
用户看到的是一片折叠的组标题,和「没有匹配的字段」在观感上没区别.光展开也还不够:
命中埋在长分组深处时视图还停在组标题上方,你照样得自己往下翻 —— 所以同一次下发里
把第一条命中滚到视野中央.搜索词在切 tab 时不会清掉,所以**切过去也会重来一次**:
每个 tab 的折叠状态各存一份,不重来就又是一片折叠的组标题.

两者都只在**条件变化的那一次**下发,不是每帧都下发,所以搜索期间你照样能手动折叠某个组、
手动滚开去看别的,它们都不会被弹回来.展开会**保持**(与 `View → 展开全部分组` 同语义),
关掉搜索时不会自己收回去.

"第一条命中"按**渲染顺序**取,不是按 schema 里 `configs` 数组的顺序 —— 两处各算一套的话,
分组和顶层字段交错时就可能滚到第二条上去.

分组多的时候不必逐个点开:`View → 展开全部分组` / `折叠全部分组` 一次开合当前**看得见**
的分组.被过滤掉的分组和非当前 tab 的分组不受影响 —— 一次点击不该改动用户看不见的东西.

---

## 5. 字段类型

| `type` | `default` 类型 | UI 控件 | 额外要求 |
|---|---|---|---|
| `boolean` | boolean | Checkbox(可换成开关:`bool_widget: "switch"`) | 无 |
| `string_enum` | string | ComboBox | `default` 必须在 `options` 中;设 `option_values` 后落盘值改为映射 scalar |
| `integer` | integer | DragValue | 必须可表示为 i64 |
| `number` | finite number | DragValue | 不接受 NaN / Infinity |
| `string` | string | TextEdit | 可配置宽度和多行行数 |
| `color` | string | 色块按钮 + hex 输入框 | 必须是可解析的颜色(见下) |
| `path` | string | 文本框 + 「选择…」按钮 | 无(任何字符串都是合法路径) |
| `multi_enum` | string array | toggle 标签 / checkbox 列表 | `options` 必填;每个元素须在 `options` 中且不重复 |
| `string_list` | string array | 每行一个输入框 + ↑ / ↓ / 删除 / 添加 | 无(元素不受约束,空列表与空条目都合法) |
| `key_value` | JSON object | 每行一对 `[键] = [值]` + ↑ / ↓ / 删除 / 添加 | 键与值都必须是字符串;键不能为空或重复 |
| `combo` | string | 文本框 + 「候选」下拉 | 无;`options` 只是建议,不做校验 |
| `date` | string | 日期按钮 + 日历弹窗 | 必须是 `YYYY-MM-DD` 且是真实存在的日期(见下) |

单个配置项的字段类型/范围/enum 等非法 → 丢弃该项,其他合法项继续加载.
但点号路径层面的冲突(完整路径重复、叶子与对象冲突、空路径段)会直接判整个 schema 非法,
回退内置默认并弹告警;详见 [路径冲突校验](#22-路径冲突校验).

### 5.1 颜色控件(`type: "color"`)

左侧是色块按钮(点击展开完整取色器),右侧是 hex 输入框 —— 两者写同一个值:

```json
{
  "key": "theme.accent",
  "label": "主题强调色",
  "type": "color",
  "default": "#4A90E2"
}
```

`default` 接受与样式字段的 `color` 相同的写法:`#RRGGBB` / `#RGB` / 不带 `#` 的 hex,以及
`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `grey` / `black` / `white`.
写法不合法 → 该项被丢弃,`validate` 会直接报出来.

**落盘值与编辑值的关系**:

- 打开程序不会改写存量值.`default: "red"` 就一直落盘 `"red"`,
  只有用户真的动了控件才写成规范化后的 `"#DC5050"`.
  这与 TOML 的「schema-managed 范围外不动」是同一条原则.
- hex 输入框接受 `#abc` 这类简写,失焦后显示规范化成 `#AABBCC`,
  让用户看到真正会落盘的字面量.

**透明度 `alpha`**:默认 `false`,只编辑 RGB,落盘恒为 6 位 `#RRGGBB`.
设 `true` 后取色器多一个透明度滑块,落盘为 8 位 `#RRGGBBAA`:

```json
{
  "key": "theme.overlay",
  "label": "遮罩色",
  "type": "color",
  "default": "#00000080",
  "alpha": true
}
```

位数由 `alpha` 决定,而不是「看用户有没有拖过滑块」—— 否则同一个 schema 会写出两种形状的值,
下游解析要同时兼容.

> **注意**:egui 的取色器内部按预乘 alpha 存储,alpha 接近 0 时 u8 精度不足以还原 RGB
> (例如 `#4990C801` 往返后会变成 `#0000FF01`).需要「颜色固定 + 透明度可变」时,
> 拆成两个字段比放在一个 8 位 hex 里更稳妥.

`alpha` 写在非 `color` 类型上不会生效,`validate` 会告警.

### 5.2 路径控件(`type: "path"`)

文本框 + 右侧「选择文件…」/「选择目录…」按钮,后者打开系统原生对话框:

```json
{
  "key": "network.tls.cert_path",
  "label": "证书路径",
  "type": "path",
  "default": "~/.config/configen/cert.pem"
}
```

| 字段 | 说明 |
|---|---|
| `path_kind` | `"file"`(默认,选一个已存在的文件)/ `"directory"`(选目录)/ `"save_file"`(选保存位置,允许不存在,带覆盖确认) |
| `path_filter` | 文件对话框的扩展名过滤,逗号分隔(如 `"json,toml"`);目录选择器忽略它 |

这两个字段也适用于 `string_list` —— 表示「这个列表里每一项都是路径」,每一行尾部会
多出一个「选择…」按钮,复用同一个对话框实现;每一行的输入框同样有上面说的按目录补全:

```json
{
  "key": "search_roots",
  "label": "搜索根目录",
  "type": "string_list",
  "default": ["~/projects", "~/work"],
  "path_kind": "directory",
  "monospace": true
}
```

两个字段的别名:`path_kind` 还接受 `dir` / `folder`(`directory`)与 `save`(`save_file`),
大小写不敏感.写到无法识别的值会静默回退 `file`,`validate` 会告警.

输入时还会**按目录自动补全**:列出已输入目录下的条目,目录带分隔符,选中后可以接着
往下敲下一层;以 `.` 开头的条目只在你敲了 `.` 之后才出现.补全只改输入框里的文本,
与「选择…」按钮一样,落盘时**不展开 `~`、不转绝对路径**.

**落盘值原样保留你写的内容** —— 不展开 `~`、不转绝对路径.对话框选中的路径则是系统给出的
绝对路径,直接写入.这条与 TOML 的「schema-managed 范围外不动」是同一条原则:
工具不该擅自改写用户没碰过的字段.

`type: "path"` 不校验路径是否存在 —— 「必填」「必须存在」这类约束用 `pattern`
或 action 的 `file_exists` 条件表达,不是 schema 的职责.

> 对话框在 UI 线程上**阻塞**执行(与「打开输出文件」同一个机制).
> 如果连续点多个「选择…」,对话框会依次弹出.

### 5.3 掩码输入(`secret`)

`string` 字段可以加 `secret: true`,渲染成密码框,右侧配一个「显示 / 隐藏」切换:

```json
{
  "key": "api_token",
  "label": "API Token",
  "type": "string",
  "default": "",
  "secret": true,
  "placeholder": "sk-xxxxxxxxxxxxxxxx"
}
```

**它只防肩窥,不保密**:落盘仍是明文,与不加 `secret` 时完全一样.
「显示」状态不入 state、不落盘 —— 它是这一屏的观看姿势,不是配置内容,关掉程序即忘.

要真保密(比如存进钥匙串),请用 action 把值交给外部命令处理,别指望这个开关.

`secret` 写在非 `string` 类型上不会生效,`validate` 会告警.

`secret` 与 `multiline_rows` 同时写时**掩码优先**:按单行密码框渲染(多行设置被忽略).
多行密码框会把换行也换成圆点、行结构全丢,不如单行可用;而 secret 一旦在多行分支被
丢掉,私钥 / 证书就会以明文摊在屏幕上 —— 这是两条里更不能接受的.

### 5.4 多选枚举(`type: "multi_enum"`)

`default` 是字符串数组,`options` 是候选表(与 `string_enum` 同一份语义):

```json
{
  "key": "features",
  "label": "启用功能",
  "type": "multi_enum",
  "default": ["editor", "preview"],
  "options": ["editor", "search", "preview", "sync"]
}
```

`choices_style` 控制版式:`"radio"` → 纵向 checkbox 列表(选项多、标签长时更合适);
其余值或缺省 → 横向 toggle 标签行(选项多时自动换行).

两条值得注意的约定:

- **落盘数组的顺序恒与 `options` 一致**,而不是点击顺序.否则同一组选择在不同人手里
  会写出顺序不同的数组,`git diff` 看着像改了配置,其实只是勾选次序不同.
- **存量值不会被顺手重排**.手写进去的 `["preview", "editor"]` 在界面上照常显示为
  两个都选中,只有你**真的再点一次**才会被规范化成 `options` 顺序 —— 与「不擅自改写
  用户没碰过的字段」是同一条原则.

`options` 里没有的元素、重复元素、非字符串元素都会让该配置项被丢弃,`validate` 会
直接报出来.空数组是合法状态(表示一个都不选).

### 5.5 字符串列表(`type: "string_list"`)

一行一条,行尾「删除」,底部「+ 添加一项」:

```json
{
  "key": "allowed_hosts",
  "label": "允许的主机",
  "type": "string_list",
  "default": ["localhost", "127.0.0.1"],
  "text_width": 360.0,
  "placeholder": "example.com"
}
```

- **不需要 `options`** —— 列表元素不受候选表约束(这是它与 `multi_enum` 的关键区别:
  多选是"从候选里挑几个",列表是"随便写几条").
- 空列表、空条目都合法:新建一行还没来得及输入时就是空串,强行过滤会把用户正在
  敲的那一行删掉.
- 落盘顺序即用户看到的顺序.每行尾部有「↑」「↓」可以上下交换(首行的「↑」、末行的「↓」
  是禁用态);**不支持拖动排序** —— 拖拽要引入一个状态机,而上下按钮已经够用.
  顺序对 `search_roots` 这类字段是有意义的,所以这一步不能省.
- `text_width` 控制每行输入框宽度;`placeholder` 是每行的灰色占位提示.
- 声明 `path_kind` 后每行都是路径,行尾出现「选择…」按钮;`monospace: true` 让
  路径按字符对齐(路径这种内容等宽才好读).两者可独立使用.

### 5.6 键值对(`type: "key_value"`)

一行一对 `[键] = [值] [↑] [↓] [删除]`,底部「+ 添加一项」:

```json
{
  "key": "extra_env",
  "label": "额外环境变量",
  "type": "key_value",
  "default": { "LANG": "zh_CN.UTF-8", "TZ": "Asia/Shanghai" },
  "placeholder": "/usr/local/bin"
}
```

- `default` 必须是 JSON 对象,且**键与值都是字符串**(嵌套对象 / 数字 / null 都会让该配置项被丢弃).
- **键不能为空、不能重复** —— JSON 对象表达不了重复键.值可以先留空(先写键再写值).
- **编辑期间整批不合法时不提交**:内容留在输入框里,下方标红说明哪里不对.这条是必须的 ——
  每敲一下都提交的话,把键从 `A` 改成 `B` 的中途(键被清空)会覆盖掉别的行.
- 键序即你写的顺序(`serde_json` 开了 `preserve_order`),纯展示不会顺手排序.
  每行尾部有「↑」「↓」可以上下交换(首行的「↑」、末行的「↓」是禁用态).
  键序会原样落盘,所以挪一个键过去只能删了重加、值还得重新敲 —— 这两个按钮不是装饰.

### 5.7 可编辑下拉(`type: "combo"`)

文本框 + 右侧「候选」下拉.**候选只是建议** —— 可以下拉挑一个,也可以直接敲一个
不在列表里的值:

```json
{
  "key": "timezone",
  "label": "时区",
  "type": "combo",
  "default": "Asia/Shanghai",
  "options": ["UTC", "Asia/Shanghai", "Asia/Tokyo", "Europe/Berlin"]
}
```

与 `string_enum` 的区别就在这一点上:

| | `string_enum` | `combo` |
|---|---|---|
| 值的来源 | 只能是 `options` | 候选 + 自由输入 |
| `default` 不在 `options` 里 | **配置项被丢弃** | 正常接受 |
| 没有 `options` | **配置项被丢弃**(根本渲染不出来) | 退化成普通文本框 |
| 从 output 读回的存量值 | 必须是候选之一,否则回退 default | 任何字符串都接受 |

所以要「只能选这些」用 `string_enum`,要「推荐这些但允许自己写」用 `combo`.

不支持 `option_values`:自由输入的值没有 label → value 的映射可言,写在 `combo` 上
会被 `validate` 报出来.

> `multi_enum` **不支持** `option_values`:落盘是数组,再逐项映射成 scalar、读回时
> 还得反查,收益不抵复杂度.写在 `multi_enum` 上会被 `validate` 报出来
> (同理,`option_values` 用在 `string_enum` 以外的类型上现在也会告警).

### 5.8 日期控件(`type: "date"`)

左侧是一个日期按钮(显示当前值),点击展开日历:年 / 月 / 日三个下拉、六档翻页
(`<<<` `<<` `<` `>` `>>` `>>>`)、周数列、周末标红,底部 Cancel / Save:

```json
{
  "key": "license_expires_at",
  "label": "许可证到期日",
  "type": "date",
  "default": "2027-12-31"
}
```

落盘恒为 ISO `YYYY-MM-DD` 字符串,**不随系统区域设置变**(不会因为你把系统切成
美式就写成 `12/31/2027`):

```json
{ "license_expires_at": "2027-12-31" }
```

**解析是严格的**,过两道关:

| 关 | 接受 | 拒绝 |
|---|---|---|
| 格式 | 恰好 `YYYY-MM-DD` | `2027/12/31`、`20271231`、`27-12-31`、`2027-1-5` |
| 日历 | `2027-12-31`、`2028-02-29` | `2027-02-30`、`2027-13-01`、`2027-00-10` |

第一关用的是「往返逐字相等」判据,而不是「能解析就算」——这不是洁癖:`27-12-31`
用宽容解析会被读成**公元 27 年**,然后原样写回成 `0027-12-31`,也就是打开一下
程序就把用户的配置文件改了.往返判据让这类输入直接判非法,宁可不认.

**存量值不是合法日期时**,在**加载期**就被丢掉,该项回退到 `default` —— 和其他
所有类型走的是同一条路径(`state::from_schema_with_overrides` 用
`value_matches_item_type` 逐项过滤),所以 state 里永远不会存着一个非法日期:

```
输出文件里的值            控件显示
"2027-12-31"      →    2027-12-31(原值)
"2027/12/31"      →    default
"2027-02-30"      →    default
42(数字)          →    default
```

auto 模式下这次回退会**落盘**:打开程序就等于把非法值修正成了 `default`.想先
确认再改,用 `validate` 或手动模式.

`validate` 只校验 schema 定义(`default` 必须是合法日期),**不读 output**:

```
$ configen validate s.json
error: 配置项 "license_expires_at":type: "date" 的 default "2027/12/31" 不是合法日期(需要 YYYY-MM-DD,且该日期真实存在)
s.json 校验失败:1 项错误
$ echo $?
1
```

`date` 用不上 `options` / `option_values` —— 日历本身就是候选集合,再叠一层枚举
没有意义.写在它上面 `validate` 都会告警并忽略.

### 5.9 字符串枚举与 `option_values`

```json
{
  "key": "environment",
  "label": "运行环境",
  "type": "string_enum",
  "default": "development",
  "options": ["development", "staging", "production"],
  "size": 18,
  "color": "#4A90E2"
}
```

`string_enum` 可选 `option_values` 字段,把 UI 标签映射到写入 output 的实际值(可任意
JSON scalar).keys 必须与 `options` 严格相等:

```json
{
  "key": "part_number.color",
  "label": "料号颜色",
  "type": "string_enum",
  "default": "灰色",
  "options": ["灰色", "蓝色", "绿色"],
  "option_values": { "灰色": 1, "蓝色": 4, "绿色": 3 }
}
```

UI 仍显示 "灰色 / 蓝色 / 绿色" 三个选项,选中后写入 output 的实际是 `1` / `4` / `3`(数字),
适合与下游脚本按数字约定对齐.不写 `option_values` 时与历史行为一致:label 即落盘值.

### 5.10 字号和颜色

上面的例子已经用到了 `size`(单位 pt)与 `color`.两者也可用于所有字段类型;未写时回落到
[`font.default_size` / `font.default_color`](./style-guide.md#40-全局字体配置font),字段级优先.

`color` 支持 `#RGB` / `#RRGGBB` / 无 `#` 的 hex,以及以下名称:

`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `grey` / `black` / `white`.

无法解析的颜色会使用主题默认颜色.

### 5.11 文本宽度和多行

```json
{
  "key": "template",
  "label": "模板",
  "type": "string",
  "default": "",
  "text_width": 640,
  "multiline_rows": 8
}
```

- `text_width` 缺失时占满行内剩余宽度.
- `text_width: 0` 使用尽可能小的宽度.
- `text_width > 0` 请求固定宽度,但仍受窗口可用宽度限制.
- `multiline_rows` 缺失或为 `0` 时使用单行编辑器.
- `multiline_rows > 0` 时使用多行编辑器并设置默认显示行数.
