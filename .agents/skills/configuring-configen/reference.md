# Configen Reference

SKILL.md 的补充材料。字段以本仓库 `docs/` 为准；生成配置时最常用的部分在 §1–§10，主题、色彩与 UI 全表在 §12。
文中 `configen` 命令都按 SKILL.md §0 选同一个二进制（`$CONFIGEN` → 仓库 debug → PATH）。

## 1. Schema 顶层字段

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `title` | string | `Configen` | 窗口标题；manifest 的 `title` 优先 |
| `theme` | string | `light` | `light` / `dark` / `night`；未知值按浅色（详见 §12.1） |
| `window` | object | `560 x 460` | 尺寸 / 可缩放 / 置顶 / 启动位置（详见 §12.3） |
| `ui` | object | 全部显示 | UI 显隐开关（详见 §12.2） |
| `font` | object | 无 | 全局字体（详见 §12.4） |
| `output` | object | 无 | 输出路径与保存策略，见下 |
| `configs` | array | `[]` | 顶层配置项，按数组顺序渲染 |
| `groups` | array | `[]` | 分组卡片，见 `docs/style-guide.md` §3 |
| `extends` | string | 无 | 基础 schema 路径；相对当前 schema 目录，支持 `~` |
| `recipes` | table | `{}` | 命名 recipe：`set` / `reset` / `toggle` / `copy` |
| `profiles` | table | `{}` | 命名预设值组，`[profiles.<name>.values]` 覆盖字段 |
| `post_save` | object | 禁用 | 旧式保存后命令；新配置优先用 `actions` |
| `actions` | table | 无 | 统一 Action 表，见 `docs/actions.md` |
| `repaint_interval_ms` | integer | 禁用 | 固定重绘间隔；`0` 或缺省 = 不重绘（详见 §12.5） |
| `spacing_scale` | string | 无 | `xs` / `sm` / `md` / `lg` / `xl`（详见 §12.5） |
| `motion` | object | 无 | `hover_ms` / `focus_ms` / `transition_ms` / `easing`（详见 §12.5） |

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
- **`configen test` 的组级可见性**：截至 0.50.1，只对顶层 `configs` 里带 `"group"` 的条目应用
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
`doctor` 退出码 `0` 只表示检查完成（`2` = schema 读不到或解析失败），仍需逐行读
`parse:`、`manifest:`、`lint:`、`output:`、`writable:`、`output parse:`、
`actions executable:`、`actions trust:`；加 `--json` 可输出同样信息的单行 JSON。其余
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

## 12. 主题、色彩与 UI 全表

§1 里只写「见 docs」的 `theme`、`font`、`ui`、`window`、`spacing_scale`、`motion`、
`repaint_interval_ms` 及配置项/组的样式，这里给全。除注明 manifest 的以外都写 schema 顶层。

### 12.1 `theme` 与颜色

| 值 | 显示 |
|---|---|
| `light`（默认） | 浅色 |
| `dark` / `night` | 深色 |
| 其他字符串（含 `Dark`） | 按浅色，`validate` 报 warning |

主题名逐字符比较，大小写必须完全一致。schema 的 `theme` 只管该面板；manifest 顶层 `theme`
覆盖所有 session（写错回落浅色、盖住所有 schema 的 theme）。它同时决定原生窗口标题栏的深浅，
**不跟随系统外观**。toast / 状态栏 / 错误历史等硬编码颜色不随 theme 变，别靠改 theme 修它们。

颜色值：`#RGB` / `#RRGGBB` / 无 `#` 的 hex；命名色大小写不敏感，`grey` 等同 `gray`：

| 命名色 | hex | RGB |
|---|---|---|
| red | #DC5050 | 220,80,80 |
| green | #50B450 | 80,180,80 |
| blue | #508CDC | 80,140,220 |
| yellow | #DCC83C | 220,200,60 |
| orange | #E69632 | 230,150,50 |
| purple | #A05AC8 | 160,90,200 |
| gray / grey | #8C8C8C | 140,140,140 |
| black | #000000 | 0,0,0 |
| white | #FFFFFF | 255,255,255 |

`#RRGGBBAA` 只有 `type:"color"` 的 `alpha:true` 有意义（普通样式色会丢 alpha）。写错颜色
`validate` 报 warning 并忽略该值。`green` / `yellow` / `orange` 当文字在浅面板只有 1.6–2.5:1，
会报；`black` / `white` 只在一个主题成立；当 `accent` 可以。

**对比度（`validate` 的硬底线 3:1，4.5:1 只是推荐）**：被查的文字字段是 `font.default_color`、
`color`、`description_color`、`prefix_color`、`suffix_color`。不写文字色就跟着主题；两个主题
都查——浅面板 `#F8F8F8`、深面板 `#1B1B1B`（manifest 的 theme 可推翻你的 theme）。字段有
`background` 就用它当底（优先级：字段级不透明 `background` > `preset:"accented"` 的 `#FFFAEC`
 > 面板）；半透明 `background` 回退到面板，不算 `accented` 的底。装饰/容器色（`accent`、
`background`、`hover_background`、`border_color`、`hover_border_color`、`divider_color`）只在
和面板 ≤1:1 几乎同色时才报。组只查 `background` / `border_color` / `accent` 的解析和同色；
`actions` 的颜色只查同色，不按 3:1。

五套推荐调色板只是挑 hex 的参考——**schema 没有 `palette` 字段**，把对应 hex 填到 `accent`、
`color` 等字段即可（7 槽顺序：accent / success / warning / error / info / surface / on_surface）：

| 方案 | accent | success | warning | error | info | surface | on_surface |
|---|---|---|---|---|---|---|---|
| Light Default | #4A90E2 | #4FA85F | #E6A23C | #C83232 | #82B4E6 | #FFFFFF | #1F1F1F |
| Dark Default | #6BA6E8 | #5BC176 | #E8B65C | #E66B6B | #9CC2EC | #2A2A2C | #E5E5E5 |
| Solarized | #268BD2 | #859900 | #B58900 | #DC322F | #2AA198 | #FDF6E3 | #586E75 |
| Nord-ish | #5E81AC | #A3BE8C | #EBCB8B | #BF616A | #88C0D0 | #ECEFF4 | #2E3440 |
| High-Contrast | #0050B3 | #006A2C | #8A4500 | #8B0000 | #003E7E | #FFFFFF | #000000 |

### 12.2 `ui`（schema 或 manifest 顶层对象）

| 字段 | 默认 | 行为 |
|---|---|---|
| `hide_open_button` | false | 已废弃，写就 `validate` warning（Open 按钮已移除） |
| `hide_schema_path` | false | 隐藏 schema 路径 |
| `hide_output_path` | false | 隐藏 output 路径 |
| `hide_show_in_finder_button` | false | 已废弃，warning（Show in Finder 已移除） |
| `hide_menu_bar` | false | 隐藏菜单栏；快捷键仍可用 |
| `hide_tab_bar` | false | 隐藏顶部 session tab 条（仅 manifest 多 session；legacy 无 tab 条） |
| `show_modified_marker` | false | true 时在改动过的 label 后加 `*`（方向与 hide_* 相反） |
| `remember_ui_state` | false | true 时把滚动位置、分组折叠、界面缩放、窗口尺寸位置记到 `~/Library/Application Support/Configen/app.ron`，下次启动恢复 |
| `language` | 缺省中文 | 只认 manifest 的 `[ui]`：`zh` / `en`（带地区码如 `zh-CN` / `en-US` 也行，不区分大小写）。schema 写会 warning，且 manifest 没写也不读 schema |

`remember_ui_state` 只管 egui Memory 里的东西；原生窗口尺寸位置也归它管，但**只在 schema 没写
`window` 段时**。manifest 顶层 `ui` 一旦存在，就整段接管所有 session 的 `ui`，不是逐字段合并
（schema 的 `ui` 全段被忽略），`language` 也只读 manifest 那一份。

### 12.3 `window`（仅 schema 顶层对象）

| 字段 | 默认 | 约束 / 无效时 |
|---|---|---|
| `width` | 560 | 有限数，320..=8000；无效→整段回退 560×460 |
| `height` | 460 | 有限数，320..=8000；无效→整段回退 560×460 |
| `min_width` | 200 | 200..=width，越界→200 |
| `min_height` | 150 | 150..=height，越界→150 |
| `resizable` | true | false 只禁边缘拖拽，OS 最大化/最小化不变 |
| `always_on_top` | false | 总在最上 |
| `position` | center | topleft / left / bottomleft / top / center（centre 也认）/ bottom / topright / right / bottomright，全小写无分隔；未知串整句忽略并 warning |
| `x` / `y` | null | number / null，仅 `position` 为 null 时生效；负数或非有限→null |

只写 `window` 里任意一个字段，整段窗口几何就归这个 schema（`remember_ui_state` 的存档不再参与；
完全没写才用存档或 560×460 居中）。`position` 与 `x`/`y` 同给时 `position` 优先；`position`
拼错被忽略后，才会改用你写的 `x`/`y`。多 session 切 tab 会 resize 到该 schema 的尺寸，手动拖
不回弹。

### 12.4 `font`（schema 或 manifest 顶层对象）

| 字段 | 类型 / 默认 | 说明 |
|---|---|---|
| `family` | string，无 | 系统字体家族名；支持逗号分隔 fallback 链，`sans-serif` / `serif` / `monospace` 放链尾 |
| `style` | normal | normal / italic / oblique；**写别的值会让整个 schema 解析失败**，不是静默回退 |
| `weight` | 家族默认 | 整数 CSS 100..=900；缺省用 family 的 face |
| `path` | string，无 | 本地 .ttf/.otf 的绝对路径，优先于 family（path 在时 face 被忽略） |
| `default_size` | number，无 | 全局 label 默认字号（pt），同时按比例缩放 spacing；字段级 `size` 仍覆盖 |
| `default_color` | string，无 | 全局 label 默认色；字段级 `color` 覆盖，参与 3:1 对比度检查 |
| `face` | string，无 | family 内的 face 名；模糊关键字失败回退 weight+style |

优先级从高到低：`manifest.font` > 首个 active session 的 `schema.font` > egui 内置字体。manifest
有 `font` 时所有 `schema.font` 全被无视；manifest 没声明才取首个加载的 schema。没有 `font_size`
token，也没有 `line_height` / `letter_spacing` 字段。推荐字号只作参考：label/body 13、heading 16、
caption 11；`emphasis` 的 strong×1.10 / weak×0.92。`font.path` 写相对路径会被 validate 跳过，
绝对路径不存在则 warning。

### 12.5 `spacing_scale` / `motion` / `repaint_interval_ms`

`spacing_scale`（只 schema 顶层，字符串，trim 后大小写不敏感）：`xs` 2 / `sm` 4 / `md` 8 / `lg` 12 /
`xl` 16（数字是 px）。不写＝不启用（不是 md）；非法也等于未配置。未写 `padding` / `margin` 时
推导为统一方的 `padding [N,N,N,N]`、`margin [N,N]`。优先级：显式 padding/margin > spacing_scale
推导 > preset 默认；token 会**整组替换** preset 的 padding（card 的 12/8 会变 lg 的 12/12/12/12）
——要保留 preset 比例就显式写 padding/margin。

`motion`（只 schema 顶层对象）：

| 字段 | 默认 | 取值 / 行为 |
|---|---|---|
| `hover_ms` | 0 | 0＝瞬切；>0 才启用 hover 过渡，还要求该字段写了 `hover_background` 或 `hover_border_color` |
| `focus_ms` | 0 | 0＝瞬切；只作用于侧边栏选中行高亮，按 active tab；第一次显示已激活行没有淡入 |
| `transition_ms` | 不设 | 不设＝保留 egui 内置 0.2s（不是 0）；显式 0 才瞬切。写入全局 `Style::animation_time`，管折叠/面板/滚动条/弹层/show_when/switch；不看 easing，固定 cubic_out |
| `easing` | linear | linear / ease_in / ease_out / ease_in_out / cubic；作用于 hover_ms / focus_ms / toast 淡入，不作用于 transition_ms |

`repaint_interval_ms`（只 schema 顶层）：0 或缺省＝禁用；1..=3600000＝每 N ms 唤醒重绘；
超过 3600000 静默回退禁用。每次实际绘制重新计时；和 motion 是两回事。

### 12.6 配置项与组的样式字段

§3 已有字段之外，这些也是 ConfigItem 的样式字段（全部可选，缺省走主题默认）：

- 文字：`size`（number，pt，缺省 13）；`color`；`emphasis` normal（默认）/strong/weak，其他值
  当 normal；`tooltip` 默认 `key: <key>`，空串关闭；`description_color` / `description_size`、
  `prefix_color` / `prefix_size`、`suffix_color` / `suffix_size`；`multiline_label`（bool，默认 false）。
- 容器：`background`（null＝透明）；`border_color` + `border_width` 要同时给，`border_width <= 0`
  无边框；`radius` 只在有 background/border 时可见；`padding` = [左,右,上,下] 与 `margin` =
  [上,下] 都是 i8，-128..127，负值会与父容器重叠。
- 强调：`accent` 缺省不画；`accent_width` 默认 4.0，与主内容留 6px；`accent_position` = left（默认）/ right / top / bottom。
- 排布：`align` = left（默认）/ center / right；`width` = fill（默认）/ auto；`actions_align` =
  right（默认）/ left；`divider` 是 bool 或 `above`/`below`，`divider_style` = solid（默认）/
  dashed / thick / double / dotted，`divider_width` / `divider_color`。`divider` 的完整写法以 §3 为准。
- 状态：`hidden:true` 完全不渲染，但 state 仍按默认初始化；`disabled:true` 灰显且不能改，
  `disabled_tooltip` 只在此时 hover 显示。`hover_background` / `hover_border_color` 写了且
  `motion.hover_ms>0` 才有 hover 动画。

`preset` 只是容器样式的命名组合，显式同名字段覆盖 preset；非法 preset 忽略（＝无 preset）。
九种：`card` / `flat` / `underlined` / `bordered` / `minimal` / `ghost` / `pill` /
`outlined` / `accented`。0.50.1 的 preset 默认值（圆角 / padding / margin / 边框）：

| preset | 底 / 边框 | 圆角 | padding | margin |
|---|---|---|---|---|
| card | 主题 widget_bg / 1px 灰 | 4 | [12,8,12,8] | [4,4] |
| flat | 透明 / 无 | 0 | [6,4,6,4] | [2,2] |
| underlined | 透明 / 1px 底边线 | 0 | [2,0,6,0] | [4,6] |
| bordered | 透明 / 1px 灰 | 0 | [8,4,8,4] | [2,2] |
| minimal | 透明 / 无 | 0 | [0,0,0,0] | [1,1] |
| ghost | 透明 / 无 | 0 | [2,4,2,4] | [0,0] |
| pill | 透明 / 无 | 12 | [12,8,12,8] | [4,4] |
| outlined | 透明 / 2px 灰 | 4 | [10,6,10,6] | [2,2] |
| accented | #FFFAEC / 无 | 4 | [12,8,12,8] | [6,6] |

`ghost` 的 hover 背景由主题 `hovered.bg_fill` 自动注入；`accented` 左侧色条默认 #E69500。
组（ConfigGroup）的容器样式字段只有：`background` / `border_color` / `border_width` / `radius` /
`padding` / `margin` / `width` / `preset` / `accent` / `accent_width`（0.50.1 源码有 `width`，
虽然 style-guide §3 的一句旧话说不支持）。组没有 `align` / `emphasis` / `tooltip` / `disabled` /
`hover_*`，也没有 `color` / `size`。组的元数据是 `key` / `label`（必填）、`description`、
`default_open`（true）、`collapsible`（true）、`hidden`（false）、`show_when`、`items`、`empty_message`。
