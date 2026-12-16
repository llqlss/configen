# Configen

[![CI](https://github.com/llqlss/configen/actions/workflows/ci.yml/badge.svg)](https://github.com/llqlss/configen/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE)

Configen 是一个由 JSON schema 驱动的桌面配置编辑器.程序读取 `schema.json`,动态生成表单,并将用户输入写入 schema 指定的 output 文件.

![Configen 配置界面示例](docs/assets/screenshot.png)

<sub>示例界面:由 `examples/schema.scenario-gallery.toml` 离屏渲染.</sub>

> **本地优先**:不向外部服务发送数据,也不发布到 crates.io.你可以从 [GitHub Releases](https://github.com/llqlss/configen/releases) 下载 macOS 安装包,或用 [`Makefile`](./Makefile) 的 `make app-{arm64,x86_64,universal}` 在本地生成 `.app` + `.dmg`(ad-hoc codesign).

> 第一次接触 Configen?从 [快速开始](#快速开始) 走 30 秒.
> 已经在用,想查某个字段怎么写?看 [Schema 编写参考](docs/schema.md) / [UI 样式定制](docs/style-guide.md) / [Action 参考](docs/actions.md).
> 二次开发 / 维护?看 [开发指南](docs/development.md) / [架构说明](docs/architecture.md) / [决策记录](docs/decisions/).

## 目录

**上手**

- [当前版本](#当前版本) — 版本号来源、同步规则与安装包
- [功能](#功能)
- [快速开始](#快速开始) — `cp` + `cargo run` 30 秒上手
- [支持的格式](#支持的格式) — manifest / schema / output 各自的 JSON / TOML 支持矩阵
- [Schema 示例](#schema-示例) — 复制可改的最小例子
- [保存与交互](#保存与交互) — auto / manual 模式 / 状态栏上的 schema 诊断 / 快捷键

**写 schema**(详细内容各走各的文档)

- [Schema 编写参考](docs/schema.md) — 顶层字段 / `window` / `output` / 12 种字段类型 / 点号路径 / 过滤字段
- [UI 样式定制](docs/style-guide.md) — 全部 `configs[].*` / `groups[].*` 样式字段 + 设计系统 §6–§13
- [全局字体配置](docs/style-guide.md#40-全局字体配置font) — `font.family` 链 / `face` 精确选择
- [Action 参考](docs/actions.md) — 按钮 / 保存后 / 加载后三种触发,条件 / 重试 / 占位符
- [多 Schema 管理](docs/manifest.md) — 一个进程管多份配置

**参与开发**

- [开发](#开发) — 常用命令 / `make` 目标 / 本地构建与发布
- [工程文档](#工程文档) — 架构 / 开发 / 决策

**参与贡献**

- [参与贡献](#参与贡献) — 贡献指南 / 行为准则 / 安全报告
- [许可](#许可) — MIT OR Apache-2.0 双许可


## 当前版本

当前版本以根目录 [`VERSION`](./VERSION) 为准;历史变更见 [`CHANGELOG.md`](./CHANGELOG.md).

| 位置 | 值 | 谁负责同步 |
|---|---|---|
| [`VERSION`](./VERSION) | 版本号唯一来源 | **手动修改的唯一入口** |
| [`Cargo.toml` `[package].version`](./Cargo.toml) | 与 `VERSION` 一致 | `make check-version-sync` 强制校验 |
| [`Makefile` `BUNDLE_VERSION`](./Makefile) | 从 `VERSION` 读取 | 自动跟随,无需手动 |
| `.app/Info.plist` 的 `CFBundleShortVersionString` | 来自 `BUNDLE_VERSION` | `make app-{arch}` 写入 |

**版本号同步规则**(详见 [`docs/development.md` 「版本号同步」](docs/development.md#版本号同步)):

1. 改 [`VERSION`](./VERSION) → 同步 [`Cargo.toml`](./Cargo.toml) 的 `[package].version`;不要在文档里写死当前版本号.
2. 跑 `make check-version-sync`(已并入 `make ci`):校验 `VERSION ↔ Cargo.toml` 一致,并拦截文档中的当前版本字面值.
3. 遵循 [Semantic Versioning 2.0.0](https://semver.org/):不兼容 API → MAJOR,新功能(向后兼容) → MINOR,Bug 修复 → PATCH.

**安装包**:

- 分发走 [GitHub Releases](https://github.com/llqlss/configen/releases):下载 `Configen_V<版本>_universal.zip`(附 `SHA256SUMS.txt`),解压后把 `Configen.app` 拖入「应用程序」.首次打开若被 Gatekeeper 拦截,可在「系统设置 → 隐私与安全性」里放行.
- 不发布到 crates.io;也可以本地构建.用 [`Makefile`](./Makefile) 的 `make app-{arm64,x86_64,universal}` 产出 `.app` + `.dmg`;`make app-universal` 合成 arm64 + x86_64 胖二进制,一份产物覆盖 Apple Silicon 与 Intel Mac.
- ad-hoc codesign 由 `make app-*` 自动完成,无需 Apple Developer ID 账号(未经 Apple 公证,首次打开可能需要手工放行).



## 功能

- 支持 12 种字段类型:`boolean` / `string_enum` / `integer` / `number` / `string` / `color` / `path` / `multi_enum` / `string_list` / `key_value` / `combo` / `date`,外加 `secret` 掩码输入与 `monospace` 等宽显示.
- **路径字段输入时自动补全**:按已输入的目录列出候选,目录带分隔符、可一路往下钻;`~` 写法原样保留.声明了 `path_kind` 的 `string_list` 每一行同样适用.
- 支持 auto 实时保存和 manual 手动 Apply 两种保存模式.
- 支持撤销 / 重做 / 单字段重置和全部重置.
- **生成结果预览**(Edit 菜单):不存盘就能看到当前配置**会写成什么** —— 目标文件路径 + 语法高亮的正文,与真正落盘的字节完全一致(两条路复用同一个渲染函数).渲染失败(TOML 拒绝 `null` 等)会在窗口里当场报出来,而不是等某次自动保存才炸.
- 支持亮色 / 暗色主题 / 自定义窗口尺寸 / 字段字号和字段颜色.
- 支持单行 / 多行文本 / 自适应宽度和固定宽度.
- UI 样式完全可定制:`emphasis`(strong/weak)+ `accent`(左侧色条)+ `background` / `border_color` / `border_width` / `radius` / `padding` / `margin` + `preset`(9 种:card / flat / underlined / bordered / minimal / ghost / pill / outlined / accented)+ `align` + `width` + `tooltip` + `disabled` + `hidden`.详见 [`docs/style-guide.md`](docs/style-guide.md).
- **设计系统 token**:一行开启整套间距 / 动画风格.
  - `spacing_scale`(`xs` / `sm` / `md` / `lg` / `xl`,工作区级)
  - `motion`(`hover_ms` / `focus_ms` / `transition_ms` + `easing`,工作区级).
- 分组容器:`groups[]` 字段把若干 ConfigItem 包成可折叠 / 可样式化的卡片,支持独立的标题 / 描述 / 容器样式 / 色条.
- 命名预设值组:`[profiles.<name>.values]` 声明一组值,View → Profiles 一键套用;只覆盖声明的字段,其余保持当前值.
- 命名 recipe:`[recipes.<name>]` 的 `ops` 支持 set/reset/toggle/copy,整体校验后一次应用,可撤销;View → Recipes 触发.
- schema 组合:`extends` 指定基础 schema,子 schema 按 key 覆盖 configs/groups/profiles/recipes;相对路径按当前 schema 目录解析,支持 `~`.
- 自动检测 schema 文件修改并重新加载.
- 配置项 key 支持点号路径(如 `server.host` / `network.tls.enabled`),自动产出嵌套 JSON output;启动时校验整组路径结构,冲突时回退默认 schema 并弹告警.
- opt-in 监听 output 文件被外部修改(`output.reload_policy: "on_change"`):无本地编辑时自动同步,有本地编辑时排队待用户确认.
- 保存成功后可在后台顺序执行多条命令.
- **统一 Action 表**(`[actions.<name>]`):按钮点击 / 保存后 / 加载后三种触发时机共用一张表,支持执行条件(`when`)/ 失败重试 / 注入环境变量 / 指定工作目录 / 写 stdin / 批内并行 / 单条覆盖超时,11 个占位符.旧的 `[[configs.actions]]` 与 `[post_save]` 是它的别名,完全兼容.隐式发现的 schema/manifest 默认不执行 `load`/`save` action;显式 `--schema` / `-m`、`--trust-actions`(或 `CONFIGEN_TRUST_ACTIONS=1`)才信任,`--no-actions` 可全局禁用.
- post_save 失败时保留常驻 toast/错误列表和完整日志文件(日志名带可读日期时间与 `_fail` 后缀;想要成功也留记录,开 `manifest.log.post_save.log_on_success`).
- 系统字体(CJK / 彩色 emoji)由 egui 在渲染时按需兜底,不阻塞窗口创建.


## 快速开始

本地开发前提:Rust stable 与 macOS;构建安装包还需要 Xcode Command Line Tools.仓库的 [`.cargo/config.toml`](./.cargo/config.toml) 默认用 sccache 缓存编译,并让 Darwin 目标经 clang 调 lld 链接,所以本地开发前先 `brew install sccache lld`;CI 用 `RUSTC_WRAPPER=""` 覆盖 sccache.工具链设置以 [`.cargo/config.toml`](./.cargo/config.toml) 为准,完整环境说明见 [开发指南](./docs/development.md#环境).

```bash
cp examples/schema.example.json schema.json
cargo run
```

应用会根据 `schema.json` 生成表单,并将配置写入 `output.path`.

> ⚠️ 示例里的 `output.path` 指向的是 `~/.config/configen/…` 下的**真实路径**.
> 直接对着 `examples/` 跑 `edit` / `form` 会写这些文件——想拿示例试手,先 `cp` 一份、
> 把 `output.path` 改成临时位置再跑.

### Schema 查找顺序

1. `$CONFIGEN_SCHEMA` 指定的文件.
2. 工作目录下的 `schema.json`.
3. 可执行文件同目录下的 `schema.json`.
4. `~/configen/schema.json`.

### Schema 找不到 / 解析失败时的行为

Configen 把「找不到 schema」和「找到但读不出来」区别对待,UI 上能直观看到:

- **4 个位置全部没有 `schema.json` / `schema.toml`** — 弹出告警说明「未找到 schema 文件」并列出查找过的目录;关掉弹窗后,面板顶部仍有常驻警示条.程序用内置示例 schema 继续运行(演示字段类型 / 分组容器 / `show_when` / 样式字段,见 `default_schema()`),但**启动时不会写盘** —— 内置示例没有「你的输出路径」可写.
- **找到 `schema.json` 但读盘失败(权限/IO)** — 状态栏右上的告警弹窗列出错误详情,程序用内置默认配置继续运行,用户修复后下次启动即可恢复.
- **读出来了但 JSON 解析失败 / 关键字段缺失** — 同上弹告警,程序用内置默认配置继续运行.非法项会被静默丢弃,合法项继续加载.

无论哪种情况,程序都不会因为 schema 问题拒绝启动.

> 「找不到」为什么要弹告警:拿到分发包的人第一次启动时,看到的是一个功能完好的界面.
> 不提示的话他会以为自己编辑的就是自己的配置,而实际上改的是一个内置示例,也不知道
> 该把 `schema.json` 放到哪去.

### 命令行

```bash
configen                      # 打开编辑器(等同于 configen edit)
configen edit [schema]        # 显式子命令;可给 schema 路径
configen form <schema>        # 一次性表单:填完提交,结果写到 stdout
configen validate <path>...   # 只校验 schema / manifest,不开窗口
configen completion <shell>   # 生成补全脚本
configen keys <schema>        # 列出字段 key / 类型 / 默认值(TSV / --json)
configen dump <schema>        # 输出合并后的完整配置(默认值 + output 文件)
configen set <schema> k=v...  # 无头写入一个字段(--set-json / --dry-run / --check)
configen check <schema> [--strict]  # 检查配置文件里哪些键 / 值不会生效
configen test <schema> --cases configen.cases.toml  # 跑 schema 案例
configen init <config>        # 从现有配置反推 schema(--output / --force / --defaults type|current)
configen meta-schema          # 输出 schema 的 JSON Schema 2020-12(--write <path> [--force])
configen history <schema>    # 列出 output 的历史备份;--restore <path> 先备份当前 output 再原子恢复
configen merge <schema> <left> <right> --prefer mine|theirs  # 按字段合并;输出 JSON,或 --output *.toml 写 TOML
configen mcp [--schema <path>]           # 只读 MCP stdio server(agent 读 schema/values/validate)
configen doctor [schema]      # 诊断 schema / manifest / output / action
configen diff <schema> <left> <right>  # 对比两份配置(只读)
configen install-cli          # 把当前 App 的二进制链接到 /usr/local/bin/configen
configen version              # 打印版本号
```

| 命令 | 作用 |
|---|---|
| `edit [schema]` | 打开 GUI 编辑器;不传 schema 时按 4 级顺序查找 |
| `test <schema>` | 读取 `version = 1` 的案例 TOML,断言 `show_when` 可见性、输出子集、min/max/step/pattern,以及哪些 action 会被触发(只判定,不真正执行);不写盘 |
| `init <config>` | 从现有 JSON/TOML 配置反推 schema;对象递归拍平,字符串数组 → `string_list`,对象数组/null 跳过.默认 `default` 取类型零值(`--defaults current` 才复制现有值,避免把 secret 抄进 schema);schema 输出格式按 `--output` 扩展名(`.json`/`.toml`) |
| `meta-schema` | 输出 schema 文件的 JSON Schema 2020-12 元规范;`--write <path>` 落盘;已有不同内容时需 `--force` |
| `history` | 列出 output 的历史备份;`--restore <backup>` 先备份当前 output 再原子恢复(选中项不会被 limit 裁剪) |
| `merge` | 按字段选择 mine/theirs(数组整体选择,不逐元素合并);`--output` 落盘,格式按扩展名(`.json`/`.toml`),否则输出 JSON |
| `mcp` | 只读 MCP stdio server:`schema_summary` / `get_values` / `validate_values`,不写盘、不执行 action |
| `form <schema>` | 一次性表单;提交后把渲染结果写到 stdout 并退出 |
| `validate <path>...` | 校验一个或多个 schema / manifest 文件 |
| `completion <shell>` | 输出 bash / zsh / fish / powershell 补全 |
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
stdout,`--check` 检查父目录存在且可写,`--force` 忽略写前指纹冲突.schema 没有 `output`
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

`edit` / `form` 的选项:

| 选项 | 作用 |
|---|---|
| `-m` / `--manifest <路径>` | (仅 `edit`)指定 manifest 文件 |
| `-o` / `--output <路径>` | 覆盖 schema 里写的 output 路径,格式由扩展名决定 |
| `--log <路径>` | 把启动/运行期日志同时写入该文件.覆盖 manifest 里的 `log.system.path` 并强制开启,`max_size_kb` / `keep_archives` 仍从 manifest 合并 |
| `-q` / `--quiet` | 抑制启动期日志(等价于 `CONFIGEN_QUIET=1`,优先级更高) |
| `-v` / `--version` | 打印版本号后退出 |
| `-h` / `--help` | 打印帮助后退出;`configen <命令> --help` 看该命令的选项 |

#### `form`:一次性表单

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

#### `validate`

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
> `⚠ schema: …`,点开就是完整报告.不必为了看一眼问题再开一个终端.详见
> [状态栏上的 schema 诊断](#状态栏上的-schema-诊断).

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
- **manifest 的同类问题** —— `validate` 传的是哪一份文件**由内容决定**:顶层出现
  `version` / `schemas` / `lock_edits` 就当 manifest 校验,检查项见下面「多 Schema
  管理」一节末尾.
<!-- -->
- **非法配置项** —— 加载时被直接丢弃,合法项继续加载,界面上看不出少了什么.
- **配置路径冲突** —— 整个 schema 会回退内置默认.
- **写错的正则**(`pattern`)—— 该配置项被丢弃.
- **group 顶层用了只对字段生效的字段** —— serde 静默忽略,写了等于没写.清单是
  `ConfigItem` 的键减去 `ConfigGroup` 的键**现算**的(两个 struct 都序列化一遍取差集),
  不是手抄的 —— 手抄那版实测漏了 8 个(`alpha` / `bool_widget` / `disabled_tooltip` /
  `monospace` / `option_values` / `path_filter` / `path_kind` / `secret`).
- **`alpha` 写在非 `color` 类型上** —— 只有 `color` 的渲染路径会读它,其余类型上写了等于没写.
- **颜色值解析不了 / 跟面板糊在一起** —— 前者(拼成 `#GGGGGG` / `notacolor` / 少一位的
  `#12345`)会被 `parse_color_rgba` 判 None,渲染路径拿不到颜色就**按没写处理**;
  修之前 `validate` 对这种值一个字都不说.后者是**两个主题都查**:`font.default_color`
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
  这一组只被对应控件的渲染路径读.实测最坑的是 `{"type":"string","min":1,"max":9}`:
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

### 环境变量

| 变量 | 作用 |
|---|---|
| `CONFIGEN_SCHEMA` | 指定 schema 文件路径(manifest 不存在时生效) |
| `CONFIGEN_MANIFEST` | 指定 manifest 文件路径(最高优先级) |
| `CONFIGEN_TRUST_ACTIONS=1` | 信任隐式发现的 load/save action(与 `--trust-actions` 等价) |
| `CONFIGEN_QUIET=1` | 隐藏启动诊断日志 |


## 多 Schema 管理(manifest 模式)

一个实例里管多份配置:写一份 `manifest.json` 注册所有 schema,左侧栏点选切换,各 session
的 output / 撤销栈 / 后台任务完全隔离.手动保存模式下,还有未应用修改的 tab(以及侧边栏
那一行)会带一个黄色圆点,上次写盘失败的带红点 —— 不必切过去就知道哪份配置没落盘、
哪个出错了.

```json
{
  "version": 1,
  "schemas": [
    { "id": "app-main",  "name": "主配置",   "path": "~/configen/schema.json" },
    { "id": "app-quick", "name": "快速开关", "path": "~/configen/quick_toggle.json" }
  ]
}
```

完整字段表(含 `title` / `theme` / `font` / `ui` 等工作区级覆盖、`log` 日志配置与
`lock_edits`)、启动查找顺序、`validate` 能提前查出什么,见 **[多 Schema 管理](docs/manifest.md)**.

---

## 支持的格式

| 文件 | 支持的输入格式 | 支持的输出格式 | 默认 |
|------|--------------|--------------|------|
| `manifest` (含 `manifest.json` / `manifest.toml`) | JSON, TOML | JSON, TOML | 按扩展名 |
| `schema` (含 `schema.json` / `schema.toml`) | JSON, TOML | 不写盘 | 按扩展名 |
| `output` (用户编辑的配置文件) | JSON, TOML | JSON, TOML ([**preserve-on-rewrite**](#toml-输出保留语义)) | `format` 字段决定,缺省 JSON |

### 关键规则

- **JSON 优先**:同目录下同时存在 `manifest.json` 与 `manifest.toml`(或 `schema.json` 与 `schema.toml`)时,JSON 胜出 — 既存用户零行为变化.迁移到 TOML 的步骤是先删/重命名旧 `.json`,再启用 `.toml` 版本.
- 显式 `CONFIGEN_MANIFEST` / `CONFIGEN_SCHEMA` 环境变量按其自身的扩展名解析,**不**参与"JSON 优先"回退.
- 任何不可识别 / 缺扩展名的路径一律按 JSON 处理,最大化向后兼容.
- Output 文件格式由 schema 中 `output.format` 字段决定:`"json"`(默认,与历史行为完全一致)/ `"toml"`.

### TOML 输出保留语义

将 `schema.output.format` 设为 `"toml"` 后,Configen 写盘走 `toml_edit::DocumentMut` 的 read-modify-write 路径,具有下列保留语义:

- **保留**:用户手写的注释、`# TODO` 一类空行、键的原始顺序(`[server]` / `[server.tls]` 等)、用户自写的非 schema footprint 表(如 `[user_added_table]`).
- **schema-driven leaf**:schema 声明的所有 key 在保存时**永远**是当前 state 值(等同 JSON 全量 overwrite 在 leaf 层).
- **清理**:schema 管理的 table(`[server]` / `[server.tls]` 等)内,**不在** schema leaf 集合内的非 schema leaf key 会消失(等同 JSON overwrite 的"完整路径"清理语义).
- **范围外不动**:schema 完全不知道的表(如 `[extra_module]`)或顶层 key 全部保留,无论 schema 如何调整都不破坏.
- **形状不改**:用户把父表写成行内表(`server = { host = "0.0.0.0", port = 8080 }`)时,只换里面那个值,不会替你改写成 `[server]`.
- **拒绝非法数据**:遇到 `null` 字段或 heterogeneous `Array`(混合不同类型元素),写盘**在动盘前**报 `OutputWriteError::UnsupportedType { key, reason }`,原文件不被改动.

与 JSON 的差别:JSON 因语法天然无注释,本路径不提供保留能力;JSON 永远是"清理 + 全量重建".TOML 是"读取 + 仅改 schema leaf + 保留其他".

### 范例

> 第一次打开 `examples/` 建议先读 [`examples/README.md`](examples/README.md):它按「改配置 / 写 schema / 改源码」分了三条阅读路线,并给出一分钟选文件表.

- 通用 schema 示例(主参考):
  - [`examples/schema.example.json`](examples/schema.example.json)
  - [`examples/schema.example.toml`](examples/schema.example.toml) — 字段等价,但 `output.format = "toml"`、path 指 `.toml`,与 JSON 版在 output 形态上故意错开(本文件就是 Phase 2 TOML 输出演示).顶层 `window` 字段演示 7 个常用字段(width / height / min_width / min_height / resizable / always_on_top / position;`x` / `y` 坐标与 `position` 二选一),末尾 `profiles` 演示开发/生产预设
- 场景化示例(领域真实用例):
  - [`examples/schema.scenario-gallery.toml`](examples/schema.scenario-gallery.toml) — CLI 工具 + 本地开发服务器两个场景合并:server / tls / cache / logging 四组,`show_when` Single + Compound(All)
- 视觉样式画廊(`preset` / `accent` / `emphasis` / `divider` / `hover` + `spacing_scale` / `motion` 顶层 token):
  - [`examples/schema.style-gallery.toml`](examples/schema.style-gallery.toml) — 每组演示一个主题,样式 token + 顶层 spacing_scale / motion 一站式
- Action 按钮画廊(单/多按钮 / `confirm` 二次确认 / `timeout` / `stop_on_error`):
  - [`examples/schema.actions-gallery.toml`](examples/schema.actions-gallery.toml) — 7 组共 15 个动作按钮参考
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
    "hide_schema_path": false,
    "hide_output_path": false,
    "hide_show_in_finder_button": false,
    "hide_menu_bar": false,
    "hide_tab_bar": false,
    "show_modified_marker": false,
    "remember_ui_state": false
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


## 写 schema 时查什么

schema 顶层的每个字段、`configs[]` 里每一项能写什么、12 种字段类型各自的语义与校验规则,
都在 **[Schema 编写参考](docs/schema.md)** 里:

| 想查什么 | 去哪 |
|---|---|
| schema 顶层能写哪些字段 | [顶层字段](docs/schema.md#1-顶层字段) |
| `output` 路径与保存策略 / 反向监听外部改动 | [`output`](docs/schema.md#13-output) |
| 窗口尺寸 / 置顶 / 启动位置 | [`window`](docs/schema.md#12-window) |
| 哪些 UI 部件可以隐藏 | [`ui`](docs/schema.md#11-ui) |
| `server.host` 这样带点的 key 怎么落成嵌套 JSON | [点号路径](docs/schema.md#2-配置项-key-的点号路径嵌套-json) |
| 12 种字段类型的语义与校验规则 | [字段类型](docs/schema.md#5-字段类型) |
| 长表单里搜索 / 只看非默认值 | [过滤字段](docs/schema.md#4-过滤字段) |
| 每个字段的完整清单(一页速查) | [样式手册 §18 完整字段参考表](docs/style-guide.md#18-完整字段参考表) |

---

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

## 执行外部命令

按钮点击 / 保存后 / 加载后三种触发时机共用一张 `[actions.<name>]` 表:

```toml
[actions.sync]
trigger = "save"
[[actions.sync.commands]]
command = "rsync"
args = ["-a", "${output_path}", "nas:/backup/"]
```

触发时机 / 执行条件 / 重试 / 占位符 / 串行与阻塞 / 错误日志,以及旧写法
`[[configs.actions]]` 与 `[post_save]` 的迁移对照,见 **[Action 参考](docs/actions.md)**.

---

## 保存与交互

### Auto 模式

字段变化后按 `auto_save_interval_ms` 合并频繁写入.状态栏显示保存时间或失败原因.临时 IO 错误会保留 dirty 状态,下一次更新继续尝试写盘.

**例外:保存会锁界面时,打字期间不写盘.** 如果 schema 配了带 `blocking` 的 save action
(`[actions.x.blocking]` 或旧 `[post_save] blocking = true`),自动保存会推迟到焦点离开
输入框之后 —— blocking 遮罩要 `ui.disable()` 整个界面,而禁用会让 egui 清掉输入框焦点,
边打字边保存的表现就是"每敲一个字符输入框就失焦".没有 blocking 的 schema 不受影响,
仍然是 150ms 实时落盘.失焦后的下一帧会立刻补写,Cmd/Ctrl+S 与关窗也照常强制写盘.

### 启动时 output 解析失败

如果启动时 `output.path` 指向的已有文件读不出来(JSON/TOML 语法坏了、顶层不是对象、
路径是目录……),Configen **不会**静默用 schema 默认值顶上:

- 状态栏显示红色「读取 output 失败」,并弹一次持久错误 toast;里面带文件路径与解析错误.
- **自动保存暂停** —— 否则第一次编辑就会把磁盘上那份读不懂的文件整个重建.
- 修好磁盘上的文件后点状态栏的「↻ 重新读取」即可恢复;有未保存编辑时按钮不出现,
  请先保存或撤销,避免整体重读覆盖输入.文件变化被检测到且能解析时,警告也会自动解除.
- 也可以直接编辑并显式保存(Apply / Cmd+S):这表示你确认用当前界面值重建文件.
  JSON 与 TOML 都支持;开了 `output.history` 时旧文件仍会先备份到 `.configen-history/`.

### OnBlur 模式

`save_mode = "on_blur"`:文本输入框**失焦时**保存,同一个输入框里连续打字不写盘.

- 从字段 A 点到字段 B、点到按钮或空白处、窗口失去激活 —— 都算离开,立刻写盘,
  不等 `auto_save_interval_ms`.
- 勾选框 / 下拉框 / 滑块没有"输入中"状态,改动仍按 `auto_save_interval_ms` 落盘.
- 带 `blocking` 的 save action 在输入框持有焦点期间**攒住**,离开所有输入框后
  合并执行**一次** —— 写盘本身不锁界面,数据已经落盘;攒住的是那把会抢焦点的遮罩.
  不带 `blocking` 的 save action 照常每次写盘后执行.
- `Cmd/Ctrl+S` 立即写盘并立即执行全部 save action;关窗同样强制补写.
- 没有"最长不保存时限":长时间停在同一个输入框里连续输入期间不会落盘,
  按 `Cmd/Ctrl+S` 或点出输入框即可.追求实时落盘请用 `auto`.

**schema 里没写 `output.path` 时**,改动**不会**落盘 —— 因为根本没有可写的位置.
状态栏会直接说 `● 未设置 output,改动不会写盘 —— 在 schema 的 output.path 里指定一个`.
(manual 模式下这句话不会出现:那种模式本来就等你点 Apply,而 Apply 按钮有它自己的提示.)

### 状态栏上的 schema 诊断

schema 文件自己有毛病时(键名拼错、值认不得、颜色在某个主题下看不见 ……),状态栏左端会出现:

```
⚠ schema: 1 项错误 / 2 项警告
```

点一下打开「检查 schema」窗口看完整报告 —— 与 `configen validate` 是**同一套检查**,
结论逐字相同.只有警告时用灰不用红:那一档是"能用,但有些写法没生效",拿告警色喊它
会让正常的配色 / 调参工作满屏是"问题".

**什么时候会出现**:加载 schema 时、外部改动触发热重载时、手点 `File → 重载 schema` 时,
各算一次.

**什么时候不会出现**:没有源文件可查(内置示例 schema)、或者查了没问题.
一个总在的图标很快就会变成背景噪音,所以它只在有话说时才占位置.

数字来自**最近一次加载 / 重载**,而点开窗口时是**现查**的.两者可能不一致 ——
文件刚被外部改过、5 秒的 mtime 轮询还没走到时就是这样,而窗口里那份更新.

### Manual 模式

字段变化只更新内存和未保存状态.点状态栏右下角的 **Apply**(或按 `Cmd/Ctrl+S`),才会写入文件.

### 快捷键

| 快捷键 | 动作 |
|---|---|
| `Cmd/Ctrl+Z` | 撤销一个字段的改动(toast 会写出改了哪个字段、从什么变成什么,并把该字段滚进视野;焦点在输入框里时,撤销该输入框内的输入) |
| `Cmd/Ctrl+Shift+Z` | 重做(同上) |
| `Cmd/Ctrl+Shift+R` | 全部重置为默认 |
| `Cmd/Ctrl+S` | manual 模式立即 Apply;auto 模式立刻把待写的改动落盘 |
| `Cmd/Ctrl+Enter` | 同上(旧写法,仍支持) |
| `Cmd/Ctrl+F` | 搜索字段(再按一次回到搜索框) |
| `Cmd/Ctrl+C` | 没有选中文字、焦点也不在输入框里时,复制当前配置;否则复制选中的文字 |
| `Cmd/Ctrl+W` | 关闭当前 tab;没有别的 tab 可关时等同于退出(`Cmd/Ctrl+Q`) |
| `Cmd/Ctrl+1…9` | 切到第 n 个 tab;9 恒为最后一个(多 schema 的 manifest 模式下用) |
| `?` | 打开 / 关闭帮助(焦点在输入框里时不触发,以免打问号弹出帮助) |
| `Cmd/Ctrl+Plus` / `+Minus` / `+0` | 放大 / 缩小 / 重置界面缩放(也见 View 菜单) |
| `ESC` | 关闭最上层错误 / 帮助 / 预览窗口 |

Edit 菜单里还有**「复制当前配置」**:把当前生效的配置按 output 文件的结构复制到剪贴板
—— 报问题、跟别人对比配置时可以直接用,不必去翻 output 文件.**格式跟随
`output.format`**:TOML 的 schema 复制出来就是 TOML(与落盘那份逐字节相同,含
read-modify-write 保留的用户注释).

同一件事也绑在 `Cmd/Ctrl+C` 上,**没有选中文字、焦点也不在任何输入框时**生效.
选中了一段文字(表单里的说明文字、状态栏、预览窗口里的正文都算)时,`Cmd/Ctrl+C`
复制的是你选中的那一段 —— 剪贴板行为与系统一致,不做任何拦截,也不会误报
「已复制当前配置」.

> 这个快捷键和字段里的复制走的是**同一条系统链路**:macOS / Windows 把 `Cmd/Ctrl+C`
> 交给应用时,egui 收到的是一个 `Copy` 事件而不是 `C` 键击.输入框 / 标签自己处理了
> 选中文字时由它们处理,都没处理才轮到「复制当前配置」.

### 生成结果预览

Edit 菜单里的**「预览生成结果」**打开一个浮动窗口,显示当前配置**会写成什么** ——
不用先存盘.

为什么需要它:schema 驱动的编辑器里,用户改的是表单,落盘的是另一份东西 ——
点号 key(`server.port`)被摊成嵌套结构、`option_values` 把 label 映射回 value、
枚举按 `options` 顺序重排.改完想确认"我改的到底写成了什么",此前只有先存盘再跳出
app 用别的工具打开这一条路,而 TOML 输出是 read-modify-write,存盘本身就不一定
可逆.

窗口里给出三样东西:

- **写到哪个文件** —— `output.path` 的绝对路径.只给正文不给落点,用户没法对着它
  核对盘上那份."(未指定 output 路径)"表示这份 schema 没有 `output` 段.
- **正文** —— 带语法高亮的 JSON / TOML,**与真正落盘的字节逐字节相同**.两条路径
  复用同一个渲染函数(`io::render_output`);一个会说谎的预览比没有预览更糟.
- **复制**按钮 —— 等同「复制当前配置」:复制的是**当前格式**(TOML 的话就是 TOML).

字段有未保存的修改时,正文上方会多一行「(含未保存的修改)」—— 显示的是当前表单的
值,不是盘上那份.

**渲染失败在这里就说**.TOML 没有 `null` 这个值,异构数组也写不出去 —— 这类问题
原本要等到某次自动保存才炸,窗口会红字写「这份配置写不出去:」+ 具体原因.

没有 `output` 段的 schema 也能开,按 JSON 展示当前值,并说明不会写到任何文件.

> **与盘上文件的差异**:TOML 输出是 read-modify-write,预览会把目标文件里**用户
> 手写的部分**一并带上 —— 文件头注释、schema 不管的表、以及**每个字段上方和行尾
> 的注释**,所以看到的就是写下去之后文件的样子.行内表(`server = { port = 8080 }`)
> 也照原样保留,只改里面那个值.

### 界面缩放

`Cmd/Ctrl` + `+` / `-` / `0`,或 View 菜单里的「放大 / 缩小 / 重置缩放」.
步长 0.1,范围 0.2 ~ 5.0.

缩放**不写进 schema**:它是本机使用环境的东西(屏幕大小、视力),不是这份配置的一部分 ——
把字号塞进配置文件,等于让一份 schema 在别人的机器上显示得不对.所以它没有对应的 schema
字段,也不能被 schema 覆盖.

> 缩放值是**进程内**的,不进 output 文件,也没有对应的 schema 字段.但它会被 egui 的
> 界面存档一并带走:`zoom_factor` 存在 `egui::Memory.options` 里,而 `remember_ui_state`
> 打开时整份 Memory 落盘 —— 于是下次启动会沿用上次的缩放.与同节的其它语义一样,
> **写受开关控制、读不受控制**:存档里已经有值时,关掉开关也照样会读回来.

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
同一字段上 800ms 内的连续改动会并成一步 —— 一次连续输入(或一次滑块拖拽)算一步,按一次 `Cmd+Z` 就退得回去.


## 开发

### 常用命令

| 场景 | 命令 |
|---|---|
| 快速编译检查 | `cargo check` |
| 运行应用 | `cargo run` |
| 解析 schema,不启动 GUI | `cargo run -- validate schema.json`(逐字段报告 + 退出码) |
| 格式化 | `cargo fmt` |
| 运行测试 | `cargo test` |
| 完整开发检查 | `make dev` |
| 构建并打开单架构 app | `make run-$(uname -m)` |
| 查看全部 Makefile 目标 | `make help` |
| **版本号一致性校验**(必跑) | `make check-version-sync` |

本地开发前提是 Rust stable + macOS;构建安装包还需要 Xcode Command Line Tools.仓库的 [`.cargo/config.toml`](./.cargo/config.toml) 把 `rustc-wrapper` 设为 `sccache`,并为两个 Darwin target 指定 clang + lld 链接,本地构建(含 `make app-*` 打包)默认需要:

```bash
brew install sccache lld
```

CI 在 workflow 环境里用 `RUSTC_WRAPPER: ""` 覆盖 sccache,不要求 runner 安装;工具链设置以 [`.cargo/config.toml`](./.cargo/config.toml) 为准.

### 版本同步(发布前必跑)

`make check-version-sync` 比对 [`VERSION`](./VERSION) 与 [`Cargo.toml`](./Cargo.toml) 的 `[package].version`,两者不一致时非零退出.已经隐式依赖到所有打包 / 验证 / 测试目标,**直接 `make ci` 或 `make app-*` 即可**,无需单独跑.

校验实现细节见 [`Makefile`](./Makefile) 末尾的 `check-version-sync` 目标;CI workflow [`.github/workflows/ci.yml`](./.github/workflows/ci.yml) 的 `bundle` job 也会先独立跑一次作为冗余防御.

### 本地构建与发布(macOS)

**所有分发产物都可以用 [`Makefile`](./Makefile) 在本地构建;对外发布走 [GitHub Releases](https://github.com/llqlss/configen/releases).**`make app-{arch}` 一站式产 `.app` + `.dmg`(用 `scripts/write_info_plist.py`,Info.plist 可控,可烘 `CONFIGEN_MANIFEST`).`make build-{arch}` 只产二进制不产 `.app`;`make app-bundle-{arch}` 只产 `.app`(无 `.dmg`,headless-safe,不走 Finder;CI / Release workflow 用);`make run-{arch}` 构建后启动.四系列 × 三架构 = 12 个核心命令.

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

`CONFIGEN_MANIFEST` 默认为空 —— 不向 `.app` 烘任何路径,运行时按默认的 manifest 查找顺序.需要让双击 / `open` 启动时优先用某个 manifest 时,在打包时显式传入:

```bash
# 把 ~/configen/manifest.json 烘进 .app/Contents/Info.plist 的 LSEnvironment
make app-arm64 CONFIGEN_MANIFEST=~/configen/manifest.json

# 默认就是空;显式传空也不烘任何路径
make app-arm64 CONFIGEN_MANIFEST=
```

机制:macOS 启动 `.app` 时 `launchd` 读 `Info.plist` 的 `LSEnvironment` 字典注入到子进程 env,`default_manifest_paths()` 把它作为 manifest 查找最高优先级.烘路径时会同时写入 `CONFIGEN_TRUST_ACTIONS=1`,让这份 manifest 的 `load`/`save` action 正常执行.注意:该路径不存在时仍会继续走 home/cwd 回退,而信任开关对回退到的 manifest 同样生效——打包时应确保这个路径在安装后存在.

#### 改了 `CONFIGEN_MANIFEST` 没生效?用 `make repack-{arch}`

`make app-{arch}` 的增量判定只看 src 文件 mtime,改了命令行 `CONFIGEN_MANIFEST=` 不会触发 rebuild. 需要显式重打:

```bash
# 改 CONFIGEN_MANIFEST 想立即让 Info.plist 写入新值, 或任何显式抛弃旧产物场景
make repack-x86_64 CONFIGEN_MANIFEST=~/configen/manifest.json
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
#           target/universal/bundle/dmg/ 下(文件名含当前 VERSION)
```

产物完全本地构建 + 本地签名;需要对外分发时走 [GitHub Releases](https://github.com/llqlss/configen/releases).


## 工程文档

- [文档导航](docs/index.md) — 全部文档的入口与分类
- [Schema 编写参考](docs/schema.md) — 顶层字段 / `configs[]` / 12 种字段类型 / 点号路径
- [UI 样式定制](docs/style-guide.md) — 所有 `configs[].*` / `groups[].*` 样式字段速查 + 设计系统 §6–§13(8 章设计原则 / 调色板 / 字号 / 间距 / 暗色模式 / 动画 / 可访问性 / 快速入门)+ 全局字体配置
- [Action 参考](docs/actions.md) — 外部命令的三种触发时机与完整字段表
- [多 Schema 管理](docs/manifest.md) — manifest 模式与工作区级覆盖
- [架构说明](docs/architecture.md) — 模块边界 / 数据流 / 设计约束
- [开发指南](docs/development.md) — 验证顺序 / 修改同步要求
- [决策记录](docs/decisions/) — 重要设计决策与权衡(ADR)

## 参与贡献

欢迎反馈问题、改进文档、补测试或直接提交代码:

- [CONTRIBUTING.md](./CONTRIBUTING.md) — 问题反馈、本地开发与提交改动的约定
- [CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md) — 社区行为准则
- [SECURITY.md](./SECURITY.md) — 私下报告安全漏洞(请勿公开 issue)

## 许可

Configen 采用 MIT 或 Apache License 2.0 双许可,任选其一:

- [LICENSE](./LICENSE) — 双许可摘要
- [LICENSE-MIT](./LICENSE-MIT)
- [LICENSE-APACHE](./LICENSE-APACHE)

除非另有说明,提交贡献即表示同意按上述双许可发布.
