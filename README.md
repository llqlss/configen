# Configen

**当前版本:`{{VERSION}}`** — 版本号单一来源为仓库根目录 [`VERSION`](./VERSION) 文件(由 [`Makefile`](./Makefile) `docs-render` 一键渲染);`Cargo.toml` 的 `[package].version` 与 `Makefile` 的 `BUNDLE_VERSION` 必须保持一致,由 `make check-version-sync` 强制校验(`make ci` 与 GitHub CI 都自动跑).

Configen 是一个由 JSON schema 驱动的桌面配置编辑器.程序读取 `schema.json`,动态生成表单,并将用户输入写入 schema 指定的 output 文件.

> **离线优先**:本项目不发布到 crates.io 等公网包仓库,不提供线上下载链接.所有分发产物通过 [`Makefile`](./Makefile) 的 `make app-{arm64,x86_64,universal}` 一站式产出 `.app` + `.dmg`,**完全在本地构建**,ad-hoc codesign 后双击即可运行.

> 第一次接触 Configen?从 [快速开始](#快速开始) 走 30 秒.
> 已经在用,想看特定功能?跳到 [配置项](#配置项) / [Action 表](#统一-action-表-actions) / [`post_save`](#post_save) / [全局字体配置](#全局字体配置).
> 二次开发 / 维护?看 [开发指南](docs/development.md) / [架构说明](docs/architecture.md) / [决策记录](docs/decisions/).

## 目录

- [当前版本](#当前版本) — `{{VERSION}}`,版本号同步与离线打包约束
- [功能](#功能)
- [快速开始](#快速开始) — `cp` + `cargo run` 30 秒上手
- [多 Schema 管理(manifest 模式)](#多-schema-管理manifest-模式) — 一个进程管多份配置
- [支持的格式](#支持的格式) — manifest / schema / output 各自的 JSON / TOML 支持矩阵
- [Schema 示例](#schema-示例) — 复制可改的最小例子
- [顶层字段](#顶层字段) — `title` / `window` / `output` / `theme` / `ui` 等
- [配置项 key 的点号路径(嵌套 JSON)](#配置项-key-的点号路径嵌套-json) — `server.host` → 嵌套对象
- [配置项](#配置项) — 12 种字段类型:基本类型 / `color` / `path` / `multi_enum` / `string_list` / `key_value` / `combo` / `date`
- [全局字体配置](#全局字体配置) — `font.family` 链 / `face` 精确选择
- [UI 样式定制](#ui-样式定制) — 重点提示 / 卡片 / 色条 / 分割线
- [统一 Action 表 (`[actions.*]`)](#统一-action-表-actions) — 触发时机 / 条件 / 重试 / 占位符 (**新写法**)
- [字段命令按钮 (`actions`)](#字段命令按钮-actions) — 字段旁的命令按钮(旧写法,等价于 `trigger = "click"`)
- [`post_save`](#post_save) — 保存后钩子 / 安全建议(旧写法,等价于 `trigger = "save"`)
- [`repaint_interval_ms`](#repaint_interval_ms) — 强制固定重绘心跳
- [保存与交互](#保存与交互) — auto / manual 模式 / 状态栏上的 schema 诊断 / 快捷键
- [过滤字段](#过滤字段) — `Cmd/Ctrl+F` 搜索 + 只看已修改
- [开发](#开发) — 常用命令 / `make` 目标 / 离线打包
- [工程文档](#工程文档) — 架构 / 开发 / 决策

## 当前版本

**`{{VERSION}}`** — 版本号单一来源是仓库根目录的 [`VERSION`](./VERSION) 文件(由 `make docs-render` 注入).

| 位置 | 值 | 谁负责同步 |
|---|---|---|
| [`VERSION`](./VERSION) | `{{VERSION}}` | **手动修改的唯一入口**(单一来源) |
| [`Cargo.toml` `[package].version`](./Cargo.toml) | `{{VERSION}}` | 改 `VERSION` 后必同步;`make check-version-sync` 强制校验 |
| [`Makefile` `BUNDLE_VERSION`](./Makefile) | 从 `VERSION` 读取 | 自动跟随,无需手动 |
| `.app/Info.plist` 的 `CFBundleShortVersionString` | 来自 `BUNDLE_VERSION` | `make app-{arch}` 写入 |

**版本同步硬规则**(详见 [`docs/development.md` 「版本号同步」](docs/development.md#版本号同步)):

1. 改 [`VERSION`](./VERSION) → 同步 [`Cargo.toml`](./Cargo.toml) 的 `[package].version` → 跑 `make docs-render`(把 README.md 内的花括号占位符渲染为 VERSION 当前内容).
2. 跑 `make check-version-sync`(已并入 `make ci`)自动校验 `VERSION ↔ Cargo.toml` + 文档无未渲染占位符.
3. 遵循 [Semantic Versioning 2.0.0](https://semver.org/):不兼容 API → MAJOR,新功能(向后兼容) → MINOR,Bug 修复 → PATCH.

**离线打包约束**:

- 本项目**不发布**到 crates.io / 公网包仓库,**不提供**线上下载链接.
- 所有分发产物通过 [`Makefile`](./Makefile) 在本地构建: `make app-{arm64,x86_64,universal}` 产 `.app` + `.dmg`(拖拽安装器).
- ad-hoc codesign 是 `make app-*` 自动执行的步骤,确保在 Apple Silicon 上双击即可运行;无需 Apple Developer ID 账号.
- `make app-universal` 合成 arm64 + x86_64 胖二进制,一份产物同时覆盖 Apple Silicon 与 Intel Mac.

## 功能

- 支持 12 种字段类型:`boolean` / `string_enum` / `integer` / `number` / `string` / `color` / `path` / `multi_enum` / `string_list` / `key_value` / `combo` / `date`,外加 `secret` 掩码输入与 `monospace` 等宽显示.
- 支持 auto 实时保存和 manual 手动 Apply 两种保存模式.
- 支持撤销 / 重做/单字段重置和全部重置.
- **生成结果预览**（Edit 菜单):不存盘就能看到当前配置**会写成什么** —— 目标文件路径 + 语法高亮的正文,与真正落盘的字节完全一致(两条路复用同一个渲染函数).渲染失败(TOML 拒绝 `null` 等)会在窗口里当场报出来,而不是等某次自动保存才炸.
- 支持亮色 / 暗色主题/自定义窗口尺寸/字段字号和字段颜色.
- 支持单行 / 多行文本/自适应宽度和固定宽度.
- UI 样式完全可定制:`emphasis`(strong/weak)+ `accent`(左侧色条)+ `background` / `border_color` / `border_width` / `radius` / `padding` / `margin` + `preset`(9 种:card / flat / underlined / bordered / minimal / ghost / pill / outlined / accented)+ `align` + `width` + `tooltip` + `disabled` + `hidden`.详见 [`docs/style-guide.md`](docs/style-guide.md).
- **设计系统 token**:一行开启整套间距 / 动画风格.
  - `spacing_scale`(`xs` / `sm` / `md` / `lg` / `xl`,工作区级)
  - `motion`(`hover_ms` / `focus_ms` / `transition_ms` + `easing`,工作区级).
- 分组容器:`groups[]` 字段把若干 ConfigItem 包成可折叠 / 可样式化的卡片,支持独立的标题 / 描述 / 容器样式 / 色条.
- 自动检测 schema 文件修改并重新加载.
- 配置项 key 支持点号路径(如 `server.host` / `network.tls.enabled`),自动产出嵌套 JSON output;启动时校验整组路径结构,冲突时回退默认 schema 并弹告警.
- opt-in 监听 output 文件被外部修改(`output.reload_policy: "on_change"`):无本地编辑时自动同步,有本地编辑时排队待用户确认.
- 保存成功后可在后台顺序执行多条命令.
- **统一 Action 表**(`[actions.<name>]`):按钮点击 / 保存后 / 加载后三种触发时机共用一张表,支持执行条件(`when`)/ 失败重试 / 注入环境变量 / 指定工作目录 / 写 stdin / 批内并行 / 单条覆盖超时,11 个占位符.旧的 `[[configs.actions]]` 与 `[post_save]` 是它的别名,完全兼容.
- post_save 失败时保留常驻 toast/错误列表和完整日志文件.
- macOS 后台加载 CJK 字体,避免字体发现阻塞窗口创建.

## 快速开始

```bash
cp examples/schema.example.json schema.json
cargo run
```

应用会根据 `schema.json` 生成表单,并将配置写入 `output.path`.

### Schema 查找顺序

1. `$CONFIGEN_SCHEMA` 指定的文件.
2. 工作目录下的 `schema.json`.
3. 可执行文件同目录下的 `schema.json`.
4. `~/configen/schema.json`.

### Schema 找不到 / 解析失败时的行为

Configen 把「找不到 schema」和「找到但读不出来」区别对待,UI 上能直观看到:

- **4 个位置全部没有 `schema.json` / `schema.toml`** — 弹出告警说明「未找到 schema 文件」并列出查找过的目录;关掉弹窗后,面板顶部仍有常驻警示条.程序用内置示例 schema 继续运行(里面带 5 个示例配置项),但**启动时不会写盘** —— 内置示例没有「你的输出路径」可写.
- **找到 `schema.json` 但读盘失败(权限/IO)** — 状态栏右上的告警弹窗列出错误详情,程序用内置默认配置继续运行,用户修复后下次启动即可恢复.
- **读出来了但 JSON 解析失败 / 关键字段缺失** — 同上弹告警,程序用内置默认配置继续运行.非法项会被静默丢弃,合法项继续加载.

无论哪种情况,程序都不会因为 schema 问题拒绝启动.

> 「找不到」为什么要弹告警:拿到分发包的人第一次启动时,看到的是一个功能完好的界面.
> 不提示的话他会以为自己编辑的就是自己的配置,而实际上改的是一个内置示例,也不知道
> 该把 `schema.json` 放到哪去.

### 命令行选项

| 选项 | 作用 |
|---|---|
| `-v` / `--version` | 打印版本号后退出 |
| `-h` / `--help` | 打印帮助后退出 |
| `--schema <路径>` | 指定 schema 文件(JSON / TOML) |
| `--manifest <路径>` | 指定 manifest 文件 |
| `--output <路径>` | 覆盖 schema 里写的 output 路径,格式由扩展名决定 |
| `--validate <路径>` | 只校验 schema,不开窗口 |

`--validate` 的退出码:`0` 通过 / `1` schema 非法(含「这根本不是 schema」)/ `2` 读不到文件.
适合放进 CI:

```bash
configen --validate my-schema.json || exit 1
```

> 同样的这套检查也在**界面里**:schema 有问题时状态栏左端会显示
> `⚠ schema: …`,点开就是完整报告.不必为了看一眼问题再开一个终端.详见
> [状态栏上的 schema 诊断](#状态栏上的-schema-诊断).

TOML 里每条告警都带**行号**,直接跳到出问题的那一项:

```
warning: 配置项 "beta"(第 10 行) 的 color = "notacolor" 不是合法颜色 —— 会被忽略,按缺省处理
```

行号是 `key = "..."` 那一行(定义这项身份的地方),分组里的项也一样。
**查不到行号的一律不加** —— 比如 `show_when` 指向一个文件里根本不存在的 key,
给那种告警编一行只会把人带偏。JSON 没有位置信息,则整条退化成不带行号.

告警还**按文件里的位置排好序**了(说不清位置的那些排在最后),从上往下照着改一遍
就完事 —— 不必在文件里来回跳.

它会报出运行时**会静默丢掉或改掉**的东西 —— 这些在 GUI 里都不会打扰你:

- **传进来的文件根本不是 schema** —— 空文件(编辑器清空过 / 写了一半崩掉)、写着
  别的工具配置的 TOML,它们**全都能「解析成功」**(`ConfigSchema` 每个字段都带
  `#[serde(default)]`),然后一条检查都不触发.修之前这几类一律报 `OK` + 退出码 0,
  其中空文件最危险:CI 一路绿灯,而 GUI 里打开的是一份空表单.现在会直说
  「没有任何顶层键」.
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
  `[post_save]` / `[motion]` 六个段里写了各段 struct 没有的键(实测 `[font]` 里写
  `faimly = "X"` 修之前拿到的是 `OK` + 退出码 0).报出来的位置就是用户在文件里看到的
  那一行:`[font] 里的 faimly 不会被读取`.键集是**从 struct 自己现取的**,不是手抄
  一份会过期的清单 —— `skip_serializing_if` 会让现取漏掉字段,那条由一条守卫测试
  逐字段核对钉住.
- **manifest 的同类问题** —— `--validate` 传的是哪一份文件**由内容决定**:顶层出现
  `version` / `schemas` / `lock_edits` 就当 manifest 校验,检查项见下面「多 Schema
  管理」一节末尾.
<!-- -->
- **非法配置项** —— 加载时被直接丢弃,合法项继续加载,界面上看不出少了什么.
- **配置路径冲突** —— 整个 schema 会回退内置默认.
- **写错的正则**(`pattern`)—— 该配置项被丢弃.
- **group 顶层用了只对字段生效的字段** —— serde 静默忽略,写了等于没写。清单是
  `ConfigItem` 的键减去 `ConfigGroup` 的键**现算**的(两个 struct 都序列化一遍取差集),
  不是手抄的 —— 手抄那版实测漏了 8 个(`alpha` / `bool_widget` / `disabled_tooltip` /
  `monospace` / `option_values` / `path_filter` / `path_kind` / `secret`)。
- **`alpha` 写在非 `color` 类型上** —— 只有 `color` 的渲染路径会读它,其余类型上写了等于没写.
- **颜色值解析不了 / 跟面板糊在一起** —— 前者(拼成 `#GGGGGG` / `notacolor` / 少一位的
  `#12345`)会被 `parse_color_rgba` 判 None,渲染路径拿不到颜色就**按没写处理**;
  修之前 `--validate` 对这种值一个字都不说.后者是**两个主题都查**:`font.default_color`
  与 `color` / `description_color` / `prefix_color` / `suffix_color` 是文字色,对不上
  面板底色的 3:1 就点名是哪个主题 —— 实测示例里写死的 `#333333` 在深色面板
  (`#1B1B1B`)上只有 1.4:1,整屏文字糊成一片.之所以两个主题都查,是因为
  **manifest 顶层的 `theme` 会覆盖 schema 自己的 `theme`**:作者按浅色挑的颜色,
  用户一个全局深色主题就能让它在界面上消失.
  装饰色(`accent` / `background` / `border_color` / `divider_color` 等)只查解析 ——
  `divider_color = "#E0E0E0"` 配浅色面板正是画细分隔线的手法,拿文字的尺子量它只会
  满屏假警告;它们只在**跟面板一模一样**时报一句(那个颜色等于没写).
  按钮上的颜色(`[actions.x]` 与旧写法 `[[configs.actions]]` 两条路各查各的)同理.
- **`font.path` 指不到文件** —— 运行时 `load_user_font` 只打一行日志就回落到
  family / CJK,屏幕上没有任何提示,用户看到的是"配了字体但没变样".
  **只查绝对路径**:相对路径按进程当前目录解析,而 `--validate` 未必从你启动应用的
  那个目录跑 —— 查了就是误报,而会误报的检查很快会被忽略.
- **`secret` 写在非 `string` 类型上** —— 同上,掩码只对单行 string 输入框有意义.
- **`option_values` 写在非 `string_enum` 类型上** —— 只有 `string_enum` 会读它.
- **`options` 写在非 `string_enum` / `multi_enum` / `combo` 的类型上** ——
  只有这三条渲染路径会读它(`combo` 只当作输入建议,不做约束).给 `boolean` 配一组
  「是 / 否」候选是常见误解,界面照样渲染成勾选框.
- **`path_kind` / `path_filter` 写在既非 `path` 也非 `string_list` 的类型上** ——
  写了等于没写;`path_filter` 用在目录选择器上同样不生效.
- **字符串枚举写了不认识的值** —— `preset` / `emphasis` / `align` / `actions_align` /
  `width` / `divider_style` / `choices_style` / `number_widget` / `bool_widget` /
  `format` / `path_kind` / `theme` / `spacing_scale` / `output.reload_policy` 共用一套
  「认不得就用缺省值」的解析器:界面照常打开,只是长得跟你想的不一样.`--validate`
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
  这一组只被对应控件的渲染路径读.实测最坑的是 `{"type":"string","min":1,"max":9}`:
  作者以为限了长度,实际 `--validate` 一个字不说、输入框一个字符都不拦.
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

**`--schema` / `--output` 会强制走 legacy 单 schema 模式并忽略 manifest** —— 显式旗标
必须权威,否则工作目录里存在 `manifest.json` 时 `--schema` 会被静默忽略.`CONFIGEN_SCHEMA`
环境变量没有这个强制语义(manifest 仍然优先),这是为向后兼容保留的差异.

### 环境变量

| 变量 | 作用 |
|---|---|
| `CONFIGEN_SCHEMA` | 指定 schema 文件路径(manifest 不存在时生效) |
| `CONFIGEN_MANIFEST` | 指定 manifest 文件路径(最高优先级) |
| `CONFIGEN_QUIET=1` | 隐藏启动诊断日志 |

## 多 Schema 管理（manifest 模式）

从 Configen 0.3 开始支持在同一个实例里管理多份配置文件，通过 `manifest.json` 注册：

```json
{
  "version": 1,
  "schemas": [
    {
      "id": "configen-main",
      "name": "Configen 主配置",
      "path": "~/Library/Application Support/Configen/schema.json"
    },
    {
      "id": "configen-quick",
      "name": "Configen 快速开关",
      "path": "~/Library/Application Support/Configen/quick_toggle.json"
    }
  ],
  "lock_edits": false
}
```

#### 顶层字段

| 字段 | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| `version` | `u32` | `1` | manifest 文件格式版本,与代码内 [`MANIFEST_VERSION`] 不一致时启动拒绝 |
| `schemas` | `Vec<ManifestEntry>` | `[]` | 所有声明的 schema,顺序即 UI 列表顺序 |
| `lock_edits` | `bool` | `false` | 是否锁定 manifest 编辑.见下 |
| `title` | `string` | (无) | 工作区标题,所有 session 共用.优先级高于 schema.title,见下文 |
| `theme` | `"light"` / `"dark"` / `"night"` | (无) | 全局 UI 主题,所有 session 共用.深色白名单为 `"dark"` / `"night"`,其他字符串一律浅色.优先级高于 schema.theme |
| `repaint_interval_ms` | `u64` | (无) | 全局固定重绘心跳(毫秒),所有 session 共用.优先级高于 schema.repaint_interval_ms |
| `font` | `object` | (无) | 工作区级字体覆盖,结构与 schema 的 `font` 相同(见「全局字体配置」一节).优先级高于 schema.font |
| `ui` | `object` | (无) | 工作区级 UI 显隐覆盖,结构与 schema 的 `ui` 相同(见「`ui`」一节).优先级高于 schema.ui |

#### `schemas[]` 条目字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | `string` | 稳定标识,tab / session 的键.**与文件路径解耦** —— 移动 schema 文件只需改 `path`.软件内 `+` 新增时自动生成(`<名称清洗后>-<路径哈希前 8 位>`,重名追加 `-2`);手写时**原样使用**,不做字符清洗 |
| `name` | `string` | 侧边栏与 tab 的显示名 |
| `path` | `string` | schema 文件路径.`~` 会展开;**相对路径按 manifest 所在目录解析**,与启动时的 CWD 无关 |

> **重复 `id`**:加载时会把后出现的重命名成 `id-2` / `id-3` … 并弹窗告知.
> 不改名的话侧边栏两个条目都列得出来,但后一个永远打不开 —— session 按 `id` 索引,
> 点击只会命中最先出现的那个,两行还会一起高亮.改名结果在下次写回 manifest 时落盘.

#### `lock_edits` — 锁定 manifest 编辑

把 `"lock_edits": true` 加到 manifest 顶层会让 Configen 在软件内隐藏所有会**修改 manifest 文件本身**的入口:

- 侧边栏右上 `+` 按钮 → 直接隐藏(不留占位)
- 侧边栏右键菜单"从 manifest 移除" → 直接隐藏(连同前面的分隔符一起)

> manifest 的修改只能通过侧边栏的 `+` 按钮 / 右键"移除"在软件内进行;
> File 菜单不再提供该入口.

如果用户绕过 UI 直接编辑 `manifest.json`,Configen 会在下次启动时按 lock_edits 字段重新加载.

仍然**允许**的操作:

- 切换 / 激活 / 关闭 tab(运行时状态,不属于 manifest 内容)
- 重载 schema(只是重读磁盘上的 schema.json 文件,manifest 不变)
- 修改并保存任何 schema 字段(每个 session 独立写自己的 output.json)

适用场景:运维同学把 manifest 作为"金科玉律"通过 Git / Ansible 推送到多台机器,普通用户不应该能从 UI 改坏它.默认 `false` → 老用户行为完全不变.

#### `title` / `theme` / `repaint_interval_ms` / `font` / `ui` — 工作区全局覆盖

这五个字段在 manifest 顶层写出后,**所有**注册到 manifest 的 schema session 都共享同一份值,不需要每个 schema.json 重复写.优先级:**manifest > schema > default**.

```json
{
  "title": "我的工作区",
  "theme": "dark",
  "repaint_interval_ms": 1000,
  "schemas": [/* ... */]
}
```

- `title` — 所有 session 的窗口标题统一使用此值(`trim` 空串视为未设,自动回退)
- `theme` — `"light"` 或 `"dark"` 或 `"night"`(深色白名单),认不到的关键字视作 `"light"`
- `repaint_interval_ms` — 固定重绘心跳(毫秒),适合状态栏显示时钟 / 动画 / 轮询外部文件.范围 `[1, 3600000]`,越界值静默忽略
- `font` — 工作区级字体配置,结构与 schema 的 `font` 相同
- `ui` — 工作区级 UI 显隐开关,结构与 schema 的 `ui` 相同

> 上面两条"认不到就回落"的规则意味着**拼错等于没写**,而且盖住所有 schema 自己的值 ——
> `theme = "Dark"` 不报错、不生效、还让所有 schema 的 `theme` 一起作废.
> `configen --validate` 会把这两个字段点名(见「用 `--validate` 检查 manifest」).

后三个(`theme` / `font` / `ui`)**整段接管**:manifest 里写了就以它为准,各 session
的 schema 里写的那一段被整段忽略 —— 不是逐字段合并.

没有 manifest 时(legacy 单 schema 模式),依然从单 schema 顶层 `title` / `theme` / `repaint_interval_ms` 字段读取 — 行为字节级一致,不破坏老用户.

#### 用 `--validate` 检查 manifest

```bash
configen --validate ~/configen/manifest.toml || exit 1
```

`--validate` 传的是 schema 还是 manifest **由文件内容决定**(顶层出现 `version` /
`schemas` / `lock_edits` 就当 manifest).检查项:

- **顶层或条目上写了不存在的键** → error.`ManifestEntry` 同样没有
  `deny_unknown_fields`,写错的键被 serde 默默丢掉:早年被删掉的 `icon` 至今留在老
  manifest 里,加载一切正常,只是那一项少个图标.报的是 `schemas[N].icon` 这种坐标.
  这类键**没有"写对了但当前不该写"这一档** —— 要么是拼错,要么是历史遗留,
  都该清掉;报 warning 的话它能在 CI 一路绿灯的情况下潜伏好几年,正是因为没人在意过它.
- **`path` 指不到文件** → error.运行时那一项会退回内置示例 schema 并弹窗,而
  `--validate` 能提前说,并且**报出解析后的绝对路径** —— 相对路径按 manifest 所在目录
  解析这件事,光看文件内容是看不出来的.
- **`version` 不是当前格式版本** → error(启动时会拒绝整个 manifest).
- **重复 `id`** → warning(启动时后出现的那个会被改名).
- **工作区级覆盖层写了不生效的值** → warning.覆盖层就三个:`theme` /
  `repaint_interval_ms` / `font`,它们会盖住每个 schema 自己的同名设置 —— 同一个错
  写在这里和写在 schema 里的后果不一样:写进 schema 只影响那一份,写进 manifest
  影响全部,而改哪一份 schema 都没用.
  - `theme` 走"认不得就当浅色"的白名单匹配,`theme = "Dark"` 这种大小写错既不报错
    也不生效.
  - 越界的 `repaint_interval_ms` 是**整条禁用**固定重绘(不是夹到边界).
  - `font` 与 schema 侧同一份判据:`default_color` 在两个主题的面板底色上都要够看,
    `path` 指不到文件要报(见上一条).
- **`font.default_color` 在某个主题下几乎看不见** → warning.两个主题的面板底色都查,
  因为主题可能来自另一份文件 —— 按浅色面板挑的 `#222222` 在深色面板 `#1B1B1B` 上
  只有 1.1:1.
- **`font.path` 指不到文件** → warning.运行时 `load_user_font` 只打一行日志就回落,
  屏幕上没有任何提示,用户看到的是"配了字体但没变样".**只查绝对路径** —— 相对路径
  按进程当前目录解析,而 `--validate` 未必从你启动应用的目录跑.

### 启动查找顺序

跟 `schema.json` 完全对称的 4 级查找:

1. `$CONFIGEN_MANIFEST` 指定的文件(最高优先级,环境变量)
2. 工作目录下的 `manifest.json`
3. 可执行文件同目录下的 `manifest.json`
4. `~/configen/manifest.json`（兜底，常驻 manifest）

未找到 → 不创建空 manifest,直接回退到旧的单 schema 4 级查找(向后兼容)。

**写入语义**:写到"实际加载成功"的路径(`在哪读就在哪改`)。从未加载到 manifest 时不落盘。

### UI 行为

- 左侧栏列出 manifest 所有 schema，点击切换/激活
- 顶部 tab 列出当前打开的 session，可关闭
- 右上 `+` 按钮添加新 schema（弹文件选择对话框，写入 manifest 落盘；`lock_edits=true` 时整个按钮隐藏）
- 右键 schema 条目：重载 / 关闭 tab / 从 manifest 移除（`lock_edits=true` 时"移除"项整个隐藏,连同分隔符一起）
- 各 session 状态完全隔离：独立的 output / 自动保存计时器 / 撤销栈 / 后台任务

### 完全向后兼容

如果 manifest 不存在，Configen 自动沿用旧的 4 级回退查找 `schema.json`，UI 退化为单页布局，**所有现有用户无需任何改动**。已存在的 manifest 没写 `lock_edits` 字段时,按 `false`(允许编辑)处理.

### 手动添加示例

运行 Configen → 左侧点 `+` → 选择 `~/configen/manifest.example.json` → 立即获得多 schema 工作区。


## 支持的格式

| 文件 | 支持的输入格式 | 支持的输出格式 | 默认 |
|------|--------------|--------------|------|
| `manifest` (含 `manifest.json` / `manifest.toml`) | JSON, TOML | JSON, TOML | 按扩展名 |
| `schema` (含 `schema.json` / `schema.toml`) | JSON, TOML | 不写盘 | 按扩展名 |
| `output` (用户编辑的配置文件) | JSON, TOML | JSON, TOML ([**preserve-on-rewrite**](#toml-输出保留语义)) | `format` 字段决定,缺省 JSON |

### 关键规则

- **JSON 优先**：同目录下同时存在 `manifest.json` 与 `manifest.toml`(或 `schema.json` 与 `schema.toml`)时,JSON 胜出 — 既存用户零行为变化。迁移到 TOML 的步骤是先删/重命名旧 `.json`,再启用 `.toml` 版本。
- 显式 `CONFIGEN_MANIFEST` / `CONFIGEN_SCHEMA` 环境变量按其自身的扩展名解析,**不**参与"JSON 优先"回退。
- 任何不可识别 / 缺扩展名的路径一律按 JSON 处理,最大化向后兼容。
- Output 文件格式由 schema 中 `output.format` 字段决定:`"json"`(默认,与历史行为完全一致)/ `"toml"`。
- UI 顶部 `schema: <path>` 行后追加 `(format: json)` / `(format: toml)` 标签,始终展示当前生效格式。

### TOML 输出保留语义

将 `schema.output.format` 设为 `"toml"` 后,Configen 写盘走 `toml_edit::DocumentMut` 的 read-modify-write 路径,具有下列保留语义:

- **保留**:用户手写的注释、`# TODO` 一类空行、键的原始顺序(`[server]` / `[server.tls]` 等)、用户自写的非 schema footprint 表(如 `[user_added_table]`)。
- **schema-driven leaf**:schema 声明的所有 key 在保存时**永远**是当前 state 值(等同 JSON 全量 overwrite 在 leaf 层)。
- **清理**:schema 管理的 table(`[server]` / `[server.tls]` 等)内,**不在** schema leaf 集合内的非 schema leaf key 会消失(等同 JSON overwrite 的"完整路径"清理语义)。
- **范围外不动**:schema 完全不知道的表(如 `[extra_module]`)或顶层 key 全部保留,无论 schema 如何调整都不破坏。
- **形状不改**:用户把父表写成行内表(`server = { host = "0.0.0.0", port = 8080 }`)时,只换里面那个值,不会替你改写成 `[server]`。
- **拒绝非法数据**:遇到 `null` 字段或 heterogeneous `Array`(混合不同类型元素),写盘**在动盘前**报 `OutputWriteError::UnsupportedType { key, reason }`,原文件不被改动。

与 JSON 的差别:JSON 因语法天然无注释,本路径不提供保留能力;JSON 永远是"清理 + 全量重建"。TOML 是"读取 + 仅改 schema leaf + 保留其他"。

### 范例

- 通用 schema 示例(主参考):
  - [`examples/schema.example.json`](examples/schema.example.json)
  - [`examples/schema.example.toml`](examples/schema.example.toml) — 字段等价,但 `output.format = "toml"`、path 指 `.toml`,与 JSON 版在 output 形态上故意错开(本文件就是 Phase 2 TOML 输出演示).顶层 `window` 字段演示 9 个扩展字段(width / height / min_width / min_height / resizable / always_on_top / position)
- 场景化示例(领域真实用例):
  - [`examples/schema.scenario-gallery.toml`](examples/schema.scenario-gallery.toml) — CLI 工具 + 本地开发服务器两个场景合并:server / tls / cache / logging 四组,`show_when` Single + Compound(All)
- 视觉样式画廊(`preset` / `accent` / `emphasis` / `divider` / `hover` + `spacing_scale` / `motion` 顶层 token):
  - [`examples/schema.style-gallery.toml`](examples/schema.style-gallery.toml) — 每组演示一个主题,样式 token + 顶层 spacing_scale / motion 一站式
- Action 按钮画廊(单/多按钮 / `confirm` 二次确认 / `timeout` / `stop_on_error`):
  - [`examples/schema.actions-gallery.toml`](examples/schema.actions-gallery.toml) — 7 组共 11 个动作按钮参考
- [`examples/manifest.example.toml`](examples/manifest.example.toml)

> 所有 `examples/schema.<topic>.{toml,json}` 都受 `gallery_*_parses_without_warnings` 测试守护 —
> 任何人删了字段 / 改了解析逻辑,都能立刻在这组测试里发现.

## Schema 示例

仓库中的 [`schema.example.json`](examples/schema.example.json) 覆盖全部字段类型/UI 属性/保存策略和 post_save 执行模式.下面是精简结构:

```json
{
  "title": "应用配置",
  "window": {
    "width": 720,
    "height": 560
  },
  "output": {
    "path": "~/.config/my-app/config.json",
    "create_parents": true,
    "save_mode": "auto",
    "auto_save_interval_ms": 200
  },
  "theme": "light",
  "ui": {
    "hide_open_button": false,
    "hide_schema_path": false,
    "hide_output_path": false,
    "hide_show_in_finder_button": false,
    "hide_menu_bar": false,
    "hide_tab_bar": false,
    "show_modified_marker": false
  },
  "configs": [
    {
      "key": "enable_logging",
      "label": "启用日志",
      "type": "boolean",
      "default": true
    },
    {
      "key": "log_level",
      "label": "日志级别",
      "type": "string_enum",
      "default": "info",
      "options": ["debug", "info", "warn", "error"]
    },
    {
      "key": "server.host",
      "label": "服务器地址",
      "type": "string",
      "default": "127.0.0.1"
    },
    {
      "key": "server.port",
      "label": "服务器端口",
      "type": "integer",
      "default": 8080
    },
    {
      "key": "network.tls.enabled",
      "label": "启用 TLS",
      "type": "boolean",
      "default": true
    }
  ],
  "post_save": {
    "enabled": false,
    "timeout_ms": 30000,
    "stop_on_error": true,
    "commands": [
      {
        "command": "echo",
        "args": ["config saved to ${output_path}"]
      }
    ]
  }
}
```

## 顶层字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `title` | string | `Configen` | 窗口标题 |
| `window` | object | `560 x 460` | 窗口初始尺寸 |
| `output` | object | 无 | 输出路径和保存策略 |
| `theme` | string | `light` | 支持 `light` / `dark` |
| `ui` | object | 全部显示 | UI 显隐开关;见下表 |
| `configs` | array | `[]` | 配置项列表,按数组顺序渲染和输出 |
| `post_save` | object | 禁用 | 保存成功后的命令列表 |
| `repaint_interval_ms` | integer | 禁用 | 固定重绘间隔(ms);0 / 缺省 = 不做固定周期重绘 |

### `ui`

UI 开关集合.前 6 个 `hide_*` 缺省 `false` 是"显示",最后那个 `show_modified_marker`
缺省 `false` 是"不显示" —— **方向相反**,别照前 6 个类推.

```json
{
  "ui": {
    "hide_open_button": false,
    "hide_schema_path": false,
    "hide_output_path": false,
    "hide_show_in_finder_button": false,
    "hide_menu_bar": false,
    "hide_tab_bar": false,
    "show_modified_marker": false
  }
}
```

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `hide_open_button` | boolean | `false` | 隐藏 File 菜单中的 "Open" 按钮(切换 output 路径) |
| `hide_schema_path` | boolean | `false` | 隐藏中央面板顶部的 `schema: <path>` 源码来源行 |
| `hide_output_path` | boolean | `false` | 隐藏中央面板顶部的 `output: <path>` 路径行 |
| `hide_show_in_finder_button` | boolean | `false` | 隐藏中央面板顶部的 "Show in Finder" 按钮 |
| `hide_menu_bar` | boolean | `false` | 隐藏整个顶部菜单栏(File / Edit / View).**快捷键仍然可用**(`Cmd+Z` 撤销、`Cmd+Shift+R` 重置全部、`Esc` 关闭弹窗等) |
| `hide_tab_bar` | boolean | `false` | 隐藏顶部 tab 标签栏(仅 manifest 多 session 模式有效;legacy 模式本来就不渲染 tab bar) |
| `show_modified_marker` | boolean | `false` | 值 ≠ `default` 的字段,label 末尾追加 `*`.缺省**关闭**;打开后悬停仍提示"已修改:右键可重置为默认" |

7 个字段独立判断,可任意组合.典型用法:
- 制作"普通用户"版 schema:把 `hide_open_button` / `hide_schema_path` / `hide_output_path` / `hide_show_in_finder_button` 设为 `true`,只留表单 + 状态栏;
- 制作"只读终端"版 schema:再加 `hide_menu_bar = true`,用户只能通过键盘和弹窗交互.

同样的 `ui` 也可以写在 **manifest 顶层**,一次覆盖所有 session —— 优先级
**manifest > schema**;冲突时整个 `ui` 段由 manifest 那份接管,不做逐字段合并(每个
session 的 schema 里写的 `ui` 整段被忽略).见「多 Schema 管理」一节.

### `window`

控制窗口初始尺寸、最小尺寸、是否可缩放、是否置顶以及启动位置.7 个字段全部可选,缺失或非法时按默认值静默生效.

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
| `always_on_top` | boolean | `false` | 窗口是否始终置顶.启动期生效;运行时通过 `ConfigApp::set_window_always_on_top` 切换 |
| `position` | string \| null | `"center"` | 预设位置字符串(`topleft` / `left` / `bottomleft` / `top` / `center` / `centre` / `bottom` / `topright` / `right` / `bottomright`),**全小写无分隔** —— 写成 `top_right` 这类不报错,但也不生效.不认识的串会被整句忽略:`--validate` 会列出来运行时只打日志.与 `x` / `y` 同时给出时以本字段为准,`x` / `y` 被忽略 |
| `x` | number \| null | `null` | 启动期窗口左上角 X 屏幕坐标(像素).负数或非有限值视为非法,自动改为 `null`.仅在 `position` 为 `null` 时生效 |
| `y` | number \| null | `null` | 启动期窗口左上角 Y 屏幕坐标(像素).同 `x` |

> **多 session 模式**(manifest 注册了多个 schema)下,`window` 同时控制切换行为:在侧栏或顶部 tab 切到对应 schema 后,应用窗口会自动 resize 到该尺寸.手动拖拽窗口边界不会触发回弹.
>
> **`resizable=false` 时的细节**:egui 0.35 中 `ViewportCommand::Resizable(false)` 只控制"用户拖拽边缘缩放",OS 自带的最大化按钮、最小化按钮、菜单栏拉伸行为由系统决定,不在本字段控制范围内.
>
> **预设位置与屏幕坐标怎么选**:二选一,`position` 优先.
>
> - 只写 `position`(或不写)→ 按预设摆放;启动期要等第一帧拿到显示器尺寸才发位置命令.
> - 只写 `x` / `y` → 直接按屏幕坐标摆放,`NativeOptions` 阶段就发,不需要等.
> - 两个都写 → 以 `position` 为准,`x` / `y` 被忽略.`configen --validate` 会提示这一点
>   ——**前提是 `position` 写对了**:串要是不认识,`position` 会被当成没写,反倒轮到
>   `x` / `y` 生效,`--validate` 报的是这一条.
>
> ```json
> { "window": { "width": 720, "height": 560, "x": 120, "y": 120 } }
> ```
>
> 上面这份会把窗口摆在离屏幕左上角 (120, 120) 处.注意**不要**顺手写上 `"position": "center"` —— 那会让 `x` / `y` 失效.

### 运行时窗口 API(ConfigApp)

Schema 是**启动期配置**;运行时(ConfigApp 已构造后)需要修改窗口行为,可调用 4 个公开方法,内部走与 `queue_window_size_change` 相同的 `pending_viewport_cmds` 机制,在下一次 `ui()` 帧消费:

| 方法 | 说明 |
|---|---|
| `set_window_min_size(&mut self, w: f32, h: f32)` | 设置最小尺寸;非法值(负数 / 非有限)静默忽略 |
| `set_window_resizable(&mut self, resizable: bool)` | 切换用户拖拽缩放权限 |
| `set_window_always_on_top(&mut self, on_top: bool)` | 切换置顶;egui 0.35 通过 `ViewportCommand::WindowLevel(AlwaysOnTop/Normal)` 实现 |
| `set_window_position(&mut self, pos: WindowPositionUpdate)` | 移动窗口.`MonitorDefault` / `Coords(x, y)` / `Preset(p)` 三种形式,详见 [`docs/decisions/0004-window-extensions.md`](docs/decisions/0004-window-extensions.md) |

本 PR 不在 UI 上提供切换按钮 — 调用入口仅为 Rust API;后续 PR 会在 View 菜单或状态栏加入交互入口.

### `output`

```json
{
  "output": {
    "path": "~/.config/my-app/config.json",
    "create_parents": true,
    "save_mode": "auto",
    "auto_save_interval_ms": 150,
    "reload_policy": "on_change"
  }
}
```

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `path` | string | 必填 | 绝对路径/相对工作目录的路径或 `~/...` |
| `create_parents` | boolean | `true` | 写入前创建缺失的父目录 |
| `save_mode` | string | `auto` | `auto` 实时保存,`manual` 由 Apply 触发 |
| `auto_save_interval_ms` | integer | `150` | auto 模式的最小写盘间隔,范围 `1..=60000` |
| `reload_policy` | string | `none` | 反向 watch 外部对 output 文件的修改:`none` 完全不监听(opt-in);`on_change` 启用 FS 事件监听;未知字符串一律视作 `none` |

`path` 为空时整段 output 配置无效.`auto_save_interval_ms` 为 `0`/缺失或超过上限时使用 `150`.

#### `reload_policy` — 监听外部对 output 文件的修改

应用写入 output 文件后,其他软件(脚本 / 同步工具 / 运维)可能也会改同一份文件.把 `reload_policy` 设成 `"on_change"` 后,Configen 会用 [notify](https://docs.rs/notify)(平台原生 FS 事件)自动把外部改动反映到 UI,延迟在百毫秒级:

- 输出文件无未保存编辑 → 直接 reseed 内存 state,UI 控件值即时更新;
- 输出文件改动发生时本地有未保存编辑 → 排队到 `pending_external_changes`,状态栏出现 "↻ Reload from disk" 按钮,由用户点确认后覆盖本地编辑(避免静默丢失输入).

`reload_policy` 是 **opt-in**:缺省 `"none"` 时,所有原有行为完全保留,零侵入.存量 schema 文件无需任何改动即可继续工作.

兜底:即便 [`notify`] 在 sandbox / 网络 FS / 启动竞态下漏事件,Configen 仍保留 5s mtime 轮询 + markdown 文件(隐含的 last-resort)同步覆盖 schema 与 output 两端,所以极端环境下也不会永久错失事件.

程序按 schema 顺序输出 key,使用 2 空格缩进,并只写入 schema 声明的字段.这样可保持稳定 diff,也不会把已移除字段重新写入文件.


## 配置项 key 的点号路径(嵌套 JSON)

`configs[].key` 默认是 output 顶层的字段名.从 Configen 0.4 开始,**key 中出现 `.` 时会被解释为 JSON 层级分隔符** —— 这让一份扁平 schema 直接产出有结构的嵌套 output,不必为每个层级写一份 schema.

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

### 行为细节

- **UI 仍按扁平 key 处理**:label 旁悬停提示显示完整 key(如 `server.host`),撤销栈 / 自动保存计时器 / 字段搜索 / 单字段重置等内部数据结构都不感知层级.也就是说"嵌套"只在 output 序列化时发生,UX 上零额外成本.
- **顺序按 schema 声明**:同一父对象内的兄弟字段按 `configs` 数组顺序写入,所以即便 schema 中 `server.port` 排在 `server.host` 之前,output 也保留这个顺序.
- **读取对称**:启动时从 output.json 读回已有值时,`read_output` 沿路径取叶子;中间节点不是 object、叶子类型不匹配、或路径缺失 → 该 key 不出现在结果中,UI 回退到 `default`.
- **支持任意深度**:`a.b.c.d` 这样的多层 key 同样合法,产出 `{a:{b:{c:{d:...}}}}`.
- **不影响顶层字段**:顶层 schema 字段(`title` / `output` / `post_save` 等)不使用点号路径语义,行为不变.

### 路径冲突校验

为了让点号路径语义清晰可推断,Configen 启动时**对整组 key 做路径结构校验**.任何冲突都视为整个 schema 结构非法,程序回退到内置默认 schema 并在启动告警弹窗中提示"schema 配置路径冲突",不会静默保留一部分.

| 情形 | 示例 | 判定 |
|---|---|---|
| 完整路径重复 | `host` 出现两次 | 非法 — 提示 `"host" 重复声明` |
| 叶子与对象冲突(顺序无关) | 同时声明 `server` 和 `server.host` | 非法 — 提示 `'server' 不能同时作为配置值和对象(与 'server.host' 冲突)` |
| 空路径段 | `.host` / `server.` / `server..host` | 非法 — 提示对应的原始 key 含空段 |
| 兄弟字段共享父对象 | `server.host` + `server.port` | 合法 |
| 任意深度的兄弟嵌套 | `a.b.c` + `a.b.d` | 合法 |

校验失败的 schema 不会进入 UI 渲染;但程序仍会正常启动,使用内置默认配置继续运行,修复文件后通过 `File → 重载 schema` 重试即可.

> 这是**整体 schema 级别**的拒绝,与单个 `configs` 元素的字段类型/范围校验不同(后者是单项静默丢弃,前者直接回退默认 + 告警).

## 配置项

每个 `configs` 元素包含以下字段:

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `key` | string | 是 | output 中的 JSON key,必须非空 |
| `label` | string | 是 | UI 显示名称 |
| `type` | string | 是 | 控件类型 |
| `default` | JSON value | 是 | 默认值,类型必须匹配 `type` |
| `options` | string array | `string_enum` / `multi_enum` 必填 | 枚举候选项;`combo` 用它当**建议**(不校验),`string_list` / `key_value` 不需要。写在其余类型上会被 `--validate` 报出来 |
| `option_values` | JSON object | 否 | `string_enum` 可选:label → 落盘值的映射表,keys 须与 `options` 严格相等;value 可为任意 JSON scalar。**只对 `string_enum` 生效** |
| `size` / `color` | number / string | 否 | label 和控件字号 / 颜色 |
| `text_width` / `multiline_rows` | number / integer | 否 | 编辑器宽度 / 多行行数(含义随类型变化,见下)。`text_width` 只对有输入框的六种类型生效,`multiline_rows` 只对 `string` 的多行分支生效 |
| `actions` | array | 否 | 字段旁的命令按钮列表,适用所有字段类型 |
| 样式定制(详细见 [`docs/style-guide.md`](docs/style-guide.md)) ||||
| `emphasis` / `accent` / `accent_width` | string / string / number | 否 | label 强调(`strong`/`normal`/`weak`)/ 左侧色条 + 宽度 |
| `background` / `border_color` / `border_width` / `radius` | string / string / number / number | 否 | 容器背景 / 边框色 / 边框宽 / 圆角 |
| `padding` / `margin` | int[4] / int[2] | 否 | 行内 [L,R,T,B] / 行外 [T,B] 间距 |
| `align` / `width` | string / string | 否 | `left`/`center`/`right` / `fill`/`auto` |
| `preset` | string | 否 | 快速预设:`card`/`flat`/`underlined`/`bordered`/`minimal`/`ghost`/`pill`/`outlined` |
| `description` / `prefix` / `suffix` | string / string / string | 否 | 控件下方辅助说明 / label 前后装饰文本 |
| `divider` | bool / string | 否 | `true` 画线 / `"above"` 标题上方 / `"below"` 字段下方 |
| `tooltip` | string | 否 | 自定义 hover 文本(空串关闭) |
| `disabled` / `hidden` | bool / bool | 否 | 控件灰显 / 不渲染 |
| `disabled_tooltip` | string | 否 | 灰显时 hover 显示的说明;缺省「此字段已锁定,不可编辑」,空串关闭 |
| `group` | string | 否 | 引用顶层 `groups[]` 的归属 |
| 范围 / 提示 / 校验 ||||
| `min` / `max` / `step` | number / number / number | 否 | clamp 范围 + 步长。**只对 `number` / `integer` 生效** —— 给 `string` 配 `min` 不会限长度,输入框一个字符都不拦 |
| `placeholder` | string | 否 | 灰色 hint_text(聚焦时消失)。**只对 `string` / `path` / `string_list` / `combo` / `key_value` 生效**(这五种类型才有输入框) |
| `secret` | bool | 否 | `string` 字段渲染成掩码输入框 + 「显示 / 隐藏」切换(见下) |
| `monospace` | bool | 否 | `string` / `string_list` 用等宽字体渲染(代码、路径、正则) |
| `pattern` | string | 否 | string 字段的正则校验(**子串匹配**,要整串匹配请自己写 `^...$`)。不匹配时字段下方标红,**只提示、不阻断保存**;值为**空串时不校验** —— 空是"还没填",不是"填错了" |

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
  一致;`--validate` 能直接报出来.
- 提示文本显示为 `正则: <pattern>`,与 `description` 一起出现在字段下方.

鼠标悬停 label 会显示字段 key(或自定义 `tooltip`).

字段值不同于 `default` 时,label 末尾会追加一个 `*`,悬停时提示"已修改:右键可重置为默认",
右键控件即可重置。长表单里"我改过哪些"是最常问的问题,而这个能力此前完全藏在右键菜单里,
没有任何视觉线索指向它。

**这个标记缺省关闭**,要 `[ui] show_modified_marker = true` 才打开 —— 每个改过的字段
尾巴都挂一个字符,长表单里读起来碍事。关掉只影响这个 `*`:悬停提示与右键"重置为默认"
照常,下面的「只看已修改」过滤也不受影响。

> 用 ASCII 的 `*` 而不是 `●` / `•`:后者依赖字体里有没有该字形,缺了会画成豆腐块,
> 而 headless 测试看不出来(galley 里仍是原文,宽度也非零)。

### 过滤字段

长表单里靠滚动找字段很累,有两个过滤条件,都在**同一条过滤条**上:

- **搜索**(`Cmd/Ctrl+F`):按 label 或 key 过滤,大小写不敏感。
- **只看已修改**:只留下值不等于 `default` 的字段,从 `View → 只看已修改字段` 打开。

两者可同时生效(「搜索命中的 ∩ 已修改的」)。过滤粒度是「顶层字段 + 整组」:组内任一
字段命中就让整组照常渲染,不做组内逐项过滤 —— 但命中的那条 label 会带下划线,所以整组
显示出来也一眼看得出是哪个。

**为什么"只看已修改"不是独立开关**:它和搜索一样会让字段凭空消失。打开它时过滤条一定
会出现,`×` 和 `Esc` 也一定把两个条件一起关掉 —— 否则会出现「字段不见了,但控制它的
控件也已经跟着消失」这种用户无从恢复的状态。

**过滤条件一变,命中所在的分组会被展开,并滚到第一条命中**。不做展开的话搜索会静默地
少给结果:组内字段命中就让整组照常渲染,但分组若正折叠着,命中的那条根本不画出来 ——
用户看到的是一片折叠的组标题,和「没有匹配的字段」在观感上没区别。光展开也还不够:
命中埋在长分组深处时视图还停在组标题上方,你照样得自己往下翻 —— 所以同一次下发里
把第一条命中滚到视野中央。

两者都只在**条件变化的那一次**下发,不是每帧都下发,所以搜索期间你照样能手动折叠某个组、
手动滚开去看别的,它们都不会被弹回来。展开会**保持**(与 `View → 展开全部分组` 同语义),
关掉搜索时不会自己收回去。

"第一条命中"按**渲染顺序**取,不是按 schema 里 `configs` 数组的顺序 —— 两处各算一套的话,
分组和顶层字段交错时就可能滚到第二条上去。

分组多的时候不必逐个点开:`View → 展开全部分组` / `折叠全部分组` 一次开合当前**看得见**
的分组。被过滤掉的分组和非当前 tab 的分组不受影响 —— 一次点击不该改动用户看不见的东西。

### 字段类型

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
但点号路径层面的冲突(完整路径重复、叶子与对象冲突、空路径段)会直接判整个 schema 非法,回退内置默认并弹告警;详见上文「路径冲突校验」.

### 颜色控件 (`type: "color"`)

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
`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `black` / `white`.
写法不合法 → 该项被丢弃,`--validate` 会直接报出来.

**落盘值与编辑值的关系**:

- 打开程序不会改写存量值。`default: "red"` 就一直落盘 `"red"`,
  只有用户真的动了控件才写成规范化后的 `"#DC5050"`。
  这与 TOML 的「schema-managed 范围外不动」是同一条原则。
- hex 输入框接受 `#abc` 这类简写,失焦后显示规范化成 `#AABBCC`,
  让用户看到真正会落盘的字面量。

**透明度 `alpha`**:默认 `false`,只编辑 RGB,落盘恒为 6 位 `#RRGGBB`。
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
下游解析要同时兼容。

> **注意**:egui 的取色器内部按预乘 alpha 存储,alpha 接近 0 时 u8 精度不足以还原 RGB
> (例如 `#4990C801` 往返后会变成 `#0000FF01`)。需要「颜色固定 + 透明度可变」时,
> 拆成两个字段比放在一个 8 位 hex 里更稳妥。

`alpha` 写在非 `color` 类型上不会生效,`--validate` 会告警。

### 路径控件 (`type: "path"`)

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
多出一个「选择…」按钮,复用同一个对话框实现:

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
大小写不敏感。写到无法识别的值会静默回退 `file`,`--validate` 会告警。

**落盘值原样保留你写的内容** —— 不展开 `~`、不转绝对路径。对话框选中的路径则是系统给出的
绝对路径,直接写入。这条与 TOML 的「schema-managed 范围外不动」是同一条原则:
工具不该擅自改写用户没碰过的字段。

`type: "path"` 不校验路径是否存在 —— 「必填」「必须存在」这类约束用 `pattern`
或 action 的 `file_exists` 条件表达,不是 schema 的职责。

> 对话框在 UI 线程上**阻塞**执行(与「打开输出文件」同一个机制)。
> 如果连续点多个「选择…」,对话框会依次弹出。

### 掩码输入 (`secret`)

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

**它只防肩窥,不保密**:落盘仍是明文,与不加 `secret` 时完全一样。
「显示」状态不入 state、不落盘 —— 它是这一屏的观看姿势,不是配置内容,关掉程序即忘。

要真保密(比如存进钥匙串),请用 action 把值交给外部命令处理,别指望这个开关。

`secret` 写在非 `string` 类型上不会生效,`--validate` 会告警。

### 多选枚举 (`type: "multi_enum"`)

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
其余值或缺省 → 横向 toggle 标签行(选项多时自动换行)。

两条值得注意的约定:

- **落盘数组的顺序恒与 `options` 一致**,而不是点击顺序。否则同一组选择在不同人手里
  会写出顺序不同的数组,`git diff` 看着像改了配置,其实只是勾选次序不同。
- **存量值不会被顺手重排**。手写进去的 `["preview", "editor"]` 在界面上照常显示为
  两个都选中,只有你**真的再点一次**才会被规范化成 `options` 顺序 —— 与「不擅自改写
  用户没碰过的字段」是同一条原则。

`options` 里没有的元素、重复元素、非字符串元素都会让该配置项被丢弃,`--validate` 会
直接报出来。空数组是合法状态(表示一个都不选)。

### 字符串列表 (`type: "string_list"`)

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
  多选是"从候选里挑几个",列表是"随便写几条")。
- 空列表、空条目都合法:新建一行还没来得及输入时就是空串,强行过滤会把用户正在
  敲的那一行删掉。
- 落盘顺序即用户看到的顺序。每行尾部有「↑」「↓」可以上下交换(首行的「↑」、末行的「↓」
  是禁用态);**不支持拖动排序** —— 拖拽要引入一个状态机,而上下按钮已经够用。
  顺序对 `search_roots` 这类字段是有意义的,所以这一步不能省。
- `text_width` 控制每行输入框宽度;`placeholder` 是每行的灰色占位提示。
- 声明 `path_kind` 后每行都是路径,行尾出现「选择…」按钮;`monospace: true` 让
  路径按字符对齐(路径这种内容等宽才好读)。两者可独立使用。

### 键值对 (`type: "key_value"`)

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

- `default` 必须是 JSON 对象,且**键与值都是字符串**(嵌套对象 / 数字 / null 都会让该配置项被丢弃)。
- **键不能为空、不能重复** —— JSON 对象表达不了重复键。值可以先留空(先写键再写值)。
- **编辑期间整批不合法时不提交**:内容留在输入框里,下方标红说明哪里不对。这条是必须的 ——
  每敲一下都提交的话,把键从 `A` 改成 `B` 的中途(键被清空)会覆盖掉别的行。
- 键序即你写的顺序(`serde_json` 开了 `preserve_order`),纯展示不会顺手排序。
  每行尾部有「↑」「↓」可以上下交换(首行的「↑」、末行的「↓」是禁用态)。
  键序会原样落盘,所以挪一个键过去只能删了重加、值还得重新敲 —— 这两个按钮不是装饰。

### 可编辑下拉 (`type: "combo"`)

文本框 + 右侧「候选」下拉。**候选只是建议** —— 可以下拉挑一个,也可以直接敲一个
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

所以要「只能选这些」用 `string_enum`,要「推荐这些但允许自己写」用 `combo`。

不支持 `option_values`:自由输入的值没有 label → value 的映射可言,写在 `combo` 上
会被 `--validate` 报出来。

> `multi_enum` **不支持** `option_values`:落盘是数组,再逐项映射成 scalar、读回时
> 还得反查,收益不抵复杂度。写在 `multi_enum` 上会被 `--validate` 报出来
> (同理,`option_values` 用在 `string_enum` 以外的类型上现在也会告警)。

### 日期控件 (`type: "date"`)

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
程序就把用户的配置文件改了。往返判据让这类输入直接判非法,宁可不认。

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

auto 模式下这次回退会**落盘**:打开程序就等于把非法值修正成了 `default`。想先
确认再改,用 `--validate` 或手动模式。

`--validate` 只校验 schema 定义(`default` 必须是合法日期),**不读 output**:

```
$ configen --validate s.json
error: 配置项 "license_expires_at":type: "date" 的 default "2027/12/31" 不是合法日期(需要 YYYY-MM-DD,且该日期真实存在)
s.json 校验失败:1 项错误
$ echo $?
1
```

`date` 用不上 `options` / `option_values` —— 日历本身就是候选集合,再叠一层枚举
没有意义。写在它上面 `--validate` 都会告警并忽略。

### 字号和颜色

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

`string_enum` 可选 `option_values` 字段,把 UI 标签映射到写入 output 的实际值(可任意 JSON scalar).
keys 必须与 `options` 严格相等:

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

`color` 支持 `#RGB` / `#RRGGBB` / 无 `#` 的 hex,以及以下名称:

`red` / `green` / `blue` / `yellow` / `orange` / `purple` / `gray` / `grey` / `black` / `white`.

无法解析的颜色会使用主题默认颜色.

## 全局字体配置

`schema` 或 `manifest` 顶层可以声明 `font` 对象,作为所有字段的全局默认字体.字段级 `size` / `color` 仍可单独覆盖,语义与现有「字号和颜色」一致.

### 字段

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `family` | string | 无 | 系统字体家族名;**支持逗号分隔的 fallback 链**,如 `"Helvetica Neue, Helvetica, sans-serif"`.font-kit 按顺序尝试,全部找不到时按 warn + 自动 fallback 处理,不阻断启动. |
| `style` | string | `normal` | `normal` / `italic` / `oblique`. |
| `weight` | integer | 缺省 | CSS font-weight 数字,`100..=900`.缺省由 family 自身 face 决定. |
| `path` | string | 无 | 本地 .ttf/.otf 绝对路径;提供时优先级高于 `family`. |
| `default_size` | number | 缺省 | 全局 label 默认字号(pt).会同时按比例缩放 `spacing`,避免按钮过高或过低. |
| `default_color` | string | 缺省 | 全局 label 默认颜色(hex / named color).字段级 `color` 仍可覆盖. |
| `face` | string | 无 | family 内的精确 face,关键字模糊匹配("Bold" / "Bold Italic" / "Light").失败回退到 weight/style best_match. |

### 优先级

`manifest.font` > 首个 active session 的 `schema.font` > 现有默认 CJK fallback.

- manifest 模式下:`manifest.font` 存在则直接生效,无视所有 schema 的 `font`.
- legacy 模式或 manifest 未声明 `font`:取首个加载的 schema 的 `schema.font`.
- 都没有:维持 Configen 既有 CJK 字体自动加载行为(无需任何改动).

### 示例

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

### Fallback 链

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
- 链中所有 family 都找不到时,等同于单 family 找不到 → 自动 fallback 到 CJK,不阻断启动
- 含空格的字体名无需额外引号(JSON 字符串已在外层引用):

```json
{ "family": "Helvetica Neue, Helvetica" }
```

### 经典系统字体 family 示例

下表汇总各平台常用、好用的系统字体,你可以直接拷贝对应的 `family` 字符串填到 `font.family` 里.font-kit 会按声明顺序尝试,链中任一命中即用,全部找不到时自动 fallback 到 CJK.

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

### 精确 face 选择(`face` 字段)

如果 family 下有多个 face(Bold / Light / Italic 等),而 `weight` + `style` 的 best_match 选不到你想要的(比如想强制用 `Bold Italic`),可以用 `face` 字段:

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

**算法**:对每个候选 face 推导 keyword 集合(基于其 `weight` + `style` Properties),与用户输入做子串匹配;全部命中时按 (命中数, keyword 集大小) 取最优.

**失败行为**:`face` 模糊匹配找不到时,**自动回退到 `weight` + `style` best_match**,不阻断启动.例如用户写 `"Bold Italic"` 而字体没这个 face,仍会返回一个最接近的 face.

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

**局限性**:egui 0.35 走 ab_glyph 静态光栅化,运行时不能再调 weight/width;`face` 是一次性加载选择.若要 OpenType Variable Fonts 运行时切 axes(更高级),egui 当前栈不支持.

### `manifest.json` 中

```json
{
  "version": 1,
  "schemas": [...],
  "font": {
    "family": "PingFang SC, Helvetica Neue, Helvetica, Arial, sans-serif"
  }
}
```

### 找不到字体时的行为

按 Configen 既有契约:

- 启动期日志打 warn(不阻断启动).
- 自动 fallback:CJK 字体仍会加载到 Proportional / Monospace 的尾部作为兜底.
- 中文 label 仍然能正常显示(由 CJK fallback 提供 glyph).

### 字段级覆盖仍然生效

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

### 文本宽度和多行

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

## UI 样式定制

每个 ConfigItem 支持丰富的视觉定制字段,从单字段的强调 / 色条到整组的可折叠卡片容器.所有字段缺省时维持老的外观,完全向后兼容.

快速一览:

- **强调**:`"emphasis": "strong"`(字号 × 1.10)或 `"weak"`(× 0.92).
- **左侧色条**:`"accent": "#4A90E2"` + `"accent_width": 4.0`.
- **卡片样式**:`"preset": "card"`(浅背景 + 1px 边框 + 圆角 4 + padding/margin 合理预设).
- **分组**:`groups[]` 顶层数组,每个 group 内嵌 items + 自己的容器样式.
- **状态**:`"hidden": true` 不渲染、`"disabled": true` 灰显.

完整字段语义、preset 表格、渲染顺序、链式方法、常见模式:**[`docs/style-guide.md`](docs/style-guide.md)**.

**设计系统推荐先读** [`docs/style-guide.md` §6–§13](./docs/style-guide.md):设计原则 / 推荐调色板 / 字号梯度 / 间距栅格 / 暗色模式行为 / 动画原则 / 可访问性 / 快速入门 8 个最小可复制片段.

## 统一 Action 表 (`[actions.*]`)

> **本节是新写法.** 「点击按钮 / 保存后 / 加载后执行外部命令」三种触发时机收敛成**同一张表** `[actions.<name>]`.
> 旧的 [`[[configs.actions]]`](#字段命令按钮-actions) 与 [`[post_save]`](#post_save) **完全兼容**,是同一套机制的别名 ——
> 三种写法都归一到同一个注册表,运行时只有一条执行路径,因此三者的超时 / 串行 / 阻塞语义完全一致.

`[actions.<name>]` 的表名(如 `sync`)是这条 action 的**稳定名字**,用作日志与错误历史里的来源标签 `action:sync`.

```toml
[actions.sync]                    # 一条名叫 sync 的 action
trigger = "save"                  # click(默认)/ save / load

timeout_ms = 30000                # 每条命令的默认超时,范围 1..=600000
stop_on_error = false             # 失败后是否停止后续命令
parallel = false                  # 批内并行;与 serial 命令互斥(serial 优先)
cwd = "${output_dir}"             # 工作目录,支持占位符
stdin = "y\n"                     # 写入子进程 stdin 的内容(写完即关闭)

[actions.sync.env]                # 注入子进程的环境变量(叠加在父进程环境之上)
TARGET = "prod"

[actions.sync.when]               # 整批的执行条件,不满足则整条跳过
file_exists = "${output_path}"

[actions.sync.retry]              # 默认重试策略
attempts = 3                      # 总尝试次数(含首次);1 = 不重试,上限 10
delay_ms = 100                    # 基准等待间隔,上限 60000
backoff = "exponential"           # none(默认)/ linear / exponential

[actions.sync.blocking]           # 执行期间禁用整个界面(仅 save 触发)
text = "正在同步配置…"

[[actions.sync.commands]]         # 命令列表,按数组顺序执行
command = "rsync"
args = ["-a", "${output_path}", "nas:/backup/"]
serial = true                     # 该命令的多次触发串行执行
timeout_ms = 1500                 # 单条覆盖整批

[[actions.sync.commands]]
command = "echo done"
shell = true
```

### 触发时机 (`trigger`)

| 值 | 何时执行 | 必填字段 |
|---|---|---|
| `"click"`(默认) | 字段旁的按钮被点击 | `item`(挂在哪个字段)+ `label`(按钮文字) |
| `"save"` | output 写盘成功后 | 无 |
| `"load"` | schema 加载 / 会话启动后一次 | 无 |

`click` 与 `save` 可以混用:同一份 schema 既挂按钮又配保存钩子时,注册表里是两条独立 action,各自带独立 origin 标签,日志和错误历史可分别追溯.

`trigger = "load"` 在 schema 就位后跑一次:启动加载(有 manifest 与 legacy 两条路径)和
外部改动触发的 schema 重载,各派发一遍.输出路径此刻可能尚未确定(legacy 模式无 `output` 段),
`${output_*}` 系列占位符解析为空串而不是报错.

### action 字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `trigger` | string | `"click"` | 触发时机,见上表.⚠️ **拼错是硬错误**:`trigger` / `backoff` 这类枚举字段只认字面量,写错会让**整份 schema 解析失败**并回退到内置默认 schema(弹 Parse 告警),不是静默回退 |
| `label` | string | 无 | 展示名;`click` 必填(即按钮文字),trim 后为空则整条丢弃 |
| `item` | string | 无 | `click` 必填:按钮挂在哪个字段的 key 上 |
| `enabled` | boolean | `true` | `false` 时整条丢弃(与 `[post_save] enabled = false` 对齐) |
| `confirm` | boolean | `false` | 执行前弹模态二次确认(仅 `click`) |
| `confirm_message` | string | `确认要执行: <label> 吗?` | 确认弹窗文案;建议说明**后果**而非重复提问 |
| `commands` | array | 必填 | 命令列表;空 `command` 的项在 parse 阶段被丢弃,全部为空则整条丢弃 |
| `timeout_ms` | integer | `30000` | 每条命令的默认超时,范围 `1..=600000`,越界静默回退默认 |
| `stop_on_error` | boolean | `false` | 某条失败后是否停止执行后续命令 |
| `parallel` | boolean | `false` | 批内并行;任一条命令 `serial = true` 时本字段被强制回 `false` |
| `cwd` | string | Configen 进程 cwd | 工作目录,支持占位符 |
| `stdin` | string | 无 | 写入子进程 stdin 的内容(写完即关闭);`None` 时不重定向 |
| `env` | table | `{}` | 注入的环境变量,值支持占位符 |
| `when` | table | 无 | 执行条件,见 [执行条件](#执行条件-when) |
| `retry` | table | 不重试 | 默认重试策略,可被单条命令覆盖 |
| `blocking` | table | 无 | **存在即锁定界面**(仅 `save` 触发),见 [阻塞执行](#阻塞执行-blocking) |
| `pending_text` | string | `正在执行: <label>` | 触发瞬间 toast 文案 |
| `pending_background` | string | `#82B4E6`(浅蓝) | 触发瞬间 toast 背景色 |
| `success_text` | string | `已完成: <label>` | 全部成功后的 toast 文案(仅 `click`) |
| `success_background` | string | `#4FA85F`(绿色) | 全部成功后 toast 背景色(仅 `click`) |
| `size` / `color` / `background` | number / string / string | 见 [按钮字段](#按钮字段) | 按钮外观(仅 `click`) |

> 按钮的**水平位置**是字段级属性 [`actions_align`](#按钮字段),不是 action 级:egui 的一行布局没法让同一字段上的按钮各自左右分开.同一字段上 DSL 按钮之间按表名字典序排列,旧 `[[configs.actions]]` 按钮先占位.

### 命令字段 (`commands[]`)

命令沿用 `post_save` 的 [`ShellCommand`](#post_save),并额外接受三个可选覆盖:

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `command` | string | 必填 | 可执行文件路径,或 `shell = true` 时交给 shell 的整串 |
| `args` | array | `[]` | 直接执行模式的参数列表;`shell = true` 时被忽略 |
| `shell` | boolean | `false` | `true` 时整串交给 `/bin/sh -c`(Windows:`cmd /C`) |
| `serial` | boolean | `false` | `true` 时该命令的多次触发串行执行,见 [串行执行](#串行执行serial) |
| `timeout_ms` | integer | 继承整批 | 单条超时覆盖,优先级:**单条 → 整批 → `30000`** |
| `when` | table | 无条件 | 单条执行条件,不满足则跳过这一条(其余照跑) |
| `retry` | table | 继承整批 | 单条重试覆盖,优先级:**单条 → 整批 → 不重试** |

### 执行条件 (`when`)

`when` 描述的是**触发那一刻的界面 / 进程状态**,在 UI 线程上求值(不是命令跑起来时才判断),语义与 [`show_when`](docs/style-guide.md) 对齐.不满足时整条 action 或单条命令**跳过**,`click` 触发会弹一次 `条件不满足,未执行: <label>` 的提示.

顶层多个字段之间是 **AND**;需要 OR 用 `any`,取反用 `not`:

```toml
[actions.deploy.when]
file_exists = "${output_path}"                  # 输出文件已存在
env_set = "DEPLOY_KEY"                          # 环境变量已设置且非空
state = { key = "enable_deploy", equals = true } # 与 show_when 完全同语法
env_equals = { key = "CONFIGEN_ENV", value = "prod" }

[actions.deploy.when.any]                       # 任一子条件成立
# ...
```

| 子条件 | 类型 | 说明 |
|---|---|---|
| `state` | table | 字段条件,语法与 `show_when` 一致 |
| `file_exists` / `file_missing` | string | 该路径存在 / 不存在(文件或目录),支持占位符 |
| `env_set` | string | 该环境变量存在且非空 |
| `env_equals` | `{ key, value }` | 该环境变量精确等于指定值(不做 trim / 大小写归一) |
| `all` / `any` / `not` | array / object | 全部成立 / 任一成立 / 取反;可嵌套 |

### 重试

```toml
[actions.sync.retry]
attempts = 3            # 总尝试次数(含首次);1 = 不重试
delay_ms = 100          # 基准等待间隔
backoff = "linear"      # none(固定)/ linear(第 n 次等 delay_ms × n)/ exponential(× 2^(n-1))
```

`attempts` 范围 `[1, 10]`,越界回退 `1`;`delay_ms` 上限 `60000`,越界回退 `0`(立即重试);单次等待不超过 `60000`.单条命令可以用 `retry = { attempts = 2, delay_ms = 50 }` 内联覆盖.

### 串行执行 (`serial`)

`commands[].serial: true` 时,该命令的所有触发(自动保存 / 手动 Apply / 按钮点击)通过共享后台 worker **按顺序串行执行**,保证同一时刻只有一个该命令的实例在运行;默认 `false`(并发执行,历史行为).适用场景是并发执行会与自身竞争的命令,例如 `rsync` 同步同一文件 —— 快速切换配置时并发多个 rsync 会让远端拿到不一致的快照.详见 [`serial` 专节](#串行执行serial).

### 阻塞执行 (`blocking`)

`[actions.<name>.blocking]` **存在即生效**:该 action 执行期间整个界面(菜单栏 / 表单控件)被禁用并显示居中提示,直到所有命令跑完(成功或失败)才解锁.仅 `save` 触发有此概念;异步 `click` 按钮不锁界面.

```toml
[actions.sync.blocking]
text = "正在同步配置…"      # 缺省 "正在执行保存后命令…"
background = "#1E1E2E"     # 缺省无背景
color = "#CDD6F4"          # 缺省主题前景色
size = 18                  # 缺省主题字号(px)
```

命令仍在后台线程执行(不卡死事件循环),`blocking` 只控制界面是否锁定,与 `commands[].serial` 正交,两者可组合.

### 占位符

`${...}` 在**触发那一刻**替换一次.替换范围:直接执行模式只替换 `args`,shell 模式只替换 `command` 整串(与 [`${output_path}`](#output_path) 的历史语义一致);此外 `cwd` / `env` 的值 / `stdin` / `when` 里的路径与环境变量名同样会替换.

| 占位符 | 含义 |
|---|---|
| `${output_path}` | output 文件的绝对路径 |
| `${output_dir}` | output 文件所在目录 |
| `${output_file}` | output 文件名(带扩展名) |
| `${output_stem}` | output 文件名(不含扩展名) |
| `${output_ext}` | output 扩展名(带前导点,如 `.json`);无扩展名时为空串 |
| `${manifest_title}` | manifest 顶层 `title`;缺省回退到 schema 的 `title` |
| `${schema_title}` | schema 的 `title` |
| `${action_name}` | 本条 action 的表名(如 `sync`) |
| `${item_key}` | 触发字段的 key(仅 `click`) |
| `${item_label}` | 触发字段的 label(仅 `click`) |
| `${item_value}` | 触发字段的当前值(仅 `click`;字符串不加引号,数组 / 对象为紧凑 JSON) |

规则:

- **大小写不敏感**:`${OUTPUT_PATH}` 与 `${output_path}` 等价.
- 只认完整 `${ident}`(`ident` = `[A-Za-z_][A-Za-z0-9_]*`),所以 `${1}` / `${@}` 这类 **shell 位置参数原样保留**.
- **未识别**的 ident 原样保留(不报错、不置空),`awk '{print ${1}}'` 这类合法 shell 片段不会被误伤.
- **已识别但没有值**的 token 替换为空串 —— "此时确实没有值"与"名字拼错"语义不同.
- 单次线性扫描,替换结果里恰好含 `${...}` 不会被二次替换.

> 用户可控内容(schema 里的字段值经 `${item_value}` 进入命令)在 shell 模式下必须自行正确引用,见 [安全建议](#安全建议).Configen 不对占位符做转义 —— 由 schema 作者控制.

### 校验与丢弃规则

以下情况会在 parse 阶段**静默丢弃整条 action**(只写 `info!` 日志,不弹告警,不影响同一份 schema 里的其他 action):

- `enabled = false`.
- `command` trim 后为空的命令(逐条丢弃);全部命令都被丢弃时整条丢弃.
- `trigger = "click"` 但缺 `label`(trim 后为空).
- `trigger = "click"` 但缺 `item`,或 `item` 指向的字段不存在.

`timeout_ms` / `retry` 的越界值静默回退默认;`parallel = true` 与 `serial` 命令同时出现时 `parallel` 被强制回 `false`(以 `serial` 为准,保证"同一命令同一时刻只有一个实例").

注意区分两类错误:上面这些是**宽容回退**(丢一条 / 回默认值);而**枚举字面量写错**(`trigger` 的非枚举值、`backoff` 的非枚举值)是**硬错误** —— 整份 schema 解析失败,应用回退到内置默认 schema 并在启动时弹 Parse 告警.

### 错误和日志

三种触发共用同一套反馈通道:失败时底部常驻红色 toast + 状态栏红点 + 错误历史窗口,每条带 `action:<name>` 来源标签.日志落在 `~/.configen/logs/post_save/`.完整说明见 [`post_save` — 错误和日志](#错误和日志).

## 字段命令按钮 (`actions`)

> **别名写法**:本节描述的 `configs[].actions` 是 v{{VERSION}} 之前的写法,等价于 [`[actions.<name>] trigger = "click"`](#统一-action-表-actions) + `item`.两种写法可以混用,行为完全一致;新 schema 建议用统一表(能多用 `env` / `cwd` / `retry` / `when` 等能力).

`configs[].actions` 在每个字段控件的右侧追加可点击的命令按钮.点击按钮会先保存当前配置,然后在后台线程执行该按钮的 `commands`,失败反馈复用 `post_save` 的 toast / 状态栏红点 / 错误历史窗口.

> 点击按钮触发的"先保存"会顺带执行 `post_save`(若启用),所以一次点击可能同时跑出"保存后钩子"和"按钮命令"两组后台任务.二者各自带独立 origin 标签,日志和错误历史可分别追溯.

按钮结构和 [`ShellCommand`](#post_save) 共享同一种 `commands` 语法,因此 `${output_path}` 占位符和 shell 模式都适用.按钮适用于所有字段类型(含 `color` / `path` / `multi_enum` / `string_list`).

```json
{
  "key": "product_config",
  "label": "成品料号上传信息:",
  "type": "string_enum",
  "default": "819G-A928-K271",
  "options": ["819G-A928-K271", "819G-A928-K371", "819G-A928-K471"],
  "actions": [
    {
      "label": "上传",
      "size": 16.0,
      "color": "#0066CC",
      "background": "#E6F2FF",
      "timeout_ms": 15000,
      "commands": [
        {
          "command": "~/Library/Application Support/Configen/upload_product_config.sh",
          "shell": true
        }
      ]
    },
    {
      "label": "同步",
      "size": 16.0,
      "color": "#009966",
      "background": "#E6F8F0",
      "timeout_ms": 15000,
      "commands": [
        {
          "command": "~/Library/Application Support/Configen/rsync_config.sh",
          "shell": true
        }
      ]
    }
  ]
}
```

### 按钮字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `label` | string | 必填 | 按钮显示文字;trim 后空字符串会被丢弃 |
| `size` | number | None | 按钮文字字号,单位 pt |
| `color` | string | None | 按钮文字色,hex / 命名色 |
| `background` | string | None | 按钮填充色,hex / 命名色 |
| `pending_text` | string | `正在执行: <label>` | 点击瞬间弹出的 toast 文案 |
| `pending_background` | string | `#82B4E6`(浅蓝) | 点击瞬间 toast 背景色 |
| `success_text` | string | `已完成: <label>` | 全部成功时弹出的 toast 文案 |
| `success_background` | string | `#4FA85F`(绿色) | 全部成功 toast 背景色 |
| `timeout_ms` | integer | `30000` | 每条命令独立超时,范围 `1..=600000` |
| `stop_on_error` | boolean | `false` | 失败时是否停止后续命令 |
| `commands` | array | 必填 | 顺序执行的命令列表 |

### 校验规则

- 空 `label` / 空 `commands` 的按钮会被静默丢弃,不影响其他按钮或整个 item.
- 全部按钮非法时 `actions` 等同未配置,UI 不渲染按钮.
- 按钮不区分 `enabled` 字段(点击本身就是触发器).

### 提示与反馈

按钮点击后的完整生命周期(每段 toast 都可以通过 `pending_text` / `pending_background` / `success_text` / `success_background` 字段自定义):

- 点击瞬间:**浅蓝** Info toast,3s 自动消失.
- 全部成功:**绿色** Success toast,3s 自动消失.
- 任一失败:红色 persistent toast(需手动关闭),例如 `action:product_config.upload:1/2 条失败(...)`.

默认 toast 颜色:

| 阶段 | 默认背景色 | 说明 |
|---|---|---|
| 点击瞬间 | `#82B4E6`(浅蓝) | 与按钮通用 Info toast 的深蓝区分 |
| 全部成功 | `#4FA85F`(绿色) | 与通用 ToastKind::Success 深绿区分 |
| 失败 | 红 | 复用已有错误 toast |

后台线程串行执行 `commands`,与 `post_save` 共用一条事件通道.失败时状态栏红点 + 错误历史窗口都标注来源;错误历史窗口每条带 `[action:product_config.upload]` 来源标签和 `Open log` 入口.错误日志写入 `~/.configen/logs/post_save/`(与 `post_save` 同目录),可通过 `Open log` 在 Finder / Explorer 中定位.

## `post_save`

> **别名写法**:`[post_save]` 是 v{{VERSION}} 之前的写法,等价于 [`[actions.<name>] trigger = "save"`](#统一-action-表-actions)(旧写法固定使用 `post_save` 这个名字,因此日志来源标签逐字保持 `post_save`).两种写法可以混用,行为完全一致.

`post_save` 在 output 文件保存成功后执行外部命令.命令运行在后台线程,不会阻塞界面.命令失败不会回滚已经写入的配置文件,因此 output 始终代表用户已确认的配置状态.

```json
{
  "post_save": {
    "enabled": true,
    "timeout_ms": 30000,
    "stop_on_error": true,
    "commands": [
      {
        "command": "/Users/me/scripts/reload.sh",
        "args": ["--config", "${output_path}"]
      },
      {
        "command": "printf '%s\\n' 'saved ${output_path}' >> ~/.configen/save-history.log",
        "shell": true
      }
    ]
  }
}
```

### `post_save` 字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `enabled` | boolean | `false` | 总开关 |
| `timeout_ms` | integer | `30000` | 每条命令的独立超时,范围 `1..=600000` |
| `stop_on_error` | boolean | `false` | 命令失败后是否停止执行后续命令 |
| `blocking` | boolean | `false` | 命令执行期间禁止整个界面操作,直到命令执行完毕 |
| `blocking_text` | string | `正在执行保存后命令…` | blocking 提示文案 |
| `blocking_background` | string | 无背景 | blocking 提示背景色(hex / 命名色) |
| `blocking_color` | string | 主题前景色 | blocking 提示文字颜色 |
| `blocking_size` | number | 主题字号 | blocking 提示字号(px) |
| `commands` | array | `[]` | 按数组顺序执行的命令 |

`enabled: false`/空 commands 或所有 command 为空时,post_save 不执行.`timeout_ms` 为 `0`/缺失或超过上限时使用 `30000`.

### 直接执行模式

`shell` 缺失或为 `false` 时,`command` 是可执行文件名 / 路径,`args` 中每个元素都是一个独立参数:

```json
{
  "command": "echo",
  "args": ["config saved to ${output_path}"]
}
```

该模式不解析 `>` / `|` / `&&` / `~` / glob 等 shell 语法.不经过 shell 可保留明确的参数边界,适合脚本路径和普通 CLI 调用.

下面的配置不会重定向,因为 `> ~/Desktop/result.log` 只是 echo 的第二个普通参数:

```json
{
  "command": "echo",
  "args": [
    "config saved to ${output_path}",
    "> ~/Desktop/result.log"
  ]
}
```

### Shell 模式

`shell: true` 时,整个 `command` 字符串交给平台 shell:

- Unix / macOS: `/bin/sh -c`.
- Windows: `cmd /C`.

```json
{
  "command": "echo config saved to '${output_path}' > ~/Desktop/result.log",
  "shell": true
}
```

该模式支持重定向/管道/条件执行/`~` 展开和 glob.`args` 在 shell 模式下会被忽略.如果路径可能包含空格,应在 command 字符串中正确引用 `${output_path}`.

### 串行执行（`serial`）

`commands[].serial: true` 时,该命令的所有触发(自动保存 / 手动 Apply / 按钮点击)会通过共享后台 worker **按顺序串行执行**,保证同一时刻只有一个该命令的实例在运行;默认 `false`(并发执行,历史行为)。适用场景是并发执行会与自身竞争的命令,例如 `rsync` 同步同一文件——快速切换配置时并发多个 rsync 会让远端拿到不一致的快照:

```json
{
  "command": "/Users/me/scripts/sync-to-remote.sh",
  "shell": true,
  "serial": true
}
```

同一 `command` 字符串的所有 `serial: true` 命令共享一个 worker(跨 `post_save.commands` 与 `actions[].commands` 都算)。列表里其他 `serial: false` 命令仍按 fire-and-forget 并发执行。

### 阻塞执行（`blocking`）

`blocking: true` 时,保存成功触发 post_save 后,整个界面(菜单栏 / 表单控件)被禁用并显示居中提示"正在执行保存后命令…",直到所有命令执行完毕才自动解锁;默认 `false`(异步 fire-and-forget,界面不阻塞)。适合需要"保存期间请勿操作"的同步场景:

```json
{
  "enabled": true,
  "timeout_ms": 30000,
  "stop_on_error": true,
  "blocking": true,
  "blocking_text": "正在同步配置…",
  "blocking_background": "#1E1E2E",
  "blocking_color": "#CDD6F4",
  "blocking_size": 18,
  "commands": [
    {"command": "/Users/me/scripts/sync-to-remote.sh", "shell": true}
  ]
}
```

命令仍在后台线程执行(不卡死事件循环),`blocking` 只控制界面是否锁定,与 `commands[].serial` 正交,两者可组合使用。命令执行完毕(成功或失败)都会自动解锁;失败时照常展示错误 toast。

居中提示的文案与样式可通过 `blocking_text` / `blocking_background` / `blocking_color` / `blocking_size` 自定义(背景 / 文字颜色支持 hex 或命名色,字号单位为 px)。全部缺省时保持默认外观,向后兼容。

### `${output_path}`

`${output_path}` 会被替换为 output 文件的绝对路径,匹配不区分大小写,同一字符串中可以出现多次:

- 直接执行模式替换 `args` 中的占位符.
- shell 模式替换 `command` 中的占位符.

> 除 `${output_path}` 外还支持 `${output_dir}` / `${output_file}` / `${output_stem}` / `${output_ext}` / `${manifest_title}` / `${schema_title}` / `${action_name}` / `${item_key}` / `${item_label}` / `${item_value}` 共 11 个占位符.完整表格与替换规则见 [占位符](#占位符).

### 触发时机

post_save 在以下写盘成功后触发:

- auto 模式完成 debounce 写盘.
- manual 模式点击 Apply 或按 `Cmd/Ctrl+Enter`.
- 启动时需要同步 output.
- File -> Open 切换 output 路径后写入新文件.

如果没有 output 路径/写盘失败/post_save 未启用或 commands 为空,则不会执行命令.

### 错误和日志

命令失败时:

1. 界面底部显示常驻红色 toast,窄窗口会自动换行.
2. 状态栏右侧显示红色错误入口和累计数量.
3. 点击错误入口可查看最近 50 条失败命令的完整 stderr / stdout.
4. 点击 `Open log` 可在文件管理器中定位对应日志.
5. toast 和错误窗口都支持 `X` 或 `ESC` 关闭.

日志目录:

```text
~/.configen/logs/post_save/   (macOS / Linux)
%USERPROFILE%\.configen\logs\post_save\   (Windows)
```

每个日志包含时间/command/退出码/stderr 和 stdout.如果进程无法启动或超时,退出码显示为空并在 stderr 中记录原因.

> **保留最新 200 份**,每写一份日志就按修改时间清掉更旧的 —— 失败是会反复发生的(断网、
> 凭据过期、目标主机没起来),一次自动保存就能写一份.只删这个程序自己写出的文件
> (`<unix秒>_<命令>.log`),同目录下别的东西不动.清理动作会写进日志.
> 想全清仍然可以 `rm -rf ~/.configen/logs/post_save/*.log`.
> Windows 上路径分隔符与上述示例一致,日志大小按 stderr / stdout 实际长度累加.

### 安全建议

- 只对可信 schema 启用 post_save.
- 普通 CLI 优先使用直接执行模式.
- 只有需要 shell 语法时才使用 `shell: true`.
- shell 模式中的用户可控内容必须正确引用,避免命令注入.
- 脚本路径建议使用绝对路径,避免 GUI 启动环境中的 PATH 差异.

## `repaint_interval_ms`

egui 默认只在收到输入事件时才重绘.但有些 UI(状态栏时钟、轮询某个外部文件、loading 旋转)在用户不动鼠标时也需要刷新.开启 `repaint_interval_ms` 后,应用会按固定间隔强制唤醒一帧.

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

固定间隔被显式唤醒后,从"本次实际绘制时间"重新开始计时,所以即便长时间高强度操作也不会堆积.被后台任务 / 输入事件抢占唤醒时,同样重置起点,行为与"上次实际绘制"对齐.

## 保存与交互

### Auto 模式

字段变化后按 `auto_save_interval_ms` 合并频繁写入.状态栏显示保存时间或失败原因.临时 IO 错误会保留 dirty 状态,下一次更新继续尝试写盘.

**schema 里没写 `output.path` 时**,改动**不会**落盘 —— 因为根本没有可写的位置.
状态栏会直接说 `● 未设置 output,改动不会写盘 —— 用 File → Open 选一个`.
(manual 模式下这句话不会出现:那种模式本来就等你点 Apply,而 Apply 按钮有它自己的提示.)

### 状态栏上的 schema 诊断

schema 文件自己有毛病时(键名拼错、值认不得、颜色在某个主题下看不见 ……),状态栏左端会出现:

```
⚠ schema: 1 项错误 / 2 项警告
```

点一下打开「检查 schema」窗口看完整报告 —— 与 `configen --validate` 是**同一套检查**,
结论逐字相同.只有警告时用灰不用红:那一档是"能用,但有些写法没生效",拿告警色喊它
会让正常的配色 / 调参工作满屏是"问题".

**什么时候会出现**:加载 schema 时、外部改动触发热重载时、手点 `File → 重载 schema` 时,
各算一次.

**什么时候不会出现**:没有源文件可查(内置示例 schema)、或者查了没问题.
一个总在的图标很快就会变成背景噪音,所以它只在有话说时才占位置.

数字来自**最近一次加载 / 重载**,而点开窗口时是**现查**的.两者可能不一致 ——
文件刚被外部改过、5 秒的 mtime 轮询还没走到时就是这样,而窗口里那份更新.

### Manual 模式

字段变化只更新内存和未保存状态.点击菜单 / 状态栏的 Apply,或按 `Cmd/Ctrl+Enter`,才会写入文件.

### 快捷键

| 快捷键 | 动作 |
|---|---|
| `Cmd/Ctrl+Z` | 撤销(焦点在输入框里时,撤销该输入框内的输入) |
| `Cmd/Ctrl+Shift+Z` | 重做(同上) |
| `Cmd/Ctrl+Shift+R` | 全部重置为默认 |
| `Cmd/Ctrl+S` | manual 模式立即 Apply |
| `Cmd/Ctrl+Enter` | manual 模式立即 Apply(旧写法,仍支持) |
| `Cmd/Ctrl+F` | 搜索字段(再按一次回到搜索框) |
| `Cmd/Ctrl+C` | 焦点不在输入框里时,复制当前配置 (JSON);焦点在输入框里时,复制选中文字 |
| `?` | 打开 / 关闭帮助(焦点在输入框里时不触发,以免打问号弹出帮助) |
| `Cmd/Ctrl+Plus` / `+Minus` / `+0` | 放大 / 缩小 / 重置界面缩放(也见 View 菜单) |
| `ESC` | 关闭最上层错误 / 帮助 / 预览窗口 |

Edit 菜单里还有**「复制当前配置 (JSON)」**:把当前生效的配置按 output 文件的结构
复制到剪贴板 —— 报问题、跟别人对比配置时可以直接用,不必去翻 output 文件.

同一件事也绑在 `Cmd/Ctrl+C` 上,**焦点不在任何输入框时**生效.焦点在输入框里时,
`Cmd/Ctrl+C` 照常复制你选中的那段文字(剪贴板行为与系统一致,不做任何拦截).

> 这个快捷键和字段里的复制走的是**同一条系统链路**:macOS / Windows 把 `Cmd/Ctrl+C`
> 交给应用时,egui 收到的是一个 `Copy` 事件而不是 `C` 键击.输入框自己能处理时由它处理,
> 处理不了(没有焦点)才轮到「复制整份配置」.

### 生成结果预览

Edit 菜单里的**「预览生成结果」**打开一个浮动窗口,显示当前配置**会写成什么** ——
不用先存盘.

为什么需要它:schema 驱动的编辑器里,用户改的是表单,落盘的是另一份东西 ——
点号 key(`server.port`)被摊成嵌套结构、`option_values` 把 label 映射回 value、
枚举按 `options` 顺序重排。改完想确认"我改的到底写成了什么",此前只有先存盘再跳出
app 用别的工具打开这一条路,而 TOML 输出是 read-modify-write,存盘本身就不一定
可逆。

窗口里给出三样东西:

- **写到哪个文件** —— `output.path` 的绝对路径。只给正文不给落点,用户没法对着它
  核对盘上那份。"(未指定 output 路径)"表示这份 schema 没有 `output` 段。
- **正文** —— 带语法高亮的 JSON / TOML,**与真正落盘的字节逐字节相同**。两条路径
  复用同一个渲染函数(`io::render_output`);一个会说谎的预览比没有预览更糟。
- **复制**按钮 —— 等同「复制当前配置」,但复制的是**当前格式**(TOML 的话就是 TOML)。

字段有未保存的修改时,正文上方会多一行「(含未保存的修改)」—— 显示的是当前表单的
值,不是盘上那份。

**渲染失败在这里就说**。TOML 没有 `null` 这个值,异构数组也写不出去 —— 这类问题
原本要等到某次自动保存才炸,窗口会红字写「这份配置写不出去:」+ 具体原因。

没有 `output` 段的 schema 也能开,按 JSON 展示当前值,并说明不会写到任何文件。

> **与盘上文件的差异**:TOML 输出是 read-modify-write,预览会把目标文件里**用户
> 手写的部分**一并带上 —— 文件头注释、schema 不管的表、以及**每个字段上方和行尾
> 的注释**,所以看到的就是写下去之后文件的样子。行内表(`server = { port = 8080 }`)
> 也照原样保留,只改里面那个值。

### 界面缩放

`Cmd/Ctrl` + `+` / `-` / `0`,或 View 菜单里的「放大 / 缩小 / 重置缩放」.
步长 0.1,范围 0.2 ~ 5.0.

缩放**不写进 schema**:它是本机使用环境的东西(屏幕大小、视力),不是这份配置的一部分 ——
把字号塞进配置文件,等于让一份 schema 在别人的机器上显示得不对.所以它没有对应的 schema
字段,也不能被 schema 覆盖.

> 缩放值是**进程内**的,关掉就没了,不会跨启动记忆.同理也不进 output 文件.

### 搜索字段

字段多了之后逐行滚动找很费劲,`Cmd/Ctrl+F` 打开搜索框:

- 按**字段 label 或 key** 匹配,大小写不敏感.
- 过滤粒度是**字段 + 整组**:顶层字段逐个判断;组则只要组名或组内任一字段命中,
  就整组照常渲染(组内不做逐项过滤 —— 你要找的字段一定在显示出来的组里).
  **命中的字段 label 带下划线**,整组都画出来也一眼看得出是哪个.
- 命中落在**折叠**的分组里时,该组会被自动展开,并**滚到第一条命中** —— 否则
  「整组照常渲染」这句话在用户眼里是不成立的:命中根本没画出来,和没搜到长得一样;
  而只展开不滚动的话,命中埋在长分组深处时你也还是得自己往下翻.
- 一个都没命中时显示「没有匹配的字段」.
- `Esc` 或搜索框右侧的 `×` 关闭;关闭后立即恢复完整列表.

搜索只影响显示,**不会改动任何值**,也不会影响 `output` 的写入内容.

每个字段最多保留 50 步撤销记录.每一步只保存发生变化的字段,因此内存开销不会随 schema 字段总数成倍增长.

## 开发

### 常用命令

| 场景 | 命令 |
|---|---|
| 快速编译检查 | `cargo check` |
| 运行应用 | `cargo run` |
| 解析 schema,不启动 GUI | `cargo run -- schema.example.json`(parse_only 已移除,改用启动应用验证) |
| 格式化 | `cargo fmt` |
| 运行测试 | `cargo test` |
| 完整开发检查 | `make dev` |
| 构建并打开单架构 app | `make run-$(uname -m)` |
| 查看全部 Makefile 目标 | `make help` |
| **版本号一致性校验**(必跑) | `make check-version-sync` |

`.cargo/config.toml` 使用 sccache 缓存编译结果,并在 macOS 上通过 clang 驱动 lld 链接.本机开发需要:

```bash
brew install sccache lld
```

### 版本同步(发布前必跑)

`make check-version-sync` 比对 [`VERSION`](./VERSION) 与 [`Cargo.toml`](./Cargo.toml) 的 `[package].version`,两者不一致时非零退出.已经隐式依赖到所有打包 / 验证 / 测试目标,**直接 `make ci` 或 `make app-*` 即可**,无需单独跑.

校验实现细节见 [`Makefile`](./Makefile) 末尾的 `check-version-sync` 目标;CI workflow [`.github/workflows/ci.yml`](./.github/workflows/ci.yml) 也在 `Build .app + .dmg` 之前独立跑一次作为冗余防御.

### 离线打包(macOS)

**本项目不联网发布,所有分发产物通过 [`Makefile`](./Makefile) 在本地构建.**`make app-{arch}` 一站式产 `.app` + `.dmg`(用 `scripts/write_info_plist.py`,Info.plist 可控,可烘 `CONFIGEN_MANIFEST`).`make build-{arch}` 只产二进制不产 `.app`;`make run-{arch}` 构建后启动.三系列 × 三架构 = 9 个核心命令.

```bash
# Apple Silicon(本机最常见,推荐给 M 系列 Mac)
make app-arm64

# Intel Mac
make app-x86_64

# 同时支持 Apple Silicon 与 Intel(发布产物,推荐)
make app-universal

# 只编译二进制 / 构建后启动
make build-arm64
make run-universal   # = open target/universal/bundle/osx/Configen.app

# 默认产物路径参考 `make help` 或文件规则定义
```

**ad-hoc codesign**:`make app-*` 自动执行 `codesign --force --deep --sign -`(ad-hoc 签名),无需 Apple Developer ID 账号,产物在 Apple Silicon 上双击即可启动;Intel Mac 与 Apple Silicon 共用一份产物时,统一选 `app-universal`.

#### `CONFIGEN_MANIFEST`(可选):烘 manifest 路径到 .app

```bash
# 把某个 manifest 烘进 .app/Contents/Info.plist 的 LSEnvironment,
# 让双击 / open 启动时优先用它(默认空 = 现状,走 ~/configen/manifest.json)
make app-arm64 CONFIGEN_MANIFEST=/Users/example/configen/manifest.json
```

机制:macOS 启动 `.app` 时 `launchd` 读 `Info.plist` 的 `LSEnvironment` 字典注入到子进程 env,Rust 端 `default_manifest_paths()` 把它作为 manifest 查找最高优先级.若该路径不存在,继续走 home/cwd 回退,等价未设置 env.

`CONFIGEN_MANIFEST` 借助 macOS 的 `LSEnvironment` 机制生效:Finder 双击或 `open` 启动 `.app` 时,`launchd` 读取 `Info.plist` 的 `LSEnvironment` 字典注入到子进程 env,Rust 端 `default_manifest_paths()` 把它作为最高优先级. 应用运行时若该路径不存在,会继续走 home/cwd 回退,与未设置 env 时完全一致.

#### 改了 `CONFIGEN_MANIFEST` 没生效?用 `make repack-{arch}`

`make app-{arch}` 的增量判定只看 src 文件 mtime,改了命令行 `CONFIGEN_MANIFEST=` 不会触发 rebuild. 需要显式重打:

```bash
# 改 CONFIGEN_MANIFEST 想立即让 Info.plist 写入新值, 或任何显式抛弃旧产物场景
make repack-x86_64 CONFIGEN_MANIFEST=/Users/example/configen/manifest.json
```

`repack-{arch}` 删 `$(.*_APP)` + `$(.*_DMG)` (保留 binary, Cargo cache 让 build_app_recipe 极快), 整个端到端 < 5s. 与 `clean-{arch}` (删整个 `target/{arch}/`) 区分: repack 只重打 bundle, clean 是 debug build issue 时重头来.

#### 发布前完整流程

```bash
# 1. 同步版本号(改 VERSION 后必做)
make check-version-sync

# 2. 跑全套 CI 等价验证
make ci

# 3. 产出 universal .app + .dmg
make app-universal

# 产物路径: target/universal/bundle/osx/Configen.app
#           target/universal/bundle/dmg/Configen_V{{VERSION}}_universal.dmg
```

无需任何网络操作,不依赖 crates.io / 公网 CDN,产物完全本地构建 + 本地签名 + 本地分发.

## 工程文档

- [文档导航](docs/index.md) — 全部文档的入口与分类
- [架构说明](docs/architecture.md) — 模块边界 / 数据流 / 设计约束
- [开发指南](docs/development.md) — 验证顺序 / 修改同步要求
- [UI 样式定制](docs/style-guide.md) — 所有 `configs[].*` / `groups[].*` 字段速查 + 设计系统 §6–§13(8 章设计原则 / 调色板 / 字号 / 间距 / 暗色模式 / 动画 / 可访问性 / 快速入门)
- [决策记录](docs/decisions/) — 重要设计决策与权衡(ADR)
