---
name: configuring-configen
description: Use when the user wants to create or change Configen configuration files — add or modify settings fields, build a settings panel, generate or edit schema.json / schema.toml / manifest.json / manifest.toml, or register a schema in a manifest. 用户说“给某个配置加字段 / 做个设置面板 / 生成 configen 配置 / 改 manifest / 把 schema 加到 manifest”时使用。
---

# Configuring Configen

把用户的配置需求落成 configen 能直接加载的 `schema` + `manifest`，并用 CLI 验证通过。
**默认不打开 GUI**；验收走 `validate` / `doctor` / `dump`；只要 schema 里有 `show_when`，
就必须再跑一个最小 `configen test` 做行为验证。

## 最短路径

1. **看现场**：找现有 manifest / schema，读清楚再写。
2. **写 schema**：按需求选类型，点号 key 建嵌套，`groups` 分组，`show_when` 做依赖。
3. **注册 manifest**：追加 `schemas[]` 条目，保留原有内容。
4. **验证**：跑本 skill 的 `scripts/verify-schema.sh <schema> <manifest>`（等价于
   `validate --strict` → `validate <manifest>` → `doctor` → `dump --defaults`）；
   有 `show_when` 时补 cases。需要 output 文件时按 §1 用 `configen set --no-actions` 生成，
   再跑 `check`；别人已有的 output 只 `check`，不要 `set`。
5. **报告**：精确路径 + 启动命令 + 你做的假设。

## 先判断改哪里

| 用户的需求 | 落点 |
|---|---|
| 给新应用做设置面板 / 从零生成 | 新建 schema，再往 manifest 追加一条 |
| 给已有面板加字段、改默认值、改分组 | 先通过 manifest 找到对应 schema，在原文件上改；不要新建第二个 schema |
| 再加一个独立面板 | 新建 schema + manifest 追加条目；不要把新面板的字段塞进旧 schema |
| 改工作区级标题 / 主题 / 字体 / 语言 / 日志 | manifest 顶层（`title` / `theme` / `font` / `ui` / `repaint_interval_ms` / `log`）；`ui.language` 和 `log` 只在 manifest 生效；`font` / `ui` 整段接管 |
| 只改某个面板的标题 / 主题 / 窗口 | 该 schema 的 `title` / `theme` / `window` |
| 改某个面板的输出路径 / 保存方式 | 该 schema 的 `output` |
| 只做演示 / 验收 | 临时目录 + 隔离 HOME，见 §0 |
| 从现有 JSON/TOML 反推 | `configen init`，仅当用户明确要求 |

能自己查到的事（现有 manifest/schema、CLI 行为、字段类型）不要问；直接生成，最后在报告里列假设。只有三类问题先问：`output.path` 指向哪个外部程序的真实配置、是否覆盖已存在的文件、action 具体要执行什么命令。

## 0. 先确认现场

```bash
if [ -n "${CONFIGEN:-}" ]; then
  C=$CONFIGEN
elif [ -x ./target/debug/configen ]; then
  C="$PWD/target/debug/configen"
else
  C=configen
fi
"$C" version || { echo "选定的 configen 不可用：$C" >&2; exit 2; }
```

选哪个二进制（按优先级）：

1. `$CONFIGEN`（显式指定，最优先；可以是绝对路径）。
2. 当前在 configen 仓库根目录，且 `./target/debug/configen` 存在 → 用它；不存在就先
   `cargo build`。
3. 否则用 PATH 上的 `configen`。
4. 都没有 → 在仓库根 `cargo build`；仍失败就报告用户，不要猜路径。

自动选择（没设 `CONFIGEN`）时版本不一致，以仓库源码为准（先 build 再用 debug 二进制）；
显式设了 `CONFIGEN` 就尊重它，不要静默替换。下面命令里的 `configen` 都按这个规则替换；
§1、§4 用 `$C` 变量统一代替。每次新开 shell 都先重设 `$C`、隔离用的 `HOME` 和 cwd
（工具调用之间 shell 状态不保留）。**验证和启动用同一个二进制**，不要验证用 debug、
启动却写 PATH 上的旧版。

自动选择只看当前目录的 `./target/debug/configen`：按下面 §0 隔离 `cd` 到空目录后它不存在，
忘设 `CONFIGEN` 会静默落到 PATH 上的 `configen`（实测可能是 0.48.0）——隔离前缀里必须
把 `CONFIGEN` 写成仓库 debug 二进制的绝对路径。`verify-schema.sh` 会从脚本自己的路径回溯
仓库根，不设 `CONFIGEN` 也对；手动敲的 `$C` 没有这层回溯。

按 4 级查找现有 manifest，**先读再写**：

1. `$CONFIGEN_MANIFEST`
2. `./manifest.json` → `./manifest.toml`
3. 可执行文件同目录
4. `~/configen/manifest.json` → `~/configen/manifest.toml`

同一目录下 `.json` 优先于 `.toml`。**已有 manifest 时只追加，不要新建另一种扩展名的
同名文件去盖住它**：例如已有 `~/configen/manifest.toml`，再新建 `manifest.json`，原来
注册的所有 schema 会全部消失（JSON 优先）。

如果只是验收/试手而不是真要给用户落配置，先隔离：

- 换到一个空目录再跑，避免当前目录的 `manifest.json` / `manifest.toml` 抢先命中
  （cwd 查找优先于 HOME，单靠 HOME 盖不住它）。
- 在**子 shell** 里 `export HOME=/tmp/<name>/home`，再用 `"$HOME/configen/..."` 传路径。
  不要写 `HOME=/tmp/x <cmd> ~/...`——`~` 在父 shell 就展开了，仍指向真实 HOME；
  临时 HOME 不会作用到同一行的参数。
- 要指定 manifest：`configen edit --manifest <path>` 用参数；`doctor` / `validate` /
  `dump` 没有 `--manifest`，用 `CONFIGEN_MANIFEST=<path>`。
- 用了隔离 HOME，报告里的启动命令也必须用同样的子 shell，并明确说这是演示产物；
  不要把临时产物说成用户真实配置。

每条命令都重新带这个前缀（不要依赖上一次 Bash 调用的 `export` / `cd`）：

```bash
( export HOME=/tmp/<name>/home
  export CONFIGEN=/abs/path/configen   # 必填绝对路径；隔离后 cwd 找不到 ./target/debug/configen
  cd /tmp/<name>/work || exit 1
  mkdir -p "$HOME/configen"
  "$CONFIGEN" <command> ... )
```

`set`、`check`、`doctor`、`edit` 都会读/写 output，必须带这个前缀；`validate` / `dump` /
`test` 不写 output，但用同一个前缀能避免 cwd 里的 manifest 抢先命中。

否则会读到真实 `~/configen/` 里的 manifest，并可能把产物写进用户的真实配置目录。

如果用户要改的是已有字段，先找到对应 schema 并 Read；只改用户点名的部分，保留其他键、
注释和顺序。想快速看全量字段/类型/默认值时，跑 `configen keys <schema>`（比 `dump` 更
直接，不读也不写 output）。已有 schema 是 TOML 就保持 TOML；新建默认 JSON，两者字段完全相同。

## 1. 默认产物

用户没指定路径时：

| 产物 | 默认路径 | 说明 |
|---|---|---|
| schema | `~/configen/<slug>.schema.json` | 新建；`<slug>` 用 `[a-z0-9-]` |
| output | `~/configen/<slug>.output.json` | 写进 `output.path`；首次保存或 `configen set` 时创建 |
| manifest | 按 §0 找到的现有文件；没有才新建 `~/configen/manifest.json` | 新文件用 `{"version":1,"schemas":[]}` |

目录不存在就先 `mkdir -p "$HOME/configen"`。

**要不要真的写 output？**

- 新路径 / 演示 / 用户明确要文件：先 `"$C" set <schema> --no-actions --dry-run` 预览，
  再 `"$C" set <schema> --no-actions` 生成默认值；随后跑 `check`。
- 隔离验收时，`set` / `check` 都必须带隔离的 `HOME`（先 `export HOME=...`，或
  `HOME=/tmp/<name>/home "$C" ...`）；`~` 是按进程的 HOME 展开的，忘了就会读写真实
  `~/configen/`。
- `set` 会把隐藏字段的默认值也写进 output（隐藏只是 UI 不显示，不是不落盘）；不想写
  隐藏字段就别用 `set`，等用户首次保存生成。
- 已存在的真实配置：不要 `set`——它会把 schema 未声明的键丢掉；只跑 `check` 报告差异。
- output 指向外部程序的真实配置：先问用户是否允许写入；默认不动。

如果这是给某个已有 app 的配置，**优先用 app 真实读取的路径**作为 `output.path`，不要
默认写到 `~/configen/`。用户没给路径、又明显是给外部程序用时，先问一句目标路径；
只是做演示/试验则用默认路径并说明。

不要覆盖已存在的 schema / manifest。文件名或 `id` 冲突就换一个 slug，不要悄悄重写。

## 2. 写 schema

### 2.1 骨架

```json
{
  "title": "示例应用配置",
  "output": {
    "format": "json",
    "path": "~/configen/example.output.json",
    "create_parents": true,
    "save_mode": "auto"
  },
  "configs": [],
  "groups": []
}
```

顶层只写需要的段。`title` / `output` / `configs` / `groups` 是常用组合；`theme`、
`window`、`ui`、`font`、`actions`、`profiles`、`recipes`、`extends`、`post_save` 等
用户明确提到再加。**`log` 只放 manifest，schema 里写不会被读取。**

`output` 关键字段：

| 字段 | 默认 | 说明 |
|---|---|---|
| `path` | 必填 | 绝对路径 / 相对 schema 目录 / `~/...` |
| `format` | `json` | `json` / `toml`；路径以 `.toml` 结尾时显式写 `toml` |
| `create_parents` | `true` | 写入前创建缺失父目录 |
| `save_mode` | `auto` | `auto` / `manual` / `on_blur` |
| `auto_save_interval_ms` | `150` | 仅 auto 模式，范围 `1..=60000` |
| `reload_policy` | `none` | 需要跟随外部修改时写 `on_change` |
| `history` | `false` | 需要备份旧 output 时再开 |

### 2.2 12 种字段类型

`configs[]` / `groups[].items[]` 的每一项至少要有 `key`、`label`、`type`、`default`。

| `type` | `default` 写法 | 关键额外字段 | 什么时候用 |
|---|---|---|---|
| `boolean` | `true` / `false` | `bool_widget: "switch"` 可换开关 | 开关 |
| `string_enum` | `"info"` | `options` 必填且 `default` 必须在其中；`option_values` 可做 label→落盘值映射 | 只能选一个 |
| `integer` | `8080` | `min` / `max` / `step`；`number_widget` / `format` | 端口、数量、毫秒 |
| `number` | `1.5` | 同上 | 小数、比例 |
| `string` | `""` | `multiline_rows`、`secret`、`monospace`、`pattern`、`placeholder` | 文本、密码、模板 |
| `color` | `"#4A90E2"` | `alpha: true` 时落盘 `#RRGGBBAA` | 颜色 |
| `path` | `"~/x"` | `path_kind`: `file` / `directory` / `save_file`；`path_filter` | 文件/目录选择 |
| `multi_enum` | `["a","b"]` | `options` 必填，`default` 必须是其子集；`choices_style: "radio"` | 多选 |
| `string_list` | `["a","b"]` | `path_kind`、`monospace` | 任意字符串列表 |
| `key_value` | `{"LANG":"zh_CN.UTF-8"}` | 键和值都必须是字符串；键非空、不重复 | 环境变量、额外参数 |
| `combo` | `"Asia/Shanghai"` | `options` 只是建议，可自由输入 | 可自定义的下拉 |
| `date` | `"2027-12-31"` | 严格 `YYYY-MM-DD`，必须是真实日期 | 到期日 |

按需求选型：

| 需求 | 写法 |
|---|---|
| 开关 | `boolean`（`bool_widget: "switch"` 换开关样式） |
| 固定选项单选 | `string_enum` + `options` |
| 可自由输入的下拉 | `combo` + `options`（仅作建议） |
| 多选 | `multi_enum` + `options` |
| 端口 / 超时 / 数量 | `integer` + `min` / `max` / `step` |
| 小数 / 比例 | `number` + `min` / `max` |
| 普通文本 / 模板 | `string`（多行加 `multiline_rows`） |
| 密码 / Token | `string` + `secret: true`（只掩码显示，落盘仍是明文） |
| 文件 / 目录 / 另存为 | `path` + `path_kind` |
| 一组字符串 / 路径 | `string_list`（路径列表加 `path_kind`） |
| 环境变量 / 键值对 | `key_value` |
| 颜色 | `color`（带透明度加 `alpha: true`） |
| 日期 | `date`（`YYYY-MM-DD`） |

### 2.3 key 的点号路径

`key` 里的 `.` 会被解释成 JSON 层级：

```json
{"key": "server.host", "label": "地址", "type": "string", "default": "127.0.0.1"}
```

落盘为：

```json
{"server": {"host": "127.0.0.1"}}
```

硬规则（违反会让整个 schema 非法并回退内置默认）：

- 完整路径不能重复；
- 不能同时声明叶子与对象：`server` + `server.host` 非法；
- 不能有空路径段：`.host`、`server.`、`server..host` 非法；
- 兄弟字段可以共享父对象：`server.host` + `server.port` 合法；
- `configs` 与 `groups[].items` 里的 key 属于同一命名空间，不要重复声明。

### 2.4 groups

```json
{
  "groups": [
    {
      "key": "server",
      "label": "服务器连接",
      "description": "客户端与服务器之间的网络设置",
      "default_open": true,
      "collapsible": true,
      "items": [
        {"key": "host", "label": "地址", "type": "string", "default": "127.0.0.1"},
        {"key": "port", "label": "端口", "type": "integer", "default": 8080, "min": 1, "max": 65535}
      ]
    }
  ]
}
```

- `key` / `label` 必填；组 key 不是配置 key，但也不要和某个配置 key 同名，避免混淆。
- 组只是 UI 容器，**不会给组内 key 加前缀**：落盘要顶层 `host` 就写 `host`，要嵌套
  `server.host` 才写 `server.host`。不要因为归到了 `server` 组就自动补前缀。
- 只在一个地方声明：放进 `groups[].items`，**或**放顶层 `configs` 并加
  `"group": "<组 key>"`；两边都写会以组内为准，多余的那份被忽略。
- **什么时候用组级 `show_when`**：只有“整组依赖组外开关”时才给组加。控制键在本组内时
  不要加组级 `show_when`——组被隐藏时开关自己也被藏掉，用户永远打不开。例如 TLS 组里的
  `cert_path` 依赖同组 `enable_tls`，只给 `cert_path` 加字段级 `show_when`，不要给 TLS
  组加。交付默认是 `groups[].items` + 字段级条件；组级条件只负责整组显隐。
- **组级 `show_when` / `hidden` 与 `configen test`**：截至 0.50.1，test 只对顶层
  `configs` 里带 `"group"` 的条目应用组条件；直接写在 `groups[].items` 里的条目不会被
  组条件隐藏。把条目搬到顶层 `configs` + `"group"` 能让 test 通过，但 GUI 里它会被当成
  orphan（未出现在任何 `groups[].items`）：legacy 布局追加在所有 group 之后，
  source-order 布局按顶层位置渲染——**不会出现在组卡片内**。所以这个写法只适合临时
  test 副本，不适合交付 schema。
- 既要视觉分组、又要 test 覆盖组条件：条目留在 `groups[].items`，给每个条目加与组
  条件相同的字段级 `show_when`（组级条件仍负责整组隐藏）。这样 GUI 正常分组，test
  也能验证条目显隐；代价是条件写了两遍。组级 `hidden` 同理：给条目加 `hidden: true`。
- 顶层 `configs` 与 `groups` 按源文件中的相对顺序渲染。父开关要放在依赖它的 group
  之前（JSON 里把 `configs` 数组写在 `groups` 前面，或把开关放进同一个 group）。

如果只想为组级条件做行为验证，可以建一个临时 test 副本用这个写法：

```json
{
  "configs": [
    {"key": "enable_advanced", "label": "启用高级选项", "type": "boolean", "default": false},
    {"key": "timeout_ms", "label": "超时(毫秒)", "type": "integer", "default": 5000, "group": "advanced"}
  ],
  "groups": [
    {"key": "advanced", "label": "高级", "show_when": {"key": "enable_advanced", "equals": true}, "items": []}
  ]
}
```

这个副本只用来跑 test，不要作为交付 schema；交付用 `groups[].items` + 字段级条件。

### 2.5 条件显示 show_when

```json
{"key": "enable_advanced", "equals": true}
```

```json
{"all": [{"key": "mode", "equals": "advanced"}, {"key": "env", "equals": "dev"}]}
```

```json
{"any": [{"key": "env", "equals": "dev"}, {"key": "env", "equals": "staging"}]}
```

- `equals` 支持任意 JSON 值；严格值匹配，数字按数值比（`1` 等于 `1.0`）。
- **`equals` 的类型必须和字段值一致**：boolean 字段写 `true`，不是 `"true"`；integer
  写 `1`，不是 `"1"`。写错时条件永远不成立、字段永远不显示，而 `validate` 只检查
  引用的 key 是否存在，查不出类型问题——所以有 `show_when` 就必须按 §4 跑 `test`。
- 字段用了 `option_values` 时，`equals` 要写**落盘值**（如 `"advanced"`），不是界面
  label（如 `"高级"`）；写 label 同样会让条件永远不成立。schema 的 `default` 仍写 label；
  `dump --defaults` / `configen keys` / cases 的 `set` 用的是映射后的落盘值，别以为 dump
  错了。
- 状态里不存在的 key 视为 `null`，只有 `equals: null` 才匹配。
- `hidden: true` 永远不显示；`hidden: false` + `show_when` 不满足则不显示。
- 隐藏期间 state 里的值仍保留，切换可见性不会重置。
- 指向不存在的 key 不会报错，只会让字段永远不显示；`validate` 会告警，务必用
  `--strict` 跑一遍。
- group 也支持同样的 `show_when`，条件不满足时整组消失；但控制键在本组内时不要加组级
  条件（会把开关一起藏掉），只给联动字段加字段级条件。注意 §2.4 的 test 限制：直接
  写在 `groups[].items` 的条目不会被组条件隐藏；既要 GUI 分组又要 test 覆盖，就给组内
  每个条目加同样的字段级 `show_when`，别把条目搬到顶层（会跑出组卡片）。

### 2.6 约束与提示

- `min` / `max` / `step` 只对 `integer` / `number` 生效；`default` 越界会被 clamp。
- `pattern` 只对 `string` 生效，是**子串匹配**；要整串匹配写 `^...$`。空串不校验，
  不匹配只标红、不阻断保存；正则本身写错会让该字段被丢弃。
- `placeholder` 只对 `string` / `path` / `string_list` / `combo` / `key_value` 生效。
- `secret` 只对 `string` 生效；它只做界面掩码，output 里仍是明文——不要让用户把真实
  密钥写进 `default`，报告里提醒一句。
- `alpha` 只对 `color` 生效；`options` 只对 `string_enum` / `multi_enum`（`combo`
  可选）；`option_values` 只对 `string_enum`。
- `text_width` 是像素；`multiline_rows` 只对 `string` 的多行分支生效。
- 常用展示字段：`description`（字段说明）、`placeholder`、`prefix` / `suffix`、
  `text_width`、`monospace`、`divider`。没有明确需求时保持默认，别堆样式。

### 2.7 主题、色彩与 UI

用户没明确要求主题、配色或控件风格时，保持默认：不写 `theme`、`font`、`window`、
`spacing_scale`、`motion`，也别加 `accent` / `background` / `preset`。要改时，完整字段表
和取值在 `reference.md` §12，视觉规范原文是 `docs/style-guide.md`。在报告里说明这是推断。

- **落点与覆盖**：`theme` / `font` / `ui` / `repaint_interval_ms` 写 manifest 顶层会作用于所有
  session，优先级 manifest > schema；`font` / `ui` 是整段接管，不逐字段合并。`ui.language`
  只认 manifest 的 `[ui]`。`spacing_scale` / `motion` 只能写 schema 顶层。
- **`theme`**：`light`（默认）/ `dark` / `night`，只有后两个是深色。其他字符串（含 `Dark`）
  按浅色并 warning。它同时决定窗口标题栏，不跟随系统外观。
- **颜色值**：`#RGB` / `#RRGGBB` / 无 `#` hex，或 `red` `green` `blue` `yellow` `orange`
  `purple` `gray`（也认 `grey`）`black` `white`（大小写不敏感）。`green` / `yellow` /
  `orange` 当文字太浅，写 `color` 会报对比度；`black` / `white` 只在一个主题成立。
  `#RRGGBBAA` 只对 `type:"color"` 的 `alpha:true` 有意义。
- **对比度**：用户 hex 不会随主题反相。不写文字色就跟着主题走；`validate` 对浅色 `#F8F8F8`
  和深色 `#1B1B1B` 两个面板都按 3:1 查（有字段自己的 `background` 就用那个底，
  `preset:"accented"` 用 `#FFFAEC`）。装饰色只在和面板 ≤1:1 时才报。推荐 ≥4.5:1。
- **文字样式**：`size`（pt，默认 13）、`color`、`emphasis`（normal/strong/weak）、`tooltip`；
  还有 `description_*`、`prefix_*`、`suffix_*` 三组颜色+字号和 `multiline_label`。
- **容器样式**：`background`、`border_color` + `border_width`（要成对，≤0 无边框）、`radius`、
  `padding`（[左,右,上,下]）、`margin`（[上,下]）；`accent` + `accent_width`（默认 4.0）+
  `accent_position`（left/right/top/bottom）；`align`（left/center/right）、`width`（fill/auto）、
  `hover_background` / `hover_border_color`、`divider` / `divider_style` / `divider_width` /
  `divider_color`、`actions_align`（right 默认）/ left。
- **`preset`**：9 种 `card` / `flat` / `underlined` / `bordered` / `minimal` / `ghost` / `pill` /
  `outlined` / `accented`，字段的显式同名属性覆盖 preset，非法值忽略。组只支持
  `background` / `border_color` / `border_width` / `radius` / `padding` / `margin` / `width` /
  `preset` / `accent` / `accent_width`（没有 `align` / `hover_*` / `disabled`）。
- **`ui`**：布尔默认全 false：`hide_schema_path`、`hide_output_path`、`hide_menu_bar`、
  `hide_tab_bar`、`show_modified_marker`（true 才在改动 label 后加 `*`）、`remember_ui_state`；
  `hide_open_button` / `hide_show_in_finder_button` 已废弃（warning）。`language` 只写 manifest：
  `zh` / `en`（带地区码也行，不区分大小写）。`hide_menu_bar:true` 仍可用快捷键；
  `hide_tab_bar` 只在 manifest 多 session 有 tab 条时有用；`remember_ui_state:true` 把
  滚动/折叠/缩放记到 `~/Library/Application Support/Configen/app.ron`，但 schema 写了
  `window` 段时窗口几何归 schema。
- **`font`**：`family`（逗号 fallback 链，`sans-serif` 放最后）、`style`（normal/italic/
  oblique；**写错是解析失败**）、`weight`（100..=900）、`path`（.ttf/.otf 绝对路径，优先于
  family）、`default_size`、`default_color`、`face`。优先级 manifest.font > 首个 active
  session 的 schema.font > egui 内置；manifest 有 font 时无视所有 schema 的 font。
- **`window`**：`width` 560 / `height` 460 / `min_width` 200 / `min_height` 150 /
  `resizable` true / `always_on_top` false / `position` center / `x` `y` null。`width` 在
  320–8000，`min_width` 在 200..=width（高度同）。写任意一个字段，整段窗口几何就归 schema
  （不再读 `remember_ui_state` 的上次窗口尺寸）；`position` 合法时压过 `x`/`y`，拼错则整句无效。
  合法 `position`：topleft/left/bottomleft/top/center/centre/bottom/topright/right/bottomright。
- **`spacing_scale`**：`xs` 2 / `sm` 4 / `md` 8 / `lg` 12 / `xl` 16。显式 padding/margin >
  spacing_scale 推导 > preset 默认；它会整组替换 preset 自带 padding，不会保留原比例。
  不写就是未配置（不等于 md），非法值也按未配置。
- **`motion`**：`hover_ms`（默认 0）、`focus_ms`（0）、`transition_ms`（不写＝保留 egui 0.2s，
  要瞬切写 0）、`easing`（linear/ease_in/ease_out/ease_in_out/cubic）。hover 要有
  `hover_background` / `hover_border_color` 且 hover_ms>0 才生效；easing 不作用于 transition。
- **`repaint_interval_ms`**：0 或缺省禁用，1..=3600000 每 N ms 刷新，超过则回退禁用。

## 3. 注册 manifest

用户明确只要 schema、不要 manifest 时跳过本节：`configen edit <schema>` 可以直接打开，
验证用 `validate --strict` + `dump`（+ `test`），不必为了验证造 manifest。

新 manifest（JSON）：

```json
{
  "version": 1,
  "schemas": [
    {
      "id": "example",
      "name": "示例应用配置",
      "path": "./example.schema.json"
    }
  ],
  "lock_edits": false
}
```

已有 manifest 是 TOML 时，保持 TOML，追加：

```toml
[[schemas]]
id = "example"
name = "示例应用配置"
path = "./example.schema.json"
```

规则：

- `version` 必须是 `1`；`schemas[]` 每项 `id` / `name` / `path`。
- `id` 稳定且唯一，用 `[a-z0-9-]` 的 slug，和 schema 文件名保持一致；`path` 可以用相对
  manifest 所在目录的路径，或 `~/...`。
- 已有 manifest：保留所有原条目、`[ui]` / `[font]` / `[log]` 等段，只追加/更新自己那一条。
- 同一个 schema 已在 manifest 里：更新那条的 `name` / `path`，不要重复添加。
- 不要为了单个 schema 添加 manifest 级 `title` / `theme` / `font` / `ui`——它们是整段
  接管（不逐字段合并），会影响所有 session。`ui.language` 和 `log` 只在 manifest 生效，schema 里写没用。
- `lock_edits: true` 只锁 UI 里的增删入口，不影响直接编辑文件；不要为了写入而改它。

## 4. 验证（必须跑）

一键跑完（推荐）：

```bash
ROOT="$(git rev-parse --show-toplevel 2>/dev/null || true)"
# 不在 git 仓库时 ROOT 为空，把下一行换成你读到的 skill 绝对路径
SKILL_DIR="${CLAUDE_SKILL_DIR:-$ROOT/.agents/skills/configuring-configen}"
VERIFY="$SKILL_DIR/scripts/verify-schema.sh"
if [ ! -x "$VERIFY" ]; then
  echo "找不到 $VERIFY；脚本就在本 SKILL.md 同目录的 scripts/ 下" >&2
  exit 2
fi

"$VERIFY" "$HOME/configen/example.schema.json" "$HOME/configen/manifest.json"
# 有 show_when 时补第三个参数；脚本也会自动找同目录的 <slug>.cases.toml
"$VERIFY" "$HOME/configen/example.schema.json" "$HOME/configen/manifest.json" "$HOME/configen/example.cases.toml"
```

脚本真身在本 SKILL.md 同目录的 `scripts/` 下；不在 configen 仓库时不要依赖
`git rev-parse`，直接用你读到的本 SKILL.md 的绝对路径替换 `SKILL_DIR`。脚本自动选二进制
（`CONFIGEN=/path/to/configen` 可覆盖）：先看当前 git 仓库的 `target/debug/configen`，
再从脚本所在目录回溯仓库根找同一文件，最后才用 PATH；逐项打印 `OK` / `FAIL`，最后汇总；
`--no-strict` 用于已有 schema 的历史 warning。下面是它等价的手工命令，排错时用。

先设变量（按实际路径改；`$C` 照 §0 选，别在这里用 `git rev-parse` 重设——隔离 cwd 里它是空的）：

```bash
if [ -n "${CONFIGEN:-}" ]; then
  C=$CONFIGEN
elif [ -x "$PWD/target/debug/configen" ]; then
  C="$PWD/target/debug/configen"
else
  C=configen      # 走 PATH——隔离 cwd 走到这里说明忘设 CONFIGEN 了
fi
S="$HOME/configen/example.schema.json"
M="$HOME/configen/manifest.json"   # 已有 manifest.toml 就改成实际文件
```

必跑：

```bash
"$C" validate --strict "$S"               # 1) schema 零 error 零 warning
"$C" validate "$M"                        # 2) manifest 能加载、path 指得到文件
CONFIGEN_MANIFEST="$M" "$C" doctor "$S"   # 3) 逐行判读，见下
"$C" dump "$S" --defaults                 # 4) 核对默认值与嵌套结构
```

按条件追加：

```bash
# 5) schema 里有 show_when：在 schema 同目录写最小 cases，至少一假一真
"$C" test "$S" --cases "$HOME/configen/example.cases.toml"

# 6) output 已存在：检查旧文件里有没有新 schema 接不住的键/值
"$C" check "$S"

# output 不存在，且是新路径/演示：先预览，再生成默认值，然后 check
"$C" set "$S" --no-actions --dry-run
"$C" set "$S" --no-actions
"$C" check "$S"
```

已存在的真实配置**不要**跑 `set`（它会丢掉 schema 未声明的键）；只 `check`。只有新路径、
演示、或用户明确要你生成 output 时才写。

最小 cases（条件为假 / 为真各一条；点号 key 在 `set` 里要加引号）：

```toml
version = 1

[[case]]
name = "默认隐藏"
expect_hidden = ["timeout_ms"]

[[case]]
name = "开启后可见"
set = { enable_advanced = true }
expect_visible = ["timeout_ms"]
```

判读：

- `validate`: 退出码 `0` 通过 / `1` 有错误（`--strict` 下警告也算）/ `2` 读不到。
- `doctor`: 退出码 `0` 只表示“检查完成”，不表示干净（`2` = schema 读不到或解析失败）。
  `--json` 输出同样信息的单行 JSON。逐行判读：
  - `parse: ok`
  - `manifest:` 必须是你指定的那份——`CONFIGEN_MANIFEST` 指向的文件不存在时会静默
    回落到默认查找，看到别的路径就说明 manifest 写错了
  - `lint: 0 error, 0 warning`
  - `output:` 路径正确；`writable: yes`；已有 output 时 `output parse:` 没有解析错误
  - `actions executable:` 不能是 error（没有 action 时显示 ok / 0 个，属正常）
  - `actions trust:` 只在有 action 时判读
  - `schema:` 的命中方式 / `source` / `timezone` / `version` 是环境信息，异常时再追
- 已有 manifest 如果本来就有历史遗留错误（例如已删除的 `icon` 键），`validate` 会继续
  报它。**只修你这次新增/改动引入的问题**，把既有问题原样报告给用户；不要为了绿而
  删改无关条目，除非用户明确要求清理。
- `dump --defaults` 不读也不写 output，是核对结构最安全的方式。
- `test`: 有 `show_when` 时必须跑，`0 failed` 才算通过。`validate --strict` 只查
  `show_when` 引用的 key 是否存在，**不查 `equals` 的类型**——boolean 字段写成
  `"equals": "true"` 也能通过 validate，但条件永远不成立。cases 只做内存求值，
  不写 output、不启动 GUI；模板见 `reference.md`。
- `check`: 退出码 `0` 没有不生效的键 / `1` 有 / `2` 读不到；有输出就逐条向用户说明。

`configen test` 是 `show_when` 唯一的行为级验证；只要 schema 里有 `show_when`（哪怕只有
一条），就不能省。只有 action 触发条件需要额外覆盖时才加 `expect_actions`。验证阶段不要
启动 GUI，也不要 `make dev-inspect`。

如果 `show_when` 挂在 group 上、条目又写在 `groups[].items` 里，test 会把组内条目当成
可见（截至 0.50.1 的已知限制）。组级条件只用于“整组依赖组外开关”；控制键在组内时不要
给组加条件（会把开关一起藏掉）。不要为了过 test 把交付 schema 改成顶层 `configs` +
`"group"`——那会让条目在 GUI 里跑出组卡片。按 §2.4：条目留在组内，给每个条目加同样的
字段级 `show_when`（test 能验证），或只为测试建临时副本。

## 5. 报告

生成完成后，用这个结构回复：

```
已生成/修改：
- 二进制: /abs/path/target/debug/configen（填 `configen version` 的实际版本）
- schema:  /abs/path/example.schema.json
- output:  /abs/path/example.output.json（首次保存或 configen set 时创建）
- manifest:/abs/path/manifest.toml（新增/更新 id=example）
- cases:   /abs/path/example.cases.toml（有 show_when 时）

验证：
- verify-schema.sh: 全部通过
- validate --strict: OK
- validate manifest: OK
- doctor: parse ok, manifest 命中指定文件, lint 0 error 0 warning, writable yes
- dump --defaults: 3 个顶层键，结构与需求一致
- test: 2 cases, 0 failed（有 show_when 时）
- check: OK（output 已存在时）

启动（与验证同一个二进制）：
  /abs/path/target/debug/configen edit --manifest /abs/path/manifest.toml
  或 CONFIGEN_MANIFEST=/abs/path/manifest.toml /abs/path/target/debug/configen

假设：
- output 路径 / 字段默认值 / 分组方式 …

未做/跳过：
- （例如没有 show_when，未生成 cases；output 不存在，未跑 check）

既有问题：
- （只报告、不修；没有就写“无”）
```

路径写展开后的绝对路径，不要写 `~`。启动命令必须能直接复制执行，且和验证用同一个
二进制；不要写裸 `configen`（PATH 上可能是旧版）。只要 schema、没有 manifest 时省略
manifest 行，启动写 `... edit /abs/path/schema.json`。`configen` 不带参数时会走 4 级查找，
如果当前目录另有 `manifest.json` 就会盖掉你刚改的那份，所以优先显式 `--manifest`。

如果验证时用了隔离 HOME，启动命令必须用同样的子 shell，并明确写“演示产物”：

```bash
( export HOME=/tmp/<name>/home; /abs/path/configen edit --manifest "$HOME/configen/manifest.toml" )
```

不要写 `HOME=/tmp/<name>/home <cmd> ~/...`——`~` 在父 shell 就展开了。

## 常见错误

| 现象 | 原因 / 修法 |
|---|---|
| `... 不会被读取` / `... 只对 ... 生效` | 顶层写错键（如 schema 里的 `log`），或把 `min` / `secret` / `alpha` 用在了不支持的类型上 |
| `show_when` 指向的 key 不存在 | key 拼错；字段会永远不显示，改 key 后用 `--strict` 复验 |
| `validate` 通过但字段永远不显示 | `show_when.equals` 类型写错（boolean 写成 `"true"`）；validate 不查类型，跑 `test` 复验 |
| `default` 类型不匹配 | `integer` 用整数、`number` 用数字、`boolean` 用 bool；不要用字符串 `"8080"` |
| `default` 不在 `options` 中 | `string_enum` 的 default 必须命中 `options`；`multi_enum` 必须是子集 |
| 路径冲突 / 重复声明 | 检查 `server` + `server.host`、重复 key、`.host` / `server.` 空段 |
| `output.format` 与 path 扩展名不一致 | `.toml` 配 `"format": "toml"`，否则 JSON |
| manifest 的 `path` 指不到文件 | 相对路径按 manifest 所在目录解析；检查文件名拼写 |
| `与前面的条目指向同一个 schema 文件` | 同一个 schema 只能注册一次；更新原条目，不要新增重复条目 |
| 新建 `manifest.json` 后原条目消失 | 同目录已有 `manifest.toml`，JSON 优先把它盖住了；改回原文件 |
| `pattern` 明明匹配却不通过 | 它是子串匹配；要整串匹配写 `^...$` |
| 数字字段改了之后依赖它的字段消失 | `show_when` 的 `equals` 和控件类型不一致；数字按数值比，但字符串 `"1"` ≠ 数字 `1` |

## 按需查阅

- 常用字段表、manifest 全部字段、`configen.cases.toml` 模板：`reference.md`
- Action / 保存后命令：`docs/actions.md`
- 主题、色彩与 UI 全表（theme / font / ui / window / spacing_scale / motion、对比度）：`reference.md` §12；原文 `docs/style-guide.md`、`docs/schema.md`
- 多 schema 与 manifest：`docs/manifest.md`
- 从现有 JSON/TOML 配置反推：`configen init <config> -o <schema>`，**只有用户明确说
  “从现有配置反推/改”时才用**；默认从零按需求生成。
