# 命令行与校验参考

Configen 的命令行参考:子命令、常用参数、退出码,以及 `validate` 查什么.日常使用也可以只开 GUI;命令行适合脚本、自动化和批量检查.每个子命令的完整参数见 `configen <子命令> --help`;全局选项(如 `-v` / `--version`)见 `configen --help`.

[返回 README](../README.md) · [文档索引](index.md)

## 命令速查

```bash
configen                                                       # 打开编辑器(等同于 configen edit)
configen edit [schema]                                         # 显式子命令;可给 schema 路径
configen form <schema>                                         # 一次性表单:填完提交,结果写到 stdout
configen validate <path>...                                    # 只校验 schema / manifest,不开窗口
configen completion <shell>                                    # 生成补全脚本
configen keys <schema>                                         # 列出字段 key / 类型 / 默认值(TSV / --json)
configen dump <schema>                                         # 输出合并后的完整配置(默认值 + output 文件)
configen set <schema> k=v...                                   # 无头写入一个字段(--set-json / --dry-run / --check)
configen check <schema> [--strict]                             # 检查配置文件里哪些键 / 值不会生效
configen test <schema> --cases configen.cases.toml             # 跑 schema 案例
configen init <config>                                         # 从现有配置反推 schema(--output / --force / --defaults type|current)
configen meta-schema                                           # 输出 schema 的 JSON Schema 2020-12(--write <path> [--force])
configen history <schema>                                      # 列出 output 的历史备份;--restore <path> 先备份当前 output 再原子恢复
configen merge <schema> <left> <right> --prefer mine|theirs    # 按字段合并;输出 JSON,或 --output *.toml 写 TOML
configen mcp [--schema <path>]                                 # 只读 MCP stdio server(agent 读 schema/values/validate)
configen doctor [schema]                                       # 诊断 schema / manifest / output / action
configen diff <schema> <left> <right>                          # 对比两份配置(只读)
configen install-cli                                           # 把当前 App 的二进制链接到 /usr/local/bin/configen
configen version                                               # 打印版本号
```

| 命令 | 作用 |
|---|---|
| `edit [schema]` | 打开 GUI 编辑器;不传 schema 时按 4 级顺序查找 |
| `test <schema>` | 读取 `version = 1` 的案例 TOML,断言 `show_when` 可见性、输出子集、min/max/step/pattern,以及哪些 action 会被触发(只判定,不真正执行);不写盘 |
| `init <config>` | 从现有 JSON/TOML 配置反推 schema;对象递归拍平,字符串数组 → `string_list`,对象数组/null 跳过.默认 `default` 取类型零值(`--defaults current` 才复制现有值,避免把 secret 抄进 schema);默认写到配置文件旁的 `schema.json`(输入本身叫 `schema.json` 时则是 `schema.schema.json`;`--output` 可改);输出格式按 `--output` 扩展名(`.json`/`.toml`) |
| `meta-schema` | 输出 schema 文件的 JSON Schema 2020-12 元规范;`--write <path>` 落盘;已有不同内容时需 `--force` |
| `history` | 列出 output 的历史备份;`--restore <backup>` 先备份当前 output 再原子恢复(选中项不会被 limit 裁剪) |
| `merge` | 按字段选择 mine/theirs(数组整体选择,不逐元素合并);`--output` 落盘,格式按扩展名(`.json`/`.toml`),否则输出 JSON |
| `mcp` | 只读 MCP stdio server:`schema_summary` / `get_values` / `validate_values`,不写盘、不执行 action |
| `form <schema>` | 一次性表单;提交后把渲染结果写到 stdout 并退出 |
| `validate <path>...` | 校验一个或多个 schema / manifest 文件 |
| `completion <shell>` | 输出 bash / elvish / fish / powershell / zsh 补全 |
| `keys <schema>` | 列出字段:默认 `key<TAB>类型<TAB>默认值`;`--json` 输出对象数组 |
| `dump <schema>` | 输出合并后的完整配置(默认值 + output 文件回填),不写盘;`--format json\|toml` 覆盖输出格式,`--defaults` 只给纯默认值 |
| `check <schema> [--strict]` | 检查配置文件里哪些键 / 值**不会生效**;`--strict` 额外报 min/max/step 超界与 pattern 不匹配 |
| `install-cli` | 把当前 `.app` 内的二进制链接到 `/usr/local/bin/configen`;已有链接改指向,已一致则不动.需要系统密码确认,取消返回 1.链接指回 App 内路径,覆盖安装后自动仍指向新版本 |
| `version` | 打印版本号(等价于 `-v` / `--version`) |

`configen test` 的案例文件最小形态:

```toml
version = 1

[[case]]
name = "tls 打开后端口可见"
set = { tls = true, port = 8443 }
expect_visible = ["port"]
expect_output = { tls = true, port = 8443 }

[[case]]
name = "保存后部署"
set = { tls = true }
expect_actions = ["post_save"]   # [] 表示精确要求一个都不触发
```

支持 `seed = "fixture.json"`(相对案例文件)、`expect_hidden`、`expect_warnings`、`expect_errors`;默认只做输出子集匹配,`--exact` 改为全量匹配.`--filter <子串>` 过滤 case;显式给了 `--filter` 但零匹配时返回 2,避免 CI 拼错 filter 假绿(`--list` 例外,仍返回空列表/0).`--list` 只列名字;`--list --json` 输出 JSON 数组,便于脚本消费.

`expect_actions` 断言「哪些 action 会被触发」,只做判定、不执行命令.名字用 DSL `[actions.<name>]` 的表名;旧 `[[configs.actions]]` 的字段按钮用 `click:<字段 key>#<按钮下标>`,旧 `[post_save]` 用 `post_save`;不写=不检查,写了(包括 `[]`)=精确集合.Click 和 Save 都要求 schema 声明了 `output`(Click 还要求目标字段可见),Load 不需要;部分命令因 `when` 跳过仍算触发.旧 `[post_save]` 默认 `enabled = false`,要断言 `post_save` 需在 schema 里显式写 `enabled = true`.`file_exists` / `file_missing` 与 action 的相对 `cwd` 以案例文件目录为基准.`[case.env]` 不写时读真实进程环境,写了就只用这张表(空表即完全隔离),便于固定 `env_set` / `env_equals` 的结果.

`keys` / `dump` 都是**只读**的:不写盘、不触发 action.`keys` 默认 TSV,`--json`
输出 `[{"key","label","type","default","options","option_values","description","group","group_label","min","max","step","pattern","placeholder","secret","hidden","disabled","multiline_rows","text_width"}]`
(默认不列 `hidden: true` 的字段,`--include-hidden` 可打开;`secret` 字段的
默认值默认输出 `null`,`--show-secrets` 才回显.`options` 是枚举候选值,`option_values` 是 label → 落盘值的映射 —— 有它时 `default`
已经是映射后的值,脚本要写配置得按这张表换算;`group` / `group_label` 是分组 id 与
显示名,没有的字段一律为 `null`).`dump` 的格式默认跟随 schema 的 `output.format`,
没有 `output` 段时用 JSON;`--format json` / `--format toml` 可以覆盖它(例如 output
是 TOML,但想直接喂给 `jq`).`--defaults` 则**不读** output 文件,只给 schema 默认值——
拿一份干净模板用(`configen dump s.json --defaults > config.toml`).schema 非法或文件读不到时退出码 `2`;传的是 manifest
时会报错并**列出它声明的每个 schema 的路径**,换那条路径再跑即可.
`output` 文件存在但读不出来时,`dump` 退回 schema 默认值并在 stderr 打一行
`warning:` —— 退出码仍是 `0`,脚本不会误把默认值当成文件里的生效值而不自知.

`check` 反过来看**配置文件本身**:GUI 读盘时,认不得的键和用不上的值都是
**静默丢掉**——用户手改配置写错一个键名(比如 `port` 写成 `prot`),界面上一切正常,
那行却从来没生效过.它把这两类分开报:键不在 schema 里,以及值用不上(类型对不上,
或取值不在候选里,如枚举写了 `verbose`).`configen check schema.json` 把这些点出来;加 `--strict` 还会报「值能读进来但违反 min/max/step/pattern」的软问题,
退出码 `0` / `1` / `2`
(没有 / 有 / 读不到).默认只看 schema 的 `output` 段指向的那个文件,不写盘;
`--file <path>` 可以改查另一份配置(格式按扩展名判断,`.toml` 之外都按 JSON)——
比如验一下已经部署出去的那份,而不必先改 schema.
`--json` 给它一行机器可读的结果 `{"path":…,"ok":…,"problems":[…],"error":null}`,
形状与 `validate --json` 对齐(`error` 只在检查本身跑不起来时有值).

`set` 是无头写入入口:`configen set schema.json server.port=9090 mode=debug`.
值按字段类型解析(`boolean/integer/number` 按字面量,`string_list/multi_enum` 可传
JSON 数组或逗号分隔,`key_value` 要 JSON object);`--set-json key=<json>` 强制按
JSON 解析.默认读现有 output 再改,保留 TOML 注释;`--dry-run` 只把结果打到
stdout,`--check` 按与真实写入相同的规则检查路径:父目录不存在但允许创建(schema 的
`output.create_parents = true`,默认)也算可写,`--create-parents` 可显式允许,`--force` 忽略写前指纹冲突.schema 没有 `output`
段时用 `--file <path>` 指定目标.`--run-actions` 会在写盘成功后执行 schema 的
save action,失败退出 `3`.退出码 `0` / `1` / `2` / `3`(成功 / 输入错误 / 写盘冲突或 IO / action 失败).

`doctor` 只读诊断:schema 命中级别、manifest、lint、output 是否存在/父目录/可写/
能否解析、action 数量、静态可执行性与隐式来源的信任状态、history 目录/备份数、时区、版本;`CONFIGEN_NO_ACTIONS=1` 时明确报告 action 已禁用.它不执行任何 action;`--json`
输出一行机器可读结果.`diff` 按 schema 的 key 并集比较两份 JSON/TOML(数组整体比较,不按元素展开),`--exit-code`
时有差异退出 `1`,读不到或解析失败退出 `2`;secret 字段显示 `<redacted>`.

界面**不会自动**提示这类问题,这是有意的:同一个配置文件可能被别的工具共写,
多出来的键是合法的,每次启动都弹一屏「不认识的键」会变成噪音.想查的时候按需触发:
`File → 检查配置文件…`,或命令行 `configen check`——两者用的是同一套判定.

`-v` / `--version` / `version` 打印版本号后退出;`-q` / `--quiet` 只对 `edit` / `form`
(含无子命令的默认启动)有作用,写在 `validate` / `completion` 上会直接报错.

与 action 有关的全局开关:`--trust-actions`(信任隐式发现的 schema)只在 `edit` / `form` / `doctor` 的帮助里显示;`--no-actions`(禁用全部 action)还在 `set` 的帮助里显示.完整语义见 [Action 参考](actions.md).

`edit` / `form` 的选项:

| 选项 | 作用 |
|---|---|
| `-m` / `--manifest <路径>` | (仅 `edit`)指定 manifest 文件 |
| `-o` / `--output <路径>` | 覆盖 schema 里写的 output 路径,格式由扩展名决定 |
| `--log <路径>` | 把启动/运行期日志同时写入该文件.覆盖 manifest 里的 `log.system.path` 并强制开启,`max_size_kb` / `keep_archives` 仍从 manifest 合并 |
| `-q` / `--quiet` | 抑制启动期日志(等价于 `CONFIGEN_QUIET=1`,优先级更高) |
| `-v` / `--version` | 打印版本号后退出(全局参数,只在顶层 `configen --help` 列出) |
| `-h` / `--help` | 打印帮助后退出;`configen <命令> --help` 看该命令的选项 |

### form: 一次性表单

```bash
name=$(configen form ./profile.toml --json | jq -r .name)
```

- schema **有** `output` 段:启动时从 output 文件读回上次的值回填表单;提交时写盘,
  并照常触发 `trigger = "save"` 的 action.写盘成功后会等**全部** action 结束再关窗.
- schema **没有** `output` 段:用默认值打开,提交只写 stdout,不写盘、不触发 action.
- 没改动也能提交;取消(Esc / 关窗)不输出,退出码 `1`.
- stdout **只有结果**,诊断全在 stderr.需要安静的脚本自己加 `2>/dev/null`.
- `--json` 只强制 stdout 为 JSON,写盘仍按 `output.format`.
- 退出码:`0` 成功 / `1` 取消 / `2` 启动或参数错误 / `3` 已输出但某条 save action 失败
  (失败详情同时写到 stderr).

### validate

`validate` 的退出码:`0` 全部通过 / `1` 至少一个文件非法(含「这根本不是 schema」)/
`2` 至少一个文件读不到.适合放进 CI:

```bash
configen validate my-schema.json || exit 1
```

要**读到**错在哪、有哪几条警告(而不只是"过没过"),加 `--json`:

```bash
configen validate --json my-schema.json
# {"path":"my-schema.json","ok":false,"errors":["…"],"warnings":["…"]}
```

单文件保持上面的对象形状;一次校验多个文件时输出同样对象组成的数组.
不带 `--json` 时,多文件校验会在最后补一行总账(`共 3 个文件:2 通过 / 1 失败`),
免得逐文件的行读到最后不知道整体过没过.
`ok` 只看 `errors` —— 只有警告时仍是 `true`、退出码仍是 `0`(与不带 `--json` 时一致).
想让警告也拦住 CI,加 `--strict`:有警告即视为失败,退出码 `1`、`ok` 为 `false`
(警告本身仍原样留在 `warnings` 里,不并进 `errors`).

> 同样的这套检查也在**界面里**:schema 有问题时状态栏左端会显示
> `⚠ schema: …`,点开就是完整报告.不必为了看一眼问题再开一个终端.详见 [状态栏上的 schema 诊断](interaction.md#状态栏上的-schema-诊断).

TOML 里每条告警都带**行号**,直接跳到出问题的那一项:

```
warning: 配置项 "beta"(第 10 行) 的 color = "notacolor" 不是合法颜色 —— 会被忽略,按缺省处理
```

行号是 `key = "..."` 那一行(定义这项身份的地方),分组里的项也一样.
**查不到行号的一律不加** —— 比如 `show_when` 指向一个文件里根本不存在的 key,
给那种告警编一行只会把人带偏.JSON 没有位置信息,则整条退化成不带行号.

告警还**按文件里的位置排好序**了(说不清位置的那些排在最后),从上往下照着改一遍
就完事 —— 不必在文件里来回跳.

它会报出运行时**会静默丢掉或改掉**的东西 —— 这些在 GUI 里都不会打扰你:

- **传进来的文件根本不是 schema** —— 空文件(编辑器清空过 / 写了一半崩掉)、写着
  别的工具配置的 TOML,它们**全都能「解析成功」**(`ConfigSchema` 每个字段都带
  `#[serde(default)]`),然后一条检查都不触发.其中空文件最危险:CI 一路绿灯,
  而 GUI 里打开的是一份空表单.现在会直说「没有任何顶层键」.
- **顶层键拼错** —— `[widnow]` 这种:serde 对认不得的键默默忽略,整块都不生效.
  报 **error**(退出码 1),但**后面的检查照跑** —— 文件其余部分是好的,那些问题一并
  报出来,不必改一处跑一次.整份文件一个能识别的键都没有是另一回事(那压根不是
  schema),就地结束.`section_order` 是解析产物、不进入 schema 文本,写了同样会被点名.
- **配置项 / 分组自己的键名拼错** —— `"lable"` / `"defualt"` 这种.这是最容易碰上的
  一类(`ConfigItem` 61 个键,一份 schema 里要写好几遍),也比顶层键更难自查:那一项
  照常渲染,只是少了你写的东西.报出来的位置带着条目自己的 `key`,例如
  `configs[3] ("server_host").lable 不会被读取`;分组里的会带上两层下标
  (`groups[1].items[2] ("…")`).
- **顶层表段内部的键名拼错** —— `[font]` / `[window]` / `[output]` / `[ui]` /
  `[post_save]` / `[motion]` 六个段里写了各段 struct 没有的键.报出来的位置就是用户
  在文件里看到的那一行:`[font] 里的 faimly 不会被读取`.键集是**从 struct 自己现取的**,不是手抄
  一份会过期的清单 —— `skip_serializing_if` 会让现取漏掉字段,由一条测试逐字段核对钉住.
- **manifest 的同类问题** —— `validate` 传的是哪一份文件**由内容决定**:顶层出现
  `version` / `schemas` / `lock_edits` 就当 manifest 校验,检查项见 [用 `validate` 检查 manifest](manifest.md#7-用-validate-检查-manifest).
<!-- -->
- **非法配置项** —— 加载时被直接丢弃,合法项继续加载,界面上看不出少了什么.
- **配置路径冲突** —— 整个 schema 会回退内置默认.
- **写错的正则**(`pattern`)—— 该配置项被丢弃.
- **group 顶层用了只对字段生效的字段** —— serde 静默忽略,写了等于没写.清单是
  `ConfigItem` 的键减去 `ConfigGroup` 的键**现算**的(两个 struct 都序列化一遍取差集),
  不是手抄的 —— 手抄的清单容易漏字段(`alpha` / `bool_widget` / `disabled_tooltip` /
  `monospace` / `option_values` / `path_filter` / `path_kind` / `secret` 等).
- **`alpha` 写在非 `color` 类型上** —— 只有 `color` 的渲染路径会读它,其余类型上写了等于没写.
- **颜色值解析不了 / 跟面板糊在一起** —— 前者(拼成 `#GGGGGG` / `notacolor` / 少一位的
  `#12345`)会被 `parse_color_rgba` 判 None,渲染路径拿不到颜色就**按没写处理**;
  `validate` 会点名这种值.后者是**两个主题都查**:`font.default_color`
  与 `color` / `description_color` / `prefix_color` / `suffix_color` 是文字色,对不上
  面板底色的 3:1 就点名是哪个主题 —— 示例里写死的 `#333333` 在深色面板
  (`#1B1B1B`)上只有 1.4:1,整屏文字糊成一片.之所以两个主题都查,是因为
  **manifest 顶层的 `theme` 会覆盖 schema 自己的 `theme`**:作者按浅色挑的颜色,
  用户一个全局深色主题就能让它在界面上消失.
  装饰色(`accent` / `background` / `border_color` / `divider_color` 等)只查解析 ——
  `divider_color = "#E0E0E0"` 配浅色面板正是画细分隔线的手法,拿文字的尺子量它只会
  满屏假警告;它们只在**跟面板一模一样**时报一句(那个颜色等于没写).
  按钮上的颜色(`[actions.x]` 与旧写法 `[[configs.actions]]` 两条路各查各的)同理.
- **`font.path` 指不到文件** —— 运行时 `load_user_font` 只打一行日志就回落到
  family / 系统字体兜底,屏幕上没有任何提示,用户看到的是"配了字体但没变样".
  **只查绝对路径**:相对路径按进程当前目录解析,而 `validate` 未必从你启动应用的
  那个目录跑 —— 查了就是误报,而会误报的检查很快会被忽略.
- **`secret` 写在非 `string` 类型上** —— 同上,掩码只对单行 string 输入框有意义.
- **`option_values` 写在非 `string_enum` 类型上** —— 只有 `string_enum` 会读它.
- **`options` 写在非 `string_enum` / `multi_enum` / `combo` 的类型上** ——
  只有这三条渲染路径会读它(`combo` 只当作输入建议:下拉可选,输入时也按前缀补全,
  不做约束).给 `boolean` 配一组
  「是 / 否」候选是常见误解,界面照样渲染成勾选框.
- **`path_kind` / `path_filter` 写在既非 `path` 也非 `string_list` 的类型上** ——
  写了等于没写;`path_filter` 用在目录选择器上同样不生效.
- **字符串枚举写了不认识的值** —— `preset` / `emphasis` / `align` / `actions_align` /
  `width` / `divider_style` / `choices_style` / `number_widget` / `bool_widget` /
  `format` / `path_kind` / `theme` / `spacing_scale` / `output.reload_policy` 共用一套
  「认不得就用缺省值」的解析器:界面照常打开,只是长得跟你想的不一样.`validate`
  逐个报出来并列出合法值(分组自己也能写 `preset` / `width`,一并会报).两处写法值得
  单记:`theme` 逐字符比较(写 `"Dark"` 不算 `dark`,会按浅色走),`output.reload_policy`
  更是认不得就当 `none` —— 监听没生效,而你在界面上找不到任何痕迹.
- **`monospace` 写在既非 `string` 也非 `string_list` 的类型上** —— 只有这两个类型会读它.
- **`format` / `number_widget` 写在非 `number` / `integer` 的类型上,`choices_style` 写在
  非 `string_enum` / `multi_enum` 的类型上,`bool_widget` 写在非 `boolean` 的类型上** ——
  前者只被数字/整数的渲染路径读,后者只被两个枚举控件的渲染路径读,`bool_widget` 只被
  布尔控件的渲染路径读.给 `string` 配 `"number_widget": "slider"` 之类是常见误解:
  界面照原样渲染,而作者以为生效了.
- **`min` / `max` / `step` 写在非 `number` / `integer` 的类型上,`multiline_rows` 写在非
  `string` 的类型上,`text_width` / `placeholder` 写在"没有输入框"的类型上** ——
  这一组只被对应控件的渲染路径读.最容易误解的是 `{"type":"string","min":1,"max":9}`:
  作者以为限了长度,实际 `validate` 一个字不说、输入框一个字符都不拦.
  `text_width` 只在 `string` / `color` / `path` / `string_list` / `combo` / `key_value`
  六条路径被读,`placeholder` 只在其中五条(没有 `color` —— hex 框不挂 hint).
- **actions 条目被丢弃**(空 label / 空命令)—— 按钮照常渲染,但永远不跑.
- **`show_when` / 动作 `when` 指向不存在的 key** —— 取不到值的 key 会被当成 JSON `null`
  去比,于是 `equals = true` 这类子句**永远不成立**:字段永远不显示、整个分组永远不显示、
  按钮点了命令永远不跑.而界面上没有任何痕迹能说明为什么 —— 作者只能对着 schema 反复读.
  四处挂载点都查:字段的 `show_when`、分组的 `show_when`、动作整批的 `when.state`、
  以及**每条命令自己的 `when.state`**(后者漏掉的话,表现是"点了按钮只跑了一条,
  另外几条不吭声").同一个错 key 只报一次(复合条件里复制粘贴很常见).
- **越界的 `window` / `repaint_interval_ms`** —— 会被静默回退默认.`window` 的会逐字段
  点名是哪个、改成了什么.
- **越界的 `output.auto_save_interval_ms`** —— 走的是"重置为默认"而不是"夹到上限":
  写 `0` 想表达"别自动保存"的人,拿到的是最激进的 150ms.
- **越界的 `action.timeout_ms`** —— 同样重置为默认 30s.顶层与分组内的都会报.

**error 还是 warning 怎么分**:看**你写的那一行还在不在起作用**.

- 写的东西**整个消失**了(键名认不得、键被 serde 丢掉、文件根本不是 schema、
  配置项非法被丢弃、路径冲突回退默认)→ **error**,退出码 1.
  CI 拦得住,而且这一类作者自己几乎不可能发现 —— 界面上没有任何痕迹.
- 写的东西**还在,但用了个别的值**(枚举值认不得退回缺省、越界值被重置、
  颜色解析不了按没写处理)→ **warning**,退出码仍是 0.改不改由作者判断,
  一刀切成 error 会让正常的配色工作被 CI 拦住.

它**不会**报「没写的字段被填上了默认值」那一类 —— 那只是默认值填充,报了会让警告
变成噪音.校验器只在真的有东西被丢掉时才出声.

**`edit <schema>` / `edit --output` 会强制走 legacy 单 schema 模式并忽略 manifest** —— 显式参数
必须权威,否则工作目录里存在 `manifest.json` 时位置参数会被静默忽略.`CONFIGEN_SCHEMA`
环境变量没有这个强制语义(manifest 仍然优先),这是为向后兼容保留的差异.

## 环境变量

| 变量 | 作用 |
|---|---|
| `CONFIGEN_SCHEMA` | 指定 schema 文件路径(manifest 不存在时生效) |
| `CONFIGEN_MANIFEST` | 指定 manifest 文件路径(最高优先级) |
| `CONFIGEN_TRUST_ACTIONS=1` | 信任隐式发现的 load/save action(与 `--trust-actions` 等价) |
| `CONFIGEN_QUIET=1` | 隐藏启动诊断日志 |
