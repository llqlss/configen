---
name: configuring-configen
description: Use when the user wants to create or change Configen configuration files — add or modify settings fields, build a settings panel, generate or edit schema.json / manifest.json, or register a schema in a manifest. 用户说“给某个配置加字段 / 做个设置面板 / 生成 configen 配置 / 改 manifest / 把 schema 加到 manifest”时使用。
---

# Configuring Configen

把用户的配置需求落成 configen 能直接加载的 `schema` + `manifest`，并用 CLI 验证通过。
**默认不打开 GUI**；验收走 `validate` / `doctor` / `dump`；只要 schema 里有 `show_when`，
就必须再跑一个最小 `configen test` 做行为验证。

## 最短路径

1. **看现场**：找现有 manifest / schema，读清楚再写。
2. **写 schema**：按需求选类型，点号 key 建嵌套，`groups` 分组，`show_when` 做依赖。
3. **注册 manifest**：追加 `schemas[]` 条目，保留原有内容。
4. **验证**：`validate --strict` → `validate <manifest>` → `doctor` → `dump --defaults`；
   有 `show_when` 时加 `test`。
5. **报告**：精确路径 + 启动命令 + 你做的假设。

## 0. 先确认现场

```bash
command -v configen && configen version
```

选哪个二进制（按优先级）：

1. 当前在 configen 仓库内，且 `./target/debug/configen` 存在 → 用它；不存在就先
   `cargo build`。
2. 否则用 PATH 上的 `configen`。

两者版本不一致时，以仓库源码为准（先 build 再用 debug 二进制）。下面命令里的
`configen` 都按这个规则替换。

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
- 给命令加 `HOME=/tmp/<name>/home`，让 `~/configen/` 落到临时目录。
- 要指定 manifest：`configen edit --manifest <path>` 用参数；`doctor` / `validate` /
  `dump` 没有 `--manifest`，用 `CONFIGEN_MANIFEST=<path>`。

否则会读到真实 `~/configen/` 里的 manifest，并可能把产物写进用户的真实配置目录。

如果用户要改的是已有字段，先找到对应 schema 并 Read；只改用户点名的部分，保留其他键、
注释和顺序。想快速看全量字段/类型/默认值时，跑 `configen keys <schema>`（比 `dump` 更
直接，不读也不写 output）。

## 1. 默认产物

用户没指定路径时：

| 产物 | 默认路径 | 说明 |
|---|---|---|
| schema | `~/configen/<slug>.schema.json` | 新建；`<slug>` 用 `[a-z0-9-]` |
| output | `~/configen/<slug>.output.json` | 写进 `output.path`；首次保存时由 configen 创建 |
| manifest | 已有则沿用；没有才新建 `~/configen/manifest.json` | 新文件用 `{"version":1,"schemas":[]}` |

目录不存在就先 `mkdir -p ~/configen`。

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

选型口诀：能枚举就用 `string_enum`（强制）或 `combo`（建议）；数值用
`integer`/`number` 并配 `min`/`max`；密码用 `string` + `secret: true`；路径用
`path`；一组同类字符串用 `string_list`；键值对用 `key_value`。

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
- **组级 `show_when` / `hidden` 与 `configen test`**：0.47.0 的 test 只对顶层 `configs`
  里带 `"group"` 的条目应用组条件；直接写在 `groups[].items` 里的条目不会被组条件隐藏。
  需要行为验证时，把条目放顶层 `configs` 并加 `"group": "<组 key>"`（`groups[]` 里保留
  组定义，`items` 写空数组）。纯 GUI 使用两种写法效果一致。
- 顶层 `configs` 与 `groups` 按源文件中的相对顺序渲染。父开关要放在依赖它的 group
  之前（JSON 里把 `configs` 数组写在 `groups` 前面，或把开关放进同一个 group）。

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
  label（如 `"高级"`）；写 label 同样会让条件永远不成立。
- 状态里不存在的 key 视为 `null`，只有 `equals: null` 才匹配。
- `hidden: true` 永远不显示；`hidden: false` + `show_when` 不满足则不显示。
- 隐藏期间 state 里的值仍保留，切换可见性不会重置。
- 指向不存在的 key 不会报错，只会让字段永远不显示；`validate` 会告警，务必用
  `--strict` 跑一遍。
- group 也支持同样的 `show_when`，条件不满足时整组消失。注意 §2.4 的 test 限制：组内
  条目要能被 test 正确隐藏，得用顶层 `configs` + `group` 的写法。

### 2.6 约束与提示

- `min` / `max` / `step` 只对 `integer` / `number` 生效；`default` 越界会被 clamp。
- `pattern` 只对 `string` 生效，是**子串匹配**；要整串匹配写 `^...$`。空串不校验，
  不匹配只标红、不阻断保存；正则本身写错会让该字段被丢弃。
- `placeholder` 只对 `string` / `path` / `string_list` / `combo` / `key_value` 生效。
- `secret` 只对 `string` 生效；`alpha` 只对 `color` 生效；`options` 只对
  `string_enum` / `multi_enum`（`combo` 可选）；`option_values` 只对 `string_enum`。
- `text_width` 是像素；`multiline_rows` 只对 `string` 的多行分支生效。
- 颜色支持 `#RGB` / `#RRGGBB` / 无 `#` hex，以及 `red` / `green` / `blue` /
  `yellow` / `orange` / `purple` / `gray` / `black` / `white`。

## 3. 注册 manifest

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
- `id` 稳定且唯一；`path` 可以用相对 manifest 所在目录的路径，或 `~/...`。
- 已有 manifest：保留所有原条目、`[ui]` / `[font]` / `[log]` 等段，只追加/更新自己那一条。
- 同一个 schema 已在 manifest 里：更新那条的 `name` / `path`，不要重复添加。
- 不要为了单个 schema 添加 manifest 级 `title` / `theme` / `font` / `ui`——它们是整段
  覆盖，会影响所有 session。`ui.language` 和 `log` 只在 manifest 生效，schema 里写没用。
- `lock_edits: true` 只锁 UI 里的增删入口，不影响直接编辑文件；不要为了写入而改它。

## 4. 验证（必须跑）

用实际会加载的那份 manifest。设 `M=~/configen/manifest.toml`（或你的实际路径）：

```bash
# 1) 新 schema 必须零 error 零 warning
configen validate --strict ~/configen/example.schema.json

# 2) manifest 能否加载、path 是否指得到文件
configen validate "$M"

# 3) 让 doctor 读你刚改的那份 manifest（否则它会走默认查找）
CONFIGEN_MANIFEST="$M" configen doctor ~/configen/example.schema.json

# 4) 只看默认值，确认嵌套结构和类型与需求一致
configen dump ~/configen/example.schema.json --defaults

# 5) 只要 schema 里有 show_when，就在 schema 同目录写最小 cases 并跑行为验证
#    至少两个 case：条件为假 expect_hidden、条件为真 expect_visible
configen test ~/configen/example.schema.json --cases ~/configen/example.cases.toml

# 6) output 已存在时，检查旧文件里有没有新 schema 接不住的键/值
configen check ~/configen/example.schema.json
```

判读：

- `validate`: 退出码 `0` 通过 / `1` 有错误（`--strict` 下警告也算）/ `2` 读不到。
- `doctor`: 退出码 `0` 只表示“检查完成”，不表示干净。逐行判读：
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
可见（0.47.0 的已知限制）；先按 §2.4 把条目改成顶层 `configs` + `"group"` 再跑，否则
`expect_hidden` 会误报。

## 5. 报告

生成完成后，用这个结构回复：

```
已生成/修改：
- schema:  /Users/.../example.schema.json
- output:  /Users/.../example.output.json（首次保存时创建）
- manifest:/Users/.../manifest.toml（新增 id=example）
- cases:   /Users/.../example.cases.toml（有 show_when 时）

验证：
- validate --strict: OK
- validate manifest: OK
- doctor: parse ok, lint 0 error 0 warning, writable yes
- dump --defaults: 3 个顶层键，结构与需求一致
- test: 2 cases, 0 failed（有 show_when 时）

启动：
  configen edit --manifest /Users/.../manifest.toml
  或 CONFIGEN_MANIFEST=/Users/.../manifest.toml configen

假设：
- output 路径 / 字段默认值 / 分组方式 …
```

启动命令必须能直接复制执行；`configen` 不带参数时会走 4 级查找，如果当前目录另有
`manifest.json` 就会盖掉你刚改的那份，所以报告里优先给显式 `--manifest` 的写法。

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
- 视觉样式（颜色、间距、preset、动画）：`docs/style-guide.md`
- 多 schema 与 manifest：`docs/manifest.md`
- 从现有 JSON/TOML 配置反推：`configen init <config> -o <schema>`，**只有用户明确说
  “从现有配置反推/改”时才用**；默认从零按需求生成。
