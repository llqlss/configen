# Configen Reference

SKILL.md 的补充材料。字段以本仓库 `docs/` 为准；这里只收录生成配置时最常用的部分。
文中 `configen` 命令都按 SKILL.md §0 选同一个二进制（`$CONFIGEN` → 仓库 debug → PATH）。

## 1. Schema 顶层字段

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `title` | string | `Configen` | 窗口标题；manifest 的 `title` 优先 |
| `theme` | string | `light` | `light` / `dark` / `night`；未知值按浅色 |
| `window` | object | `560 x 460` | 尺寸 / 可缩放 / 置顶 / 启动位置，见 `docs/schema.md` §1.2 |
| `ui` | object | 全部显示 | UI 显隐开关，见 `docs/schema.md` §1.1 |
| `font` | object | 无 | 全局字体，见 `docs/style-guide.md` §40 |
| `output` | object | 无 | 输出路径与保存策略，见下 |
| `configs` | array | `[]` | 顶层配置项，按数组顺序渲染 |
| `groups` | array | `[]` | 分组卡片，见 `docs/style-guide.md` §3 |
| `extends` | string | 无 | 基础 schema 路径；相对当前 schema 目录，支持 `~` |
| `recipes` | table | `{}` | 命名 recipe：`set` / `reset` / `toggle` / `copy` |
| `profiles` | table | `{}` | 命名预设值组，`[profiles.<name>.values]` 覆盖字段 |
| `post_save` | object | 禁用 | 旧式保存后命令；新配置优先用 `actions` |
| `actions` | table | 无 | 统一 Action 表，见 `docs/actions.md` |
| `repaint_interval_ms` | integer | 禁用 | 固定重绘间隔；`0` 或缺省 = 不重绘 |
| `spacing_scale` | table | 无 | `xs` / `sm` / `md` / `lg` / `xl` |
| `motion` | table | 无 | `hover_ms` / `focus_ms` / `transition_ms` / `easing` |

`schema` 里写 `log` 不会被读取；`log` 只在 manifest 生效。

## 2. `output`

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `path` | string | 必填 | 绝对路径 / 相对 schema 目录 / `~/...`；空串使整段 output 无效 |
| `format` | string | `json` | `json` / `toml`；与 `.toml` 路径不匹配时 `validate` 告警 |
| `create_parents` | boolean | `true` | 写入前创建缺失父目录 |
| `save_mode` | string | `auto` | `auto` / `manual` / `on_blur` |
| `auto_save_interval_ms` | integer | `150` | `1..=60000`；越界回退 150 |
| `reload_policy` | string | `none` | `none` / `on_change`；监听外部修改 |
| `history` | boolean | `false` | 写盘前备份到同目录 `.configen-history/` |
| `history_limit` | integer | `20` | `1..=1000`；越界回退 20 |

`on_blur` 只在文本输入上与 `auto` 不同：输入框持续聚焦时不写，失焦时写。
`Cmd/Ctrl+S` 和关窗始终立即写盘。

无 GUI 生成 output：

```bash
configen set <schema> --no-actions --dry-run   # 预览将写入的内容
configen set <schema> --no-actions             # 写入默认值；已有值保留
configen check <schema>                        # 检查不生效的键/值
```

`set` 会把 output 里 schema 未声明的键丢掉，也会把隐藏字段的默认值一并写入（隐藏只是
UI 不显示）；**已存在的真实配置不要跑**，只跑 `check`。只在新路径、演示、或用户明确要求
生成文件时写。隔离验收时 `set` / `check` 都要带隔离的 `HOME`，因为 `~` 是按进程 HOME
展开的。

## 3. 配置项字段

必填：`key`、`label`、`type`、`default`。

| 字段 | 类型 | 说明 |
|---|---|---|
| `options` | string[] | `string_enum` / `multi_enum` 必填；`combo` 仅建议；写错类型会被告警 |
| `option_values` | object | 只对 `string_enum`；label → 落盘值，keys 必须与 `options` 严格相等；schema 的 `default` 写 label，`dump` / `keys` / cases 用落盘值 |
| `text_width` | number | 输入框像素宽度；`string` / `path` / `string_list` / `key_value` 等有效 |
| `multiline_rows` | integer | 只对 `string`；`>0` 用多行编辑器并设默认行数 |
| `actions` | array | 字段旁命令按钮（旧写法），见 `docs/actions.md` |
| `emphasis` | string | `strong` / `normal` / `weak` |
| `accent` / `accent_width` | string / number | 左侧色条 / 宽度 |
| `background` / `border_color` / `border_width` / `radius` | string / string / number / number | 容器样式 |
| `padding` / `margin` | int[4] / int[2] | 行内 [L,R,T,B] / 行外 [T,B] |
| `align` / `width` | string / string | `left`/`center`/`right`；`fill`/`auto` |
| `preset` | string | `card` / `flat` / `underlined` / `bordered` / `minimal` / `ghost` / `pill` / `outlined` / `accented` |
| `description` / `prefix` / `suffix` | string | 辅助说明 / label 前后装饰 |
| `divider` | bool / string | `true` / `"above"` / `"below"` |
| `tooltip` | string | 自定义 hover 文本；空串关闭 |
| `disabled` / `hidden` | bool | 灰显 / 不渲染 |
| `disabled_tooltip` | string | 灰显时的 hover 说明 |
| `group` | string | 归属顶层 `groups[]` 的组 key |
| `min` / `max` / `step` | number | 只对 `number` / `integer`；default 越界会 clamp |
| `placeholder` | string | 只对 `string` / `path` / `string_list` / `combo` / `key_value` |
| `secret` | bool | 只对 `string`；掩码 + 显示/隐藏切换；与 `multiline_rows` 同写时掩码优先 |
| `monospace` | bool | `string` / `string_list` 等宽字体 |
| `pattern` | string | 只对 `string`；子串匹配；空值跳过；非法正则丢弃该字段 |
| `show_when` | object | 条件显示，见下 |

## 4. 类型专有字段

| 类型 | 专有字段 |
|---|---|
| `boolean` | `bool_widget`: `checkbox`（默认） / `switch` |
| `string_enum` | `options`（必填）、`option_values` |
| `integer` / `number` | `number_widget`: `drag`（默认） / `slider` / `stepper`；`format`: `raw` / `hex` / `bytes` / `si_bytes` / `duration_seconds` / `duration_ms` / `percentage` / `seconds` |
| `string` | `multiline_rows`、`secret`、`monospace`、`pattern`、`placeholder` |
| `color` | `alpha`: true 时落盘 `#RRGGBBAA`，否则恒 6 位 `#RRGGBB` |
| `path` | `path_kind`: `file`（默认） / `directory` / `save_file`，别名 `dir`/`folder`/`save`；`path_filter`：逗号分隔扩展名，如 `"json,toml"` |
| `multi_enum` | `options`（必填）、`choices_style`: `dropdown`（默认） / `radio` / `segmented` |
| `string_list` | `path_kind`、`path_filter`、`monospace` |
| `key_value` | 键和值都必须是字符串；键非空、不重复；`placeholder` |
| `combo` | `options` 仅作建议，可自由输入 |
| `date` | 严格 `YYYY-MM-DD`，必须是真实日期 |

## 5. key 的点号路径

- `"server.host"` → `{"server":{"host":...}}`。
- 完整路径不能重复；不能同时有 `server` 和 `server.host`；不能有空段（`.host`、`server.`、`server..host`）。
- 兄弟字段共享父对象合法：`server.host` + `server.port`。
- `configs` 与 `groups[].items` 共用 key 命名空间。
- 冲突会让整个 schema 非法并回退内置默认；`validate` 通常只报第一条冲突，修完一条再跑
  一遍，不要指望一次列全。

## 6. `show_when`

```json
{"key": "enable_advanced", "equals": true}
{"all": [{"key": "mode", "equals": "advanced"}, {"key": "env", "equals": "dev"}]}
{"any": [{"key": "env", "equals": "dev"}, {"key": "env", "equals": "staging"}]}
```

- `equals` 支持任意 JSON 值；严格值匹配；数字按数值比（`1 == 1.0`）。
- 字段用了 `option_values` 时，`equals` 必须写**落盘值**（如 `"advanced"`），不是 UI 上
  看到的 label（如 `"高级"`）；写 label 会让条件永远不成立。schema 的 `default` 写 label，
  但 `dump --defaults` / `configen keys` / cases 的 `set` 用映射后的落盘值。
- `equals` 的类型必须和字段值一致：boolean 写 `true`，不是 `"true"`。`validate` 不查
  类型，只有 `configen test` 能发现。
- 缺失 key 视为 `null`；只有 `equals: null` 匹配。
- `hidden: true` 永远隐藏；`hidden: false` + 不满足 `show_when` 也不显示。
- 隐藏期间 state 值保留，切换可见性不重置。
- group 支持同样的语法；整组隐藏。
- 指向不存在的 key 不会报错，但字段永远不显示；`validate --strict` 会告警。

## 7. groups

```json
{
  "key": "server",
  "label": "服务器连接",
  "description": "客户端与服务器之间的网络设置",
  "default_open": true,
  "collapsible": true,
  "show_when": {"key": "enable_server", "equals": true},
  "items": [
    {"key": "host", "label": "地址", "type": "string", "default": "127.0.0.1"}
  ]
}
```

- `key` / `label` 必填；组 key 不是配置 key。
- 组只是 UI 容器，不会给组内 key 加前缀：要顶层 `host` 就写 `host`，要嵌套才写 `server.host`。
- 只在一个地方声明：`groups[].items` **或** 顶层 `configs` + `"group": "<组 key>"`。
- **`configen test` 的组级可见性**：截至 0.48.0，只对顶层 `configs` 里带 `"group"` 的条目应用
  group 的 `hidden` / `show_when`；直接写在 `groups[].items` 里的条目不会被组条件隐藏。
  把条目搬到顶层能让 test 通过，但 GUI 会把它们当 orphan 渲染在组卡片之外（legacy 在所有
  group 之后，source-order 在源位置）。交付 schema 要视觉分组就留在 `groups[].items`，
  并给每个条目加同样的字段级 `show_when`；顶层写法只用于临时 test 副本。
- 顶层 `configs` 与 `groups` 按源文件相对顺序渲染；父开关必须排在依赖它的 group 之前。
- 其他容器字段：`default_open`、`collapsible`、`hidden`、`empty_message`、`show_when` 及样式字段。

## 8. Manifest

顶层：

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `version` | u32 | `1` | 必须与程序 `MANIFEST_VERSION` 一致，否则启动拒绝 |
| `schemas` | array | `[]` | 条目顺序即 UI 列表顺序 |
| `lock_edits` | bool | `false` | 锁 UI 增删入口；不阻止直接编辑文件 |
| `title` | string | 无 | 工作区标题；优先于 schema.title |
| `theme` | string | 无 | 优先于 schema.theme |
| `repaint_interval_ms` | integer | 无 | 优先于 schema.repaint_interval_ms |
| `font` | object | 无 | 工作区字体覆盖，优先于 schema.font |
| `ui` | object | 无 | 工作区 UI 覆盖；`language` 只在这里生效 |
| `log` | object | 无 | 日志落盘；只在 manifest 生效 |

`schemas[]` 条目：

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 稳定唯一；tab/session 的键，与路径解耦 |
| `name` | string | 侧边栏 / tab 显示名 |
| `path` | string | schema 路径；`~` 展开；相对 manifest 所在目录解析 |

JSON / TOML 等价；同一目录 JSON 优先于 TOML。重复 `id` 在 `validate` 里是 warning（非
strict 仍退出 0）；启动时后出现的条目会被改名。

## 9. `configen.cases.toml` 模板

```toml
version = 1

[[case]]
name = "默认隐藏超时项"
expect_hidden = ["timeout_ms"]

[[case]]
name = "打开开关后可见"
set = { enable_experimental = true, timeout_ms = 5000 }
expect_visible = ["timeout_ms"]
expect_output = { enable_experimental = true, timeout_ms = 5000 }

[[case]]
name = "保存触发部署"
set = { enable_experimental = true }
expect_actions = ["post_save"]
```

- `set` 的 key 必须写成**带引号的完整点号 key**，例如
  `set = { "app.mode" = "advanced" }`。TOML 的嵌套表 `app = { mode = ... }` 和不带引号的
  `app.mode` 都不会被识别，会报 `未知字段 app`。`seed` 指定初始 JSON（相对案例文件）。
- `expect_visible` / `expect_hidden` 断言 `show_when` 求值后的可见 key；`hidden` / `disabled` 算隐藏。
- `expect_output` 默认子集匹配，`--exact` 全量匹配。
- `expect_warnings` / `expect_errors` 断言 lint 结果，字符串是内部标签，例如
  `OutOfRange:<key>`、`WrongType:<key>`、`StepMismatch:<key>`、`PatternMismatch:<key>`；
  失败信息会打印实际集合。
- `expect_actions` 只判定不执行；不写 = 不检查，`[]` = 精确要求一个都不触发。
- `[case.env]` 不写读真实环境；写了就只用该表（空表 = 完全隔离）。
- 运行：`configen test <schema> --cases <cases.toml>`；`--list`、`--filter <子串>`。
- schema 里有 `show_when` 时，cases 是必跑项：至少覆盖条件为假（`expect_hidden`）和
  条件为真（`expect_visible`）各一次。`validate` 不检查 `equals` 的类型，只有这里能发现
  boolean 写成 `"true"` 这类永远不成立的条件。

## 10. 验证与排错

一键验证（`--no-strict` 用于已有 schema 的历史 warning）：

```bash
ROOT="$(git rev-parse --show-toplevel 2>/dev/null || true)"
SKILL_DIR="${CLAUDE_SKILL_DIR:-$ROOT/.agents/skills/configuring-configen}"
"$SKILL_DIR/scripts/verify-schema.sh" <schema> <manifest> [cases.toml]
```

脚本真身在本文件同目录的 `scripts/` 下；不在 configen 仓库时不要依赖 `git rev-parse`，
直接写 skill 的绝对路径。

等价的单项命令（先按 SKILL.md §0 选同一个二进制）：

```bash
if [ -n "${CONFIGEN:-}" ]; then
  C=$CONFIGEN
else
  C="$(git rev-parse --show-toplevel 2>/dev/null)/target/debug/configen"
  [ -x "$C" ] || C=configen
fi
"$C" validate --strict "<schema>"
"$C" validate "<manifest>"
CONFIGEN_MANIFEST="<manifest>" "$C" doctor "<schema>"
"$C" dump "<schema>" --defaults
"$C" keys "<schema>"                         # 快速核对 key / type / default
"$C" test "<schema>" --cases "<cases.toml>"  # schema 里有 show_when 时必跑
"$C" check "<schema>"                        # output 已存在时，检查不生效的键/值
```

`validate` 退出码：`0` 通过 / `1` 有错误（`--strict` 下 warning 也算）/ `2` 读不到。
`doctor` 退出码 `0` 只表示检查完成，仍需逐行读 `parse:`、`manifest:`、`lint:`、
`output:`、`writable:`、`output parse:`、`actions executable:`、`actions trust:`；其余
命中方式 / `source` / `timezone` / `version` 是环境信息。

`validate` 只检查 `show_when` 引用的 key 是否存在，不检查 `equals` 的类型；boolean
字段写成 `"equals": "true"` 也能通过。只要有 `show_when`，就必须用 `configen test`
跑最小 cases（条件为真/假各一次），`0 failed` 才算通过。

常见报错：

| 报错 / 现象 | 修法 |
|---|---|
| `... 不会被读取 —— 这一项上没有这个字段` | 删掉未知键；schema 顶层的 `log` 移到 manifest |
| `... show_when 指向的 key 不存在` | 修正 key；被引用字段必须存在且可见性逻辑正确 |
| `default` 类型不匹配 | `integer` 用整数，`number` 用数字，`boolean` 用 bool |
| `default` 不在 `options` 中 | 改 default 或补 option |
| 路径冲突 / 重复 key | 消除 `server` + `server.host`、重复路径、空段 |
| `output.format` 与扩展名不一致 | `.toml` 配 `"format":"toml"` |
| `path` 指不到 schema | 相对路径按 manifest 所在目录解析 |
| `pattern` 匹配不上 | 子串匹配；整串写 `^...$`；空串不校验 |
| 改了数字后依赖字段消失 | `show_when.equals` 类型与控件值不一致；字符串 `"1"` ≠ 数字 `1` |
| manifest 原有条目突然不见 | 同目录新建了 `manifest.json`，盖住了 `manifest.toml` |

已有 manifest 的历史遗留错误（例如已废弃的 `icon`）不要为了绿而删改；只修本次引入的问题，
并把既有问题原样报告。

## 11. 按需能力

- `actions` / `post_save`：见 `docs/actions.md`。用户提到“保存后执行命令 / 按钮跑脚本 /
  文件存在才启用”时再生成。
- `profiles` / `recipes`：见 `docs/schema.md` 与 `docs/actions.md`。用户提到“预设 / 一键切换 /
  批量改值”时再生成。
- `extends`：基础 schema 复用；子 schema 的 configs/groups/profiles/recipes 按 key 覆盖。
- 视觉样式：`preset`、`accent`、`background`、`spacing_scale`、`motion` 见
  `docs/style-guide.md`；没有明确审美要求时用默认样式，不要自行发明配色。
- 从现有 JSON/TOML 反推：`configen init <config> -o <schema>`。只在用户明确说“从现有配置
  反推 / 在现有配置上改”时使用；默认从零生成。
