# Changelog

本文件记录 Configen 的所有重要变更.格式基于 [Keep a Changelog](https://keepachangelog.com/),
版本遵循 [Semantic Versioning](https://semver.org/).

## [0.51.0] - 2026-12-22

### Changed

- **最低 Rust 版本升到 1.100** —— `Cargo.toml` 声明 `rust-version = "1.100"`，启用 Cargo 1.100 的 `[lints.cargo] unused_dependencies = "deny"`：声明了却没被任何 target 用到的依赖直接报错。`make doctor` 改扫 Rust 1.100 新 build 布局的 `target/*/build/*/*/out`；用 `str::trim_prefix`、`bool::toggle`、`Vec::from_fn`、`String::from_utf8_lossy_owned` 简化调用。
- **全部依赖升级到最新版** —— egui / eframe / egui_extras 0.38.1、jiff 1.1.1、notify 9.0.0、rfd 0.18.0、toml 1.2.3、toml_edit 0.25.22、clap 4.6.10、clap_complete 4.6.12、indexmap 2.15.0、serde 1.0.230、serde_json 1.0.157、anyhow 1.0.105、regex 1.13.2；适配 jiff 的 `ZonedDateTime` 命名。
- **配置向导 skill 补全校验与主题 UI 指引** —— 修正 `verify-schema.sh` 在隔离 cwd 下的二进制回退，补充 `doctor` 退出码与 `--json` 说明，新增主题、色彩与 UI 全表。

### Fixed

- **开发者检查器「重绘原因」区不再逐帧跳动** —— 固定四行高度；超出时末行显示「还有 n 条」，悬停可看被折叠的原因。

## [0.50.1] - 2026-12-17

### Fixed

- 修正 README 的 TOML 输出说明:只清理 schema 管理的表内陈旧 key,顶层 key 与 schema 不知道的表保留.
- 快速开始补上试示例后的下一步;`docs/cli.md` 删除沿历史叙事的措辞、对齐命令速查表并澄清全局选项看顶层 help.
- `configen check --strict` 的帮助行补上 step;`--trust-actions` 的说明改成信任隐式发现的 schema.
- 开发指南补充发布顺序:等 main 的 CI 通过后再推 tag,并说明 macOS runner 排队取消后用 `gh run rerun` 重跑.

## [0.50.0] - 2026-12-17

### Changed

- **README 重写并拆分长参考** —— 从 907 行精简到 304 行：首屏直接说明是什么、给谁用、怎么安装；命令行完整参考移到 [docs/cli.md](docs/cli.md)，保存与交互移到 [docs/interaction.md](docs/interaction.md)，主 README 只留入口和文档导航。
- **`configen --help` 增加常见任务示例** —— 首次写 schema、校验 schema、诊断问题、无头修改各一行，并修正 `doctor` 的退出码说明。
- **子命令 `--help` 只展示该命令实际支持的全局选项** —— `--trust-actions` / `--no-actions` 和 `--version` 不再在无关子命令的帮助里重复。

### Fixed

- **`configen doctor` 遇到 schema 解析失败时退出 2** —— 以前解析失败仍按内置默认 schema 继续检查并返回 0，看起来一切正常；现在 stderr 报「解析 schema 失败」并返回 2，不再打印 fallback 报告。
- **`configen doctor` 在 `create_parents = true` 时如实显示可写** —— 父目录不存在但首次保存会创建时，writable 为 yes 并附提示；不再一律说 no。
- **`configen set` 也遵循 schema 的 `output.create_parents`** —— 与编辑器一致，父目录不存在且该选项为 true 时自动创建；`--check` 同样接受这种情况。
- **`configen init` 的文本输出列出未推断字段** —— 以前只报 `skipped 2`；现在给出字段名和下一步命令 `configen edit …`。
- **未找到 schema 的弹窗给出下一步** —— 中文 / 英文指引现在说明 `configen init`、可复制的 `examples/schema.example.json` 与字段文档位置。

### Added

- **`docs/cli.md` 与 `docs/interaction.md`** —— 从 README 拆出的命令行与保存交互完整参考；`docs/index.md` 和文档守卫同步登记。

## [0.49.0] - 2026-12-16

### Changed

- **BREAKING:CLI 模块目录化** —— `configen::cli_*` 不再存在,改为 `configen::cli::*`;`configen::io::*` 路径不变.下游如有 `use configen::cli_...` 需要跟着改.

### Added

- **对外发布与社区文档** —— 新增 `CONTRIBUTING.md`、`CODE_OF_CONDUCT.md`、`SECURITY.md`、`LICENSE` / `LICENSE-MIT` / `LICENSE-APACHE`(MIT OR Apache-2.0 双许可)以及 GitHub issue / PR 模板;README 补徽章、参与贡献与许可入口.
- **CI 与发布 workflow** —— 新增 `Release` workflow:推送版本 tag(或手动触发)后校验 tag 与 `VERSION` 一致,构建 universal `.app` 并上传 zip 与 `SHA256SUMS.txt` 到 GitHub Releases;CI 同步适配权限与 headless 打包.
- **文档** —— 开发指南改写为「本地构建 + GitHub Releases 发布」,重写版本号同步规则(当前版本引用 `VERSION`,不写死字面),并补充本地开发前提.

### Notes

- 本轮为公开发布准备:除上述库模块路径调整外,无功能行为变更.

## [0.48.0] - 2026-11-13

### Added

- **菜单栏与 `configen install-cli` 能把 App 二进制链接到 `/usr/local/bin/configen`** —— File 菜单点「安装命令行工具…」即弹系统密码框完成软链；升级覆盖安装后 App 内二进制路径不变，链接自动指向新版本，无需重装。已经指向当前版本时不弹框,直接提示已最新。从 dmg 里的 `.app` 直接运行（`/Volumes/` 或 Gatekeeper 的 `AppTranslocation` 临时目录）会被拒绝并提示先拖进「应用程序」，避免链接指向 App 退出即消失的目录。CLI 侧同语义：成功/已最新退出 0，取消或失败退出 1。

- **`configen test` 支持 `expect_actions`** —— 案例可以断言“哪些 action 会被触发”，只做判定、不执行命令。名字用 DSL `[actions.<name>]` 的表名；旧 `[[configs.actions]]` 的字段按钮用 `click:<字段 key>#<按钮下标>`，旧 `[post_save]` 用 `post_save`；不写=不检查，写了（包括 `[]`）=精确集合。判定与运行时共用 action 级门，覆盖命令为空 / action 级 `when` / 每条命令的 `when`，并校验 Click/Save 对 `output` 的依赖（Click 还要求目标字段可见）；失败时列出已登记 action。旧 `[post_save]` 默认 `enabled = false`，要断言它需显式开启。`[case.env]` 可注入环境变量（写了就不再读真实进程环境），相对路径以案例文件目录为基准。

## [0.47.0] - 2026-11-09

### Added

- **action 的「跳过」诊断带上 `when` 引用的环境变量名** —— 一条按钮不跑,此前 info 日志只有 origin 和命令串,变量名要自己翻 schema。现在跳过日志(顺序/并行两条路)会列出变量名(递归 `all`/`any`/`not`,去重);`ResolvedCommand` 增加 `when` 字段只为诊断。

- **`validate` 现在逐条报出「action 命令是空串」与「命令含 NUL」** —— 空命令启动侧本就静默丢(此前只报条数不带位置,归到 `lint.actions.dropped` 一类),NUL 命令更糟:要拖到 spawn 才化作一条与真因无关的「启动 …失败」。现在 DSL `actions` / 按钮 `actions` / `post_save` 三类来源都逐条报 **error** 带位置;命令串没有加长度上限 —— 阈值没有语义锚点,只会在某天误杀合法长命令。docs/actions.md §9 与 CHANGELOG 同步。

- **`validate` 能点出「条目 path 指向一份 manifest(也许是它自己)」这种混用** —— 此前这种结构完全合法的写法会静默 OK,启动后那一项却只会拿到空 schema + 警告。现在 `lint_manifest` 对被指文件做一次嗅探(顶层出现非空 `schemas`),报 `lint.manifest.path_is_manifest` 警告;文档 §7 同步。

- **schema 的复用与预设** —— 新增 `extends`（基础 schema 合并）、`profiles`（命名值组，View 菜单切换）、`recipes`（Set/Reset/Toggle/Copy 复合操作）；schema 侧的可复用性不再靠复制粘贴。
- **CLI 自动化工具** —— 新增 `diff`（两文件字段级差异，`--exit-code` 可进 CI）、`merge`（按字段选 mine/theirs）、`set`（无头写入，`--set-json`/`--dry-run`/`--check`）、`doctor`（只读诊断）、`history`（写盘前备份与恢复）、`init`（从现有配置反推 schema）、`meta-schema`（生成 Draft 2020-12 契约）、`test`（schema 内声明案例回归）、`mcp`（只读 MCP stdio server）。
- **历史备份** —— `output.history = true` 时写盘前备份到 `.configen-history`，`history_limit` 控制保留份数；恢复前也会先备份当前文件。

### Fixed

- **action 超时杀掉整个进程组（Unix）** —— 此前 `child.kill()` 只杀 `/bin/sh`，`sh -c 'sleep 100 | cat'` 的孙进程仍会存活并继续产生副作用。现在命令在独立进程组中启动，超时先 `kill(-pgid)`；Windows 仍只杀直接子进程。
- **原子写盘的临时文件改用 `create_new` 并重试** —— 预置 symlink/FIFO 或崩溃残留的 tmp 不再被跟随/截断；遇到已存在文件自动换后缀。仍显式收紧为 0600，防止含 secret 的配置在 rename 前被其他用户读到。
- **profile / recipe 不再绕过字段范围与 pattern** —— 此前只校验类型，schema 里的 `profiles.dev.port=99999` 或 recipe `set` 的超范围值会直接写进 state 并落盘，绕过 UI 的 min/max 与 pattern 提示。现在统一走 `value_satisfies_item`，失败整体拒绝、不改 state。
- **原子写盘先收紧临时文件权限** —— `mode(0600)` 只对新建 tmp 生效；现在 open 后显式 `set_permissions(0600)`，避免上次崩溃留下的 0644 tmp 让含 secret 的配置在 rename 前可读。
- **内置 schema 启动时读取已有 output** —— 之前 `startup_state` 只对 `File` 源读取 output，内置 schema 指向的 `~/.config/configen/example-output.json` 即使存在也被忽略，第一次编辑就会覆盖；现在 `Builtin` 同样读取并回填。
- **`configen test --filter` 零匹配不再假绿** —— 显式 `--filter` 且非 `--list`、没有任何案例匹配时返回 2，避免 CI 里 filter 拼错却静默通过；`--list` 保持查询语义，零匹配输出空列表并返回 0。
- **点击 action 不再重建启动读失败的 output** —— 按钮触发前的落盘曾借用显式保存权限，坏 JSON/TOML 会被默认值覆盖；现在与关窗补写一样只允许写可解析文件，失败则中止 action。
- **`configen set` 在读取旧值前捕获指纹** —— 避免读后、写前的外部修改被当成基线而被静态覆盖；`--force` 仍显式跳过。
- **`configen merge --output` 拒绝覆盖 left/right 输入** —— 防止把合并结果写回输入文件。
- **路径守卫识别符号链接后的 `..`** —— 同时比较原始路径 canonicalize 与词法归一化，覆盖 `link/../schema.json`；`--log` 的 schema 预读也展开 `~`。
- **关窗/切 tab 的补写不再把启动读失败的坏 output 重建** —— 关闭窗口或标签时的自动补写此前借用了“显式保存”的权限，会把刚读失败、无法解析的 JSON/TOML 直接覆盖成当前内存值。现在补写只允许写已有且可解析的文件，失败会触发正常的未保存确认；只有 Cmd+S / Apply / form 提交这类明确动作才能重建坏文件。
- **schema 重载换 `output.path` 时先读新文件，不再盲写覆盖** —— 路径变化后若新文件已有内容且本地无未保存修改，会读取并采用其值；读失败或本地有编辑则重新暂停自动保存并提示，等待用户处理，而不是把旧 state 写进新路径。
- **“保留我的修改”后清除过期的启动读错误** —— watcher 已成功读到磁盘文件后，旧的 `startup_read_error` 继续挂着会让后续自动保存永久暂停；现在该路径会清掉错误，仅保留 `auto_save_paused` 的一次性暂停。
- **`--log` / `--output` 路径守卫补齐词法归一化与隐式 manifest/schema output** —— `newdir/../schema.json` 这类尚不存在的父目录路径此前绕过 canonicalize 比较；现在先归一化 `.` / `..`。`--output` 也拒绝默认/环境 manifest，`--log` 还会 best-effort 预读显式 schema/manifest 与自动发现 schema，拒绝落到 schema 声明的 `output.path` 上。
- **`--log` 拒绝与 schema/manifest/output 同路径** —— 日志 sink 会创建或轮转目标文件，指到这些文件上会破坏 schema/manifest 或与配置互相覆盖；启动前返回 2。
- **`--output` / `--log` 守卫覆盖全部隐式发现候选** —— 只传 `--output schema.json` 或 `--log schema.json` 时，即使文件尚不存在，也会因为下次启动可能被当成 schema 而拒绝；相对路径先按 cwd 绝对化再比较。
- **`history --restore` 拒绝把备份恢复到 schema 自身** —— 若历史 schema 的 `output.path` 指回 schema，恢复会直接覆盖 schema；现在命令返回 2 并保持原文件。
- **`doctor` 提示 output 与 schema 是同一个文件** —— 此前只检查目录可写性，历史 schema 若把 `output.path` 指回 schema 自身，doctor 不会指出保存会覆盖 schema。
- **history 备份失败时取消写盘** —— 此前 `backup_output` 的错误被 `.ok()` 吞掉，history 已开启但备份目录不可用时仍会覆盖当前 output；现在保存失败并保留原文件，错误类型为 `OutputWriteError::HistoryBackup`。
- **`configen test --list --json` 现在输出 JSON 数组** —— 此前 `--json` 只影响失败汇总,`--list` 仍逐行打印纯文本,脚本无法稳定解析。现在与其它 `--json` 输出保持机器格式一致。
- **启动读 output 失败后可从状态栏重试** —— 修好文件后不必重启:没有未保存编辑时状态栏出现「↻ 重新读取」,成功即恢复值并解除自动保存暂停;有编辑时按钮隐藏,避免整体重读覆盖输入。
- **GUI 启动读取已有 output 失败时不再静默用默认值覆盖** —— 解析失败或 output 不是普通文件时,界面仍显示默认值,第一次编辑的自动保存就会把磁盘上那份文件整个重建;现在启动错误会进持久 toast 与状态栏,自动保存暂停,直到用户显式保存。显式保存允许把无法解析的旧文件重建(JSON/TOML 都覆盖),避免配置损坏后连修复入口都没有。
- **`meta-schema --write` 不再静默覆盖不同内容** —— 目标已存在且与将生成的内容不同时拒绝写入并提示 `--force`；内容相同则幂等放行，方便重复生成。避免误把手写 schema / 配置文件替换成 meta-schema。
- **`configen test` 案例文件的未知字段现在报错** —— `CaseFile` / `Case` 启用 `deny_unknown_fields`；`expect_visble` 这类拼写错误此前会被静默忽略，案例“通过”却什么都没断言。现在解析失败并返回 2。
- **`history --restore` 在无法备份当前 output 时不再继续** —— 恢复前备份旧文件是回滚保障；此前备份失败被静默吞掉，仍然覆盖当前 output，选错备份就再也退不回来。现在备份失败直接报错并保持原文件不变。
- **`doctor` 现在提示 output 扩展名与 `format` 不一致** —— `.toml` 配 JSON（或反过来）会写出扩展名骗人的内容；doctor 对明确的 `.json` / `.toml` 给出 note，其它扩展名不猜。
- **history 备份更安全** —— 新建 `.configen-history` 使用 `0700`;过宽时 `doctor` 警告;渲染失败不再产生无意义的备份。
- **GUI 启动读取相对 `output.path` 也统一按 schema 目录解析** —— 写盘与检查已修过,但 `startup_state` 仍用 schema 里的原样相对路径;从别的 cwd 启动时读不到已有配置,再用默认值保存就会覆盖磁盘内容。现在启动读取、写盘、检查、CLI 全部走同一解析。
- **`doctor` 不再把非 shell 命令的 `~/...` 当成已展开路径** —— 非 shell 模式文档本就说明不解析 `~`;诊断却展开后判为可执行,真正 spawn 仍找不到。现在与执行层一致。
- **action 的 `cwd = "~/..."` 现在执行层也会展开** —— 此前 `doctor` 会先展开再检查,真正 spawn 却把字面 `~` 交给 `current_dir`,诊断通过、按钮失败。`resolve_cwd` 与诊断统一走 `expand_tilde`。
- **`doctor` 补上 history/信任状态并统一 `~` 路径** —— `doctor` 现在报告 `.configen-history` 路径、备份数与可写性；`actions.trusted/disabled` 尊重 `--trust-actions` / `--no-actions` / `CONFIGEN_NO_ACTIONS`，不再把 `--no-actions` 下仍说成可执行；output、action cwd 与命令路径里的 `~` 都会展开。`test` / `set` 的 schema 路径也补了 `~` 展开。

- **相对 `output.path` 现在统一按 schema 所在目录解析** —— GUI 此前按进程 cwd 解析，CLI 的 `set`/`history`/`check`/`doctor` 却按 schema 目录，同一份 schema 从不同目录启动会写不同文件。现在 GUI、`check` 与 CLI 一致；绝对路径与 `~/...` 行为不变。相对路径若要指向 cwd，请改用绝对路径或显式 `--output`。
- **`configen edit` / `--manifest` 指到一个「存在但读不了」的文件时照旧开 GUI,进程永不退出** —— 显式路径读失败(无权限 / 非 UTF-8)会被 `load_schema_for` 的错误回退接住并启默认 schema 窗口,脚本把窗口当终点就永远挂住(2026-11-06 无权限探针实测).现在显式路径在开窗前校验可读性,读不了就报「无法读取」+ 路径并 exit(2),与 `form` 模式同一条契约.
- **style-guide §9 有两处与实现不符的描述** —— `spacing_scale` 写非法值的实际行为是「视为未配置 + `--validate` 逐个点名」,不是「静默回退 md」;`preset` 与 `spacing_scale` 的真实关系是「token 档位替换 preset 自带的 padding」(`card` + `lg` → `[12,12,12,12]`),不是「token 在 preset 上不生效」.代码语义与 ADR 0003 一致,只改文档.
- **数字框里输入 `inf` / `1e999` 会把配置写成 `null`** —— `DragValue` 的文本解析接受非有限浮点数,写进 state 后 `serde_json` 会序列化成 `null`(界面上又显示回 0);stepper 的加减也可能溢出成 `inf`.现在非有限值一律不写回,保留原值.
- **TOML schema 里的 `min = nan` / `step = inf` 此前能通过校验** —— JSON 写不出 NaN / Infinity,TOML 可以.运行时 egui 的 clamp 会算出非有限值,`serde_json` 再把它写成 `null`:用户拖一下数字字段,配置里就多出一个 `null`.现在 `min` / `max` / `step` 的非有限值按「非法值 → 丢弃该项」处理,`text_width = nan` 同样拒绝.
- **首帧拿不到显示器尺寸时,`window.position` 的预设位置会静默失效** —— 启动期应用 `center` / `top-left` 这类预设需要显示器尺寸,而代码先把预设取走了再看尺寸是否可用;窗口尚未上屏、平台延迟上报的那一帧一旦命中,窗口就停在 OS 默认位置.现在尺寸不可用时预设保留到下一帧.
- **同步保存等待后台写盘超时后,迟到的旧快照可能把磁盘改回旧值且不再重写** —— 后台自动保存超过 5 s 未落地时,Apply / `Cmd+S` 仍会继续写入新值并清掉未保存标记;后台那次随后 `rename` 上去,磁盘就回到旧值,而会话已经没有任何"待保存"状态,关窗也不再提示.现在迟到的旧快照结果会重新标脏,由自动保存把当前值再写一遍.
- **同一 key 同时写在顶层与 `group.items` 时,DSL `click` 按钮会挂到不渲染的那一份** —— 这类重复 key 的约定是「group 版本赢」(渲染 / state / 落盘都取 group 那份),但按钮降级按「先找顶层」定位,于是按钮被追加到被忽略的顶层字段上,界面上看不见.降级阶段的定位现在与 `all_items()` 同一优先级.
- **action 顶层 `when` 里的相对路径没有按该 action 的 `cwd` 解释** —— `file_exists` / `file_missing` 写成相对路径时,挂在某条命令下的 `when` 会以 action 的 `cwd` 为基准,而写在 action 顶层的同一条件却按进程 CWD 判断,于是 `cwd = "/backup"` + `when = { file_exists = "marker" }` 可能被判成不成立(或反之).现在两处统一以 action 的 `cwd` 为基准.
- **`${manifest_title}` 在 manifest 模式下拉到的其实是 schema 标题** —— 文档承诺该占位符取 manifest 顶层 `title`、缺席才回退 schema 的 `title`,但 session 构造时从未带上 manifest 标题,于是 manifest 明明写了 `title` 时 action 里拿到的仍是各 schema 自己的标题.现在首个 session(启动)与懒创建的 session(切 tab)都会继承 manifest 标题,回退规则不变.

## [0.46.0] - 2026-11-05

### Added

- **路径字段输入时自动补全** —— `type: "path"` 的文本框会按已输入的目录列出候选
  (目录带分隔符,`path_kind = "directory"` 只给目录);声明了 `path_kind` 的
  `string_list` 每一行同样适用.与 `combo` 共用 0.37 的 `CompletionPopup`,同样只在
  光标位于结尾时给候选.目录列表按字段缓存,同一个目录只读一次盘;以 `.` 开头的
  条目只在输入以 `.` 开头时出现.
- **`Cmd/Ctrl+1…9` 切换 tab** —— 数字 n 切到第 n 个 tab,9 恒为最后一个(浏览器惯例);
  越界与裸数字都不接管(后者要留给输入框).多 schema 的 manifest 模式下不必再去点
  顶部 tab 条;帮助弹窗的快捷键表与 README 同步列出.
- **tab 与侧边栏都标出「有东西没落盘」** —— 手动保存模式(`save_mode = "manual"`)下,
  有还没 Apply 的改动时,tab 名前会出现与状态栏「● 未保存」同色的黄色圆点,侧边栏
  对应的那一行左侧也有一个同色圆点;上次写盘失败则是红点(优先级更高),悬停能看到
  错误原文.多 schema 时不必逐个切过去才知道哪份配置没落盘 / 哪份出错了 —— 状态栏
  只讲激活的那一个.auto 模式的 debounce(≈150ms)不标 —— 那会让圆点在打字时闪烁.
- **开发者检查器多一段「重绘原因」** —— 用 egui 0.37 的 `Context::repaint_causes`,列出
  上一趟 pass 里**谁**请求了重绘(`file:line` + 理由;长路径截断到末两段,全文进 tooltip,
  最多列 5 条,同一条重复出现时合并成 `×N`).「为什么一直在重绘」此前只能靠猜.
  与整个检查器一样只在 debug 构建里.

### Changed

- **`check` 把「取值不被接受」和「类型对不上」分开报** —— 枚举值写了个不在候选里的
  (或 `color` 写成解析不了的串),此前报的是「值对不上字段类型 string_enum」,
  会把用户引去查类型,而他要改的是取值.现在单独报「值不在 … 允许的取值里」,
  命令行与界面(含英文)同一套判定.
- **样式枚举字段写错不再拖垮整份 schema** —— `accent_position` / `divider` 这类纯展示
  字段写了不认识的值时,按文档回退默认值;此前会让整个 schema 解析失败、界面退回内置示例.
- **表单控件 ID 按 session 隔离** —— 切 tab 后焦点不会跟着 Id 跑到另一份 schema 的同名
  控件;同一 schema 里两个 `string_list` 路径字段也不再共用补全状态.
- **决策弹窗打开期间冻结快捷键** —— `Cmd+1…9` / `Cmd+W` / `Cmd+Shift+R` 等在确认框开着时
  不再切换或关闭 tab,避免确认操作落到另一个 tab.
- **精简内部 API 与依赖** —— 删除仓库内零调用的运行时窗口 API、`ConfigApp::new` 等公开项;
  日志时间格式化改用已有的 `jiff`,去掉 `time` 直接依赖.

### Fixed

- **`path` 字段此前忽略 `monospace`** —— 其余文本类控件都认这个开关,唯独路径输入框
  直接 `ui.add(TextEdit)`.接补全时顺带改成与 `string` / `combo` 同一个 `apply_monospace`.
- **`validate` / `check --file` 收到目录时只报 OS 的英文原话** —— `validate adir`
  打出来是「Is a directory」.现在与 `keys` / `dump` 读 schema 时的判据同源,
  说「是目录,不是文件」.
- **`combo` 补全在光标不在结尾时会拼接出错误的值** —— 0.37 的 `CompletionPopup`
  只替换「光标之前那段」,于是把光标放在值中间再采用候选会留下后半截
  (`Gra|nular` 选 `Granular` → `Granularnular`).现在只在光标位于结尾(整值可被
  完整替换)时给候选.
- **action 确认弹窗可能描述另一个 tab 的 action** —— manifest 里挂两份共用同一个
  key 的 schema(基础版 / 完整版)时,确认框的 label / `confirm_message` 取自
  「第一个声明了这个 key 的 session」,而确认后执行的是 active session 那条.
  现在只按 active session 解析,与 `run_action` 的执行目标一致.
- **`form` 的结果写 stdout 失败时静默退出 0** —— 它自己手写了一段 `write_all` 并吞掉
  所有错误,与 `keys` / `dump` / `check` 走的 `write_stdout` 不是同一套.现在共用:
  管道下游提前关闭(EPIPE)照旧忽略,满盘之类的真失败会报出来.
- **`format: "hex"` 的数值格式化在极端值上会 panic** —— `-9.22e18` 显示时对
  `i64::MIN` 取负,debug 构建直接溢出 panic(release 静默绕成自身).改用
  `unsigned_abs`.
- **「检查配置文件」窗口按 Esc 不关** —— 帮助 / 生成结果预览都在 Esc 梯子上,0.44.0
  新加的这个窗口漏了,开着它按 Esc 毫无反应.
- **同步写盘失败后立刻自动重试一次** —— `force_flush_now`(⌘S / 关窗前补写)会先把
  `last_write` 拨到 debounce 之前强行写一次;失败分支没把它拨回来,下一帧
  `flush_if_dirty` 会再 spawn 一遍,同一个磁盘错误重试两次.现在与两条后台失败路径
  一致地推进 `last_write`.
- **tab 上的关闭按钮在无障碍树里只叫 `X`** —— 0.45.0 给 `↑` / `↓` / `×` / `+` 补
  可访问名时漏了这一个.现在读作「关闭 <tab 名>」,复用 hover 提示那句文案.
- **TOML 保存会删掉根级用户 key** —— read-modify-write 现在只递归 schema 管理的表,
  根级自定义标量 / 数组原样保留.
- **TOML 空对象 leaf 整段消失** —— 清空 `key_value` 后保存不再把 `[env]` 连 key 一起省略.
- **output 读取失败后首次编辑会覆盖整份文件** —— 读取容忍 UTF-8 BOM;现有 JSON 无法解析
  或顶层不是 object 时拒绝覆盖并报错,不再静默重建.
- **外部 reseed / schema 重载后 `Cmd+Z` 会把旧值写回磁盘** —— 这些整体替换 state 的入口
  现在清空撤销栈.
- **侧边栏「重载 schema」不更新窗口 / 主题 / watcher / 标题** —— 两个入口现在走同一套
  运行期副作用;legacy 模式同样生效.
- **manifest 移除 schema 写盘失败时不回滚** —— 失败时 entry 放回原位、tab 保留;加载期
  忽略指向同一 schema 的重复条目,`lint` 会报出来.
- **`--manifest '~/...'` 被判为不存在;`font.path` 的 `~` lint 放行、运行期打不开** ——
  两处都按 `~` 展开;字体文件损坏时继续尝试配置的 `family`.
- **顶层 `version` 让 schema 被误判成 manifest** —— 只有出现 `schemas` / `lock_edits`,
  或 `version` 且没有任何 schema 独有键时才按 manifest 处理.
- **`option_values` 的 null / 重复映射静默失效** —— TOML 输出下映射为 null 会在
  `validate` 提前报错;两个 label 映射到同一个值也会被判非法.
- **日志 `[log.system] enabled = false` 被 `path` 覆盖** —— `enabled` 现在是总开关,
  空路径按文档走默认位置.
- **`format_bytes` 负数显示成 `--1.50 KB`**.
- **`write_info_plist.py` 传裸文件名时崩溃** —— 无目录部分时跳过 `makedirs`.

## [0.45.0] - 2026-11-04

### Added

- **`combo` 字段输入补全** —— 输入框获得焦点后按前缀过滤候选,回车 / Tab / 点击采用;
  右侧「候选」下拉保留.底层用 egui 0.37 的 `CompletionPopup`;未聚焦时不生成候选,
  不增加每帧开销.
- **整行右键「重置为默认」** —— 指针落在字段 label、输入框、按钮或行内空白处右键都能弹;
  `key_value` 这类没有单一主控件的字段第一次有了重置入口.`disabled` 字段不给入口.
- **图标按钮可访问名** —— `↑` / `↓` / `×` / `+` 在无障碍树里有可读名称,不再是符号本身.

### Changed

- 升级 egui / eframe / egui_extras / egui_kittest 到 0.37,notify 8.2.1;迁移
  `Id::unique`、`Ui::scope_id`、`Role`、`scroll_area::State` 等 0.37 破坏性变更.
- 缺字形(CJK / 彩色 emoji / 非拉丁文字)改由 egui 0.37 的系统字体 provider 在渲染时
  兜底,删除自研的 STHeiti 快速路径与 CJK 候选链;用户字体配置(`font.path` / `family` /
  `face` / `weight` / `style`)行为不变.
- 界面外观跟随 0.37 默认样式(按钮更宽松、圆角更大、滚动带橡皮筋).

### Fixed

- 右键「重置为默认」对非字符串默认值(bool / number / key_value / array)会写入空字符串;
  现在统一写 schema 的真实 default.
- kittest 测试适配 0.37 的缺字形 panic 与无障碍检查.

## [0.44.0] - 2026-11-04

### Added

- **界面:`File → 检查配置文件…`** —— 查当前 schema 的 `output` 文件里有没有
  **不会生效**的键 / 值,与 `configen check` 是同一套判定.按需触发而不是每次启动
  都提示:配置文件可能被别的工具共写,多出来的键是合法的,自动弹提示会变成噪音.
- 为此把 `check` 的判定改成**结构化**输出(`CheckProblem` / `CheckError`),命令行在
  自己的边界上渲染中文,界面按当前语言渲染.此前底层直接拼死中文句子,界面在英文
  模式下也只能说中文.

## [0.43.0] - 2026-11-04

### Added

- **`dump --defaults`** —— 只输出 schema 默认值,**不读** output 文件.用途是拿一份
  干净模板:`configen dump s.json --defaults > config.toml`.此前 `dump` 永远给
  「默认值 + 文件回填」的合并结果,想要模板只能手动删掉已有值.

## [0.42.0] - 2026-11-04

### Added

- **`check --file <path>`** —— 校验任意一份配置文件,而不只是 schema 的 `output` 段
  指向的那个.典型场景:验已经部署出去的那份,或者 schema 压根没写 `output` 时临时
  查一下.格式按扩展名判断(`.toml` 之外都按 JSON).不给 `--file` 时行为不变;
  不带 `--file` 且 schema 没有 `output` 段,仍是退出码 `2`.

## [0.41.1] - 2026-11-04

### Fixed

- **`make app-universal` 必然以 Error 2 结束** —— recipe 收尾那句
  `@echo "✓ $(UNIVERSAL_DMG)` 少一个右引号,`/bin/sh` 报 `unexpected EOF`,
  产物其实**都建出来了**,但 make 退出码是 2. 脚本里 `make app-universal || exit`
  会把一次成功的打包当成失败. 校验过的还剩两件事:`PlistBuddy` 读到的
  `CFBundleShortVersionString` 是 `VERSION` 的值、`codesign -dv` 是 ad-hoc 签名.

## [0.41.0] - 2026-11-04

### Added

- **`keys --json` 增加 `description`** —— 字段自带的辅助说明(就是界面上显示在控件
  下方的那段文字).agent / 脚本面对一份陌生 schema 时,只有 key 名和类型经常不够.

## [0.40.0] - 2026-11-04

### Added

- **`keys --json` 增加 `group_label`** —— 输出变成
  `[{"key","label","type","default","options","group","group_label"}]`.
  此前只有 `group`(分组 id),脚本要渲染分节标题还得自己回去解析 schema.
  `group` 引用了一个 `groups[]` 里不存在(或被 lint 拦下)的 key 时,`group_label`
  为 `null`——不替坏 schema 编一个标题. TSV 仍是三列,契约不变.

## [0.39.1] - 2026-11-04

### Fixed

- **误用报错不再让人猜是哪个文件、错在哪** —— `keys` / `dump` / `check` 的 lint 报错
  行本身不带文件名,现在前置一行 `<path> 校验失败:`;目录被当成 schema 传进来时
  不再直接甩 OS 的英文 `Is a directory (os error 21)`,改成「是目录,不是 schema 文件」.
- **`edit` / `form` 的启动检查** —— `!is_file()` 对目录和「不存在」都是真,原本文案
  一律说「文件不存在」;现在分开口径:「路径是目录,不是文件」 / 「路径不存在」——
  两者该怎么修完全不同.

## [0.39.0] - 2026-11-04

### Added

- **`check --json`** —— 输出一行
  `{"path":…,"ok":…,"problems":[…],"error":null}`,形状与 `validate --json` 对齐.
  `check` 本来就是给 CI / pre-commit 用的,此前只有人类可读的中文行,脚本没法用.
  检查本身跑不起来时 `ok=false`、原因在 `error` 里、`problems` 为空;退出码仍是
  `0` / `1` / `2`,与不带 `--json` 一致.

## [0.38.0] - 2026-11-04

### Added

- **`configen check <schema>`** —— 报告 `output` 段指向的配置文件里**不会生效**的
  东西:GUI 读盘时认不得的键、以及类型对不上的值都是**静默丢掉**,用户手改配置
  写错一个键名(比如 `port` 写成 `prot`),界面上一切正常,那行却从来没生效过.
  - 判定与读盘同源(`value_matches_item_type`),不另写一套规则;
  - 按路径树比对:点号路径逐层走,`key_value` 这类值本身是用户自定义表的字段
    整体命中后不再看子键,不会把正常的键值对报成未知键;
  - 退出码 `0` 没有 / `1` 有 / `2` 读不到 schema 或配置文件(含 `output` 文件尚未生成).

## [0.37.0] - 2026-11-04

### Added

- **`validate` 多文件时末尾输出一行总账** —— `共 4 个文件:2 通过 / 1 失败 / 1 读不到`.
  逐文件的 `OK` / `error:` 行读到最后看不出整体结论,文件一多就得自己数.
  只在**不带 `--json`** 且文件数 > 1 时输出,`--json` 的数组契约与退出码都不变;
  零计数的分段(`0 失败`)不写,免得噪声.

## [0.36.1] - 2026-11-04

### Fixed

- **stderr 被关闭或读端提前退出时不再 panic** —— `configen validate 坏文件 2>&1 | head`
  这类用法里,`eprintln!` 在管道读端走掉后写失败会 panic(退出码 `101`),把真正的
  校验结论盖掉.现在所有 CLI 诊断走 `write_stderr`(忽略写失败),`validate` 的多行
  诊断攒成一段一次写出;`log` 的 `info!` 控制台输出同样改为忽略写错误.
  stdout 侧的同类问题此前已由 `write_stdout` 修过.

## [0.36.0] - 2026-11-04

### Added

- **`keys --json` 增加 `options` 字段** —— 输出变成
  `[{"key","label","type","default","options","group"}]`;枚举类字段
  (`string_enum` / `multi_enum` / `combo`)给出候选值数组,其余为 `null`.
  此前脚本能拿到字段名和默认值,却不知道哪些值合法,生成配置时只能猜.
  TSV 仍是三列,契约不变.

## [0.35.2] - 2026-11-04

### Fixed

- **把 manifest 传给了 `keys` / `dump` 时,报错顺手指路** —— 此前只有一句
  「是 manifest,不是 schema」,用户下一步还得回去翻文件找路径.现在直接列出
  manifest 里声明的每个 schema(`id → 解析后的绝对路径`),换那条路径即可.
  退出码仍是 `2`.

## [0.35.1] - 2026-11-04

### Fixed

- **`dump` 回退默认值时不再一声不吭** —— `output` 文件存在但解析不了时,`dump`
  一直静默给出 schema 默认值,脚本无法区分「文件里的生效值」和「回退值」.
  现在回退时 stderr 打一行 `warning: 读取 … 失败:…;输出的是 schema 默认值`,
  退出码仍是 `0`(回退不是错误,不该拦住管道下游).
- **rustfmt 漂移** —— 0.35.0 的 `main.rs` / `cli_test.rs` 未过 `cargo fmt`.

## [0.35.0] - 2026-11-04

### Added

- **`validate --strict`** —— 警告也算失败:退出码 `1`、`--json` 的 `ok` 为 `false`,
  警告本身仍原样留在 `warnings` 里.此前警告只打到 stderr、不影响退出码,CI 根本
  无法用它们拦门禁.不带 `--strict` 时行为完全不变.
- **顶层帮助补齐 `keys` / `dump` 的退出码** —— 脚本只能依赖帮助里写明的契约,
  这两个子命令的 `0 / 1 / 2` 此前只在各自的 `--help` 里隐约可推.

## [0.34.0] - 2026-11-04

### Added

- **`keys --json` 增加 `label` / `group` 字段** —— 输出变成
  `[{"key","label","type","default","group"}]`;顶层字段的 `group` 为 `null`.
  TSV 仍是三列,契约不变.

## [0.33.5] - 2026-11-04

### Changed

- **文档修正** —— 清理 rustdoc 断链与 doc 注释里未转义的 HTML 标签
  (`<label>` / `<key>` / `<path>`),`make check-rustdoc` 现在全绿.新增独立目标
  `make check-rustdoc`,不并入 `make ci`.
- **release 体积基线** —— macOS arm64、strip 后 11.7 MB(`opt-level = "s"` +
  `lto = "thin"`);补上计划里 clap / clap_complete 引入后的实测值.

## [0.33.4] - 2026-11-04

### Fixed

- **日志读路径也会把「锁忙」误判为「未开启」** —— `is_enabled` / `log_file_path`
  此前同样只做 `try_lock`,后台线程持锁时 `report_active_sink` 会整行不写.现在读、
  写共用 `lock_sink_when_busy`(`try_lock` 快路径 + 慢路径阻塞,中毒锁取回内部值).

## [0.33.3] - 2026-11-03

### Fixed

- **日志锚点行仍在并行测试里偶发丢失** —— 0.33.1 的「重试 4 次 `yield_now`」不够:
  后台线程持锁期间如果落在轮换的 fs 操作上,重试窗口远短于持有时间;锁中毒时旧实现
  也会直接丢弃.现在改为 `try_lock` 快路径 + 慢路径阻塞,中毒锁取回内部值继续写.
  日志锁内没有任何嵌套加锁,死锁边界已写进注释.

### Changed

- **CLI 的 stdout 出口统一走 `write_stdout`** —— `--help` / `--version` / `completion`
  也忽略 EPIPE,与 `dump` / `keys` / `validate --json` 同一条防御;补全先生成到内存
  再写出,不再直接写 `std::io::stdout()`.

## [0.33.2] - 2026-11-03

### Fixed

- **`dump` / `keys` / `validate --json` 在管道提前关闭时 panic** —— `configen dump
  x.json | head` 这类正常用法会让 `println!` 撞上 EPIPE,进程以 `101` 退出并刷一屏
  panic.现在统一走 `write_stdout`,把 EPIPE 当成正常结束.

## [0.33.1] - 2026-11-03

### Fixed

- **日志在并发写入时偶尔丢行** —— `write_line` 抢不到日志锁就直接丢弃,而字体加载 /
  watcher 等后台线程也会写日志;启动期的「启动完成」这类锚点行一旦被丢,诊断就分不清
  日志断在哪.现在锁忙时重试几次再放弃(仍是 `try_lock`,不做无限阻塞).

## [0.33.0] - 2026-11-03

### Added

- **`dump --format json|toml`** —— 覆盖 stdout 格式,不影响写盘;不传时仍跟随
  schema 的 `output.format`.
- **`keys --json`** —— 默认仍是 TSV;加 `--json` 输出 `[{"key","type","default"}]`,
  给需要一次解析整表的脚本用.

## [0.32.0] - 2026-11-03

### Added

- **`keys` / `dump` 只读查询命令** —— `configen keys <schema>` 每行输出
  `key<TAB>类型<TAB>默认值`,给脚本 / agent 发现字段;`configen dump <schema>` 输出
  「schema 默认值 + output 文件回填」后的完整配置,格式跟随 `output.format`,没有
  `output` 段时用 JSON.两者都不写盘、不触发 action;schema 非法或文件读不到时退出码 `2`.

## [0.31.1] - 2026-11-03

### Fixed

- **CLI 帮助泄露内部设计说明** —— `-q` 字段的多段文档注释被 clap 当成 long help,
  `configen --help` 里直接打出了「为什么它不是 global」的内部理由.现在帮助只保留
  对外可见的作用范围.
- **顶层 usage 没说清无子命令时的行为** —— 补一行说明无 `COMMAND` 时打开编辑器,
  不再是只有 `[COMMAND]` 一个可选占位符.
- **内置 help 文案仍是英文** —— `help` 子命令与 `-h/--help` 统一为中文;`parse_args`
  与补全共用同一棵命令树(`build_cli`),两处看到的帮助不会再各说各的.

## [0.31.0] - 2026-11-03

### Added

- **`form` 模式:一次性表单** —— `configen form <schema>` 打开窗口,用户填完点 Apply,
  结果写到 stdout 后退出.有 `output` 段时启动回填上次的值、提交写盘并照常触发
  `trigger = "save"` 的 action(等**全部** action 结束再关窗,有 action 失败时退出码 `3`
  并在 stderr 留一条诊断);没有 `output` 段时只输出、不写盘.没改动也能提交;
  Esc / 关窗取消,退出码 `1`;启动 / 参数错误 `2`.
- **多级子命令与 shell 补全** —— 新结构:`edit` / `form` / `validate` / `completion` /
  `version`. `--help` 由 clap 生成,每个命令有自己的帮助;`configen completion <shell>`
  输出 bash / zsh / fish / powershell 补全;`configen version` 与 `-v` / `--version`
  并存.
- **`validate` 支持一次校验多个文件** —— 退出码取最坏;`--json` 单文件保持原对象形状,
  多文件输出数组.

### Changed

- **BREAKING:命令行改为子命令结构** —— 旧写法全部移除:

  | 旧 | 新 |
  |---|---|
  | `configen --validate x` | `configen validate x` |
  | `configen --schema x --output y` | `configen edit x --output y` |
  | `configen --manifest m` | `configen edit --manifest m` |
  | `configen --log l --schema x` | `configen edit --log l x` |

- **BREAKING:`CONFIGEN_LOG` 环境变量移除** —— 改用 `--log` 或 `manifest.log.system`.
- **`--log` 只属于 `edit` / `form`** —— `validate` 在参数层就不接受它.
- **`-q` / `--quiet` 只在 `edit` / `form` 上声明** —— 此前它是全局 flag,于是
  `validate --help` / `completion --help` 里能看到它,真传了却报「只对 edit / form
  有作用」.现在这两个命令的 `--help` 不再展示一个会被拒绝的选项,写在子命令后面
  由 clap 在参数层拒绝.
- **新增依赖 `clap` + `clap_complete`** —— 多级帮助与补全的代价;release 体积增量
  在发布前实测.

### Fixed

- **legacy 单 schema 启动会读回 output 里已有的值** —— `edit <schema>` / `form` 走这条
  路径,而它此前只用 schema 默认值建状态:界面显示的是默认值,提交时把用户现有文件
  覆盖成默认值.现在与 manifest 模式共用同一段读回逻辑(`output` 文件存在时优先用其中
  的值),读失败才回落默认值.
- **`form` 会等所有 save action 跑完再关窗** —— 在飞标记原本是 bool,一次提交派发多条
  action 时收到第一条 summary 就归零,进程退出会截断后面的.改成计数后等全部结束;
  有失败时退出码 `3`、诊断写 stderr(窗口关得太快,toast 来不及看).
- **撤销历史被容量截断时给出提示** —— 撤销栈只保留最近 50 步,超出时最旧的一步被
  悄悄丢掉.撤到底时界面毫无反应,用户只会以为撤销键坏了.现在撤到底且此前丢过历史时
  提示一次「撤销历史只保留最近 50 步」,取过即清不会重复弹;若当时有常驻错误提示在屏,
  这条消息会留到它被关掉之后再弹,不会被吞掉.
- **关 tab 不再留下属于它的会话状态** —— 关闭时一并清掉外部修改排队项、在飞的
  schema 重载、属于它的预览缓存与「output 被外部修改」提示(只在提示确实属于这个
  session 时才清 —— 全局 toast 里没有 session id,按文案一概清会吞掉别的 tab 的
  警告).watcher 也在这里摘掉,不再让注册表随开关 tab 只增不减.重新打开同一个 id
  时不会继承关闭前的排队项或陈旧重载结果.
- **已关闭 session 的重载结果不再报「schema 已重新加载」** —— 后台重载回来时会话
  已经没了,旧行为仍然弹一条成功提示,界面却一个字段都没变.
- **从磁盘重载失败时保留排队项** —— 编辑器正写到一半导致读失败时,旧行为会把那条
  外部修改和状态栏按钮一起悄悄丢掉;现在保留排队项并提示失败原因,用户可以再点一次.
- **串行 action worker 死掉后不再永久失败** —— `serial: true` 的命令走常驻 worker;
  worker 一旦没能启动,旧行为会把它留在注册表里,之后**每一次**同一命令的触发都失败
  到进程退出.现在发送失败即摘除,下一次触发重建 worker.
- **临时文件先按 0600 创建再换成目标权限** —— 旧顺序(先按 umask 建、再 chmod)会让含
  `secret` 的配置在新文件写出后有短暂的可读窗口,而 chmod 失败时还会永久停在更宽的权限.

### Changed

- **output 与 manifest 的原子写盘合并为一份实现** —— 两者原本各写一段"临时文件 →
  沿用权限 → fsync → rename → fsync 父目录 → 失败清理",只有错误类型不同.现在共用
  `io::write_atomic_with_tmp`.manifest 的临时文件名同时改为唯一名,避免两个进程实例
  同时保存时互相踩,也避免失败清理误删别人的临时文件.
- **`ConfigSchema::output_format()`** —— 读 / 写 / 预览 / 监听四条路径此前各自拼
  `output.as_ref().map(|o| o.format).unwrap_or_default()`.其中一处曾误写成
  `OutputFormat::default()`,导致 TOML 的外部重载永远走 JSON 解析.收敛到一处后,
  不会再只错一边.
- **后台 schema 重载记录解析那一刻的 mtime** —— 写回 `schema_mtime` 时不再重新读盘,
  这样"解析期间文件又被改过"不会被一起盖掉,5s 兜底轮询仍能看到漂移并补一次.
  手动重载前会先取消在飞的后台重载,避免更旧的内容覆盖刚读到的版本.

### Removed

- **字体 fast path 测试里的耗时断言** —— `macos_fast_path_warm_under_100ms` 量的是
  55MB 的 `fs::read`,取决于当时的机器负载;并行跑全套测试时实测 114ms 而单独跑稳定
  通过.它抓不到真正的回归(fast path 坏了会表现为 `expect` 失败),只会在 CI 上制造
  假红.改为断言读到非空字节.

## [0.30.2] - 2026-10-28

### Added

- **原生窗口的尺寸与位置跨启动保留** —— schema **没写 `window` 段**时,窗口几何跟着
  `[ui] remember_ui_state` 一起落盘,下次启动恢复.写了 `window` 段(哪怕只写一个
  `resizable`)就整段归 schema,存档里那份不参与.恢复前会按当前显示器收一遍:尺寸缩到
  最大那块屏,位置夹回可见范围,拔掉副屏后不会被恢复到一个够不着的坐标.
- **`window` 段「没写」与「写了默认值」现在分得开** —— 解析阶段不再把缺省的 `window`
  归一化成 `Some(DEFAULT_WINDOW)`,而是保持 `None`.需要缺省尺寸的地方自己
  `validate_window(None)`.这是上面那条回退规则的前提;对既有的 schema 行为无变化.
- `src/app/window_geometry.rs` + `tests/window_geometry_test.rs`.

### Fixed

- **保存不再静默放宽 output / manifest 的文件权限** —— 原子写是「写 tmp → rename」,
  而 tmp 带的是系统默认权限.用户把含 `secret` 字段的配置手动收紧成 `0600` 之后,
  每保存一次就被改回 `0644`.现在已存在的目标文件沿用原权限;首次创建才走系统默认.
- **两个丢数据窗口** —— 后台写盘用的是一份 values 快照,结果回来时若用户已经继续编辑,
  旧行为照样清掉脏标记,等于告诉用户"都存好了"(实际盘上是旧值,关窗也不再确认);
  同步写盘(Apply / `Cmd+S` / 关窗前补写)也可能被更早启动的后台写盘用旧快照盖回去
  —— 实测 60 次里 33 次盘上留的是旧值.现在按 `state_revision` 判断是否清脏,同步写盘
  之前先等后台那一路落地.
- **同一份 schema 不会被重复添加两次** —— 之前对同一个文件点两次「添加」会得到两条
  id 不同的条目,而它们指向**同一个** output 文件:两个 session 各写各的,谁最后保存
  谁赢,另一边的界面只信自己的内存.查重按解析后的绝对路径比(相对路径 `./x.json` 与
  macOS 的 `/tmp` ↔ `/private/tmp` 都认得出来),命中就切到已有的 tab.
- **`schema.output.path` 改动后,写盘目标与监听一起跟过去** —— 手点重载那条路已有这个
  同步,自动重载(watch 事件 / 5s 兜底)漏了:界面写着新路径、保存却还落旧文件,而
  watcher 去监听新路径 —— 一个永远不会动的位置.重载换掉路径后,挂在**旧**路径上的
  「output 被外部修改」排队项也一并作废,否则点「从磁盘重载」读的是旧文件的值,
  还顺手清掉未保存标记.
- **多 session 共用同一个 output 文件时的三处失效** —— 外部改动原先只送给第一个匹配的
  session(挑中谁看 HashMap 迭代顺序),另一个 tab 的值永远是旧的;关掉一份 session 会把
  另一份共享该文件的监听一起摘掉,后者只剩 5s 兜底;兜底的 mtime 轮询同样只驱动一个.
  现在事件按路径分发给**所有**指向它的 session,摘监听前先问还有没有人指着它.
- **自写识别的时间窗改成量"这次写盘"多久** —— 原先量"距上次写盘多久":用户停手一分钟
  后敲第一个字,自己刚写的文件会被当成外部修改,弹一条假冲突并挂起本地编辑.
- **`output` 从无到有时「未设置 output」提示不消失** —— 那个标志位构造之后只被置位,
  没有清除点(文档里写的清除入口随 File → Open 一起删了).schema 补上 `output` 之后
  状态栏会永远报警,而保存其实一直是好的.
- **两级 watcher 降级路径不再可能 panic** —— 平台 watcher 建不出来时 `empty()` 的
  极端分支会 `panic!`,而"watcher 不可用时不破坏启动"正是它存在的唯一理由.
- `docs/development.md` 里「`persist_window: false` 之后 eframe 既不写也不读」的说法
  只对了一半:0.36.2 里这个开关只 gate 写,**读是无条件的**(`create_window` 在 app
  构造之前就应用了 `app.ron` 里的 `window` 键).文档已改准;行为不变.
- **ADR 目录自身的一致性**:`0003` / `0004` 的修订块把版本写成了 `{{VERSION}}`
  占位符 —— 而 `docs/decisions/` 不在 `make docs-render` 的 `DOCS_FILES` 里,这个
  占位符永远不会被渲染,每 bump 一次还会把历史修订读成"最新版发生的".已改回当时
  的版本字面 `v0.16.0`.同时统一了 `0003`–`0005` 的标题格式(`ADR 000N:`),补齐
  `0004` 缺失的文件末尾换行,并给 `docs/decisions/README.md` 的写作约定补上
  「正文冻结但实施细节会漂移,确认现状请查代码」与「修订块用版本字面」两条,
  后者由 `tests/docs_sync_test.rs::historical_version_anchors_use_literal_version` 守护.
  `0004` 另加一块 `v0.20.0` 修订:当时担心的「egui 0.36 会把
  `with_always_on_top` 改成带参」并未发生,升级后一行未改.
- `docs/schema.md` 同样含 `{{VERSION}}` 却没进 `DOCS_FILES`,渲染和分析都覆盖不到 ——
  已把它加进 `DOCS_FILES`,并把两处「废弃键从 `{{VERSION}}` 起 warning」改成实际
  版本 `v0.28.0`.

### Docs

- **全仓文档准确性核对** —— 逐条对着代码核了一遍,修掉这些会**主动误导**的说法:
  - `README.md`:删掉「UI 顶部 `schema:` 行后追加 `(format: json)` 标签」——
    那个标签在 `7e8f336`(v0.19.0)已按用户反馈移除,README 一直没跟着改.
    版本同步步骤写的「跑 `make docs-render` 把占位符渲染进 README」与现行工作流
    相反(源文件保留占位符,渲染只到 stdout / `target/docs-rendered/`).
    「内置示例带 5 个配置项」实测是 25 个顶层项 + 4 个分组.`actions-gallery`
    是 15 个按钮不是 11 个.开发命令表里 `cargo run -- schema.example.json` 如今
    会在参数解析阶段直接报「未知选项」(parse_only 早已移除,也没有位置参数),
    改成 `cargo run -- --validate …`.缩放「关掉就没了」不准确 —— `zoom_factor`
    存在 `egui::Memory.options` 里,`remember_ui_state` 打开时会跟着落盘.
    `CONFIGEN_MANIFEST` 的「默认空」也不对,`Makefile` 里有个非空默认值.
  - `docs/index.md`:去掉了指向本机 Claude 记忆的 `[[version-sync-rule]]` 双链
    (发布出去的仓库里那是死链),版本修改步骤改准.
  - `docs/development.md`:版本同步章节重写成「指当前版本用占位符 / 指当时版本用
    字面」两栏判定表,并写清 `docs-render` 不改源文件;`python3 -m json.tool
    schema.example.json` 的路径少了 `examples/`(根目录没有这个文件).
  - `docs/manifest.md`:删掉「从 Configen 0.3 开始」—— 版本序列里从没有过 0.3.0
    (0.2.0 → 0.5.0;首个 tag 是 V0.5.2).`--validate` 的覆盖层从「就三个」补上
    `ui.language` 与两个废弃键.
  - `docs/schema.md` / `docs/style-guide.md`:egui 版本引用从 0.35 改成 0.36;
    §38 两处「详见 README」改指 Schema 参考(细节那节早搬到 `docs/schema.md` 了);
    字体「egui 当前栈不支持可变字体轴」不成立 —— 0.36 的 `FontTweak.coords`
    支持,只是本项目没接.
  - `docs/architecture.md`:去掉「测试二进制当前 42 个」(实测 46 且每次加测试都变).
  - `docs/style-guide.md` 的七处历史版本锚点(`v{{VERSION}} 起` / `新增于
    {{VERSION}}`)改回当时的字面版本 —— 占位符渲染的是*当前*版本,每 bump 一次
    就篡改一次历史.新守卫 `historical_version_anchors_use_literal_version` 覆盖
    `USER_DOCS` + `docs/decisions/`.

## [0.30.1] - 2026-10-27

### Changed

- **`.dmg` 安装器改用 vendored `create-dmg` 生成** —— 不再需要 `brew install create-dmg`
  (`scripts/create-dmg/`,v1.3.0,MIT).窗口尺寸、图标坐标与背景图由 `Makefile` 的
  `build_dmg_recipe` 决定:背景图为 `icon/dmg-background.png`(极简白底 + 中英双语拖拽
  提示),`.app` 与 Applications 快捷方式按设计位摆放.改布局时背景图尺寸、`--window-size`
  (含 28pt 标题栏)、图标坐标三处要一起改;布局由 AppleScript 写入 `.DS_Store`,**打包需要
  GUI 会话**.

## [0.30.0] - 2026-10-19

### Added

- **`save_mode = "on_blur"`** —— 第三种保存模式:文本输入框失焦时写盘,同一个输入框里
  连续打字不写盘.换字段、点按钮、窗口失去激活都算离开,立刻落盘,不等
  `auto_save_interval_ms`.带 `blocking` 的 save action 在输入框持有焦点期间攒住,
  离开后合并执行一次 —— 遮罩的 `ui.disable()` 会清掉用户刚点进的下一个输入框的焦点.
  `Cmd/Ctrl+S` 与关窗仍立即写盘并执行全部 action.`examples/schema.actions-unified.toml`
  已切到该模式作演示.

### Fixed

- **侧边栏列表滚到底部时,半行不再压住状态栏** —— 行内文字原先把自己的裁剪矩形
  覆盖成整行矩形;列表滚出视口的那半行因此被允许画到面板之外,而侧边栏在状态栏
  之后绘制,于是直接盖在状态栏上.现在裁剪矩形与视口求交,越界部分干净截断.
- **带 blocking 保存钩子的 schema 不再"每敲一个字符就失焦"** —— 自动保存每
  `auto_save_interval_ms` 写一次盘,保存成功后跑带 `[actions.x.blocking]` /
  `[post_save] blocking = true` 的 action 会用 `ui.disable()` 锁住整个界面,而 egui
  在控件被禁用的那一帧会清掉 TextEdit 焦点,之后不还.表现是输入框里打一个字就跳出
  输入框,后续字符进不去.现在这类 schema 在输入框持有焦点期间推迟自动保存,失焦后的
  下一帧补写;没有 blocking 的 schema 保持 150ms 实时落盘.`Cmd/Ctrl+S` 与关窗的
  强制写盘不受影响.
- **自动保存持续失败不再拖死界面** —— 写盘失败时 `dirty` 必须保留(数据还没落盘),
  但重试节流没有跟上:失败不推进 `last_write`,于是每一帧都重新 spawn 一次写盘,
  重绘策略也一直返回 `ZERO`(立即重绘),失败 toast 每 150ms 重生一条.表现是 CPU
  满转、界面像卡死,红色提示的「关闭」点了也没用(下一帧又弹回来).现在失败同样
  推进 `last_write`,重试按 `auto_save_interval_ms` 节流;同一条错误只弹一次
  persistent toast,关掉后不会在下次重试时弹回(状态栏仍持续显示错误).
- **示例 `schema.actions-unified.toml`** —— 命令行示例统一显式写 `shell = true`
  (缺省 `shell = false` 时 `command` 被当作可执行文件路径,`echo …` 必然启动失败),
  并补充「命令怎么写」、TOML 输出 read-modify-write 等说明.

## [0.29.0] - 2026-10-19

### Changed

- **路径行超宽时从开头省略,保留结尾** —— 四处路径(`manifest:` / 侧边栏条目的路径 /
  `schema:` / `output:`)以前放不下时 egui 在**结尾**打省略号,长路径于是只剩下
  一串相同的父目录;现在先按可用宽度把开头换成一个 `…`,文件名与紧邻它的几级目录
  一定留着.前缀(`manifest:` / `schema:` / `output:`)不动.本来放得下的一行原样显示,
  一个字不省.截断后 hover 仍出完整路径(文本是我们自己缩短的,egui 不会再判定
  elided,所以这条 tooltip 由代码显式挂上).
- **常驻错误提示的关闭口改成带字的「关闭 / Close」** —— post_save 命令失败等红色提示
  原先在正文末尾挂一个 `X`,正文一换行它就跑到行中间,真机上不好找;现在单独一行、
  贴提示框右下角,文案跟着界面语言走.

## [0.28.0] - 2026-10-17

### Added

- **界面中英双语** —— 菜单栏新增「语言 / Language」,切换后整个界面立刻跟着变.
  默认中文;`zh` 之外认 `en`,也认 `zh-CN` / `en-US` 这类带地区码的写法(大小写不敏感).
  覆盖范围按**读者是谁**划:用户看得见的一律接入 —— 菜单栏、状态栏、弹窗与确认框、
  toast、表单控件内部文案(「重置为默认」「+ 添加一项」「候选」「显示 / 隐藏」、
  路径的「选择文件…」)、右键菜单、生成结果预览、「检查 schema」窗口的诊断、
  启动告警、保存失败提示。**日志与命令行输出保持中文**:它们的读者是改代码的人;
  `--validate` 也不例外(脚本用户读的是 `--json`,那份输出本就无语言问题)。
  schema 自己的内容(`title` / `label` / `description`)是作者写的**数据**,原样显示.
- **语言选择跨重启保留** —— 存在 eframe 存档(`app.ron`)里.规则一句话:**manifest
  变了听 manifest,没变听用户** —— 作者改了配置下次启动就能看到,平时用户的手动选择
  又不会被反复拽回去.存档缺失(全新用户)走默认中文.
- **manifest 的 `[ui].language`** —— 工作区级默认语言,见
  [manifest 文档](./docs/manifest.md).它是 `ui` 段里**唯一只在 manifest 生效**的字段:
  写在 schema 里不报错、不起作用(菜单栏是全局的,跟着某个 schema 换语言会让它随 tab
  跳),`--validate` 会就此报一条 warning.

### Changed

- **诊断文案也走同一张文案表** —— 「检查 schema」窗口、启动告警、保存失败这几处此前
  是硬编码中文,现在按当前语言渲染.为此把几处**存成品字符串**的内部类型改成**存结构、
  渲染时才定稿**(`SchemaLoadWarning.detail` / `OutputWriteError` / TOML 不支持的原因):
  解析器与写盘线程不该认识"界面语言",而弹窗要按**当下**语言画 —— 告警可能在解析之后
  一直挂着,期间用户已经切过语言.
- **`ManifestError` / `OutputWriteError` 的 `Display` 改为读中文那一份** —— 与表里的
  文案同源,同一句话不再在代码和表里各存一份、改的时候漏一处.

### 说明

- 文案住 `locales/zh.toml` 与 `locales/en.toml`,编译期嵌入二进制(`include_str!`),
  没有运行期文件 IO,也就没有"语言文件找不到"这种启动期失败 —— 分发的 `.app` 里
  最容易发生的正是它.
- 两道新守门:`tests/i18n_keys_test.rs` 要求源码里提到的每个 key 都能在两张表里查到
  (`t()` 缺 key 时是静默回退 —— 把 key 原样画到界面上);`tests/ui_test.rs` 的裸中文
  扫描从 `src/app/` 放宽到整个 `src/`,按读者划出豁免(命令行输出、内置示例 schema、
  套了双语外壳的命令执行细节).

## [0.27.0] - 2026-10-16

### Added

- **搜索也认字段说明** —— `description` / `tooltip` 参与匹配,输入框提示改成
  「字段名 / key / 说明」.作者写那两段的用意正是"让人按里面的词找到这个字段"
  (搜"超时""单位秒""缩进"),不认的话他得到的是"没有匹配的字段",于是得出
  "这个字段不存在".过滤条上同时多一个**命中数**(「命中 N 个字段」,0 时不显示)。

### Changed

- **控件的无障碍名挂上了字段名** —— label 与控件一直是两个独立 widget
  (`ui.checkbox(&mut b, "")`、`TextEdit`、`ComboBox`…),控件自己没有名字:
  VoiceOver 会念出一串无名的复选框 / 输入框,`make dev-inspect` 那条通道也只能按
  坐标定位字段。现在每个 renderer 都给自己的主控件挂 `labelled_by`(egui 官方文档
  给的正是本项目的用法)。`key_value` 例外 —— 它是"一行两个输入框 + 三个按钮"的行
  编辑器,没有**一个**主控件可挂(字段名照旧在它上面画着)。
- **状态栏文案统一中文** —— `mode: manual` / `● unsaved changes` / `● saved at 14:03` /
  `● 1 error` / `○ not saved yet` / `↻ Reload from disk` 改成
  `手动模式` / `● 未保存` / `● 已保存 14:03` / `● 1 项错误` / `○ 尚未保存` / `↻ 从磁盘重载`。
  README、帮助弹窗、所有 schema 报错本来就是中文,状态栏是唯一一处英文 —— 而它恰好是
  读得最多、最短的一行。CLI 侧的 `OK` / `error:` / `warning:` 前缀**保持英文**
  (那是给 grep 和 CI 解析用的)。
- **`View → 只看已修改字段` 改名为「只看非默认值字段」**(过滤条上是「只看非默认值」)——
  它的判定一直是"值 ≠ `default`",不是"我这次改过的一批":一份本来就有非默认值的配置
  加载进来,那些字段一开始就在结果里。文档早已写明这个口径,名字跟着改过来。

### Fixed

- **撤销 / 重做会说出改了哪个字段** —— 此前只弹一句「撤销」,而那个字段很可能在视野
  之外(大 schema 里滚到下面改了两处再按 `Cmd+Z`):用户看到的是屏幕毫无变化 + 一个
  通用词,既不知道刚动了什么,也不知道该不该再按一次。现在 toast 写成
  `撤销 端口:9000 → 8080`,并把那个字段滚进视野。
- **auto 模式下 `Cmd+S` 不再毫无反应** —— 那个判定里写着 `&& is_manual_mode()`,auto
  模式连一个分支都没有,按下去没有任何反馈(没有 toast、Edit 菜单里没有对应项、状态栏
  也不动)。现在立刻把待写的改动落盘并回一句「已保存」;没有待写改动时只回一句「已是最新」,
  不重写文件(重写会顺带触发 `trigger = "save"` 的 action)。
- **撤销不再是"每敲一个字符一步"** —— 一个 60 字符的路径会往 50 格撤销栈里压 60 条,
  把之前每一步别的编辑全挤出去;拖一次滑块同理(拖拽期间每帧一条).现在同一字段
  800ms 内的连续改动并成一步,栈顶那条存的是这轮输入开始前的值,`Cmd+Z` 一次退回去.
- **「重置全部为默认」先问一句** —— 它会把所有字段清成 schema 默认值、**清空撤销栈**,
  而 auto 模式下不到 debounce 就把默认值写进用户的配置文件:一次误触(菜单点偏一格、
  或 `Cmd+Shift+R` 这记有肌肉记忆的键)等于不可逆地毁掉那份配置.确认框复用现成的模态,
  写清改回多少个字段、撤销栈会清空、以及 auto 模式下会立刻写入哪个文件.
- **关 tab 前不再静默丢编辑** —— tab 上的 `●` 与状态栏的「未保存」都在说要紧,`Cmd+W`
  却一声不吭地把 session 从内存里摘掉(重开只会从文件重读).现在有未落盘改动时弹确认框,
  三个出口:返回 / 应用并关闭 / 丢弃并关闭.auto 模式的 tab 则先把 debounce 没到的那笔
  写下去,与关窗的处理对齐(`close_session` 那条写着"只是隐藏 tab"的注释与实现不符,一并改对).
- **路径「选择…」不再写进另一个 tab** —— 出队时按 item key 反查全表、谁先声明就写谁,
  manifest 里挂两份共用 key 的 schema(基础版 / 完整版这类典型用法)时,在第二个 tab 上
  选的文件会落进第一个 tab 的 state,auto 模式下还写进**第一个 tab 的 output 文件**.
  现在按点击时的 active session 定目标.
- **「错误历史」右下角多了一个 Close 按钮** —— 此前这个窗口唯一的口子是标题栏上那个
  小 ×(窗口里那句提示还写着"点 X 或 ESC 关闭"),而它偏偏是命令行失败时弹出来的红字
  窗口,真机验收时找不到怎么关.
- **窗口比帮助还小时,帮助不再被切掉** —— 帮助窗口是居中锚定的,内容比窗口大的部分
  会同时被切掉上下(左右)两头,而被切掉的正好是首尾两组内容(快捷键表开头、底下的
  「当前模式」与「关闭」),用户看不出来自己少读了什么.现在表格进了滚动区、高度按屏幕
  算,窄到撑不下时才让说明列折行;「关闭」留在滚动区外面,永远看得见.

## [0.26.0] - 2026-10-16

### Added

- **界面状态跨启动保留** —— 侧边栏宽度、分组折叠、各滚动位置、内部窗口(预览 / 错误历史 /
  帮助)的尺寸与位置不再每次启动都回到默认值(存在平台数据目录下的 `app.ron`,见
  `docs/development.md` 的「UI 状态落盘」)。窗口**本身**的尺寸与位置不受影响:那仍由
  schema 的 `window` 决定(`persist_window: false` 钉住,否则 eframe 会把上次会话的
  几何优先于 schema 采用)。
- **`[ui] remember_ui_state`** —— 上面那份界面状态是否落盘.**缺省不落盘**(那会往用户
  目录写文件,该由工作区作者明说),schema 的 `ui` 与 manifest 的 `ui` 都可写,优先级
  仍是 `manifest.ui > schema.ui`。
- **`make dev-inspect`** —— 用 egui 0.36 自带的 inspection 协议启动 app(仅本机
  `127.0.0.1:5719`),外部的 `egui-mcp` 即可读 AccessKit 树 / 对着控件点击输入 /
  要一张 app 自己 framebuffer 出的 PNG,不需要屏幕录制权限、也没有窗口坐标换算.
  **只走这一个入口**,`app-*` / `build-*` 打包目标一律不带这个 feature.
- **View → 开发者检查器**(仅 debug 构建) —— 把 egui 的 `style_ui` / `inspection_ui` /
  `memory_ui` 与 `Style::debug` 的几个叠加开关挂进窗口,回答"这个颜色解析成了什么 /
  这一行为什么把父 ui 撑宽了"这类此前只能靠离屏出图猜的问题.

### Changed

- **决策弹窗改成真正的模态(`egui::Modal`)** —— schema / manifest 加载告警与三个确认框
  (执行 action、从 manifest 移除 schema、关窗未保存)此前是 `egui::Window`:看着像模态,
  但**背景照样能点** —— 执行命令的确认框开着时还能去点别处、再往待确认队列里压;
  按 Esc 也毫无反应(那批弹窗根本不在 Esc 梯子上).换成 `Modal` 后有了一层挡住背景的
  backdrop,Esc 与「点弹窗外」都算取消,五个弹窗各补了标题与显式取消按钮(`Modal`
  不自带标题栏和 ×).帮助窗口与「检查 schema」不是决策点,仍是 `Window`.

### Fixed

- **挂在 `string` 等弹性字段上的 action 按钮不再被挤出屏幕** —— 控件会把整行吃满,
  而按钮是追加在行尾的,于是它整颗落在窗口外(1000 点宽的窗口里按钮中心在 x=1000);
  egui 对这种溢出只按裁剪矩形裁掉,不报错也不警告.改动是给控件那格扣掉按钮总宽,
  窄窗口里控件保底一个最小宽度,宁可裁按钮也不把输入框压成一条缝.

## [0.25.0] - 2026-10-15

### Added

- **`--validate --json`** —— 校验结果以一行 JSON 写到 stdout
  (`{"path":…,"ok":…,"errors":[…],"warnings":[…]}`),让 `--validate` 能直接进
  pre-commit / CI,不必再去解析人类可读的那版文本.`ok` 只看 errors —— 只有警告时
  仍是 `true`、退出码仍是 `0`(与不带 `--json` 时一致).读不到文件那条路也吐合法 JSON.

### Fixed

- **后台 tab 的 schema 重载不再改前台窗口** —— manifest 里几份 schema 的 `window`
  尺寸不同时,外部动一下后台那份,当前窗口会按后台 schema 的宽高弹一下
  (size / min_size / resizable / always_on_top 四项都跟着走),切回去再弹回来.
- **后台 tab 的改动现在会及时落盘** —— auto 模式下只有激活的那个 tab 会被写盘,
  后台那份要等切回去或关窗才落.同一个原因还让应用**持续满帧重绘**:后台 session
  停在 dirty,于是每一帧算出来的唤醒间隔都是 0,可每一帧又都无事可做.
- **外部改 schema 不再最多等 5 秒** —— watcher 对启动时那条 session 从来没注册过
  (注册只发生在"从侧边栏首次点开一个 tab"的懒创建分支里),最常用的那个 tab 反而
  一直在走 5 秒的 mtime 兜底轮询;`SchemaChanged` 事件原先也是收到即丢,真重载只在
  节流窗口里发生.两条都修了:外部改完 schema,下一帧就是新内容.
  (应用**完全空闲**时仍是每 5 秒一次 —— watcher 事件不会唤醒 UI,只堆在队列里;
  这条边界写在 `src/watcher.rs` 的模块文档里.)

### Changed

- **预览窗口不再每帧重读目标文件** —— TOML 输出是 read-modify-write,打开预览期间
  等于每帧 `fs::read` + parse 一遍目标文件,只为把用户手写的注释带进预览.改为按
  输入指纹(schema 世代 / 值指纹 / 目标文件 mtime)缓存.
- **大 schema 的每帧成本** —— `section_order` 的查找从 O(N²) 降到 O(N)
  (2000 项实测 16800 → 13072 µs/帧);没配 hover 样式的字段不再每帧算一次 hover
  动画;`key_value` 每帧少两次整表拷贝.

### Removed

- `WatcherHub::with_debounce_window` —— 生产唯一调用点传的就是 `Duration::ZERO`,
  文档承诺的 "atomic save 风暴防护" 从来没生效过,配套的两个 map 在默认路径上恒空.
  真正的防护是 `drain()` 的单帧预算,以及按路径合并的事件表.

## [0.24.0] - 2026-10-15

### Added

- **`manifest.log.post_save.log_on_success`** —— 命令**执行成功**时也留一份日志记录
  (默认 `false`,与既有行为一致:只记失败)。开了之后成功记录与失败记录进同一目录、
  共用 `keep_archives` 那个 200 份上限,文件名以 `_ok` 结尾(失败是 `_fail`)。
  按钮 action 与保存钩子两条路径都适用。
  成功**仍然**不弹 toast、也不进错误列表 —— 这个开关管的是"要不要留证据",不是"要不要提示"。
  写成功记录时系统日志会多一行(`… 成功记录已写入 <路径>`):成功那一路 UI 是静默的,
  不报路径就没人知道记录落在哪。

### Changed

- **post_save 日志文件名改成可读格式**:
  `2026-10-15_143012_upload.sh_fail.log`(本地日期时间 + 命令 + 结果后缀),取代原来的
  `1792037955___Users_alice_Application_Support_ExampleApp_config_s.log`。旧名字里那个 unix 秒要靠
  心算才知道是哪天几点;命令里的 `/` 全折成 `_`、40 字符预算又被路径吃光之后,连"跑的
  是哪个脚本"都看不出来。现在只留 basename,参数跟在后面。
  - **同一秒里的同名记录不再互相覆盖**(追加 `-2`、`-3`)。同一批命令共用一个时间戳,
    所以撞名走的是正常路径而不是意外,而旧实现是后写的把先写的顶掉 —— 证据静默消失。
  - **命令里的中文留在文件名里**(字符白名单从 ASCII 放宽到 Unicode 字母数字):
    `printf '连接超时,稍后重试\n'` 以前折成 `printf_n`,那串中文恰恰是最一眼认出
    "是哪条命令"的部分。
  - **保留策略同时认旧名字与新名字**:改名之前写下的几千份仍会被按 mtime 清理,
    不会因为"认不出"而永远留在磁盘上。

## [0.23.0] - 2026-10-15

### Added

- **日志可以配了:manifest 的 `log` 段**.以前所有参数(路径 / 大小上限 / 保留份数)
  都是硬编码常量,只能靠 `--log` 换个路径.现在:

  ```jsonc
  {
    "log": {
      "system":    { "enabled": false, "path": "~/.configen/logs/configen.log",
                     "max_size_kb": 1024, "keep_archives": 3, "rotate_on_write": true },
      "post_save": { "enabled": true,  "dir": "~/.configen/logs/post_save",
                     "max_size_kb": 1024, "keep_archives": 200, "rotate_on_write": true }
    }
  }
  ```

  **只放在 manifest,不放 schema** —— 这不是随手定的:sink 开得越早能落的日志越多,
  而 manifest 读完后、schema 加载前就能开.代价是 manifest 自身的加载期日志落不了盘
  (那一刻还不知道要不要开日志),`--log` 可以兜住;**换来的**是 schema 解析告警
  (全部日志里最大的一类,约 18 条"你写的东西没生效,我悄悄用了默认")终于能落盘了.
  schema 里写 `log` 段不会被读取,但会有一条现成的「顶层键不会被读取」告警点名它.

  `rotate_on_write` 是新增的检查点:此前日志大小**只在启动那一刻**查一次,app 连续运行
  期间被 bug 刷屏涨过上限不会当场轮换 —— 而刷屏恰恰发生在长跑期间.

- **`post_save` 日志有了单份上限**(`max_size_kb`,默认 1 MiB).此前那条路径没有上限:
  一条吐几十 MB stderr 的命令就能让单份文件任意大,200 份 × 未知大小 = 目录总量无界.
  超限时按 **UTF-8 字符边界**截断(正文里是命令输出,中文很常见),末尾仍保留
  `--- end ---` 这一行.

- **日志行带线程标识**:action / 后台写盘 / schema 重载都有名字了,交错输出时能认领 ——
  这件事比时间戳精度实际得多.主线程(rustc 1.96 给它起的名字是 `main`)仍显示
  `[configen]`,与 stderr 那一路的前缀一致.

- **启动边界标记**:`=== configen X.Y.Z 启动 (pid N) ===` 与
  `=== 启动完成,用时 X ms,进入运行 ===`.前者是 sink 就位后写入的第一行,夹不住
  manifest 加载本身,但**能**夹住 schema 加载的全过程 —— 而那正是告警最密集的一段.

### Changed

- **文件日志的时间戳格式变了**:`2026-10-15 10:00:00` → `2026-10-15 10:00:00.123+08:00`.
  **解析日志的脚本会被破坏,请注意.**

  带时区偏移是有意的:取不到本地时区时会回退 UTC(静默),而带上偏移之后这个回退
  就看得见了 —— 回退时显示 `+00:00`.没有偏移的话,同一个文件里可能混着本地时间的行和
  UTC 的行,读者完全无从分辨.毫秒让同一秒内的先后可辨(stderr 那一路**不变**,仍是
  `[configen] <正文>` 无时间戳:终端看的是"刚才发生了什么",绝对时间是噪音).

- **`CONFIGEN_LOG` 环境变量废弃**.它与 `--log` 功能完全重叠,而后者才是配置文件本身
  写坏时的救命绳.设了它启动时会有一条提示(**不是静默忽略** —— 否则用户的日志会毫无
  解释地消失).请改用 `--log` 或 `manifest.log.system`.

- **`--log` 与 manifest 的合并语义**:`--log <路径>` 覆盖 `log.system.path` 并强制开启,
  其余参数(`max_size_kb` / `keep_archives` / `rotate_on_write`)**照常从 manifest 合并**
  —— "把日志开到别处但保留我配的 10 MB 上限"是成立的.谁在生效由那行
  `日志写入 <路径> (来源: --log / manifest.log.system)` 回答.

- **post_save 日志目录的默认位置不变** (`~/.configen/logs/post_save/`),但保留策略的
  `keep` 现在可配;`rotate_on_write: false` 表示不自动清理、保留全部.

### Removed

- `CONFIGEN_LOG` 环境变量的功能(见上,留有废弃提示).
- 公共 API:`io::log_dir()`(改用 `log::post_save_sink().dir`).
  `io::POST_SAVE_LOG_LIMIT` 仍在原路径可用,但定义搬到了 `log::`(与其余日志常量作伴).

## [0.22.0] - 2026-10-14

### Fixed

- **选中文字后按 `Cmd/Ctrl+C`,不再弹「已复制当前配置到剪贴板」**.

  实际复制的是选中那段文字,提示却在说整份配置 —— **用户做对了,提示是假的**,
  而这种假提示比不提示更糟:它让人以为剪贴板里是配置,粘出来才发现不是.

  根因是**一帧里有两份复制,而且顺序是反的**:app 层在帧头用 `ctx.copy_text(整份配置)`,
  标签选区则由 egui 的 `LabelSelectionState` 在**帧末**(`Plugin::on_end_pass`)才写进去.
  后端按顺序应用,最后落进剪贴板的是选中文字 —— 于是复制结果对、toast 错.

  此前只挡住了「焦点在输入框里」这一种(`ctx.text_edit_focused()`),而**标签选区不取焦点**:
  表单里的说明文字、状态栏、预览窗口正文……全都在那条判定的盲区里.
  现在多读一个信号 `LabelSelectionState::has_selection()`,有选区就让位 ——
  不看事件队列(看得出有人按了 Cmd+C,看不出后面还有谁要复制),也不看焦点(标签根本不要焦点).

### Added

- **`Cmd/Ctrl+W`:关掉当前 tab**;没有别的 tab 可关时**等同于退出**.

  eframe 在 macOS 上没装原生菜单,⌘W 就是一颗普通键击 —— 之前按下去什么都不会发生.
  退出走 `ViewportCommand::Close`,与点窗口红点**完全同一条路**:关窗前的未保存确认框
  照样会弹,这里不自己再实现一遍"要不要保存".`Cmd+Shift+W` 不接管(那是"关掉全部窗口").

### Changed

- **「复制当前配置」跟随 `output.format`** —— TOML 的 schema 复制出来就是 TOML.

  此前固定复制 JSON,理由是"TOML 用户想贴给别人的通常也是 JSON".问题是**贴出来的东西
  与落盘那份对不上**,而用户正是照着它核对字段名的(预览窗口早就是这个口径了).
  现在两条路都走 `io::render_output`,贴出去与写下去逐字节相同,连 TOML read-modify-write
  保留的用户注释都在.没有 `output` 段的 schema 仍按 JSON —— 那种 schema 没有别的格式可谈.

- **manual 模式的 Apply 只剩状态栏右下角一个入口**.

  Edit 菜单里那条 `Apply` 移除了:同一个动作此前有三个入口(菜单 / 状态栏 / ⌘S),
  而菜单里那条是唯一**不显示状态**的 —— 只能靠文案写「(无可用)」表达"没什么可应用",
  状态栏那个是真的置灰.

  状态栏里的 Apply 同时也从左端那一串状态文字里搬到了**右下角**:左端全是"现在是什么
  状态"(模式 / 未保存 / schema 诊断),用户要在那排字里找唯一的按钮.而 post_save 的
  错误红点(原本在右端)移到 schema 诊断之后 —— 位置换过之后,**动作在右、状态在左**,
  不再互相挤.

- **帮助窗口重排**:键位与说明改成两列 `Grid`(键位长短不一,横排时右边参差不齐,
  十几行下来没法扫),并分成「快捷键」/「鼠标与菜单」两组.

  同时删掉两条复述屏幕上已有控件的行(「顶部 tab 点切换激活;× 关闭」、「侧边栏 点 schema
  切换」):那些看得见,写进帮助只会把真正需要记的东西埋掉(右键菜单、双击路径之类
  没有别的发现入口的,留着).「侧边栏右键一行」改成一行小字.

### Docs

- README 的快捷键表 / 复制与预览 / Manual 模式三处同步;`docs/architecture.md` 的
  `keyboard.rs` / `copy_config.rs` 两行描述更新.

## [0.21.0] - 2026-10-14

### Added

- **运行期日志可以落盘了:`--log <路径>` / `CONFIGEN_LOG`**,让「打开 app 之后发生了什么」
  第一次有了事后可查的记录.

  起因是个很具体的盲区:`info!` 一直只写 stderr,交互式跑 `cargo run` 时够用,
  但 `open Configen.app` 起的进程**没有任何地方能看它说了什么** —— 启动期那十几行诊断
  (字体走了哪条路径、timings、manifest 告警)在 GUI 启动路径上等于没写.

  开关有三档,默认**关闭**(不建目录、不开文件、不碰磁盘,行为与从前完全一致):

  | 给谁 | 落点 |
  | --- | --- |
  | `--log <路径>` | 该文件(优先级最高) |
  | `CONFIGEN_LOG=<路径>` | 该文件 |
  | `CONFIGEN_LOG=1` / `=true` | `~/.configen/logs/configen.log` |
  | 都不给 | 关闭 |

  位置与 post_save 日志(`~/.configen/logs/post_save/`)同级同源,不走 `~/Library/Logs/`
  —— 项目在 `dirs` / `font-kit` / `notify` 上已选跨平台一致路线.
  格式 `YYYY-MM-DD HH:MM:SS [configen] <正文>`,一行一条,超过 1 MiB 时**下次启动**
  轮转成 `.1`、保留 3 份(约 1.5 KB/次启动,正常用量大概一年才触发一次).

  三处刻意的取舍:

  - **同步写、无缓冲**,不用 channel + 后台 writer —— release profile 是
    `panic = "abort"`,缓冲里没 flush 的日志会在崩溃时全丢,而**崩溃前那几行恰恰最值钱**.
  - **锁一律 `try_lock`**,抢不到就丢这一行.日志锁是所有线程都会碰的那把,
    阻塞在这里就是给死锁留门.
  - **绝不成为故障源**:目录建不了 / 文件开不了 / 写失败全部静默降级回 stderr 那一路.

  两个容易踩的接线点已各配一条测试守着:`--log` **不参与**模式选择(顺手加进
  `force_legacy` 会让「我只想开日志」变成「tab 全没了」),也**不进**显式文件存在性校验
  (那个文件本来就该由 sink 创建,加进去等于开日志这个动作自己 `exit(2)`).
  与 `--validate` 互斥(`CliCommand::Validate` 不带 `opts`,支持它只能靠静默忽略).

  它与 `CONFIGEN_QUIET` **正交**:后者只压 stderr,不影响文件.所以两者同时开时终端是安静的、
  文件照写 —— 这是设计意图,但第一次遇到的人会以为日志没开,因此 `init` 成功后固定多打一行
  「日志写入 `<路径>`」自报家门.零新依赖,没有引入 `tracing` / `log` / `env_logger`.

- **表单区每帧成本的基线量具:`tests/frame_cost_baseline_test.rs`**,顺带把
  「要不要给表单区上虚拟化」这个问题结掉.

  表单区一直是裸 `ScrollArea::vertical()`(全仓 grep 不到 `show_rows` /
  `show_viewport`),成本线性正比于 item 数.这个问题在仓库里悬了很久,却始终没有一条能
  拿来下结论的测量:唯一相关的那条断言是时序微基准,负载一高就 flaky —— 于是
  「要不要虚拟化」每次被重新怀疑一遍,又每次都推不出结论.

  新量具跑**真实启动路径**(`ConfigApp::new_with`,与 `main.rs` 同一个构造函数)的离屏帧
  循环,把 item 数当自变量扫一遍,约 3 秒出结果:

  ```text
  items   UI µs/帧   UI µs/项   UI 占 16.7ms
     10         65       6.48          0.4%
    100        454       4.54          2.7%
    500       2386       4.77         14.3%
   2000      15750       7.87         94.3%
  ```

  同机跑两次逐档差 ≤11%,别把小数位当真.而 `render` 那一栏(镶嵌 + GPU)实测几乎不随
  item 数变,10 项与 2000 项都是 7 ms 上下 —— 里面压着量具自己 clone 一帧 shapes、
  再回读 1000×800 像素的固定开销,生产环境的 eframe 不做这件事,所以它只用来证明
  「镶嵌 + GPU 不是瓶颈」.

  **结论:不虚拟化.** 曲线确实是线性的,但本仓最大的示例 schema 才 85 项
  (`schema.style-gallery.toml`),折算约 0.4 ms/帧;悬崖在 2000 项上下 —— 远超这个工具的
  实际用量.给 85 项的东西加一层虚拟化,换来的是「滚动条高度估算不准、搜索定位要跨出渲染
  窗口」这类新问题,不划算.判据写进了 `src/app/form.rs` 里 `ScrollArea` 那处的注释,以后
  有人再起这个念头,不用从头推一遍.

  它是**量具不是门禁**,默认 `#[ignore]`、不含计时断言 —— 本仓已经被那条 flaky 的时序
  微基准咬过一次,不重复那个错误.要跑必须用优化档:

  ```sh
  cargo test --profile release-dev --test frame_cost_baseline_test -- --ignored --nocapture
  ```

### Fixed

- **`schema.font` 的 `family` / `path` / `face` / `style` / `weight` 一路被丢掉,现在真的生效了**.

  [`docs/style-guide.md` §40.2](./docs/style-guide.md) 承诺的优先级是
  「`manifest.font` > 首个 active session 的 `schema.font` > CJK fallback」,但装配顺序上
  字体线程**在 schema 读进来之前**就 spawn 了,而 `build_font_definitions` 全仓只在那个
  spawn 的闭包里被调一次 —— 于是交给它的是 `None`,事后再补 `ConfigApp::user_font`
  也**回灌不进那条已经开跑的线程**.净值:legacy 模式(以及没写 `manifest.font` 的
  manifest 模式)下,schema 里写的字体族完全不起作用,而界面上没有任何提示.
  用户按文档写 `font.family`,拿到的是一份「改了没反应」的配置.

  修法是把字体解析与 spawn 挪到**首个 schema 落地之后**——`start_with_manifest` /
  `start_in_legacy_mode` 各自在 sessions 建好、构造 `Self` 之前做这一步.
  代价是 `cjk_font_spawn` 不再与 schema 加载并行,而它俩原本也没并行多少
  (schema 加载实测 0.2~5 ms).

  同一个洞还有另一半,一并修掉:`ConfigApp::user_font` ——运行时 `default_size` /
  `default_color` 读的就是它 —— 在 manifest 模式下**压根没人写**,只有 session 的 schema
  也带了 `font` 时才会被那句「补一次」填上,填进去的还是优先级更低的那份.
  现在字体线程与 `user_font` 吃的是**同一份**解析结果,优先级与文档一致.

  漏出去的原因值得记一笔:字体那些测试全打在纯函数上(`build_font_definitions` /
  `load_user_font`),**没有一条跨 boot 装配** —— 测试边界恰好停在出问题的那一侧.
  新增 `tests/startup_font_wiring_test.rs` 补的就是这一环,3 条用例覆盖 legacy /
  manifest 显式 `font` / manifest 回落三条路径.断言的是**交给字体线程的入参**
  (新增 `FontLoader::spawned_with`),不是字体构建结果 —— 后者取决于这台机器上真正装了
  哪些字体,拿它做断言就是给自己埋 flaky.修复前实测 3 条里挂 2 条,
  绿的恰好是本来就通的那条(`manifest.font`).

### Documentation

- **`docs/development.md` 新增「多任务并行:什么时候开 worktree」**:写了一直缺的判据与实测
  数字。

  起因是两个会话同时改这个仓库会互相踩(`git checkout` 动到对方的文件、`git status` 里
  冒出不属于自己的改动),而 `git worktree` 是标准解法 —— 但"值不值得为它付一次隔离成本"
  此前只能凭感觉。实测(10 核机器):新 worktree 从零到能跑测试,debug 档 **30 秒**、
  release-dev 档 4:48;主工作区改一个文件到能跑测试,debug 档 9 秒、release-dev 档 4:42。
  入场费就是一次完整编译,之后每次迭代的成本与主工作区一样 —— 所以它是**隔离工具,不是
  提速工具**,判据只有一条:那两个任务是否必须同时改这个仓库。

  顺带写明一条容易被误解的事:`Makefile` 的 `CONFIGEN_MANIFEST` 当时默认指向
  本机某个真实 manifest 路径,这个**真实路径会被烘进 `.app/Contents/Info.plist`** ——
  worktree 隔离得了文件系统,隔离不了它,所以 GUI 验收仍须走无头手法。

## [0.20.0] - 2026-10-13

### Changed

- **依赖升到 egui / eframe / egui_extras 0.36.2、toml 1.1.8、toml_edit 0.25.17、dirs 7 等**.
  0.36 有两条破坏性改动落到本仓库,都不在业务代码里,而在**测试的帧驱动**上:

  - `RawInput.modifiers` 整个删掉,`Modifiers` 收编成 `egui::Event`
    (emilk/egui#8336).`InputState.modifiers` 从此**只**由 `Event::ModifiersChanged`
    更新,而且**跨帧保留** —— 旧写法"每帧重给一次 `RawInput.modifiers`"里的"每帧重给"
    正是它当初成立的原因,现在这层保障没了.受影响的是 `path_actions` 的无头手势测试:
    它靠这个字段送 `⌘`.改成每帧**无条件**发一条 `ModifiersChanged`(只在按住时发的话,
    松手之后那份 true 会一直留着,后面每一帧都还在走 Reveal 分支).
    顺带一提,`Event::PointerButton` 里那份 `modifiers` 依然在,但已经是**只读**的:
    它自述"这一下点击是按着什么键发生的",不再反过来覆盖状态.0.35 及更早会覆盖,
    所以老代码把 command 挂在指针事件上就能蒙混过关,现在不灵了.

  - `TexturesDelta` 加了 `#[must_use]` 与 `Drop` 里的 `debug_assert!`
    (emilk/egui#8356):**带未消费的纹理增量析构会直接 panic**.这条断言防的是集成方
    (eframe,或自己写 renderer 的人)把整帧的纹理更新吞掉 —— 那会让字体图集永远传不到
    GPU,症状是文字花屏,而"花屏"和"少画了一帧"在上层看不出来.测试里没有 painter,
    增量本来就无处可去,于是 91 处 `ctx.run_ui` 帧帧都炸,而且测试跑在 debug 下,
    `debug_assert!` 一定生效.

    新增 `src/app/test_frame.rs`,给 `egui::Context` 加一个 `RunUiHeadless::run_ui_headless`,
    跑完把纹理增量 `clear()` 掉再交出来;全仓 91 处测试帧入口统一改走它.
    名字不叫 `run_ui` 是被 Rust 的方法解析顺序逼的(**固有方法优先于 trait 方法**,
    同名的话 trait 里这份永远不会被调用),不叫 `run_frame` 是因为 `tests/ui_test.rs`
    与 `src/app/form.rs` 里已经有同名的本地助手.缘由写在模块文档里.

### Added

- **回归测试:`focused_drag_value_lets_an_external_change_through`**(`tests/ui_test.rs`).

  钉住 egui 0.36 对 `DragValue` 的一处修复(emilk/egui#8403).0.35 及更早,编辑态的数字框
  只把用户敲的**文本**存进 `Memory::data`,下一帧读回这段文本照着画 —— 于是"外部改动"
  被视觉上吞掉:state 已经是新值,屏幕上还是旧值,用户接着敲一个字,那个陈旧值就提交回去了.

  这条链路在本工程真实存在:output 反向 watch 把磁盘上的外部改动写回 `AppState`,而那一刻
  用户完全可能正开着某个数字字段在改.0.36 把 `String` 换成 `EditState { text, value }`,
  发现 `value` 已被别处改过就丢弃文本.断言取**画出来的文字**而不是 `state` —— state 那一侧
  本来就会变,比它永远是绿的.

### Fixed

- **主题不再跟随系统外观,窗口标题栏也跟着 `theme` 走了**.

  `docs/style-guide.md` §10.4 一直写着「configen **当前未使用** `ThemePreference::System`,
  切换必须显式」—— 但那是**意图**:代码里从没设过 `Options::theme_preference`,它一直停在
  egui 的默认值 `System` 上.后果是可见的:egui 的 `set_visuals` 只写**当前**那个主题槽
  (`style_mut_of(ctx.theme(), …)`),而 `ctx.theme()` 在 `System` 档下跟着系统跑 ——
  系统切一次深浅色,egui 就换去另一个槽,那个槽里只有 egui 的默认配色.用户看到界面
  **自己变了样**,而 schema 里的 `theme` 纹丝没动.

  `apply_theme` 现在每次把 `theme_preference` 显式设成 `theme` 对应的那一档(且必须写在
  `set_visuals` **之前** —— 后者写哪个槽由它决定).

  顺带接上 egui 0.36 的新能力:默认开启的 `Options::sync_window_theme` 按
  `theme_preference` 给原生窗口发 `ViewportCommand::SetTheme`(emilk/egui#8299).
  于是 macOS 的标题栏也跟着 schema 的主题走.实测对照:同一个 `theme: "dark"` 的 schema,
  在浅色的 macOS 上,改动前标题栏是浅色(跟系统)、改动后是深色(跟 schema).

  回归守卫 `src/app/mod.rs::schema_theme_is_not_overridden_by_the_system_theme`:既断言
  `ctx.theme()` 不被 `system_theme` 顶掉,也断言窗口真的收到 `SetTheme`.

- **`Cargo.toml` 里 `toml` / `toml_edit` 的版本约束去掉 `+spec-1.1.0`**.

  `+` 之后是 semver 的**构建元数据**,按规范不参与版本比较,`cargo` 解析时直接丢弃,
  只留一句 `warning: version requirement ... includes semver metadata which will be ignored`.
  它是 toml-rs 自己用来标注"本版本实现的是 TOML 1.1.0 规范"的,对约束没有半点作用 ——
  写进去骗到的只有读的人.约束值取 `1.1.8` / `0.25.17`,与原先的 caret 语义一致.

## [0.19.1] - 2026-10-13

### Fixed

- **File 菜单不再以一条孤零零的分隔线开头**.

  上一条把 `Open` 移除之后才显出来的:菜单顶上那条 `ui.separator()` 是无条件的,
  而它上面那一项「重载 schema」只在该 session 有源文件时才画.以前这条线上面总归有
  `Open` 顶着,于是内置 schema(找不到 schema 文件时的首次启动)变成了"菜单顶上一条
  横线,下面孤零零一项".

  判据收进同一个 `if` —— 要么两项加一条线,要么一项都不带线.顺带把 File 子菜单的
  内容从 `menu_button` 闭包里抽成 `file_menu_contents`,与 `view_menu_contents`
  同款:菜单内容要点击才展开,而菜单弹窗既不在 `FullOutput.shapes` 里也没法靠点击
  注入展开,内联在闭包里等于这段没有无头验证的手段.分隔线尤其如此 —— 它不产生任何
  `Shape::Text`,只看文字的断言一个字都不会说.

  这处回归正是这么漏出去的,所以补了两道:渲染断言数分隔线的条数(File 来源 2 项 +
  1 条线,内置 1 项 + 0 条线),以及 `test_support` 里那个 `count_hlines`.

## [0.19.0] - 2026-10-13

### Removed

- **File 菜单的 `Open` 项整条移除 —— 它的真实行为是改 output 路径**.

  那条菜单项弹一个原生保存框,把 session 的 `output_path` 换到另一个文件.可它问的是
  "写去哪儿",而 output 路径本来就该由 schema 声明:菜单里挑一个文件**留不下任何记录**
  (schema 里那一行纹丝不动),也没有第二处入口 —— 下次启动照旧,要换就得再挑一遍.

  移除之后路径只在启动期读一次,来源有两个:schema 的 `output.path`,以及 `--output`
  覆盖.它是**运行期唯一**能改 `output_path` 的入口,连带三处文案改了口径:状态栏两条
  与 `Cmd+S` 失败时的 toast,从「用 File → Open 选一个」改成「在 schema 的
  `output.path` 里指定」.帮助弹窗里那一行说明也随之删掉.

  `ui.hide_open_button` **保留但不再有任何效果**(与 0.18.0 里
  `hide_show_in_finder_button` 的处置同款):删掉的话老 schema 会撞上「未知键」那条
  error,那就不是废弃而是启动受阻.`--validate` 与状态栏 lint 会就此报一条 warning;`ui` 段的
  示例文件、README 与 docs 里都去掉了这个键(示例是给人照抄的模板,不该示范一个已经
  不生效的键).

  一个内部后果值得记下:`write_dropped_no_output` 那个标志**再也不会被清除** —— 以前
  清在"用户刚选完一个新路径"之后.这不是遗漏:schema 里没写 output 路径,就是永远没得
  写,这条提示也就永远为真.

## [0.18.0] - 2026-10-13

### Added

- **路径支持双击手势:双击复制,`⌘` 双击在文件管理器中定位**.

  四处统一 —— 侧边栏顶部的 `manifest:` 行、侧边栏每个 schema 行、中央面板的 `schema:`
  与 `output:` 行.行为由同一个 `app::path_actions` 提供:四处各写一遍的话,"`⌘` 是定位
  还是复制"这类规则会长出四个版本,而它们之间的不一致只有在动手试的时候才暴露.

  复制带一句 toast 反馈 —— 剪贴板看不见,而双击是"手比脑子快"的操作,没有反馈用户
  会去别处粘贴一下才知道成没成,那时原来的剪贴板已经被覆盖了.

  截断时悬停仍出全文(egui 的 `show_tooltip_when_elided`,一条自带的路径).

- **侧边栏顶部常驻一行 manifest 路径**.

  多 schema 模式下,侧边栏只列得出一份份 schema 的路径,却没说这个工作区挂在哪份
  manifest 上 —— 改完 manifest 没生效时(启动的 4 级查找命中了别处那一份),界面上没有
  任何东西能对质;同时开两个工作区,也认不出这个窗口是哪个.

  `manifest_loaded_path` 从加载那一刻就存着了,此前只被写盘和相对路径解析消费,UI 里
  一处都没有.现在接在侧边栏标题下方:原样绝对路径(与中央面板的 `schema:` / `output:`
  两行同口径,不做 `~` 归一化),过长自动截断、悬停看全文.没有 manifest 文件时整行不画.

  与状态栏那个「⚠ schema: …」不重叠:那个管**这份 schema 写坏了**,这行管**这个工作区
  挂在哪**.

- **状态栏显示 schema 诊断指示器,点开即「检查 schema」窗口**.

  schema 里的 6 类软警告(键名拼错 `lable` / 顶层键拼错 `[widnow]` / 表段内键名
  拼错 `[font]` 里的 `faimly` / `window.position` 预设名写错 / `output.reload_policy`
  认不得 / group 顶层误用字段)**每次解析都在查**,但结果只走一行日志到 stderr ——
  而双击 `.app` 的用户的 stderr 进 Console.app 或直接丢弃,等于没有.此前唯一的出口是
  手动点 `File → 检查 schema…`,那要求用户先怀疑自己写错了.

  现在:加载、热重载、手点重载之后都会算一次,状态栏左端出现
  `⚠ schema: 1 项错误 / 2 项警告`,点一下开窗口看完整报告(与 `configen --validate`
  逐字相同).只有警告时用灰不用红 —— 那一档是"能用,但有些写法没生效".

  **干净的 schema 上一个字符都不会多** —— `None`(内置 schema,没有源文件可查)与
  "查了没问题"在数据层就是两回事,指示器对两者都沉默.

  热重载那条走**已有的**后台线程,UI 帧零开销;同步的那几条实测约 10ms
  (release,46.6 KB TOML,含读盘与解析).

### Fixed

- **auto 模式 + 没有 output 路径时,改动被无声丢弃**.

  `spawn_write` 走到 `write_context() == None` 时,原来的行为是一句无声的
  `clear_all_dirty()` 然后 return:用户改了半天,盘上什么都没变,屏幕上一句话都没有,
  而且连"有未保存修改"这个线索也被一并清掉(`dirty` 归 false)—— 界面看起来一切正常.

  现在状态栏会说 `● 未设置 output,改动不会写盘 —— 用 File → Open 选一个`.
  补救办法直接写在文案里:这个场景的症状是"用户根本不知道有东西需要补救",
  藏进悬停提示等于没有.

  manual 模式不受影响(`flush_if_dirty` 对它早返回,`Apply` 那条路本来就有提示).

  实现上用了独立标志位而不是复用 `last_save_error`:关窗逻辑把后者当成"有未落盘数据"
  来拦,而复用会让确认框**永远**弹、用户无从消除.

### Changed

- **"Show in Finder" 按钮移除,`ui.hide_show_in_finder_button` 随之废弃**.

  按钮的活儿现在归「`⌘` 双击路径」.字段**保留但不再有任何效果** —— 删掉的话老 schema
  会撞上"未知键"那条 error(本版刚从 warning 升上来),那就不是废弃而是启动受阻了.
  `--validate` 与状态栏 lint 会就此报一条 warning,`ui` 段的示例文件里也去掉了这个键
  (示例是给人照抄的模板,不该示范一个已经不生效的键).

- **中央面板顶部的 `schema:` / `output:` 两行现在会截断**.

  以前长路径会换行占掉两行.截断之后悬停出全文才成立 —— 不截断就没有 `elided`,egui
  也就不会挂那条 tooltip.

- **`--validate` 把「键名写错」从 warning 升级为 error**(破坏性:退出码由 0 变 1).

  受影响的四类:顶层键只拼错一部分(`[widnow]`)、配置项 / 分组自己的键名
  (`lable` / `defualt` / `colapsible`)、六个表段内部的键名(`[font]` 里的 `faimly`)、
  以及 manifest 顶层与条目上的未知键(早年被删掉的 `icon` 这种).

  分档规则说清楚:**你写的那一行整个消失了 → error;写的东西还在、只是用了个别的值
  → warning**.前者作者在界面上根本看不到痕迹(serde 静默丢掉那个键,那一项照常渲染,
  只是少了你写的东西),只有退出码能说话;后者(枚举值认不得退回缺省、越界值被重置、
  颜色解析不了按没写处理)改不改由作者判断,一刀切成 error 会让正常的配色工作被 CI 拦住.

  顶层键那条保留了一个刻意的行为:报 error 之后**后面的检查照跑**,文件其余部分的
  问题一并报出来,不必改一处跑一次.整份文件一个能识别的键都没有是另一回事
  (那压根不是 schema),就地结束.

  **放进 CI 的项目会开始报红** —— 这正是这次改动的目的:此前这类键能在 CI 一路绿灯的
  情况下潜伏好几年,`icon` 至今留在一份实测的老 manifest 里就是证据.清掉即可.

  顺带修掉一处**误报**:配置项专属字段(`alpha` / `secret` / `option_values` 这种)
  写在 `[[groups]]` 顶层时,会被两个检测器各报一次,而 `unknown_item_and_group_keys`
  那条说的是「没有这个字段名」—— 字段名是对的,只是位置不对,真正有用的诊断是
  `find_group_field_misuse` 那条「这些字段只对 `ConfigItem` 生效,请移到 `items[]` 内」.
  升级成 error 之后一条指错方向的 error 足以让人改错地方,所以让后者单独报.

### Documentation

- **README 拆成四份文档**:README 只留"从零到跑起来"(2079 行 → 682 行),按字段查阅
  的内容各自独立成 `docs/schema.md`(schema 编写参考)/ `docs/actions.md`(执行外部
  命令)/ `docs/manifest.md`(多 schema 管理);「全局字体配置」并入
  `docs/style-guide.md` 作为 §40。

  起因是一份 2000 行的 README 既没人通读,也让"只想查 `min` 怎么写"的人先翻过两千行。
  顺带去掉一处实打实的重复:旧写法 `[[configs.actions]]` 与 `[post_save]` 原先各占
  一章,字段表与统一表逐列重复,而 `docs/index.md` 自己早就写着"它们只是别名" ——
  现在收成一张迁移对照表,只留旧写法独有的东西(`blocking_*` → `blocking.*` 的字段
  映射、点击按钮顺带跑 save 钩子、以及原先埋在 post_save 章里的「直接执行 vs Shell
  模式」).

  修掉几处文档与代码对不上的地方:schema 顶层字段表缺 `font` / `actions` /
  `spacing_scale` / `motion` / `groups` / `repaint_interval_ms`;`theme` 的合法值缺
  `night`;§18「完整字段参考表」缺 13 个字段;`docs/architecture.md` 的模块表缺 24 个
  源文件(含 `src/cli.rs` 与半个 `src/app/`);`docs/style-guide.md` 目录里 6 个锚点
  点不进去.这些位置现在都有测试守着(`tests/docs_sync_test.rs`).

## [0.17.0] - 2026-10-13

> 本节把 `--validate` 那一整套检查搬进了界面(File → 「检查 schema…」),新增
> 「生成结果预览」窗口(Edit 菜单,不存盘先看会写成什么)、`boolean` 的开关渲染
> (`bool_widget: "switch"`)、`key_value` 的上下移动、状态栏的 schema 重载进度;
> `--validate` 自己也补齐了六类检查 —— 颜色(解析失败 + 文字对比度)、条件表达式里
> 的 key、顶层表段内部的键名、manifest 的三个覆盖字段 —— 并给告警带上行号、按
> 文件里的位置排序(**MINOR**)。另修掉 20 处缺陷,其中三处会**静默吃掉用户的
> 数据**:TOML 输出吃掉字段上方与行尾的注释(每保存一次少一句)、父表写成行内表时
> 子字段写不进去(叶子已存在则静默跳过、不存在则 panic)、只把键序调一下的重排
> 在 state 与盘上都不生效(界面上行换了位,文件纹丝不动)。
>
> 既有 schema 无需任何改动。一处默认行为变化值得单独说:字段 label 末尾的
> 「已修改 `*`」标记从「默认显示」改成 **opt-in、缺省关闭** —— 长表单里每个改过的
> 字段尾巴都挂一个字符太吵,要显示得在 schema 里写 `[ui] show_modified_marker =
> true`。它只影响这个字符:悬停提示「已修改:右键可重置为默认」、右键重置菜单、
> `View → 只看已修改字段` 过滤都不受影响。
>
> 另有两处观感 / 一致性修正:`show_when` 字段的显隐从瞬跳改成高度补间 + 淡入淡出
> (写 `"transition_ms": 0` 即回到瞬切),次级文字(description / 状态栏)不再走
> egui 那个写死的 0.6 倍混合比例,改为按 4.0:1 的目标反推 —— 此前浅色 2.89:1、
> 深色 2.70:1 都低于本仓库给作者定的 3:1,而显式写同一个颜色反倒会被 `--validate`
> 拦下来。

### Changed

- **字段 label 末尾的「已修改 `*`」改为 opt-in,缺省关闭**.

  以前只要值 ≠ `default` 就在 label 后面追加 `*`,没有开关.每个改过的字段尾巴都挂上
  一个字符,长表单里读起来碍事.现在要 schema 里写 `[ui] show_modified_marker = true`
  才出现;manifest 顶层 `[ui]` 同样能整段覆盖,优先级与其它 `ui` 字段一致.

  缺省 `false` 是刻意的,也是这个字段唯一与 6 个 `hide_*` 方向相反的地方:那些的
  `false` 是"显示",这个的 `false` 是"不显示".所以它没有叫 `hide_modified_marker` ——
  那个名字要让默认值取 `true` 才符合"默认关闭",而 `UiConfig` 是
  `#[derive(Default)]`,serde 默认值与 `Default::default()` 会给出相反的结果.

  关掉只影响这个字符:悬停提示「已修改:右键可重置为默认」、右键重置菜单、
  `View → 只看已修改字段` 过滤都不受影响 —— 后两者走的是同一份 `is_at_default`,
  与这个开关无关.

### Fixed

- **手动「重载 schema」后,样式永远停在旧 schema 上**.

  菜单 File → 重载 schema / 侧栏右键「重载 schema」走的是 `reload_schema_from_disk`,
  它**没有重建 `item_views` / `group_views`** —— 而渲染读的正是这两个预计算缓存,
  里面连 `egui::Frame` 都提前建好了.于是重载后 label / 类型 / 默认值会更新(那些直接
  读 `schema`),而**颜色、边框、圆角、padding、accent、字号全是旧的样子**,且不重启
  就恢复不了.

  自动重载路径(`app::schema_reload`)一直是对的,三件事都做了;手动那条漏了
  `refresh_views()`、`schema_epoch` 的 bump 和 `fire_load_actions()`.前者的漏失还
  被 `refresh_views` 自己的文档背着书 —— 它写着「正常路径:`schema` 重载走
  `reload_schema_from_disk` …… 都不需要显式调用」,那句是反的,已改.

  `schema_epoch` 不 bump 的后果是另一件:H-IO-4 靠它丢弃飞行中的 `WriteResult`,
  手动重载期间落盘的仍是旧 schema 的结果.`trigger = "load"` 的动作同理漏跑.

### Fixed

- **`--validate` 现在也查分组自己那三个颜色字段**.

  对外承诺的是「所有颜色字段都查」,而 `[[groups]]` 的 `background` / `border_color` /
  `accent` 一直不在射程内 —— 实测:同一串 `notacolor` 写在配置项上会报,写在分组上
  一声不吭,`--validate` 照样输出 `OK`、退出码 0.

  而这三个是**容器级**的:写错的话整个组的边框、底色、色条一起静默消失
  (`merge_group` 里解析失败即 `None`,那一段就不画),作者以为生效了 —— 正是这条检查
  存在的理由.

  漏掉的原因是颜色字段那张表的签名收 `&ConfigItem`,分组套不进去;上一轮给分组补
  `preset` / `width` 检查时没跟上颜色.

### Tests

- **「错误历史」的清空按钮点了真的清得掉**.

  那是这个窗口里唯一改数据的入口,而且是破坏性动作:按钮画出来、点了没反应的话,
  用户会以为清掉了 —— 下次保存再看,"早就清掉的"错误还在那儿.按文字断言完全看不
  出来(「清空」两个字照样画着).

- **告警弹窗的 OK 按钮:点了真的关得掉**.

  `dismiss` 是"弹窗能不能关掉"的全部实现 —— 按钮画出来、点了没反应的话,弹窗会一直
  压在界面上挡住所有操作,而按文字断言完全看不出来:OK 那两个字照样画着.

  点击走 `tests/ui_test.rs` 那套注入(`PointerMoved` + 按下 + 抬起同一帧),坐标从
  **上一帧画出来的 OK 文字外接矩形**取,不写死 —— 窗口宽度随文案变,写死的坐标下
  文案一改就点到别处去了.为此给 `test_support` 加了带外接矩形的
  `rendered_text_rects` / `center_of_label`.

- **schema / manifest 两个加载告警弹窗补上渲染测试**.

  这两条告警是**用户最容易撞上**的失败:schema 写坏了,启动后该看到一句"错在哪、
  怎么办",结果静悄悄换内置 schema 跑起来 —— 他改的是自己的文件,看到的却是示例
  配置,越改越糊涂.

  之前只有 `warning_title` / `warning_footer` 两个**纯函数**的单测.它们对了只
  说明文案写对了:`render_*_warning` 里少一句 `ui.label`、或整个函数没接到 `main_loop`
  上,屏幕上照样什么都没有,而纯函数测试全绿.现在钉住三段(标题 / 正文 / 指引)真的
  画出来.

  manifest 那条额外钉住**按致命与否选标题**:`DuplicateId` 是"加载成功之后的修正",
  manifest 照常生效,这个三元翻错会让只是被自动改了 id 的用户看到「已回退到单
  schema 模式」.两边都断言了 —— 只断言一边的话把三元反过来仍然是绿的.

### Fixed

- **「错误历史」窗口只有一两条时底部留一大片空白**.

  和下面那条**同一个写法、同一个坑**:`resizable(true)` 配 `default_height(420)`.
  `Window` 的 `Resize` 对可缩放窗口取 `desired_size = 默认高度.max(内容高度)`,而且
  这个值跨帧留存在 `Memory` 里 —— 于是"默认高度"实际成了"永远至少这么高".改成只设
  上限(`max_height`),滚动区的 `auto_shrink` 高度那项跟着改成自适应,两处必须一起改.

  顺带补上**这个窗口此前完全没有的渲染测试**:`main_loop` 里那句调用漏掉、或某条
  内容画错,原本没有任何无头手段能发现.

- **「检查 schema」窗口报告短时底部留一大片空白**.

  真机截图上看到的:窗口高 460 点,配一份两行的报告,底下空出四分之三 —— 看着像
  "内容还没加载出来".原因同上一条:固定高度配 `auto_shrink` 高度那项写 `false`
  的滚动区,内容恒等于 460,窗口永远缩不回去.改成**只设上限**(`max_height(520)`),
  超长报告仍被兜住,超出的部分走滚动.

  配套的是滚动区的 `auto_shrink`:高度那项写 `false` 会让它撑满可用高度,把
  "不设默认高度"整个抵消掉 —— 两者必须一起改.

  回归测试用的是**两行报告**(1 错 1 警),不是"零问题"那份:零问题走的是
  `errors.is_empty() && warnings.is_empty()` 的提前 return,根本不经过 ScrollArea,
  拿它测改不改都是 90 点,是条假绿(已实测踩到).「错误历史」那边同形的测试也一样,
  必须用一条错误而不是空历史.

- **「检查 schema」窗口里 `错误:配置项 …` 挤在一起**。

  真机验收时看出来的:`错误:` 是中文冒号,后面紧跟一个引号开头的英文片段,读起来
  是连着的一个词.加上一个空格.警告那行同理.

  这一处**只有真机才看得出来** —— 渲染测试断言的是"消息里的那段文字出现了",
  它分不出 `错误:foo` 和 `错误: foo`.

### Added

- **「检查 schema」窗口 —— `--validate` 那一整套检查搬进了界面**。

  此前它只活在命令行里:作者在界面上改 schema、保存、看界面长得对不对,而
  「有个字段名拼错了」「这个颜色在深色主题下看不见」这类话一句都看不到 —— 得另开
  一个终端跑 `configen --validate`.入口在 File 菜单,与「重载 schema」相邻(两条都是
  "把这份文件交给程序看一眼");文件里的危险操作(重载 / 关闭)与它之间有一条分隔线.

  复用 `cli::lint_file` 这**同一个入口**,所以两边给的结论逐字相同,连刚加的行号也
  一样 —— 不再有一份"界面版检查"悄悄跟命令行版漂移.

  两处刻意的区分:

  - **读不到文件报"读不到",不是给一份空报告**。空报告在窗口里显示成「没有发现
    问题」—— 那是在替一次根本没跑成的检查背书.
  - **内置 schema 没有源文件,报告是 `None` 而不是空报告**。窗口显示「没有可检查的
    东西」,与"查了,没问题"分得开.

  结果存**快照**(打开时算一次)而不是每帧重跑:每帧读一遍文件加跑一遍全部检查是
  白费,而且结果会在作者改文件时自己变 —— 那样看不出这条结论是什么时候得出的.


- **`--validate` 的告警带上行号了**。

  ```
  配置项 "beta"(第 10 行) 的 color = "notacolor" 不是合法颜色 —— 会被忽略,按缺省处理
  ```

  此前告警只说 `配置项 "beta"`,`beta` 在文件里的位置得自己 grep。长 schema 里这是一步
  实打实的手工活;而它躺在某个分组的 `items` 底下时更麻烦 —— 得先知道是哪个分组。
  `toml_edit` 的每个值都带字节 span,行号本来就是现成的。

  三个刻意的选择:

  - **在出口统一改写,不给几十个检查点各传一遍行号**。改几十个签名之外,以后新加的
    检查还一定会忘;放在出口则新的检查自动带上。
  - **认的是值不是路径**。配置项与分组都用 `key = "..."` 标身份,一层层跟着
    `configs` / `groups[].items` 去走要多写一份"schema 长什么样"的知识 —— 那份知识
    会过期。三种写法都覆盖:`[[configs]]`、`[[groups.items]]`、以及行内表
    `items = [{ key = ... }]`(那里 `key` 藏在 `Value` 里而不是 `Item`,最容易漏)。
  - **查不到的 key 一律不加行号**。一条挂着**不存在**行号的告警比没有行号更糟 ——
    作者会照着它翻到一行无关的内容,然后开始怀疑校验器。所以指向虚拟 key 的那种
    告警保持原样(注意它自己那个 `配置项 "a"` 前缀仍然有行号 —— `a` 是在文件里的)。
    JSON 没有 span,整个功能安静地退化掉,不报错。

  实现上有个不踩就白写的坑:`DocumentMut` 是给"改文档"用的,里面的值**不带 span**
  (实测 `Value::span()` 一律 `None`)—— 必须走不可变的 `Document<String>`。用错了
  不会报错,只是这个功能什么都不做。

- **告警按文件里的位置排序了**。

  此前顺序是**检查的执行顺序**,与文件顺序无关:clamp 那条跑在逐项循环里,颜色那条
  跑在整条循环之后 —— 于是第 9 行的问题报在第 2 行的问题**前面**,作者得在文件里
  来回跳。现在按行号升序;说不清位置的那些(顶层未知键 / JSON 的告警)排最后并保持
  原顺序,用稳定排序,同类之间不乱。

  顺手修掉一条**空转的假绿测试**:`lint_never_invents_a_line_number_it_does_not_have`
  里的 `show_when = "nope == true"` 是**错的语法**(它要的是 inline table
  `{ key = ..., equals = ... }`),整份 report 只剩一条「解析失败」错误,于是断言
  "没有给虚拟 key 编行号"平凡成立。现在语法写对了,而且额外断言那条告警**确实存在**
  —— 一条空转的测试比没有测试更糟,它会替一个根本没跑的逻辑背书。

- **「生成结果预览」窗口 —— 当前配置**会写成什么**,不用先存盘**。

  schema 驱动的编辑器有一个绕不开的信任问题:用户改的是表单,落盘的是另一份东西
  (点号 key 被摊成嵌套结构、`option_values` 把 label 映射成 value、枚举按 `options`
  顺序重排)。改完想确认"我改的到底写成了什么",此前只有两条路 —— 菜单里「复制当前
  配置」把 JSON 丢进剪贴板,或者先存盘再跳出 app 用别的工具打开。两条路都在
  **写盘之后**才给答案,而写盘本身可能是不可逆的:TOML 是 read-modify-write,
  配置一多,`option_values` 写错一个 label 就得翻回去改。

  入口在 Edit 菜单(与「复制当前配置」相邻 —— 一个把生成结果拿走,一个把生成结果
  看一眼;放 Edit 而不是 View,因为 View 管的是"表单怎么显示",这两条管的是"会写出
  什么")。窗口里给三样东西:**写到哪个文件**、**带语法高亮的正文**、**复制按钮**。
  字段是脏的时候正文上方多一行「(含未保存的修改)」—— 显示的是当前表单而不是盘上那份,
  不说清楚的话「预览和文件对不上」会被当成 bug 报上来。

  三处刻意的选择:

  - **复用写盘那条路,不另写一个渲染器**。新增 `io::render_output()` 与
    `toml_output::render_output_toml()`,把原先埋在 `write_output_toml` 里的
    "文档 → 字符串"那几步拆成独立函数,写盘与预览都走它。**一个会说谎的预览比没有
    预览更糟** —— 用户会照着它去核对字段名。拆出来之后
    `render_output_matches_what_write_output_puts_on_disk` 直接断言"预览的字节 ==
    盘上的字节",包括 TOML 输出那条会读旧文件、保注释的路径。
  - **渲染失败在这里就说**。TOML 拒绝 `null`、异构数组,这些原本要等到某次自动保存
    才炸(或者在 TOML 那条路上是 read-modify-write,失败发生在用户以为已经保存之后)。
    窗口会红字写「这份配置写不出去:」+ 具体原因。这是预览最有价值的一刻。
  - **没有 `output` 段也照常开**。字段值照样存在,按 JSON 展示,并说明白"这份 schema
    没有 output 段,不会写到任何文件"。能看到比看不到强。

  语法高亮走 `egui_extras::syntax_highlighting`(egui 官方 demo 的 `code_editor`
  用的就是它)。它**不需要 `syntect`**:没有该 feature 时走高亮器的回退分词器,
  结果按 `(文本, 语言, 主题)` 记在 `egui::cache::FrameCache` 里,每帧重算不额外
  花钱,所以这里不必自己缓存 `LayoutJob`。主题从 `ui.style()` 推导
  (`CodeTheme::from_style`),跟着浅色 / 深色一起变。

  建这个窗口时发现的一个既有 bug(与预览无关,直接保存也中招)已在下面 Fixed 里
  一并修掉 —— 当时它是这么暴露的:预览**如实**显示"盘上会长成什么样",而它显示的
  结果少了几行注释。预览忠实地转述了一个错误。

- **`boolean` 字段可以渲染成开关(`bool_widget: "switch"`)**。此前布尔值只有
  Checkbox 一种样子。开关把"开 / 关"表达成圆点在左还是在右,一列扫过去就能看出
  哪些是开的 —— 一列 Checkbox 得逐行去数勾没勾。别名 `"toggle"`,缺省
  `"checkbox"` 保持历史行为。

  实现照搬 egui 官方 demo 的 `toggle_switch.rs`(那份 demo 的定位就是"教你写自己的
  widget"),没有从 Checkbox 改色糊一个假的 —— 那样拿不到 `animate_bool_responsive`,
  圆点会瞬移。

  **一处对 demo 的偏离**:demo 里轨道与圆点都用 `visuals.bg_fill`。照抄到 configen
  的主题上会得到"关状态圆点与轨道同色、只剩一圈描边"的空心圈(实测截图确认)——
  因为 `bg_fill` 在两个状态下分别等于轨道色和 selection 色,而圆点需要的是与轨道
  **不同**的颜色。改用 `fg_stroke.color`:关状态是控件文字色、开状态被
  `interact_selectable` 换成 `selection.stroke`,浅色 / 深色主题四种组合都自带对比。

  滑动时长走 `motion.transition_ms`(§11 那个字段),配色走主题 `selection` 色 ——
  与已勾选的 Checkbox 同源,换主题时一起变。

  写在非 `boolean` 的类型上、或值拼错(`"swtich"`)都会被 `--validate` 点名,
  与 `number_widget` / `choices_style` 同一套门控。

- **`--validate` 开始查顶层表段内部的键名**。`[font]` / `[window]` / `[output]` /
  `[ui]` / `[post_save]` / `[motion]` 六个段里写了各段 struct 没有的键,此前
  **谁都不说话** —— 实测 `[font]` 里写 `faimly = "X"` 拿到的是 `OK` + 退出码 0。
  而 `unknown_top_level_keys` 的文档注释里一直写着"再往下的窗口 / output /
  post_save 段内的键还没管",这个缺口挂了很久。

  这几段 struct 都没有 `deny_unknown_fields`,`ConfigSchema` 自己的字段又全带
  `#[serde(default)]`,于是拼错一个键照样解析成功、照样启动,只是那一行等于没写 ——
  与条目键名(`lable` / `defualt`)是同一类问题,只是坐标不同(那边带条目自己的
  `key`,这边就是 `[font]` 这一行)。

  键集**从 struct 自己现取**,不手抄:`serde_json::from_value::<T>(json!({}))` 反序列化
  出一个全默认实例,再序列化回去取键名。两个不显然的地方:

  - `OutputConfig` 的 `path` 是**必填**,空 object 反序列化不出来 —— 它要一个 seed
    把必填项填上。seed 哪天失效了(又加一个必填字段),`default_instance_keys` 返回
    **空集**而不是 panic:这段代码在启动路径上,该有的是测试变红,不是用户开不了程序。
  - `skip_serializing_if` 会让"现取"漏掉字段,而反序列化照样接受 —— 写了那个字段的人
    反被报成未知键,这是最难受的一种误报。已有的守卫测试
    `derived_key_sets_cover_every_deserializable_field` 把六个 struct 一并挂上,
    逐字段核对,加了 `skip_serializing_if` 立刻变红(已用 `MotionConfig` 试过)。

- **`--validate` 开始查 manifest 上的工作区级覆盖**。`manifest.theme` 与
  `manifest.repaint_interval_ms` 会**盖住每个 schema 自己的同名设置**,于是同一个
  错写在这两个位置的后果不一样 —— 写进 schema 只影响那一份,写进 manifest 影响全部,
  而改哪一份 schema 都没用。而校验器此前只查 schema 那一侧。

  - `theme` 走的是"认不得就当浅色"的白名单匹配(`is_dark_theme` 是个 `THEMES` 查表),
    所以 `theme = "Dark"` 这种大小写错**既不报错也不生效**:作者以为切了深色,看到的
    是浅色,而且所有 schema 自己的 `theme` 都被它盖掉了。schema 侧的同一个坑一直在查
    (README 里专门记了一条),manifest 侧没人管。
  - 越界的 `repaint_interval_ms` 是**整条禁用**固定重绘,不是夹到边界 ——
    写 `0` 想表达"别总重绘"和写一个过大的值,拿到的是同一种结果:没有心跳。

- **`--validate` 开始查条件表达式里的 key 存不存在**。`show_when` 与动作的 `when.state`
  都靠"state 里那个 key 等于某个值"来决定显示 / 执行,而运行时把**取不到值的 key**
  当成 JSON `null` 去比(`show_when.rs` 里那句 `unwrap_or_else(|| c.equals.is_null())`)——
  于是拼错一个 key,`equals = true` 这条子句**永远不成立**:

  - 字段的 `show_when` → 字段永远不显示;
  - 分组的 `show_when` → 整个分组永远不显示;
  - 动作的 `when.state` → 按钮点了命令永远不跑;
  - 命令自己的 `when.state` → 那一条不跑,同批其余照常。

  四种后果都是"界面上凭空少一块",而在此之前 `--validate` **一个字都不说**:作者只能
  对着 schema 反复读,读不出来 —— 少的那一个往往正是他没盯着看的那个.

  四处挂载点都查,包括**每条命令自己的 `when.state`**(漏掉它的话,症状会伪装成
  "命令只跑了一条",比整批不跑更难归因)。复合形态(`all` / `any`)摊平后逐条查,
  同一个错 key 只报一次 —— 复制粘贴写两遍是常事,报两遍只是噪音。

  可以拿 state 的 key 集合当准绳:state 由 `AppState::from_schema` 建立,读盘那条路
  (`io::read_output`)也要传 schema —— 两处都只产出 schema 里声明的 key,不存在
  "盘上有、schema 里没有"的合法引用。

- **`--validate` 开始查颜色**。此前它对颜色**一个字都不说** —— 实测把三个乱写的值
  一起喂进去(`"color":"#GGGGGG"` / `"description_color":"notacolor"` /
  `"border_color":"#12345"`)拿到的仍是 `OK` + 退出码 0,而这三处在界面上全都
  按"没写"处理,作者以为生效了。

  两类检查,力度不一样:

  - **解析不了** —— 所有颜色字段都查。一个色值拼错,渲染路径静默回退缺省,
    这跟字段名拼错的后果同级,同一份文件里后者一直被报,前者却没人管。
  - **对比度** —— 只查**文字**色(`font.default_color` 与 `color` /
    `description_color` / `prefix_color` / `suffix_color`),门槛取 WCAG 的 3:1。

  门槛与范围都是量出来的,不是拍的:

  - **两个主题都查**,因为 manifest 顶层的 `theme` **会覆盖** schema 自己的 `theme`
    (见 `ConfigSchema::theme`)。作者按浅色面板挑的 `#333333`,用户一个
    `theme = "dark"` 就让对比度掉到 1.4:1 —— 实测深色模式下整屏字段标签糊成一片,
    面板底色 `#1B1B1B` 与 `#333333` 几乎同亮度。egui 自己的 `text_color` 在深色下是
    `#8C8C8C`(5.3:1)、浅色下是 `#505050`(7.9:1),中间差着三四倍。
  - **3:1 而不是正文标准的 4.5:1**。configen 是工具界面,label 字号小、配色留白也大,
    按 4.5 卡会把正常配色一并报出来 —— 一条总会误报的检查等于没有检查。
  - **装饰色只查"跟面板一模一样"**。`divider_color = "#E0E0E0"` 配浅色面板正是画细
    分隔线的手法,示例里 divider 一组全是这种低对比配色;用文字的尺子量它们只会
    得到满屏假警告。改成只在**完全相同**时报一句:那个颜色等于没写。

  顺带覆盖了按钮上的颜色 —— 新写法 `[actions.x]` 与旧写法 `[[configs.actions]]` 是
  两份独立的数据(合并要靠 `build_action_book`,而它会把整本注册表 `take()` 走,
  校验器只是读文件,不该付那个代价),两条路各查各的。

  **随仓库发的示例一并修干净**:`font.default_color` 写死的那几处(四个示例写
  `#222222`、`schema.example.toml` 写 `#333333`)全部删掉 —— 不写就跟着主题走,
  两个主题下都读得清;`style-gallery` 的 `hover.strong` 背景原本是 `#F8F8F8`,正好是
  浅色面板底色(卡片看不出来),换成 `#F0F0F0`。

  已知的边界:`green` / `yellow` / `orange` 这些**具名颜色**本身偏亮,当文字色用在
  浅色面板上是 1.6~2.5:1,会如实报出来。没有去改那张色表 —— 它是 app 自己的 API,
  改它会静默改掉所有已有用户的配色;让校验器说话是更小的动作。

- **`key_value` 支持上下移动**。这是它此前**完全没有**的能力:`string_list` 早就有
  ↑ / ↓,键值对却一个都没有 —— 而键序会原样落盘(见 `type: "key_value"` 一节),
  想挪一个键只能删了重加,值还得重新敲一遍。首行的「↑」、末行的「↓」是禁用态,
  与 `string_list` 一致。

- **状态栏显示 schema 重载进度**。schema 的热重载跑在后台线程里
  (`schema_reload::check_schema_reload_all_sessions`),结果靠每帧 poll 回收 ——
  但 `schema_reload_in_progress` 这个标志**只被写入、没有任何 UI 读它**:用户在外部
  编辑器存了 schema,界面上要等一两秒才悄悄换掉,期间没有任何迹象说明"正在重载"。

  同一个标志也接进了重绘调度(`single_session_repaint_strategy`),与
  `post_save_task_pending` 同一档走 100ms 短轮询。少了这一步,下一次醒来只可能是
  「用户碰了键鼠」或 5 秒的 mtime 心跳 —— 那期间 spinner 也转不起来,它每帧都要被
  重画才动得了。

### Changed

- **`transition_ms` 的说明文档写错了它的作用范围 —— 它不止管容器**。

  原文(`motion.rs` 模块文档):「映射到 egui 的 `Style::animation_time`,管**容器**:
  group 折叠、侧边栏/面板收放、滚动条与浮层淡入.egui 只在这四处读这个值,恰好全是
  容器.」

  后半句可证伪:egui 的 `animate_bool_responsive` 读的就是同一个 `animation_time`,
  而 configen 自己在这两处调了它 —— `show_when` 字段的显隐补间、switch 开关圆点的
  滑动(都在 `src/ui.rs`)。**这两个都是交互反馈,不是容器**。于是 `transition_ms`
  与 `hover_ms` / `focus_ms` 的分工在这里是重叠的,而原文档把这件事整个盖住了:
  作者设 `transition_ms = 600` 想把折叠放慢,开关的滑动会一起变成 600 ms。

  行为不变,只把范围说清楚,并写明为什么这是刻意的取舍(那两处走 egui 公开 API,
  缓动写死 `cubic_out` 只有时长能注入;绕开它就得自己挑一个默认时长,与「没写时
  保持内置 0.2 s」那条零回归约束冲突)。

  `docs/style-guide.md` §11 原已写对前半段(`show_when` 那处),这轮补上 switch;
  同一节里 `easing` 的覆盖范围还停在两处,一并改成三处(字段 hover / 侧边栏选中行 /
  toast 淡入淡出),并把"这个坑踩过两次"写进去。

- **`show_when` 的显隐改成了高度补间 + 淡入淡出,不再瞬跳**。
  条件翻转时字段的高度在 `motion.transition_ms`(缺省仍是 egui 内置的 0.2 s)
  内长出来 / 收回去。

  这不是纯装饰。瞬跳意味着条件字段出现的那一瞬间,它下面**每一项都凭空下移
  一整行**,而用户的鼠标还停在原来的坐标上 —— 正要点的那一项已经被换成了别的。
  补间给眼睛和手一个跟得上的过程。写 `"motion": { "transition_ms": 0 }` 即
  回到瞬切,与折叠动画同一个开关。

  实现要点两个,都是踩过才知道的:

  - **高度缓存不能只在"完全显示"时写**。第一版只在 `t >= 1` 那一支记自然
    高度,而字段**第一次显示**时缓存必然是空的(它此前一直是 `t = 0`,从没画过),
    于是整个淡入过程都落进"没有缓存就画满"的兜底分支,高度从头到尾都是满的 ——
    动画等于没有。改成:第一次显示那一帧先做一次**不占空间的量高**
    (`sizing_pass + invisible`,与 `width: auto` 那条路同一套),16 ms 后才有
    高度可补间。少这一帧看不出来,少了它第一次展开就是硬跳。
  - **裁剪用 `new_child` 而不是 `scope_builder`**。`new_child` 给子 ui 一个独立的
    Placer,子 ui 长多高都不回写到父 ui;`scope_builder` 会把子 ui 的 `min_rect`
    并回父 ui,那就得反过来把父 ui 的游标改小 —— 而 `force_set_min_rect` 是
    `pub(crate)`,够不着(egui 自己的 `CollapsingHeader` 能用,是因为它在
    crate 内部)。改成"自己画、自己 `advance_cursor_after_rect`",父 ui 只为这
    一行让出补间后的高度。

  没有 `show_when` 的字段完全不走这条路:可见性对它们是静态的,每帧每项连
  一次 id 推导 + 一次 animation_manager 查表都省掉了。

### Fixed

- **`--validate` 算"文字的底"时漏了 preset 自带的那块背景**。

  `preset = "accented"` 会带一块硬编码的浅橙底 `#FFFAEC`,而它不在字段级的
  `background` 里。只看字段级 `background` 时,告警会指着**面板**说话:

  ```
  配置项 "a" 的 color = "#FFFAEC" 在浅色主题下几乎看不见 ——
  与面板底色 #F8F8F8 的对比度只有 1.0:1(下限 3.0)
  ```

  结论碰巧对,理由完全错 —— 文字画在那张浅橙卡片上,根本不挨着面板。作者按提示
  去改面板,卡片上的字一点没动;换个主题时那条理由连结论都保不住。

  现在底按 **字段级 `background` > preset 自带的背景 > 面板** 的优先级找,而且
  告警会指名道姓:

  ```
  配置项 "a" 的 color = "#FFFAEC" 在 preset "accented" 自带的背景 #FFFAEC 上几乎看不见 ——
  对比度只有 1.0:1(下限 3.0)
  ```

  半透明的字段级 `background` 仍然退回**面板**(不是退回 preset 的底)—— 它已经把
  preset 的底盖掉了。

  测试 1 条(含"浅橙卡片上的深色字不该报"的对照组),已证伪:把 preset 那支改成
  恒 `TextBase::Panel`,测试立刻打印出上面那句指着面板的告警。

- **按钮 / `blocking` 遮罩层上的"字与自己的底同色"没人查**。

  `background` 与 `color` 是各自独立查的 —— 两个都跟面板不同色就都放行,而按钮上的
  字其实画在那个 `background` 上:

  ```toml
  [actions.sync]
  background = "#E69500"
  color      = "#E69500"   # 按钮上的字完全看不见,校验器一声不吭
  ```

  新增一条**配对**检查,覆盖 `[actions.x]` 的 `button` / `blocking` 与旧写法
  `[[configs.actions]]` 的按钮。

  力度**故意比 `ConfigItem` 那边轻**:那边按 3:1 卡,这边只卡"一模一样".按钮与
  遮罩层是配色自由度最高的地方 —— `background = "#E69500"` 配白字是常见样式
  (对橙底 2.2:1),拿 3:1 去量会满屏假警告;而"同一个颜色画在同一个颜色上"没有
  任何设计理由,报出来零误报空间.半透明的底不参与(算不准就不报).

- **`--validate` 把深色卡片上的浅字报成"几乎看不见"**。

  ```toml
  background = "#1E1E2E"   # 深色卡片
  color      = "#CDD6F4"   # 卡片上的浅字,对 #1E1E2E 是 12:1,清清楚楚
  ```

  这对配色在浅色主题下会收到「与面板底色 `#F8F8F8` 的对比度只有 1.4:1 —— 几乎看
  不见」。而 label 根本**没画在面板上** —— 它画在自己那个 `background` 上。作者照着
  提示把字改暗,卡片上的字才是真的看不见了:**一条会误导人的检查比没有检查更糟**。

  根源是"文字的底"被**两处**假定出来(写了 `background` 是一处,没写是另一处),
  而校验器只认后者。现在同一个配置项上的 label / description / prefix / suffix
  都按它自己的 `background` 算,`background` 与面板的关系仍按装饰色那条老规矩查。

  同时多了一条真的抓得住的检查:`.background` 和 `.color` 写成同一个值(文字与
  自己的底同色)现在会点名,而且指明是 `background` 而不是面板 —— 旧逻辑靠"跟面板
  比"碰巧也能抓到一部分,抓不到的那部分正是被误报掩盖过去的。

  半透明的 `background`(`#RRGGBBAA`)退回按面板算:它的最终颜色取决于叠在什么上,
  拿那个值本身当底算出来的对比度是错的 —— 宁可漏报也不报一个算不准的假警告。

- **toast 消失是瞬切,没有任何过渡**。

  成功 / 失败的提示从出现到消失都是"啪"的一下 —— 而它是界面上最需要被注意到的
  元素,凭空冒出来、凭空消失反而容易看漏.现在有淡入(0.15 s)淡出(0.30 s),
  整块(底色 / 文字 / 关闭按钮)一起乘透明度 —— 用 `Ui::set_opacity`,不用逐个改色。

  淡出比淡入长:消失是最容易"没看见就没了"的一步,错误提示读了一半就没了比
  一开始画得慢糟得多.

  实现上有一个不写就会"等于白写"的点:**内容要比 `app.toast` 多活一会儿**。
  过期或点关闭的那一刻 `app.toast` 就成 `None` 了,若照着 `None` 直接 return,
  淡出根本没有机会发生 —— 屏幕上还是瞬切.所以把最后画过的那条留在 egui 的临时
  内存里,淡出期间拿它继续画.有一条测试专门钉这一步(去掉那段就变红:"清掉之后的
  第一帧还该画着(淡出刚开始),实测已经不画了 —— 是瞬切").

  已知边界(egui 的既定行为,没有绕的必要):动画管理器的**快路径**让某个 id 第一次
  出现时直接返回终值,所以打开应用后的**第一条** toast 不淡入 —— 与侧边栏选中行
  首次不淡入是同一回事."消失"那一步每次都有,而那才是原先最突兀的地方.

  `motion.easing` 也接到了这条动画上 —— 与字段 hover、侧边栏选中行一样,它同样是
  configen 自己插值的(`animate_bool_with_time` 内部是线性的).不写 `easing` 时是
  `Linear`,逐帧与加这段之前一致,零回归.真机验收(同一时序跑两遍 `linear` / `cubic`,
  量 toast 那一行的蓝色分量):淡出途中的同一帧 `cubic` 是 112、`linear` 是 105,
  方向与 smoothstep "早期留在高位"一致.淡出只有 0.30 s,采样间隔够不到曲线上的
  更多点,所以这是个单点证据 —— 但它落在理论上该在的那一侧.

- **`--validate` 开始查 manifest 上的 `font`,一上线就抓到示例自带的一个错**。

  manifest 的 `font` 是**工作区级覆盖** —— 写了它,每个 schema 自己的 `font` 连读都不读
  (`Manifest::font` 的文档就是这么写的).可校验器此前只在 schema 侧查
  `font.default_color`,manifest 这侧一个字不说.于是同一个错写在这两处的后果差得很远:
  写进 schema 只毁那一份,写进 manifest 毁全部,而后者没人管.

  这是覆盖层那组字段里最后漏的一个.`theme` 和 `repaint_interval_ms` 是分两轮补的,
  补完第二处时 `font` 又漏了 —— 所以这次把三个列在一起一次查完,并在注释里写死
  "覆盖层就这么几个字段,列全了就不会再漏".(`ui` 也是覆盖层,但它字段全是 `bool`,
  没有"写错了"这一档可查.)

  顺手补了 schema 侧也没有的一条:**`font.path` 指不到文件**.运行时
  `load_user_font` 只打一行 `info!` 就回落,屏幕上没有任何提示 —— 用户看到的是
  "配了字体但没变样",接着会去怀疑别的东西.只查**绝对路径**:相对路径按进程
  cwd 解析,而 `--validate` 未必从用户启动 app 的那个目录跑,查了就是误报,
  而一条会误报的检查很快会被人忽略.

  **新检查抓到的第一个错就在仓库里**:`examples/manifest.example.toml` 与
  `.json` 都写着 `font.default_color = "#222222"` —— 深色面板 `#1B1B1B` 上只有
  **1.1:1**,等于没写.更有意思的是这行**此前修过一次**:再往前一轮把示例里写死的
  `font.default_color` 全删了(四个示例写 `#222222`、`schema.example.toml` 写
  `#333333`),但那次只顺着 schema 侧的检查去找,manifest 示例不在那条路径上,
  于是漏了.现在改成 `#767676`(两个主题下都在 3.8:1 以上),并在示例里写清
  为什么不能挑按单一面板取的值.

- **`motion.easing` 喂不进侧边栏的选中动画 —— 同一份配置在两处观感不同**。

  egui 的 `animate_bool_with_time` 内部是**线性**插值,它不接受缓动参数。所以
  configen 拿到进度后得自己套一遍 `easing`,而此前只有字段 hover 那条路
  (`src/ui.rs`)套了,侧边栏选中行的高亮(`src/app/sidebar.rs`)直接拿原始进度去
  lerp。结果:`easing = "cubic"` + `focus_ms = 300` 时,hover 是 cubic 缓动、
  侧边栏是线性 —— 单看哪一处都正常,摆在一起才发现不一样。

  修法是两处走同一套写法:拿到 raw 进度 → `easing.apply(raw)` → 再 lerp。
  文档同步改了口径 —— §11.1 原先写的是「`easing` 目前只作用于 `hover_ms`」,
  现在如实写成「作用于 `hover_ms` 与 `focus_ms`,不作用于 `transition_ms`」,
  并说清为什么后者喂不进去(那条是 egui 自己画的,缓动写死在它内部)。

  真机验收(`focus_ms = 1500`,连拍量侧边栏第一行的底色,同一条时序跑两遍):

  | 时刻 | `easing = "cubic"` | `easing = "linear"` |
  |------|-------------------|---------------------|
  | 0.37 s | `#90D0FD` | `#8FCCF6` |
  | 0.76 s | `#8DB5D1` | `#91B1C7` |
  | 1.16 s | `#ABB6BD` | `#A8B4BD` |
  | 1.55 s | `#E6E6E6` | `#D3D5D6` |
  | 1.93 s | `#F8F8F8`(面板底色) | `#F8F8F8` |

  两条曲线分得开,方向也对:smoothstep 在早期把进度留在高位(0.76 s 那格 cubic 明显更
  不透明),后段加速到底(1.55 s 那格 cubic 已经几乎透明,linear 还剩 `#D3D5D6`)。
  改之前这两列是完全重合的。

  顺带把「`easing` 必须两处都套」写进 `MotionConfig::easing` 的字段文档:
  这正是它此前漏掉一半的原因 —— 补了一处看起来就像补完了。

- **description / 状态栏那几行次级文字两个主题下都读不清 —— 深色下只有 2.7:1**。

  实测(从真机截图里量的像素值,不是算出来的):

  | 主题 | 面板底色 | 次级文字实际颜色 | 对比度 |
  |------|---------|----------------|--------|
  | 浅色 | `#F8F8F8` | `#939393` | 2.89:1 |
  | 深色 | `#1B1B1B` | `#5F5F5F` | 2.70:1 |

  两个主题都**低于本仓库给作者定的 3:1**。于是出现一种自相矛盾的局面:作者显式写
  `description_color = "#939393"` 会被 `--validate` 拦下来,而**不写**的时候拿到的是
  一模一样的颜色。顺带一提,11pt 的说明文字用 2.7:1 是真的读不下去 —— 深色主题下
  "点击按钮 → 调用 printf 把一行写进 …" 这类提示基本等于没画。

  来源是 egui 的 `weak_text_color()`:`text_color.gamma_multiply(0.6)`,一个**写死的
  混合比例**。它在深色面板上退过了头 —— 浅色的正文色本来就只比目标高一点点
  (7.6 → 4.0),深色却要从 5.1 退到 4.0,同一个比例不可能两边都对。

  修法是按目标反推而不是写死比例:从 `text_color` 出发一点点往 `panel_fill` 退,
  退到**刚好还够 4.0:1** 就停。新增 `schema::contrast` 模块放这套 WCAG 数学,
  顺带把 `cli.rs` 里私有的 `relative_luminance` / `contrast_ratio` / `MIN_TEXT_CONTRAST`
  搬进来共用 —— 这一个模块存在的理由就是"同一个下限被两处依赖,而两处此前各说各话"。

  覆盖的是 `Visuals::weak_text_color` 这个**字段**,不是逐个改 `.weak()` 调用点:
  后者散在几十处,漏一处就漏一处,而且新写的 `.weak()` 会把问题带回来。
  两个主题槽都要刷 —— `ctx.set_visuals` 在 egui 0.35 里只写当前那一个槽
  (`style_mut_of(ctx.theme(), …)`,而 `ctx.theme()` 默认跟着系统走),用户中途
  切换系统深浅色时会换用另一个槽,不刷的话刚修好的问题会从后门回来。

  改完实测:浅色 `#7A7A7A` = 4.04:1,深色 `#7A7A7A` = 4.01:1,两个主题同一个值。
  同时钉住"次级文字仍要弱于正文" —— 退到跟 label 一样抢眼等于把主次关系抹平了。

- **TOML 输出会吃掉写在字段上方和行尾的注释 —— 每保存一次少一句**。

  用户这么写完全合法,而且是最该保有注释的写法:

  ```toml
  [server]
  # 这台机器的监听地址,别改成 0.0.0.0
  port = 8080 # 行尾也要留着
  ```

  存一次之后这两句**都没了**,而文件头注释、"schema 不管的自定义表"里的注释却
  好好的 —— 表现为"有些注释保得住、有些保不住",很难归因。`toml_output.rs` 的
  模块文档一直写着"保留用户手写的注释",实际粒度比字面窄一大截。

  原因是 `toml_edit` 把注释挂在**装饰**上,而装饰分在两处:字段**正上方**那几行在
  `Key::leaf_decor().prefix()`,**行尾**那半句在 `Value` 的 `decor().suffix()`。
  写盘走的是 `Table::insert`,而它换掉的是**整个 [`Item`]**、连 `Key` 一起
  (`table.rs:433`,命中已有 key 时还先 `key_mut().fmt()`),两处装饰同时阵亡。

  修法:新旧值**都是标量 / 数组**时不再 `insert`,而是原地换 `Value`、把旧装饰
  (`clone_from`)搬过去 —— 上方注释跟着 `Key` 留、行尾注释从旧 `Value` 抄过来。
  只有类型真的换了形状(标量 ↔ 表)才整个替换,那时表头 / 标量行的装饰本来也留不住。

- **父表写成行内表时,子字段写不进去 —— 要么静默丢写,要么 panic**。

  ```toml
  server = { host = "0.0.0.0", port = 8080 }
  ```

  行内表是 TOML 里很常见的写法,但它是 `Item::Value(Value::InlineTable)`,
  `set_dotted_path` 里那两处 `as_table_mut()` 对它返回 `None`。两种后果:

  - 叶子**已存在**(上面这个例子)—— 走到叶子那步拿到 `None`,写入被**静默跳过**。
    用户改了、界面显示改了、盘上那一行纹丝不动,零报错。
  - 叶子**不存在**(`server = { host = "0.0.0.0" }` 而 schema 有 `server.port`)——
    走"新建中间段"分支,那里也有一个 `as_table_mut().expect(...)`,当场 panic。
    写盘跑在后台任务里,表现是"保存失败",比静默丢写容易看见,但仍然是"用户手写
    一份合法 TOML 就能触发"。

  两处一并改成 [`Item::as_table_like_mut`](`toml_edit` 的 `TableLike` trait 同时覆盖
  `Table` 与 `InlineTable`),写入落在用户原本的行内表里、形状不变。

  三条测试钉住:注释两种位置各留一条(改回 `insert` 即变红),行内表的"叶子已存在"
  与"叶子不存在"各一条。

- **只把键序改一下(按「↑」/「↓」),值写不进 state、也写不到盘上**。
  `AppState::set_with_undo` 里那句"值没变就别写"的短路,直接拿 `Value` 比 ——
  而 `serde_json` 开了 `preserve_order`,`Value::Object` 底层是 `IndexMap`,
  它的 `PartialEq` **不比较顺序**。于是"把两行对调"算出来的对象和原对象判等,
  当场 early-return:界面上的行换了位,`state.values` 没换,盘上更没换。

  这不是本轮引入的 —— 只是此前没有任何控件能**只**改顺序:`string_list` 的元素是
  数组(`Vec` 的 `PartialEq` 保序),碰不到;`key_value` 此前没有排序能力,碰不到;
  其它写路径改的都是值本身。坑一直埋着,等人踩。

  修法是在 `state.rs` 里收一个保序的比较 `unchanged()`:`IndexMap::iter()` 按插入序
  产出,`zip` 比就是保序比;长度先比、第一处不同立刻返回,仍然短路。
  `set_with_undo` 与 `apply_undo_entry` 两处都换过来 —— 后者漏了的话,撤销一次
  "只有键序变了"的编辑会值回去了、`dirty` 没置上,写盘调度不启动。

  两条测试一正一反钉住:重排必须真的写进去(断言落在**序列化结果**上 ——
  `Value` 的相等本来就看不出顺序,拿对象比对象是假绿),而值真没变时短路必须仍然
  生效(否则撤销栈每帧长一条,`Cmd+Z` 要按几百下才退得回去)。

- **`pattern` 对空值也报「与格式不符」—— 打开 schema 第一屏就是一条红字**。
  空串在几乎所有正则下都不匹配(不管作者写的是 `^sk-\w+$` 还是 `\d+`),于是
  「`pattern` 只作提示」的字段只要默认值写 `""`,用户一打开应用就看到字段下方
  挂着红色报错,而他什么都还没做。

  本仓库自己的 `examples/schema.example.toml` 就是这么个状态:`api_token` 是
  `default = ""` + `pattern = "^sk-[A-Za-z0-9_-]+$"`,那个 `sk-xxxx...` 是
  `placeholder` —— 照抄示例的人会一并照抄这条假报错。

  空是「还没填」,不是「填错了」;作者写 `pattern` 的本意是提示**填了之后**该长
  什么样。修在唯一的收口处 `pattern_match_error`(UI 那条路只有它一个调用点),
  空值直接放行 —— 连正则都不编译,所以一条写坏的正则配空值也不会在这条路上炸;
  它该由 `--validate` 在作者那一侧报出来,那才是对的时机。

  真需要「必填」的话应该加 `required` 字段,而不是让 `pattern` 兼职:后者会让
  每个可选字段在填之前都显示成错误。

- **`[[groups]]` 顶层误用 item 专属字段时,有 8 个字段的误用不会被报出来**。
  `--validate` 那条检查靠的是一份**手写常量**,注释写着「`ConfigItem` 增删字段时
  同步维护」—— 而它漏了 `alpha` / `bool_widget` / `disabled_tooltip` / `monospace` /
  `option_values` / `path_filter` / `path_kind` / `secret`。作者把 `secret = true`
  写在 `[[groups]]` 顶层,serde 静默忽略:界面照常打开、掩码没生效、`--validate`
  一个字都不说。这类「加了新字段忘了往清单里补一条」的漏法没有任何机制会报出来。

  清单本身就是两个 struct 字段集合的**差**,所以改成现算:
  `group_misuse_fields()` = `config_item_keys()` − `config_group_keys()`。
  `hidden` / `show_when` 天然不在里面(`ConfigGroup` 自己有这两个字段),比原来那句
  「注意:…故不在此列表」的注释可靠 —— 注释会跟代码脱节,差集不会。

  测试也改成不抄清单:逐个喂 `group_misuse_fields()` 自己算出来的键,以后 `ConfigItem`
  加字段自动跟着覆盖;另有一条对照组钉住 `hidden` / `show_when` / `preset` 这些
  group 自己的字段不被误报。

- **搜索命中落在折叠的分组里时什么都不显示 —— 看起来跟「没搜到」一模一样**。
  过滤的粒度是「顶层字段 + 整组」:组内任一字段命中就让整组照常渲染。但分组若正
  处于折叠态,命中的那条**根本不会被画出来**,用户看到的是一片折叠的组标题;而
  界面上那句「没有匹配的字段」只在真的一个都没命中时出现,反倒让人确信是自己
  记错了 key。搜索正是用来找「不知道在哪」的字段的 —— 这时候把命中藏起来是配置
  工具最不该有的行为。现在过滤条件一变就把命中所在的分组展开。

  **只在条件变化的那一次下发,不是每帧都下发**。每帧下发实现更短,但那样用户在
  搜索期间根本折叠不了分组 —— 折叠动作下一帧就被撤销(`a_manual_collapse_during_
  a_search_sticks` 钉住这条)。展开语义与 `View → 展开全部分组` 一致:会**保持**,
  关掉搜索时不会自己收回去。

  `Cmd/Ctrl+F` 只是打开搜索条(查询词是空串,不过滤任何东西),这条路径**不**触发
  展开 —— 否则一按快捷键就把用户手动折叠的分组全弹开。

  触发条件比快照而不是挂在输入框的 `changed()` 上:`search_query` 有三条改写路径
  (输入框本身、`Cmd/Ctrl+F` 开条、菜单里勾「只看已修改」),挂在其中一条上就会有
  两条漏网。

- **搜索展开了分组,视图却没跟过去 —— 命中的字段在屏幕外,等于只修了一半**。
  上一条把命中所在的分组展开了,但滚动位置没动:命中的字段真被画出来了,只在
  视口外面。用户看到的是一屏与查询词无关的组内字段 —— 和"没搜到"依旧难分辨。
  搜索的**全部意义**就是免去"自己找",展开却不滚动只做了一半。

  现在同一次下发里把第一条命中滚到视野中央。两个实现上的选择:

  - **"第一条命中"按渲染顺序取,不在 `form.rs` 里另算一遍**。渲染自上而下,所以
    第一个走到交付点的命中天然就是第一条 —— 在 `form.rs` 里按 `section_order`
    再算一次是第二份事实源,分组与顶层字段交错时两处会算岔。
  - **交付点放在 `render_item_enabled` 拿到行的 `Response` 之后**,把"要不要滚"
    的判断留给渲染层(它本来就认得 `search_hit`),`form.rs` 只负责在过滤条件变化
    时下发一个标记。跨层走的是 `set_search_hits` 同一套 memory 约定 —— 否则要一行行
    穿过 `render_group` → `render_group_items` 四层签名。

  标记**留到被消费为止**,不是一帧就失效:命中的分组要等下一帧才被
  `force_groups_open` 展开,那一帧字段才第一次被画出来。只活一帧的话,展开与滚动
  永远差一步。取到即清,所以搜索期间手动滚开不会被下一帧拽回去 ——
  `a_manual_scroll_during_a_search_sticks` 钉住这条,与上一条的
  `a_manual_collapse_during_a_search_sticks` 是同一个约束的两面。

- **`--validate` 的类型门控漏了 6 个字段 —— 写在读不到它的类型上一个字都不说**。
  那张表原本有 11 条门控(`alpha` / `secret` / `monospace` / `path_kind` /
  `path_filter` / `option_values` / `options` / `format` / `number_widget` /
  `bool_widget` / `choices_style` …),`min` / `max` / `step` / `multiline_rows` /
  `text_width` / `placeholder` 却一直不在里面。

  实测最坑的是长度限制:`{"type":"string","min":1,"max":9}` —— 作者以为限了长度,
  实际输入框一个字符都不拦,`--validate` 也一个字不说。`min` / `max` / `step` 只被
  `render_number` / `render_integer` 及其 slider / stepper helper 读;同理
  `multiline_rows` 只被 `render_string` 的多行分支读,`text_width` 只在有输入框的
  六条路径(string / color / path / string_list / combo / key_value)读,`placeholder`
  只在其中五条(hex 框不挂 hint)。

  根因与上面那条 group 误用清单同源:**一份要人工同步的清单,加字段时没有机制
  提醒你补一条**。这里补的是双向守卫 —— `type_gated_field_names()` 导出名单,
  测试拿它减 `ConfigItem` 的全部键,剩下的必须逐个出现在 `UNIVERSAL_ITEM_FIELDS`
  (「所有类型都读」的 44 个)里。以后 `ConfigItem` 加字段,不归类就红,两条路
  (门控 / 通用)必须选一条。

## [0.16.0] - 2026-09-21

> 本节新增 `--validate` 的 manifest 校验与配置项 / 分组键名点名、View 菜单的缩放
> 与「展开 / 折叠全部分组」、以及 `motion.transition_ms` / `motion.focus_ms` 从
> 「文档里有、渲染层从没读过」变成真正生效(**MINOR**)。另修掉 30 处缺陷(含
> `groups[].items` 被 `--validate` 整段漏掉、字段放进 `groups` 会改变 `default`、
> 分组 `key` 重名吞字段、`window.x` / `y` 写了不生效、待删 schema 的确认弹窗
> 「取消」失效、`post_save` 日志目录只增不减)。
>
> 既有 schema 无需任何改动。`transition_ms` / `focus_ms` 缺省时**原样保留** egui
> 内置值,老配置观感不变 —— 想瞬切得显式写 `0`。
>
> 一处行为变化值得单独说:`--validate` 的阈值变了。空文件 / 整份文件一个能识别的键
> 都没有,从「静默 `OK`」改成 **error(退出码 1)**;只拼错一部分仍是 warning(退出码 0)。
> CI 里那句 `configen --validate s.json || exit 1` 从此真的会拦下东西。

### Added

- **`--validate` 现在也校验 manifest**。传进去的是 schema 还是 manifest **由文件内容
  决定**(顶层出现 `version` / `schemas` / `lock_edits` 就当 manifest)—— 一个人的
  两个配置文件共用一个入口,不必再记第二个旗标。上一版那句「这是 manifest 不是 schema」
  说得没错,但它等于什么也没检查。

  检查项:`ManifestEntry` 上写了没有的键(早年被删掉的 `icon` 至今留在老 manifest 里,
  serde 默默丢掉,加载一切正常只是少个图标)、`path` 指不到文件(报**解析后的绝对
  路径** —— 相对路径按 manifest 所在目录解析这件事,光看文件内容看不出来)、
  `version` 不是当前格式版本、重复 `id`。

  键名清单同样从 struct 现取(`Manifest::default()` 序列化 = 顶层键,`ManifestEntry`
  空壳序列化 = 条目键),不手抄。

  实测拿它扫 `~/configen/manifest.toml`,立刻报出两条:**第三个条目的 `icon` 没人读**、
  **`schemas[schema_upload-…].path` 指不到文件**(那份 schema 已经不在磁盘上,那一项
  会退回内置示例 schema)。

- **View 菜单新增「放大 / 缩小 / 重置缩放」**。界面缩放一直是 egui 自带的
  (`Options::zoom_with_keyboard` 默认开着,`Cmd/Ctrl` + `+` / `-` / `0` 按下去就有
  反应)—— 但界面上**没有任何地方写着这件事**,小屏或视力受限的用户无从发现。

  动作直接调 `egui::gui_zoom::zoom_in` / `zoom_out`,不自己算 `zoom_factor + 0.1`:
  增量、钳制范围(0.2~5.0)、保留一位小数这些规则 egui 里只有一份实现,自己抄一遍
  就会出现「菜单点两下 ≠ 键盘按两下」这种只在边界上暴露的漂移。快捷键提示也从
  `gui_zoom::kb_shortcuts` 取 —— 显示的就是实际绑定的那个;`zoom_with_keyboard`
  若被关掉,提示就不再画(标着一个按了没反应的快捷键比不标更糟)。

  缩放**不写进 schema**,也不进 output 文件:它属于本机使用环境(屏幕大小、视力),
  不是这份配置的一部分。代价是它只在进程内有效,关掉就没了 —— 这条已写进 README。

- **View 菜单新增「展开全部分组 / 折叠全部分组」**。分组多的时候不必逐个点开。
  走 egui 的 `CollapsingHeader::open(Some(bool))`,做成**一次性命令**:
  `render_active_form` 开头就 `take()` 掉,只影响当帧渲染,不会在下一帧把用户手动
  折叠的分组又弹开(那三条提前 return 的分支也各自消费掉它,所以不需要在别处再配一句清理)。

  只开合当前**看得见**的分组 —— 被搜索/「只看已修改」过滤掉的、以及非 active tab 的
  分组都不受影响。一次点击不该改动用户看不见的东西。

- **`motion.transition_ms` 真正生效了**。这个字段从 v0.2.0 起就在 schema 里,
  README / `style-guide.md` / `architecture.md` / ADR-0003 四处文档都列着它 ——
  但渲染层**从来没读过**,写了等于没写。现在它接到 egui 的 `Style::animation_time`:
  group 折叠、侧边栏与面板收放、滚动条淡入、菜单/提示浮层淡入全部按它走。

  egui 0.35 里 `animation_time` 只有这四个消费点(`collapsing_header` / `panel` /
  `scroll_area` / `area`),**全是容器** —— 正好对上文档承诺的「容器展开 / 折叠 /
  主题切换时长」。

  **「没写」不等于「写了 0」**。egui 内置值是 0.2 s,老 schema 一直吃的是这个值;
  若把 `None` 当成 0,所有既有配置的折叠动画会集体从「有」变「无」。所以
  `MotionConfig::transition_ms_seconds()` 返回 `Option<f32>`:`None` 时**原样保留**
  egui 内置值,想瞬切得**显式**写 `"transition_ms": 0`。

  两条边界:①它落在 ctx 全局 style 上,所以按 **active tab** 生效(多 tab 下全局
  style 只能有一个值);②**不经过 `easing`** —— 走 egui 内置的
  `animate_bool_responsive`,固定 `cubic_out`,`easing` 目前只管 `hover_ms`。

- **`motion.focus_ms` 真正生效了**。和 `transition_ms` 一样,这个字段从 v0.2.0 起
  就在 schema 与四处文档里,但渲染层从没读过。现在它作用于**侧边栏选中行的高亮** ——
  那是 configen 自己 `rect_filled` 画的一处,所以能拿到 0→1 的中间态做插值。

  与 `transition_ms` 的关键差别:`focus_ms_seconds()` 直接返回 `f32`,**不需要
  `Option`**。`transition_ms` 之所以要区分「没写」与「写了 0」,是因为 egui 内置的
  0.2 s 是老 schema 一直在吃的值;而 `focus_ms` 此前从未被消费过,「缺省瞬切」本身
  就是既有观感,不存在需要保留的外部值。

  **只覆盖侧边栏,不覆盖顶部 tab 条**:tab 条用的是 egui 内置 `selectable_label`,
  它的选中态(`Style::interact_selectable`)是瞬切且没有注入口子 —— 想动画就得把整个
  tab 重写成自绘,收益不值得。这条边界写进了 §11.6,免得读者以为它管所有选中态。

- **`--validate` 现在点名配置项 / 分组自己的键名拼错**。`ConfigItem` 六十个键,一份
  schema 里要写好几遍,`lable` / `defualt` 这种拼错是作者最容易碰上的那一类。而 serde
  对认不得的键一律默默忽略:那一项照常渲染,只是少了你写的东西,在 GUI 里完全看不出来
  —— 别处都有兜底(`--validate` 报值不认识、报字段写在错类型上),唯独**键名本身**
  拼错谁都不说话。

  位置标签带上条目自己的 `key` —— 让人去数第 4 个 `[[configs]]` 是没道理的:

  ```
  warning: configs[0] ("server_host").lable 不会被读取 —— 没有这个字段名
  warning: groups[0] ("g1").colapsible 不会被读取 —— 没有这个字段名
  warning: groups[0].items[0] ("b").defualt 不会被读取 —— 没有这个字段名
  ```

  一律 warning(退出码仍 0):丢掉的是那个键,不是那个条目。

  合法键名同样**从 struct 现取**,不手抄第二份。`ConfigItem` 的 `option_values` 要
  单独补回来 —— 它带 `skip_serializing_if`(默认 `None`,TOML 表达不了),序列化结果
  里没有它,而 serde 照样会读(README `string_enum` 一节的正式字段),拿序列化结果
  当准会把用它的高级用法整片误报。补得对不对由守卫钉住:「现取的集合 == `pub` 字段
  − `#[serde(skip)]`」,少补一个立刻变红。

  再往下的窗口 / output / post_save 段内的键仍未扫。

### Fixed

- **`--validate` 对着一个自己完全没看懂的文件说 `OK`**:`ConfigSchema` 每个字段都带
  `#[serde(default)]`,于是**空文件、别人的 TOML、manifest、顶层键全拼错的文档全都
  能「解析成功」**,然后下面每一条字段级检查都不触发 —— 校验器输出 `OK  <路径>`、
  退出码 0.实测(修前):

  ```
  $ configen --validate ~/configen/manifest.toml   # 一个 schema 字段都没有
  OK  /Users/alice/configen/manifest.toml            # exit 0
  $ configen --validate /tmp/empty.toml            # 空文件
  OK  /tmp/empty.toml                              # exit 0
  ```

  对 CI 来说这是最坏的一种绿灯:流水线里那句 `configen --validate s.json || exit 1`
  永远不会拦下任何东西 —— 包括 schema 被清空成 0 字节的那种.

  现在开头的闸门分三种处置:**空文件 / 整份文件一个能识别的键都没有 → error(退出码 1)**;
  **只拼错一部分 → warning(退出码仍 0,文件其余部分照常校验)** —— 那种属于「schema 里
  有一块没生效」,与字符串枚举写错同类,不该让整份文件判死.传进来的若是 manifest,
  由 `--validate` 直接按 manifest 校验(见 `### Added`).

  合法键清单**从 `ConfigSchema` 自己序列化出来的键名现取**,不手抄:手抄一定会抄错 ——
  `section_order` 明明白白是 `ConfigSchema` 的 `pub` 字段,却是 `#[serde(skip)]` 的解析
  产物(作者写了也不生效),照着字段列表抄就会把它当成合法键放过去.现取之后这一条
  顺带被管住了:写 `section_order = [...]` 会被点名.

  同一类软警告在解析路径上也补了一条 `info!`(与 `window.position` / `reload_policy`
  那两条并列):GUI 不跑 `--validate`,日志是它那边唯一的痕迹.

- **README 的 manifest / `ui` 字段表各漏了一条**:`Manifest` 顶层的工作区级覆盖从三个
  变成五个(`font` / `ui` 是后加的),而 README 里那句"这五个字段"当时还写着"这三个",
  小节标题、正文和字段表三处一起停在三个;`ui` 表少了 `hide_tab_bar`,紧接着那句
  "5 个字段独立判断"也跟着一起错。字段在代码里都好好的,只有照着 README 写的人会扑空
  —— 包括那位自己 manifest 里写着 `[ui] hide_tab_bar` 的人。

  新增的守卫 `readme_field_tables_match_the_structs` 把三张表一次管住(manifest 顶层 /
  manifest 条目 / `ui`),**两个方向都查**:struct 有而表里没有(读者以为它不存在)、
  表里有而 struct 没有(照着写不生效)。键名从 struct 现取,不在测试里抄第二遍 ——
  与 §2.6 preset 表那条同源。三处变异(删 `hide_tab_bar` 行 / 删 `font` 行 /
  加一行不存在的键)各自变红,前两处正是这次修掉的原文。

- **post_save 日志目录只增不减,攒了 4228 份**:每条失败命令都会往
  `~/.configen/logs/post_save/` 写一份完整 stderr/stdout,而失败是**会反复发生**的
  (断网、凭据过期、目标主机没起来)—— 一次自动保存就能写一份.README 原先写着
  「无自动清理/轮转;长期使用可手动 `rm -rf …`」,把清理责任推给用户,而用户不会知道
  有这个东西存在.实测那台机器上 4228 份里,绝大多数是 `exit` / `false` / `echo` 打头
  的测试命令产物.

  现在每写一份日志就按 mtime 把目录压回最新 200 份(`POST_SAVE_LOG_LIMIT`),清理动作
  写进日志.只碰本模块写出的文件(名字形如 `<unix秒>_<清洗过的命令>.log`),同目录下
  别的东西一律不动 —— 那是别人放的.**不按文件名排序**:时间戳是秒级的,同一秒里会有
  多份,只能看 mtime.删除失败只记日志,不让清理把"日志已经写好了"变成失败.

  取 200 而不是与内存里错误历史同量级:内存里的 50 条是本次会话的,磁盘上留更多是为了
  「上次启动那次失败」还能翻出来对照.

  顺带修两处**写错的数字**:README 与 `architecture.md` 都写「错误列表最多 20 条」,
  而 `POST_SAVE_ERROR_LIMIT` 从引入那天起(`1c3d60e`)就是 50 —— 没有哪个版本是 20.

- **测试往用户真实的 `~/.configen/logs/post_save/` 里写日志**:`io_test` 里两条用例
  直接调 `with_log_file`,写进用户家目录再自己删掉.除了污染,它还埋了个雷 —— 文件名是
  `<unix秒>_<清洗过的命令>.log`,同一秒里跑到的同名命令指向同一个文件,先跑完的那个
  把文件删了,后跑的那个 `read_to_string` 就扑空(全量 `cargo test` 时偶发红过一次,
  单独重跑 15 次都过).

  路径改成显式参数:`with_log_file_in(dir, err)`,`with_log_file` 退化成"取
  [`log_dir`] 再调它".两条用例改用 `tempdir()`.

- **`format` / `number_widget` / `choices_style` 写在错类型上等于没写,校验器不说话**:
  `format` 与 `number_widget` 只被 `render_number` / `render_integer` 读,`choices_style`
  只被 `render_enum`(string_enum)与 `render_multi_enum` 读 —— 一共六处,写在别的类型上
  没有任何代码会看它.给 `string` 配 `"number_widget": "slider"` 是很自然的误解,而界面
  照原样渲染.

  这和上面那批"字符串值写错"是同一类漏法的两个来源:那批是"值认不得",这批是"字段根本
  不属于这个控件".`TYPE_GATED_FIELDS` 早就存在(注释还写着「加新控件时往这里加一行,
  而不是再加一个循环」),只是收录的都是"多个渲染路径共享一个字段"那一种来源,这三条
  来源不同,就没被想起来.

  没跟着加的两个候选,记在这里免得下次又想起:`min` / `max` / `step` 对非数值类型是
  "渲染上不生效",但 `min > max` 照样让该配置项被丢弃(`validate_item` 不看类型),报
  "会被忽略"就是错的;`pattern` 对所有**值是字符串**的类型都生效(string / string_enum /
  combo / path / date),而"值是字符串"不是 `ConfigType` 能表达的集合.两条都得先有更准
  的判据才谈得上报.

- **字符串枚举写错时静默回退缺省值,`--validate` 一个字都不说**:`preset` 写成
  `"crad"`、`format` 写成 `"byte"`、`output.reload_policy` 写成 `"onchange"` —— 全都
  照常启动,只是长得 / 跑得跟你想的不一样.

  这套"认不得就用缺省值"的解析器本身是**对的**(出错的配置不该阻塞启动),问题在于
  没有任何出口告诉作者他写错了.`--validate` 现在逐个点名,并给出"回退成什么"+ 合法值
  清单,共 13 个字段:`preset` / `emphasis` / `align` / `actions_align` / `width` /
  `divider_style` / `choices_style` / `number_widget` / `format` / `path_kind`(这十个
  逐项,顶层与 `groups[].items` 两层都走 `all_items_with_scope`),以及 schema 顶层的
  `theme` / `spacing_scale` 和 `output.reload_policy`.

  另外补上**分组自己**的 `preset` / `width` —— 这两个字段与配置项共用同一批样式访问器
  (`impl_shared_style_accessors!`),而 `all_items_with_scope` 迭代的是配置项,分组这一层
  原先不在任何检查里.两条都从同一份行定义取,说法与配置项逐字一致.

  四个实现上的取舍:

  - 「认不得」的判据**取自访问器本身**(回退到缺省值了 = 没认),而不是把 `match`
    再抄一遍.于是新加一个别名(`dir` / `combobox` / `save` 这类)不会让校验器开始
    误报,校验器也不用跟着改.唯一必须写死的是"缺省值自己的写法"那一列 ——
    `emphasis: "normal"` 的结果和写错**一模一样**,不列出来就会被报成错的,所以它有
    一条专门的测试逐个串验证.
  - 提示文案里的合法值清单**不参与判定**,并且有一条测试从告警**自己的输出**里把清单
    抠出来再喂回校验器:抄一份清单来对只能证明"清单 vs 抄件"一致,而文案里多列一个
    访问器其实不认的值,等于当场教作者写错.
  - `theme` / `spacing_scale` 直接读字段原文;`output.reload_policy` 只能回 raw 文本上
    扫 —— 它的 `Deserialize` 是**故意宽容**的,连"写错过"的痕迹都不留.原先只服务于
    `window.position` 的扫描函数因此抽成了 `raw_string_at`,两处共用.
  - `theme` 是**全项目唯一逐字符比较**的字符串字段(`"Dark"` 会落在浅色上).行为保持
    不动 —— 改成大小写不敏感会让现存配置换个主题,那该由人决定 —— 但不能再不吭声,
    所以校验器会把它报出来.同理,`reload_policy` 的宽容照旧,只是多一句提示.

  顺带把原先单给 `path_kind` 写的一遍检查并进了这张表:它当时还带着一个"只对 path /
  string_list 生效"的类型过滤,写在这两种类型之外的 `path_kind` 值因此从来没人查过.

- **`--validate` 漏报两处"值被悄悄改掉"**:`output.auto_save_interval_ms` 与
  `action.timeout_ms`。两者都走 `normalize_timeout_ms` 那条语义 —— 越界**重置为默认**,
  而不是夹到上限 —— 但校验器一个字都不说.

  `auto_save_interval_ms` 写 `0` 是最值得说的一档:写它的人多半想表达"别自动保存",
  拿到的却是 150ms,全套设置里最激进的自动保存频率,与意图正好相反.

  两处都归 warning(warning 而非 error:值被改了,不是被丢了),并且都按
  `all_items_with_scope` 走 —— 分组里的 `action.timeout_ms` 同样会报,带上分组定位.
  README 的 `--validate` 覆盖面清单同步补上这两条.

- **二次确认弹窗里的「取消」在多条待删共存时会失效**：点取消关不掉弹窗,下一帧原样
  回来,点几次都一样。

  弹窗对每条待删 schema 各弹一个,渲染前先 `snapshot` 一遍并**记下下标**;用户裁决完
  统一 apply —— 先处理确认,再处理取消。问题出在确认那一步:
  `confirm_remove_schema_from_manifest` 会把自己那条从 `pending_schema_removals` 里
  `retain` 掉,**队列随之缩短**,先前记下的下标就全错位了。

  队列是 `[alpha, beta]` 时确认 `alpha`、取消 `beta`:取消算出的下标是 1,而队列此时
  只剩 `[beta]`,长度 1 —— `if i < len` 判定为假,**什么都没删**。反过来的顺序(取消
  靠前、确认靠后)碰巧是对的,所以只在"确认了靠前那条"时才现形。

  修法是按 id 删。这个函数本来就写好了 —— `cancel_remove_schema_from_manifest` 做的
  正是 `retain(|p| p != id)`,对下标错位天然免疫 —— 只是**从来没有人调用过它**,弹窗
  里另写了一份按下标删的。顺带把「先确认再取消」这段抽成
  `ConfigApp::apply_remove_decisions`,让它能被真正驱动:`render_*` 拿不到 egui 上下文
  就没法在测试里点按钮,而这段顺序恰恰是出过问题的地方。

- **帮助弹窗里没有 `Cmd/Ctrl+C`**。它是 v0.15.0 的头条功能(「焦点不在任何字段里时
  按 `Cmd+C` 复制整份配置」),README 的快捷键表里也有,唯独漏了帮助弹窗 —— 而帮助
  弹窗是快捷键**唯一**的发现入口,不列等于没做。同一次把缩放快捷键也补了进去。

  顺带把「快捷键在哪些地方有说明」这件事钉住:帮助弹窗与 README 两张表各写一份,
  加一个快捷键就得记得改两处,已经漂过一次(README 有、帮助没有)。测试现在直接
  渲染帮助弹窗并断言那两行文字真的画出来了,比在源码里 `contains` 强一层。

- **`--validate` 的覆盖面与它自己文档里写的不一致**。`lint_schema` 的文档注释开头
  就写着它要覆盖「window / output / post_save 静默归一化」—— 提了 `post_save`,
  而代码里只有 window 和 output。于是一份 `"post_save": {"enabled": true,
  "commands": []}` 会被运行时**整段丢掉**(用户在界面上看不到任何保存后行为),
  而 `--validate` 报 OK、退出码 0。

  现在补上。`enabled: false`(明确的"关掉")和 `timeout_ms` 的兜底填默认(属于
  "没写的字段被填上默认值")不报 —— 本文件的口径是只报「用户写的东西被丢掉了」。

  同一批还查掉两处同类盲区:**分组里被丢掉的 action 按钮**和**越界 default**,
  原先都只有顶层那一份循环在报。这次没有再逐条补第三个循环,而是把所有逐项检查
  收进一条 `all_items_with_scope`(它自带"所属分组")—— 这类"一件事在顶层和分组
  各写一遍"的结构会持续产出同样的漏报,收掉之后"两层都覆盖"是结构性的。

- **把字段放进 `groups[].items` 会改变它的 `default`**。越界 default 的归一化
  (`default=100` 配 `min=0,max=10` → 静默 clamp 成 10)只写在顶层 `configs` 的循环里,
  group.items 那边只调了 `validate_actions`。于是**同一份字段定义,放顶层是 10、
  放进分组是 100** —— 而 clamp 的注释写得很清楚,它就是用来「避免渲染期 DragValue
  一直显示越界值」的,分组里那条恰恰一直显示越界值,直到用户手动拖一下才被拉回范围。

  两处改走同一个 `normalize_item`。顺带一提,这类"同一件事在两个地方各写一遍"的
  结构,通常就是下一个同类缺陷的住处。

- **`configen --validate` 对上面这种越界 default 完全没意见**。`lint_schema` 的注释
  写着「覆盖面要跟 `parse_schema_with_warnings` 的校验清单保持同步」,但 clamp
  一直在清单外 —— 文件里写着 `default: 100`,校验器报 OK 退出 0,界面上显示 10。
  现在顶层和分组两层都报(DragValue 会显示越界值这件事,只有作者能修)。

  归 warning 不归 error:值是被改了而不是被丢了,与 `repaint_interval_ms` / `window`
  的越界同一档。

- **`window.x` / `window.y` 完全失效 —— 写了等于没写**。这两个字段从 ADR-0005 落地
  起就写着"仅在 `position` 为 `null` 时生效",但那个前提**永远不成立**:
  `WindowConfig` 结构体上挂着 `#[serde(default)]`,缺字段时取的是
  `WindowConfig::default()`(其中 `position = Some(Center)`),而 `validate_window`
  里 position 优先于坐标 —— 于是**只要不写 `position`,`x` / `y` 当场被丢掉**。
  真要在 schema 里用坐标,反而得先显式写一句 `"position": null` 才谈得上"不写
  position",没人猜得到。

  现在给 `position` 单独挂一个字段级 `#[serde(default)]`(取 `Option::default`,
  也就是 `None`),把"没写"和"写了 center"区分开。Center 兜底仍由
  `validate_window` 负责,只是挪到了它该在的位置。测试那边有一条
  `serde_missing_fields_fall_back_to_defaults` 原本断言的就是 `Some(Center)` ——
  它把 bug 钉成了契约,已按正确语义改写。

  顺带收口"只给半边坐标":原先只写 `x = 100` 会产出
  `position: None, x: Some(100), y: None` 这种**没有任何消费者能用**的中间态 ——
  `main.rs` 要 `(Some, Some)` 才发 `with_position`,preset 路径又要求 `position`
  是 `Some`,两边都不接,窗口位置彻底听凭系统,而文档写的缺省是 center。现在坐标
  模式要求成对,缺一半就整段回退 center。

  一并修掉 `configen --validate` 在这上面的错报:只要写了 `x` / `y` 就必报
  「window 有越界值,运行时会回退默认」,而坐标本身完全合法 —— 那句文案会把用户
  引去查一个不存在的越界。现在按**逐字段**比对判越界,坐标相关的两种写法冲突
  (position + x/y、只给半边)各给各的准确文案。

- **两个分组用了同一个 `key` 时,后一个连同它的全部字段被静默丢弃**。解析期是
  `groups.retain(|g| seen.insert(g.key.clone()))` —— 整组消失,而且**不产生任何
  告警**(只有一行写进日志文件的 `info!`,用户在界面上什么都看不到)。复制一个
  group 改 label 和 items 却忘了改 key 是很容易踩的,代价是界面上凭空少一整块
  字段且无迹可寻;`--validate` 当时也报 OK、退出码 0,CI 里同样发现不了。

  现在改成**改名保住内容**(`net` → `net-2`,与 manifest 重复 id 用的是同一个
  `unique_suffixed` 函数,不是照抄一份),并弹窗告知改了哪个。改名不会打断引用:
  顶层 items 的 `group` 字段按 `.find(|g| g.key == *key)` 解析,命中的仍是重名组
  里的第一个(与原先丢弃时一致);组内 items 嵌在 group 里,不靠 key 引用。

  这类告警属于「加载**成功之后**的修正」,所以弹窗文案**不能**沿用其余几种的
  「已使用内置默认 schema 继续运行」—— schema 照常生效,一个字段都没少,那句话会
  把用户引去查一个不存在的问题(和 0.15.0 里 manifest 重复 id 那次是同一个坑)。
  另外,分组改名只发生在内存里(schema 是只读的,不像 manifest 会写回),所以这条
  提示每次启动都会出现,直到作者把 schema 改对。

  **`--validate` 现在把分组 key 重复判为 error(退出码 1)**,这可能影响已有的
  CI 门禁 —— 但那份 schema 本来就是错的,只是以前没人告诉作者。

- **label 相同的两个分组会共用一份折叠状态**。egui 的 `CollapsingHeader::new(text)`
  是**从标题文本**算出 Id 的(它自己的文档就写着 "you need to provide a unique id
  source with `Self::id_salt`"),而 `render_group` 一直没给 `id_salt`。于是手写
  schema 里出现两个同名分组时:

  - 折叠其中一个,另一个跟着动;
  - 后一组的 `default_open` 会被前一组**覆盖** —— 写了 `"default_open": false`
    的那组照样是展开的。

  改用 schema 里必然唯一的 `group.key` 作盐。分组名重复本身没什么问题(`key` 才是
  标识),所以修的是 Id,不是加一条"分组不能重名"的校验。

- **切换 tab 时会沿用上一个 tab 的滚动位置**。中央配置项区的 `ScrollArea` 没有
  指定 `id_salt`,于是用了 egui 的缺省盐 —— 那是个常量,**只由父 `Ui` 决定**,而
  中央面板对所有 tab 恰好是同一个父 `Ui`。结果所有 tab 共用一个滚动偏移槽:从长
  schema 滚到一半切到隔壁,隔壁也停在半截;在那个 tab 里滚一下,再切回来原来的
  位置又没了。

  现在按 session id 分盐(`("configen_form_scroll", session_id)`),语义从「所有
  tab 共用一个偏移」变成「每个 tab 记住自己的位置」:新 tab 从顶部开始,切回去
  恢复原位。单 schema(legacy)模式行为不变 —— 只有一个 session,本来就无从串台。

  顺带记一笔 egui 0.35 的坑,写测试时踩到了:`ScrollArea` 拿到盐后**先**包一层
  `IdSalt::new`,而 `Id::with` 内部**又**包一层,是**双层哈希**。所以
  `ui.make_persistent_id("scroll_area")` 与真正「无盐 `ScrollArea`」的 Id
  **不相等**,差的就是外面那层。测试里的 `form_scroll_id` 就是照抄这个包裹,
  注释写明了原因。

- **`preset` 的数量和参数在样式手册里各写着四份不同的数**。`docs/style-guide.md`
  §2.6 那张表还停在 `accented` 落地之前 —— 表里 5 个预设,表头写着「支持 5 个」,
  而同文档 §17 写「7 种」、§18 的字段参考写「8 种」、§9.4 的标题写「9 种」。实际是 9 个.

  **同一份数字被抄了两遍,就一定有一份是旧的。** §17 逐列抄过一遍 §2.6
  (`background` / `border` / `radius` / `padding` / `margin`),`ghost` 在 preset 视觉
  优化里从 `[0, 0, 0, 0]` / `[1, 1]` 改成了 `[2, 4, 2, 4]` / `[0, 0]` —— §2.6 改了,
  §17 没改,此后一直挂着一个错的 `ghost`。§31 也把 `accented` 的参数重抄了一遍
  (当时是对的,但同样只等下一次改动就会变旧)。

  现在数字只在 §2.6 出现一次:§17 只留「各自适合用在哪」这一列,§31 改成指回 §2.6,
  两张表都不再抄数值。§2.6 补齐到 9 行并标注「数字以代码为准」。

  同时 `PresetKind::ALL` 成为「有哪些预设」的唯一清单 —— 在这之前这件事被抄了至少
  四份(解析 match、`as_str`、字符串往返测试的表、§2.6),`accented` 落地时前两份跟上了、
  后两份没有。往返测试改成遍历 `ALL` 并加反向检查(`ALL.contains(&parsed)`),
  新增预设只改一处.

- **样式手册 9 处子标题编号错位,并因此重号**。`### N.M` 里的 `N` 是章节位置的第二份
  拷贝 —— 章节被插入或重排时正文挪对了、标题里的数字没挪:`## 16` 底下挂着 `### 8.1`,
  `## 19` 挂 `### 11.x`,`## 21` 挂 `### 13.x`,`## 22` 挂 `### 14.x`,`## 27` 挂
  `### 19.x`,`## 28` 挂 `### 20.x`,`## 32` 挂 `### 24.x`,`## 33` 挂 `### 25.x`,
  `## 34` 挂 `### 26.x`。

  危害不只是"看着别扭":重号之后 `§11.1` 在本文档里指向**两个不同的小节**(§11 的
  「字段定义」与 §19 的「`min` / `max` / `step`」),正文里那几处 `§11.4` 交叉引用
  随之失去唯一性。现已全部改回所属章节的编号。

- **另外三处同类的陈旧断言**:

  - §5.6 写「3 种 `divider_style`」,而 `DividerStyleKind` 有 5 个变体
    (`solid` / `dashed` / `thick` / `double` / `dotted`,§18 的字段表里列的是对的)。
  - `examples/schema.style-gallery.toml` 自己的头注释停在「7 种 preset」,还漏了
    `pill` / `outlined` 两个名字 —— 文件里其实早就有 9 种,只是注释没人管。
  - §5.6 的「(配套 JSON 版)」承诺了一个 `examples/schema.style-gallery.json`。该文件
    **从来没存在过**(`git log --diff-filter=D` 查无删除记录),这句从 §5.6 写下那天
    起就是空的。已删掉这句 —— 与其为一句没人看的括注补一份四百行 JSON,不如把话说准。

- **`examples/manifest.example.toml` 还在文档化 `icon` 字段**。`ManifestEntry::icon`
  在 0.15.0 已被删除(那个字段从落地第一天起就没有任何生产代码读它),文件名、
  路径、注释三处都清过了,唯独这份示例顶部的字段清单漏了一行 —— 读者照着它写
  `icon = "./tab.svg"`,解析器会当未知字段静默忽略,什么都不会发生。

- **两份 manifest 示例号称「完全等价」,实际已经不等价**。`manifest.example.toml`
  加了 `[ui]` 块(6 个开关)之后,JSON 版没有跟上 —— 于是两者解析出的 `Manifest`
  一个 `ui: Some(...)`、一个 `ui: None`。

  两份文件摆在一起就是为了让人对照 TOML ↔ JSON 的写法,一旦不等价,照着对照学的
  人先被坑。现已补齐 JSON 侧的 `ui` 块,并把「完全等价」这句话从纯承诺变成**机器校的**。

- **`window.position` 写错时一声不吭,而且提示会说反**。字段反序列化走
  `WindowPositionPreset::from_str_compat`,认不出的串返回 `None` —— 于是「写错了」和
  「压根没写」在类型上**长得一模一样**,`--validate` 拿到的 `WindowConfig` 里
  `position` 就是 `None`,自然报不出问题.

  两个后果:作者写 `"top_right"`(合法值是 `topright`)时窗口默默居中;要是同时还写了
  `x` / `y`,`position: None` 反倒**激活了坐标模式** —— `--validate` 这时报的是
  「以 position 为准,`x`/`y` 会被忽略」,与实际发生的**正好相反**.

  新增 `schema::find_unknown_window_position`:只能在 raw 文本上扫,因为解析后的类型
  已经分不出这两种情况.同一件事两个消费者(启动期 `info!`、`--validate` 报出原文 +
  合法值清单),实现只有一处 —— 和 `find_group_field_misuse` 同款.ADR-0004 里
  「`WindowPositionPreset::ALL` …本 PR 暂不消费,后续可以加 `info!` 提示」那句 TODO
  至此兑现.

- **`--validate` 的 `window` 越界告警不说是哪个字段**。原来只有一句
  「window 有越界值,运行时会回退默认」—— `window` 有 8 个字段,等于没说:作者知道
  有东西被改了,但不知道是哪个、改成了什么.现在逐字段点名并给出新值,例如
  `width: 10 → 560; min_height: 9999 → 150; x: -5 → 未设置`.

- **`examples/schema.example.toml` 的注释把 `position` 取值写错了 4 个**。注释里写的是
  `top_left` / `bottom_left` / `top_right` / `bottom_right`(带下划线),而解析器只认
  无缝的 `topleft` / `bottomleft` / `topright` / `bottomright` —— 而**紧挨着的下一行**
  `position = "topright"` 用的就是对的写法.照着注释抄的人拿到的是静默居中.

- **README 里两处关于 `position` 的说法不准**:字段表写「不识别静默回退 `center`」,
  漏掉了"若 `x`/`y` 也在则改用坐标"这一半;「预设位置与屏幕坐标怎么选」标题下写
  「两个都写 → 以 `position` 为准」,没说这只在 `position` 写对时成立.

- **README 功能列表里 `preset` 只列了 5 个**(card / flat / underlined / bordered /
  minimal),漏掉 ghost / pill / outlined / accented —— 和样式手册那四处是同一批漏的.

- **ADR 编号从 `0003` 直接跳到 `0005`**。目录里从来没有 `0004`,`git log --all
  --diff-filter=A -- 'docs/decisions/0004*'` 也查不到它存在过 —— 写标题时数错了.
  索引自己的写作约定却写着「NNNN 四位自增」,而缺号对读者只有一个含义:**我是不是
  少了个文件?** 已把 `0005-window-extensions.md` 改为 `0004-window-extensions.md`,
  同步索引 / README / `src/schema/mod.rs` / CHANGELOG 四处引用.

- **`docs/decisions/README.md` 里示范相对路径写法的那句,自己的链接是死的**:
  `[ADR 0001](./0001-...)` 里那个 `...` 从写下那天起就指不到任何文件.换成真实的
  文件名 —— 讲链接规范的例句自己 404,比没有例句更糟.

- **`CHANGELOG.md` 里四处指不到东西的链接**。`0.5.0` 那节的三份「新增示例」
  (`spacing-demo` / `motion-demo` / `window-features`)在 `b2d3e60` 把 `examples/`
  从 18 份精简到 7 份时已经并入别处 —— 那次提交同步了 README / style-guide /
  development / CHANGELOG 的 `[Unreleased]` 段,唯独没回头看历史版本段.现已去掉死链,
  并注明各自并到了哪里.

- **样式画廊第 13 组整组建在一个不存在的字段上**。三个 item 各写了一行
  `border_sides = "all" / "bottom" / "none"`,而 `ConfigItem` 根本没有这个键 ——
  serde 对认不得的键一律默默丢掉,三项全部退回 `preset = "card"` 的默认(四边都画),
  渲染出来一模一样。组标题却写着「border_sides 3 种边框策略:All / Bottom / None」,
  照抄的人只会以为是自己没看出差别。

  它压根不是输入,是 `preset` **解析出来的结果**(`ItemResolvedStyle::border_sides`)。
  改成用 preset 表达:card(四边)/ underlined(只画底边)/ flat(不画),并写明
  `border_color` / `border_width` 仍可覆盖,但「画在哪几条边」由 preset 决定。

  是同一轮新加的 item/group 键名检查回头扫仓库自己的示例时点出来的(见 `### Added`)。
  示例是别人照着抄的模板,这种「照抄就白写」的字段必须在这一层拦住。

> **为什么这条线索值得连着修几轮**:这些缺陷全是同一个形状 —— **同一份事实写在两处,
> 改的时候只改了一处**.`preset` 的数量写了六遍(5 / 7 / 8 / 9 各一处)、
> `window.position` 的取值注释和它下面那行代码打架、ADR 编号是章节位置的第二份拷贝、
> 文档链接是文件路径的第二份拷贝.每一次都没有任何机制会报出来,因为两边各自都"合法".
>
> 所以修法统一是:**只留一个事实源,其余位置要么现算、要么只检查"有没有"**,并用
> 七条守卫把这件事钉住(见下).

### 测试

- **`tests/io_test.rs`**:日志保留策略五条 —— 指定目录写日志(不再碰用户家目录)、目录
  不存在时现建、按 mtime 留最新且不碰别人的文件、没超上限时一份不删、目录不存在时
  返回 0 而不是报错;另加一条走完整路径的 `writing_a_log_enforces_the_retention_limit`
  (先铺满上限再写一份,断言总数被压回上限且刚写的那份还在).
  变异验证:关掉清理调用 / 改成按文件名排序 / 不再过滤"是不是本模块的文件",各自变红;
  把"低于上限直接返回"那个短路去掉是**等价改动**(后面的 `skip(keep)` 本来就不会删),
  不算漏网.

- **`tests/docs_sync_test.rs`** 新增 `error_history_limit_in_docs_matches_the_code`
  —— 提到错误列表 / 失败命令的行,行上的数字必须等于 `POST_SAVE_ERROR_LIMIT`.
  变异验证:把 README 与 `architecture.md` 各自改回 20,两次都变红.

- **`tests/cli_test.rs`**:`lint_reports_number_and_enum_widget_fields_on_wrong_types`
  —— 三个字段各自对着"不生效的 type"逐个要报、对着"生效的 type"逐个不能报.
  变异验证:三行分别改坏(把 `number` 从生效清单里去掉 / 整行不再匹配),对应断言变红.

- **`tests/cli_test.rs` + `src/schema/parse.rs`**:字符串枚举那一类十一条 —— 写错的
  逐个都要报、文案里列的每个合法值都要零告警、缺省值自己的写法不算写错、分组内的
  配置项同样要报、**分组自己的** `preset` / `width` 也要报、`theme` 连大小写不符一并
  报、`reload_policy` 两种格式都报、扫描函数对「没写 / `null` / 空串 / raw 本身不合法」
  一律不出声.

  其中两条刻意**不抄任何清单**:

  - 合法值清单由告警**自己的输出**反解出来再喂回校验器 —— 抄一份清单来对只能证明
    "清单 vs 抄件"一致,而两张表会各漏各的.
  - `ReloadPolicy::NAMES` 要求每个名字经 serde 往返仍是它自己,把清单钉在
    `Deserialize` / `Serialize` 两侧.

  变异验证:关掉某行的判据 / 往文案里多塞一个 `"radios"` 或 `"spinbox"` / 清空缺省值
  豁免列 / `theme` 改成不比对大小写 / 让扫描函数直接返回 `None` / 关掉
  `spacing_scale` 的判据 / 让分组那条检查直接返回空,每次改动都让对应那条变红.
  值得一提的是"往文案里塞假值"第一次跑出来是**绿的** —— 那时那条守卫只拿测试里抄的
  清单去比对,正是这一下暴露了它有等于没有,才补上从告警输出反解清单的那条.
  分组那条也一样:第一版只验了"写错要报",`width` 的缺省值豁免列清空它照样绿,
  补上"分组上写 `fill` / `none` 也不该报"才真正盖住.

- **`tests/docs_sync_test.rs`**:七条守卫,把文档里那些"第二份拷贝"钉到唯一事实源上。

  - `preset_table_matches_the_code` —— §2.6 的表对着 `ItemResolvedStyle::from_preset`:

    - **清单双向**:代码里有而表里没有(新增预设忘了写文档 —— `accented` 就是这样),
      表里有而代码不认识(未知字符串会被静默忽略,读者照着写只会白费劲)。
    - **数值**:`radius` / `padding` / `margin` 的期望值**从 `from_preset` 现算**,
      不把数字在测试里再抄一遍。报错时同时打印文档原文和代码值。
    - **检查限定在 §2.6 章节内**,不能退化成「全文搜一遍 `"accented"`」:漏掉的那几个
      预设各自在 §17 / §31 有专节,全文搜照样命中 —— 那样写出来的守卫对着本次的缺陷是绿的。

  - `subsections_are_numbered_after_their_section` —— 每个 `### N.M` 必须挂在
    `## N.` 底下,且全文不重号。不写死任何行号,对后续所有编辑都有效。

  - `gallery_demonstrates_every_preset` —— §5.6 说画廊覆盖 9 种 preset,那就对着
    **画廊文件**验,而不是对着那句话验:文字写没写对是审校的事,文件里有没有才是读者
    照着敲时会不会扑空的事。

  - `manifest_examples_are_equivalent_and_point_at_real_files` —— 两份 manifest 示例
    解析成同一个 `Manifest`,且各自引用的 schema 文件都真的在。`path` 两条分别查,
    因为"两份都指错同一个文件"正是整体比对盖不住的方向.

  - `preset_counts_in_user_docs_match_the_code` —— 面向用户的文档里,凡提到 `preset`
    的行,行上的数量必须等于 `PresetKind::ALL.len()`。与其逐个盯住那六处报数的地方,
    不如把所有"报数"一次管住。判据刻意定得粗:想在一句话里提"其中三种"会被误伤,
    那时请改写成不带数字的说法 —— **不给这条开后门,开了后门错的那几处也会溜走**。
    `CHANGELOG.md` 不在扫描范围内:它记的是每个版本当时的样子,改它等于篡改历史。

  - `adr_numbers_are_contiguous_and_indexed` —— 编号从 `0001` 连续排下来,且每份都在
    索引里。缺号的害处不在"不好看":ADR 靠编号被引用,看到 `0003` 后面跳到 `0005`,
    读者只会想「我是不是少个文件?」,而这个疑问没有任何地方能解答。

  - `local_doc_links_resolve` —— 所有 `.md` 里的本地相对链接都要指得到东西。
    这条**上线当天就抓到了一个我漏掉的**:把 ADR 0005 改名成 0004 之后,CHANGELOG 里
    还有一处指向旧文件名的链接 —— 我先前的 `grep -rn '0005' docs/ README.md src/`
    根本没扫 CHANGELOG。手工查漏和机器查漏的差距,就体现在这一次。

  七条都做了变异验证:`ghost` 的 padding 改成 `[3, 4, 3, 4]` / 从 §2.6 删掉 `accented`
  行 / `### 16.1` 改回 `### 8.1` / 同章内造一个重号 / 画廊里删掉 `preset = "pill"` /
  JSON 侧删掉 `ui` 块 / 两份都指向不存在的 schema / README 的 `preset` 数量改回 5 种 /
  §9.4 标题改回 8 种 / 把一个 ADR 改成 `0006` 造出缺号 / CHANGELOG 链接改指
  `0009-…`,十一次改动各自让对应那条变红。

- **`tests/multi_session_test.rs`**:`cancelling_one_removal_while_confirming_another_still_dequeues`
  —— 见下面的取消 bug.按**快照下标**删除的那版写法在队列缩短后会算错,这条测试把
  两种顺序(确认靠前 / 取消靠前)都钉住。

- **`tests/cli_test.rs`**:`validate_names_every_normalizer_the_parse_path_runs`
  —— 从 `src/schema/parse.rs` 里提取所有 `validate_*` / `normalize_*` 调用,要求名字
  在 `src/cli.rs` 里也出现.`lint_schema` 的文档注释早就写着"覆盖面要跟解析路径逐条
  对齐",而它**漂过一次**:`post_save` 被漏掉,解析时照跑、`--validate` 一个字不查 ——
  两边各自都自洽,只有把两份清单摆在一起才看得出来.

  唯一例外是 `normalize_item`(它自己只做 `validate_item` + `validate_actions` +
  默认值收口,三件事在 `cli.rs` 里各有检查),理由写在测试里的 `COMPOSITES` 常量上.

  变异验证:把 `validate_post_save` 在 `cli.rs` 里改成别名(模型"这条检查消失了")→ 变红;
  清空 `COMPOSITES` → 也变红,证明那个例外是承重的、不是摆设.

  **字段级的同类守卫试过,放弃了**:想按函数体里有没有 `to_ascii_lowercase` 认出所有
  会静默回退的字符串枚举访问器,实测提取到 11 个,3 个是噪音
  (`as_str` / `motion_config` / `path_filter_exts`),还漏掉两个宏生成的
  (`preset_kind` / `width_strategy`)—— 补一张例外表加一张补充表,就是把这轮要消灭的
  "同一份事实写两份"原样搬进测试里,还得跟着改名走.字段级继续靠逐个字段的行为测试兜.

- **`tests/cli_test.rs`**:「这文件到底是不是 schema」那一组五条 ——
  空 / 只剩注释 / `{}` / 别人的 TOML / 别人的 JSON / 顶层键全拼错(TOML + JSON 各一份)
  都必须报 error;manifest(TOML + JSON)要点名"这是 manifest",同时用
  `title` + `theme` + `repaint_interval_ms` 做对照组(这些键 manifest 和 schema 都有,
  不能算数,否则每份普通 schema 都会被误判);部分拼错报 warning **且后面的检查照跑**
  (同一条测试里放一个 `align = "centre"`,少了任何一半都变红);`section_order` 写了
  要被点名;示例文件里用到的顶层键必须**一个都不算未知**(反向守卫:清单从 struct 现取,
  哪天序列化结果和反序列化接受的键名对不上,普通 schema 会成片变成"未知键").

  五处变异验证:去掉空文件提前返回 / 全未知也不报 error / 报完顶层键就收工 /
  已知键里塞进 `section_order` / 已知键里漏掉 `output`,对应那条各自变红.
  (原先还有一处"去掉 manifest 识别"—— 那一段已经换成 `lint_file` 分派,见下.)

- **`tests/cli_test.rs`**:manifest 那一组六条 —— `lint_schema` 被直接喂 manifest 时
  落到"顶层键一个都不会被读取"上(不再单独写"这不是 schema",两句话说的是同一件事);
  `lint_file` 按内容分派(干净的 manifest 零告警,同时钉住相对路径按 **manifest 所在
  目录**解析);条目上的 `icon` / `icno` 被点名到 `schemas[N].键`;`path` 指不到文件;
  `version` 不符与重复 `id`;随仓库发的两份 manifest 示例零告警(反向守卫:判据抄错的
  话,最先炸的就是这两份"确定正确"的文件).

  七处变异验证:去掉条目未知键检查 / 去掉 path 存在性检查 / 去掉版本检查 / 去掉重复 id
  检查 / `lint_file` 全走 schema / 相对路径改成按 CWD 解析 / 条目键清单抄成 schema 的,
  对应那条各自变红.

- **`tests/docs_sync_test.rs`** 新增 `readme_field_tables_match_the_structs` ——
  README 的三张字段表(manifest 顶层 / manifest 条目 / `ui`)与 struct 双向比对,
  键名从 struct 现取.三处变异(删 `hide_tab_bar` 行 / 删 `font` 行 / 加一行不存在的键)
  各自变红,前两处正是这次修掉的原文.

- **`tests/cli_test.rs`**:`derived_key_sets_cover_every_deserializable_field`
  —— 「键名从序列化结果现取」这个手法的安全网.现取的键集合必须等于「struct 的 `pub`
  字段 − `#[serde(skip)]` 的字段」,四个 struct 各查一遍(源码扫描,不抄清单).

  它是被一个**真实的坑**逼出来的:`ConfigItem` 的 `option_values`(README 里
  `string_enum` 一节的正式字段)带着 `skip_serializing_if = "Option::is_none"`,
  实测 `to_value(ConfigItem::default())` 出来的 59 个键里**没有它** —— 也就是说,
  把"现取键名"这套照搬到 item 级,写 `option_values` 的人会被报"未知键",而那是
  最难排查的一种误报(文件没错,错的是校验器的清单).所以 item 级至今只到顶层,
  理由写进了 `schema_top_level_keys` 的文档注释.

  **这条守卫的第一版是错的,靠变异测试才发现**:判断 `#[serde(skip)]` 时写的是
  `contains("skip")`,而 `skip_serializing_if` 里也有 "skip" —— 于是它把这两种属性
  当成了同一回事,而它们的后果正好相反(前者是真不读,后者会让字段从现取的集合里
  消失).改成按逗号切分、逐项比 `== "skip"` 之后,三处变异(ConfigSchema / Manifest
  的 `title` 各加一个 `skip_serializing_if`、`section_order` 去掉 `#[serde(skip)]`)
  才都变红.

### Removed

- **三个从来没人调用的 `pub fn`**。它们都不是"留给将来的 API",而是**文档注释描述了一个
  并不存在的调用方**:

  - `OutputWriteError::is_unsupported_type` —— 注释写「供调用方和测试稳定分类」,
    但调用方和测试一个都没有(变体本身在 `toml_output.rs` 里被构造 9 次,用得很足,
    只有这个判定函数没人用)。
  - `io::load_schema` —— 注释写「该便捷接口忽略 UI 告警信息」,而忽略告警的调用方不存在.
  - `app::notifications::show_toast_with_bg` —— 带自定义背景色的 toast.背景色那条路
    实际走的是 `SchemaSession::pending_toast.background`,这个包装没人经过.

  删掉而非保留,理由和 0.15.0 删 `ManifestEntry::icon` 一样:没人读的 `pub` 面在 lib crate
  里**连编译器都不会提醒**,只会一直挂在那儿,还带着一句看起来像回事的说明.它们各自
  只有 3~4 行,真需要时加回来比留着便宜.

  > 如果仓库外的嵌入方在用这三个函数,这里先说明一下:本仓不发布,判断依据只有仓内
  > 调用点.要恢复的话,三个函数体都还在 git 历史里.

## [0.15.0] - 2026-09-20

> 本节新增 `Cmd/Ctrl+C` 复制整份配置、搜索命中字段的下划线提示、`disabled_tooltip`
> 锁定说明(**MINOR**)。另修掉 10 处缺陷(含 manifest 重复 `id`、相对 schema 路径
> 按 CWD 解析、顶层 `disabled` 静默失效),并移除从未被任何生产代码读取的
> `ManifestEntry::icon` 字段。既有 schema 无需任何改动。

### Removed

- **`ManifestEntry::icon` 字段**。它从 manifest 功能落地的第一天(2026-07-17)就在,
  被反序列化、被序列化、被 round-trip 测试比对 —— 但**没有任何一行生产代码读它**,
  侧边栏从来没有渲染过图标。示例里写的 `icon = "./icons/actions.svg"` 指向的
  `examples/icons/` 目录更是从来不存在。

  删掉而不是补实现,是因为渲染它要给 `egui_extras` 开 `svg` / `image` feature,
  把 `resvg` + `image` 整条依赖链拉进来 —— 为一个侧边栏图标付这个代价,和
  Cargo.toml 里「只保留影响依赖选择的必要说明」的取向相反。

  读取兼容:`ManifestEntry` 没有 `deny_unknown_fields`,老 manifest 里残留的
  `"icon": ...` 行照常解析,只是下次写回时不再输出。`manifest_ignores_the_removed_icon_field`
  钉住这一点。

### Fixed

- **`save_mode = "auto"` 时,每次启动都会把已存在的 output 文件原样重写一遍**。
  `new_with_state` 里 `dirty_at_start` 的本意写得很清楚 ——「让用户**第一次**运行就有
  一个初始文件可看」—— 但判定条件只有「非内置 schema + auto 模式」,**没判 output
  是否已存在**,于是它每次启动都成立。

  后果是用户什么都没改,文件 mtime 却动了:watch 这个文件的下游工具(构建脚本、
  另一个进程)会被无谓唤醒,版本控制里也会出现空 diff。这次是给用户的真实配置
  (`~/Library/Application Support/ExampleApp/config.json`,auto + 100ms 间隔)做视觉验收时
  发现的 —— 零交互启动,10 秒内文件 mtime 就变了。

  现在 `dirty_at_start` 追加 `output_path` 不存在这一条。**首次运行生成初始文件的行为
  不变**;已存在的文件要等用户真的改了东西才写。

  代价:如果你改了 schema 新增字段,然后只启动不编辑,新字段的默认值不会立刻落到
  output 文件里(界面上照常显示)。改任何一个字段会触发整份 state 的写入,新字段随之落盘。

- **manifest 里重复的 `id` 会让后面的条目永远打不开**。session 是按 `id` 索引的,
  而侧边栏会列出 manifest 里**每一条** entry —— 于是两个条目共用一个 `id` 时:

  - 两行都能看到、都显示为选中(session 与高亮都按 `id` 认)
  - 点后一行只会命中最先出现的那个 session,拿到的是另一份 schema 的内容

  手写 manifest 复制粘贴一个条目改内容时很容易撞上,而且全程没有任何提示。现在加载期
  会把后出现的重命名成 `id-2` / `id-3` …,编号规则与 UI 里 `+` 新增走的 `unique_id`
  一致,并弹窗告知改了哪个、还剩几处;`name` / `path` 一律不动。改名结果在下次写回
  manifest 时落盘。

  顺带把 manifest 告警弹窗按致命与否分档:原先无论哪种都写死「manifest 加载失败 /
  已回退到单 schema 模式」,套在重复 `id` 上会把用户引去查一个根本不存在的问题
  —— 这种告警下 manifest 其实照常生效。新增 `ManifestError::is_fatal()` 区分。

- **manifest 里的相对 schema 路径按进程 CWD 解析,而不是 manifest 所在目录**。
  `manifest.example.toml` 的注释写着「`./` 表示 examples/ 目录」,但实现只对
  `entry.path` 做了 `~` 展开,相对路径原样交给 `load_schema_for`,于是落到启动时的
  CWD 上。

  后果不是「报错」而是**静默走错**:`CONFIGEN_MANIFEST=~/proj/manifest.toml configen`
  从 `$HOME` 启动时,`path = "./a.toml"` 会去找 `$HOME/a.toml`;读不到就按 4 级回退
  拿到**内置示例 schema**,用户以为在编辑自己的配置,实际在编辑内置示例 —— 而内置
  schema 自带 output 路径,首次写盘会把内置示例的内容写到那个文件上。

  现在 `SchemaSession::from_manifest_entry` 接受 manifest 所在目录,相对路径按它解析;
  legacy 启动、manifest 启动、点侧栏新开 tab 三条路径都传了基准目录。绝对路径与
  `~/` 开头的行为不变。

  发现方式:搭了个多 schema 的临时工作区做视觉验收,从仓库目录启动时日志直接报
  「读取 ./a.toml 失败」,而在 manifest 目录内启动一切正常 —— 两边一对比就定位了。

- **`scenario-gallery` 里两个整数字段的 `format` 与 label 对不上**。都配了
  `format = "percentage"`,但 label 说的是数量:

  - 「并发任务数」显示成「= 4%」—— 并发数不是百分比。改成「并发使用率」,
    description 同步改成「占最大并发数的百分比」。
  - 「工作线程数」同样显示「= 4%」,而它的 description 写着「默认 = CPU 核数」,
    本身就是数量语义,硬改成百分比描述只会自相矛盾 —— 这个去掉了 `format`。
    percentage 的演示已由「主音量」「并发使用率」和 style-gallery 的 `fmt.percentage`
    覆盖,不缺这一处。

  和 `cache_size_mb` 那条是同一类毛病:为了演示某个 format 硬套在语义不符的字段上。
  这条是**视觉验收时看到「并发任务数 = 4%」才发现的** —— 光读 schema 不觉得有问题,
  渲染出来才扎眼。

- **`examples/schema.example.{toml,json}` 里 `cache_size_mb` 自相矛盾**。这个字段演示
  `format = "bytes"`(整数按二进制字节数格式化),但给的是 `default = 64` 配 label
  「缓存大小(**MB**)」和 description「建议 32-256 **MB**」—— 界面上于是显示成
  「缓存大小(MB) [64] **= 64 B**」,看着像单位换算坏了,实际是 64 字节被如实格式化。
  现在 `default = 67108864`(64 MiB),显示成「= 64 MB」,才演示出 `bytes` 格式该有的
  效果;label 里写死的 `(MB)` 也去掉了。

  `key` 保留 `cache_size_mb` 没动:它被 6 个文件十几处引用(含两个回归测试),改名波及
  面远大于这次要修的「显示不自洽」。代价是 key 名与值的语义仍有出入,但那不影响用户
  看到的东西。

  跑默认 schema 的话,`example-output.toml` 里的旧值 `cache_size_mb = 64` 会显示成
  「已修改」—— 这是预期的,字段的 default 确实变了,右键重置即可。

- **过滤条的关闭按钮和「未加载 schema 文件」警告画出来是豆腐块**。前者用 `✕`(U+2715)、
  后者用 `⚠`(U+26A0),这两个字符都不在 configen 的字体链里(egui 内置字体与系统 CJK
  都没有字形),渲染成一个空心方框 —— 看起来像「有个控件坏了」而不是「点这里关闭」。
  分别换成 `×`(U+00D7,Latin-1)和 `※`(中文语境的注意标记)。

  发现方式不是等截图撞见,而是**列一份「UI 里当图标用的字符」清单逐个查
  `FontsImpl::has_glyphs`**:扫出 23 种非 ASCII 符号,滤掉注释与用户 schema 内容里的,
  剩下 9 个真在界面上显示的,一查就露出这两个。顺带确认其余 7 个
  (`▼` `↑` `↓` `↻` `○` `●` `⌘`)都有字形。新增的 `fonts::tests::ui_icon_glyphs_exist`
  把整份清单钉住 —— 以后再加图标字符,缺字形会在测试里直接报出来。

  豆腐块和 tooltip 一样是 **headless 测不出形状的**:galley 里存的仍是原文、宽度也非零,
  只有真去问字体链才知道有没有字形。这条测试问的正是渲染用的那个字体链。

- **每帧一条的 `[剪贴板追踪]` 日志**。上一轮排查 headless 剪贴板测试时加的追踪打印
  忘了摘:`handle_clipboard_events` 每帧都无条件 `info!` 一条,60fps 下就是每秒 60 条,
  还附带每帧一次字符串格式化。功能本身有 7 个测试兜底,不靠日志回放。

- **焦点在输入框里时,`Cmd/Ctrl+Z` 会同时触发两套撤销,导致历史错位**。egui 的 `TextEdit`
  自带一个 undoer 并监听 `Cmd/Ctrl+Z`(`text_edit/builder.rs:1147`),configen 自己也有一个
  全局撤销栈;两边都只读 `InputState`(谁都不消费事件),同一个按键被处理两次。实测症状:
  焦点在字段里连按两次 `Cmd+Z`,第二次文本框内容没动,但**全局撤销栈被白白消耗一步** ——
  全局那一步应用后又被 `TextEdit` 的 undoer 改回原样,净效果为零,历史却少了一条。

  现在全局撤销/重做在焦点位于文本编辑器时让位,与 `?` 帮助、`Cmd+C` 走同一条规矩。
  代价是焦点在字段里时 `Cmd+Z` 只撤销该字段内的输入,要跨字段撤销得先点出输入框 ——
  这是 egui 应用的标准行为,也是唯一不会让两套历史错位的选择。

- **日期字段看起来像只读文本,看不出能点开日历**。`DatePickerButton` 的日历 emoji
  (`show_icon(true)`)被关掉了 —— 实测 `📆` 在 configen 的字体链里**没有字形**
  (egui 内置字体与系统 CJK 都没有),开着会画成豆腐块。但去掉之后按钮只剩一行浅灰底
  日期,与只读文本几乎无异。现在补一个 `▼` 提示:实测该字形存在(系统 CJK 有),
  且与 `combo` / `string_enum` 的「可展开」语义一致。

  查字体覆盖用的是 `FontsImpl::has_glyphs` 直接问渲染时的字体链,而不是肉眼猜 ——
  headless 测试看不出豆腐块(galley 里仍是原文、宽度也非零),这个结论必须靠查字形表。

- **顶层字段的 `disabled` 一直被忽略**。`disabled` 只在 group 内那条渲染路径
  (`ui.rs` 的 `render_group_items`)被检查,而顶层 `configs[]` 走的是 `app/form.rs`
  的另外三处 `render_item` 调用 —— 那里没人看这个标志。schema 作者给顶层字段写
  `disabled = true`,拿到的是一个**完全可编辑**的控件:灰显、锁定全都没有,属于静默失效。
  现在禁用逻辑收进 `render_item` 自己,顶层与 group 内共用同一条路径。

### Added

- **`disabled_tooltip`:字段灰显时的 hover 说明**。此前灰掉的控件 hover 上去只有
  `key: <key>`,没有任何东西解释「为什么改不了」。缺省文案「此字段已锁定,不可编辑」,
  写空串可显式关闭(与 `tooltip` 同款约定)。它**顶掉**常规 tooltip 而不是并列追加 ——
  两条 tooltip 同时挂在一个控件上会同时弹出、叠成两团。

  实现用 egui 自带的 `Response::on_disabled_hover_text`(官方 tooltips demo 里
  `.on_disabled_hover_ui` 的同一机制):该 tooltip 只在控件 `!enabled()` 时出现,
  字段可编辑时自然不显示,不需要我们额外判断。

- **`Cmd/Ctrl+C` 复制当前配置 (JSON)** —— 焦点不在任何输入框时生效,行为与 Edit 菜单里
  那条「复制当前配置 (JSON)」完全一致(同一段渲染、同一句 toast 反馈)。此前菜单能做到的
  事键盘做不到:光标不在字段里时按 `Cmd/Ctrl+C` 什么都不会发生。

  实现**没有自己读写剪贴板**,而是接进 egui 那条原生链:macOS / Windows 把
  `Cmd/Ctrl+C` 交给应用时,egui 收到的是一个 `Copy` 事件而不是 `C` 键击
  (`egui-winit-0.35.0/src/lib.rs:1000-1015`,那里是提前 `return`),输入框收到它就会
  把选中文本写进系统剪贴板。所以**字段内的复制一个字节都没动**,我们只是补上
  「没人有焦点」时的兜底:同一条事件,输入框处理不了才轮到整份配置。

  焦点判定用 `Context::text_edit_focused()`,与 `?` 打开帮助时那条既有规则同源
  (`src/app/keyboard.rs`)。

  两个方向都有测试兜底:无焦点时复制整份配置、以及**焦点在字段里时拖选一段文字按
  `Cmd/Ctrl+C` 确实产出写系统剪贴板的命令**(后者走真实指针拖选,证明 egui 那条原生
  链本身是通的 —— 只测「我们不干预」是不够的,那样 egui 哪天坏了测试也不会响)。

- **搜索命中的字段带下划线**。过滤粒度是「字段 + 整组」:组内任一字段命中就整组照常
  渲染(取舍见 `schema/search.rs` 的模块文档)。代价是搜 `端口` 会把整个网络组画出来,
  `主机地址` 和 `端口号` 长得一模一样,用户看不出是哪个命中的。现在命中的那条 label
  带下划线,同组没命中的保持干净。

  实现用 egui 的 `Response::highlight()`(官方 highlighting demo 的同一机制)。它对
  非交互 label 的效果**只有下划线** —— 文字颜色走 `visuals.text_color()`,与 hovered
  无关,不会变色。另外它写的是 next-pass 状态,下划线下一帧才出现;渲染循环每帧重新
  调一次,所以稳态下一直亮着。

  命中集合经 `Context` 传递而不是加函数参数:这个信息要穿过 `render_group` →
  `render_group_items` → `render_item` → `labelled_with_key` 四层,而那几层已经有
  6~7 个参数,只为一条下划线再加一个是噪声。egui 自己的 `Context::highlight_widget`
  同样是把状态挂进 pass-local 存储.

  与 tooltip 不同,这个效果在 headless 测试里**可测**:下划线是 `TextShape` 的一部分
  (`TextShape.underline`),不需要靠肉眼看截图。

## [0.14.1] - 2026-09-20

> 本节修复示例文件里 5 处「底色撞面板色 → 按钮隐形」,并补上 `options` 写错类型的
> 校验告警(**PATCH**)。既有 schema 无需任何改动。

### Fixed

- **示例里 5 处 action 按钮的 `background` 与浅色主题面板色撞车,按钮完全隐形**。egui 0.35
  的 `Visuals::light()` 里 `panel_fill` 是 `gray(248)`(即 `#F8F8F8`),而
  `widgets.inactive.bg_stroke` 是空 stroke —— 浅色主题下的按钮**没有描边**。两者相乘:
  `background` 取面板色时按钮整个融进背景,只剩一行灰字浮在那里,点得到但看不出是个按钮。
  `schema.actions-gallery.toml` 的「重置为默认」最典型 —— 它的描述写着「灰底轻量按钮」,
  渲染出来却什么都没有。涉及 `actions-gallery`(3 处)、`schema.example.{toml,json}`(1 处,
  两份孪生文件),统一改成 `#F0F0F0`(该文件里「debug」按钮已在用的灰)。
- `schema.style-gallery.toml` 的 `border.none` 项同一根因:描述是「无边框;只剩 background
  作为视觉提示」,而那个 background 正是面板色 —— 三项 `border_sides` 对照里它成了唯一隐形项。
- 新增回归测试 `example_action_backgrounds_are_not_panel_colored`:遍历 `examples/` 全部
  schema,走真实解析路径取出每个 action 的 `background`,断言不等于浅色主题面板色。
  这类问题 GUI 不报错、`--validate` 也查不出,只能在这一层拦。故意**只覆盖 action 按钮** ——
  卡片项即使底色等于面板色还有边框兜底,不是硬缺陷。

### Added

- **`--validate` 新增 `options` 写错类型的告警**。`options` 只被三条渲染路径消费
  (`string_enum` 的候选表、`multi_enum` 的勾选组、`combo` 的输入建议),写在别的 type 上
  serde 照样收下,但没有任何代码会读它 —— 给 `boolean` 配一组「是 / 否」候选是常见误解,
  界面照常渲染成勾选框。与 `option_values` 同属「静默失效」,此前只有后者有告警。
  实现是往 `cli.rs` 的 `TYPE_GATED_FIELDS` 加一行,不新增循环。

## [0.14.0] - 2026-09-20

> 本节新增 `date` 字段类型(**MINOR**)。既有 schema 无需任何改动。

### Added

- **`type: "date"` —— 日期字段,日历弹窗选择**。此前要填日期只能用 `string` 手敲,敲成什么格式全凭自觉;现在落盘恒为 ISO `YYYY-MM-DD`,不随系统区域设置变:

  ```json
  { "key": "license_expires_at", "label": "许可证到期日",
    "type": "date", "default": "2027-12-31" }
  ```

  控件用 `egui_extras` 的 `DatePickerButton`(年 / 月 / 日三个下拉 + 六档翻页 + 周数列 + 周末标红),不是手写的日历网格 —— 见下文「为什么用 egui_extras」。

- **解析两道关:格式 + 真实日历**。格式关用的是「往返逐字相等」判据,而不是「能解析就算」。这不是洁癖:`27-12-31` 用宽容解析会被读成**公元 27 年**,然后原样写回成 `0027-12-31` —— 打开一下程序就把用户的配置文件改了。往返判据让这类输入直接判非法。日历关拦 `2027-02-30` / `2027-13-01` 这类格式对但不存在的日期。

- `src/schema/format.rs` 新增 `parse_date` / `format_date`;`ValidationError::InvalidDateDefault` 与 `matches_type` / `validate_item` 的 `Date` 分支;`cli.rs` 的 `type_name` 分支;`default_schema` 与两个示例 schema 各加一条 `license_expires_at`。

- 新增依赖:`egui_extras`(只开 `datepicker` feature)与 `jiff`。

### 为什么用 egui_extras 而不是手写

我一开始 grep 了本地的 `egui-0.35.0/src/`,没找到日期控件,于是断定 egui 没有,开始手写日历网格。**这个结论是错的,而且错得很有代表性**:官方 demo 在独立的 `egui_demo_lib` crate 里,本地 Cargo 缓存根本没有它,所以「本地 grep 不到」推导不出「上游没有」。查 egui 的 UI 选型应当先看官方 demo 仓库,再退回 registry 源码。

### 测试

- `parse_date_tests` 4 条:往返相等、容忍首尾空白、只认 `YYYY-MM-DD`(拒 `2027/12/31` / `20271231` / `2027-1-5`)、拒不存在的日期。其中「往返相等」这条是测试**自己发现**的 —— 最初只写「能解析就算」,测试里 `27-12-31` 被接受并写成 `0027-12-31`,才暴露出宽容解析的写回危害。
- `schema_test` 5 条:`default` 必须是合法日期、拒非字符串 `default`、存量值必须**能解析**而不只是「是字符串」、示例 schema 里 `date` 项存在且 JSON / TOML 等价。
- `ui_test` 5 条:纯展示不弄脏 state、存值画在屏内、渲染成 ISO 而不是区域格式、存值不可解析时回退 `default`、纯展示不产生可撤销操作。

### 文档

- README 新增「日期控件」小节:两道关的对照表、回退规则、`--validate` 的真实报错样例、以及「存量值非法时在**加载期**就被替换成 `default`,auto 模式下这次替换会落盘」。
- `docs/style-guide.md` §38 速查表加 `date` 行;§18 的 `type` 取值表补全为 12 种(此前漏了 `key_value` / `combo`)。

## [0.13.0] - 2026-09-20

> 本节是**首次真实窗口视觉验收**的产物(**MINOR**)。此前所有验证都是 headless 几何断言,这一轮把 app 真的跑起来截图看,立刻发现两个测试完全没覆盖的显示缺陷。既有 schema 无需任何改动。

### Fixed

- **`type: "key_value"` 的行恒定溢出屏幕右边缘,并连累排在它后面的每一行** —— 真实窗口里 `key_value` / `combo` / `secret` 三个控件的行尾按钮都被窗口右边缘裁掉,而**单独渲染 `combo` / `secret` 却是完全正常的**,说明问题不在它们自己身上。

  打印每行的 `available_width` 才看清:

  ```
  key=p_file    avail=1084.0  max_x=1092.0
  key=kv_env    avail=1084.0  max_x=1092.0
  key=cb_shell  avail=1114.7  max_x=1122.7   ← +30.7
  key=s_token   avail=1114.7  max_x=1122.7   ← +30.7
  ```

  `key_value` 的行尾宽度只扣了「删除」按钮,漏了「=」的宽度;而 4 个兄弟控件之间有 3 个 `item_spacing`,也只扣了 2 个。于是整行恒定溢出 23px,**溢出的控件把父 ui 的 `max_rect` 撑宽,排在它后面的每一行跟着一起溢出** —— 一个控件少扣几像素,连累整张表单。同一行内的第二行也因此拿到了更宽的 `available_width`,表现为「环境变量」两行的 `=` 列错位。

  修复方式是把「扣掉固定宽度兄弟」的记账收成一个 `flexible_width()`,并且**不再手写间距个数**,由控件总数推导(n 个兄弟之间有 n-1 个间距)—— 手写个数正是这次出错的地方。这段记账原先分散手写过 5 份,错了 3 份。「=」改用 `add_sized` 钉死宽度,不再依赖字体自然宽度。

- **`type: "integer"` 的 `number_widget: "slider"` 显示 `8.0` 而不是 `8`** —— 同一份 schema 里 DragValue 和 stepper 都正确显示整数(`3` / `8080`),只有 slider 退化成了小数。声明为整数的字段显示小数,用户会怀疑自己是不是配错了类型。

  根因是 `render_slider_widget` 固定收 `&mut f64`,egui 拿不到整数信息。egui 的 `Slider::new` 内部本来就写了 `if Num::INTEGRAL { slf.integer() }`,而 `.integer()` = `fixed_decimals(0).smallest_positive(1.0).step_by(1.0)` —— `fixed_decimals(0)` 正是「不要小数位」的开关。改成泛型后顺带删掉了两处冗余:手写的 `else if Integer { step_by(1.0) }` 特判,以及 `render_integer` 里 f64 ↔ i64 的来回转换。

### 测试

- **`painted_bounds()` —— 断言所有绘制图形的包围盒,而不只是文字。** 这是 0.12.0 测试全绿却在实际界面里明显被裁的原因:按钮背景比文字宽,溢出时先出界的是背景,文字还留在屏内,`assert_painted_inside_screen` 只查文字所以漏判。
- **`a_wide_row_does_not_widen_the_rows_below_it` —— 在「多个 item 竖排」的组合里测。** 把每个控件单独渲染时它们都是好的,级联只有在组合里才暴露得出来。这条测试是本次 bug 的唯一有效回归防线。
- 两条新测试都验证过「退回修复即变红」(行宽:恒定溢出 48px;slider:失败信息为 `["并发度", "", "8.0", ""]`)。

### 文档

- `flexible_width()` 的文档注释记下了这个失效模式:egui 不换行、不 panic、不警告,只是把溢出的控件画到 `max_rect` 之外,并且会**连累同一容器里后面的每一行**。

## [0.12.0] - 2026-09-20

> 本节是长表单的可读性与可发现性打磨(**MINOR**):值不等于 `default` 的字段在 label 上加标记,并新增「只看已修改」过滤。既有 schema 无需任何改动。

### Added

- **「已修改」标记** —— 字段值不等于 `default` 时,label 末尾追加 `*`,悬停提示「已修改:右键可重置为默认」。右键重置这个能力此前完全藏在右键菜单里,长表单里没有任何视觉线索指向它。
  - 标记与重置菜单共用抽出来的 `ui::is_at_default`,不会出现「标了星号却点不出重置」这种自相矛盾的界面。`option_values` 的反查逻辑一并搬过去并补了测试(state 存的是 mapped scalar `1` 而 default 是 label `"灰色"`,直接 `==` 比不出相等)。
  - 用 ASCII `*` 而不是 `●` / `•`:后者依赖字体里有没有该字形,缺了会画成豆腐块,而 headless 测试看不出来(galley 里仍是原文,宽度也非零)。
- **「只看已修改」过滤** —— 过滤条上与搜索并列的第二个条件,从 `View → 只看已修改字段` 打开,可同时生效(搜索命中的 ∩ 已修改的)。
  - **它不是独立开关**:它和搜索一样会让字段凭空消失,所以打开时过滤条一定会出现,`✕` 与 `Esc` 也一定把两个条件一起关掉 —— 否则会出现「字段不见了,但控制它的控件也已经跟着消失」这种用户无从恢复的状态。
  - 判定抽成 `ui::modified_keys` 纯函数,字段一侧走 `schema.all_items()`,与渲染路径同一份遍历 / 去重逻辑。

### Fixed

- **`Esc` 关闭搜索条时没有一并关掉「只看已修改」** —— 只清 `search_query` 会留下一个开着的过滤条件,而它的唯一入口(过滤条)已经消失。

### 测试

- **`examples/` 下每份 schema 都必须零告警通过 `--validate`** —— 遍历目录而非写死清单,新增示例文件会自动纳入。示例是别人照着抄的模板,任何一处字段类型误用都该在改的时候被拦住。已验证:往示例的 boolean 字段上塞一个 `alpha: true`,测试立刻失败并点名到具体配置项。
- **`key_value` / `string_list` 的编辑缓冲与撤销的一致性** —— 缓冲型控件最容易在 state 被外部改动后失效(撤销后界面还挂着撤销前的内容)。已验证:把 `resync` 那几行注释掉后测试立刻失败。
- 关键交互走两帧真实输入(注入指针 / 键盘事件)而非只测状态机:`clicking_a_multi_enum_chip_adds_it` / `typing_into_a_key_field_*` / `combo_menu_pick_replaces_the_value` / `string_list_{up,down}_button_*`。

## [0.11.0] - 2026-09-20

> 本节继续扩字段类型(**MINOR**):新增 `key_value` / `combo`,并补上 `monospace` 与 `string_list` 的排序、路径选择。既有 schema 无需任何改动。

### Added

- **`type: "key_value"` 键值对** —— 一行一对 `[键] = [值] [删除]`,底部「+ 添加一项」。`default` 是 JSON 对象,键与值都必须是字符串。
  - **编辑期间整批不合法时不提交**:内容留在输入框里,下方标红说明哪里不对。这条是必须的 —— 每敲一下都提交的话,把键从 `A` 改成 `B` 的中途(键被清空)会覆盖掉别的行。
  - 缓冲里同时记一份「上次与 state 对齐的值」,用来区分「用户正在编辑」和「state 被外部改了」(撤销 / 重置 / schema 重载):后者覆盖缓冲,前者不覆盖。
- **`type: "combo"` 可编辑下拉** —— 文本框 + 「候选」下拉。**候选只是建议**:`default` 可以不在 `options` 里,用户也能自己敲。没有 `options` 时退化成普通文本框,而不是像 `string_enum` 那样丢掉整项。一句话分工:要「只能选这些」用 `string_enum`,要「推荐这些但允许自己写」用 `combo`。
- **`monospace: true`** —— 让 `string`(单行 / 多行)与 `string_list` 的每一行用等宽字体。只改字体,不改内容与落盘格式。
- **`string_list` 上的 `path_kind` / `path_filter`** —— 表示「这个列表每一项都是路径」,每一行尾部多出一个「选择…」按钮,对话框实现与 `type: "path"` 完全共用。
- **`string_list` 的上下排序** —— 行尾「↑」「↓」交换相邻行(首行的「↑」、末行的「↓」是禁用态),不使用拖拽状态机。

### Changed

- 路径选择队列从 `Vec<String>` 泛化为 `Vec<(String, Option<usize>)>`:行下标只有 `string_list` 会填。取值逻辑抽成 `path_pick_seed`,行下标越界时**丢弃这次请求而不是夹紧** —— 点击与处理之间列表可能已被改短,夹紧会改错行。
- `--validate` 的类型门控表改成每个字段可归属多个类型(`path_kind` 既服务单值 `path` 也服务 `string_list`),并补上 `monospace`;`path_kind` 的值校验也从「仅 `type=path`」扩展到 `string_list`。

### Fixed

- **`string_list` 的「+ 添加一项」按钮不出现在界面上** —— `render_item` 的 body 是 left_to_right 布局(为了 `[label][控件]` 同行),在它下面连排多个兄弟控件会顺着同一行流出屏幕,egui 只是按 `clip_rect` 裁掉,不 panic 也不警告。现在整块包在一个 `ui.vertical` 里。
- **`path` 控件的按钮会被挤出可视区域** —— `TextEdit` 的 `desired_width` 只受 `available_width` 截断,不会为后面还没排的按钮留位置;先排文本会把按钮推到 `max_rect` 之外,先用 `right_to_left` 把按钮推到行尾又会反过来把文本框挤没。现在统一显式扣掉按钮宽度。
- `string_list` 的相邻行交换用 `checked_add_signed` 做边界检查而不是 `as usize` —— 后者在 `i=0` 且 `delta=-1` 时会绕成 `usize::MAX` 直接 panic 掉 UI 线程。

### 测试

- 新增 `assert_painted_inside_screen`:断言控件各部分真的被画出来且在屏幕内。上面两个 Fixed 都属于「不报错的失败」,普通状态断言抓不到。
- 新增「缓冲型控件 + 撤销」一致性测试:`key_value` / `string_list` 的编辑缓冲在 state 被外部改动后必须同步,否则撤销后界面还挂着撤销前的内容。已验证把 `resync` 那几行注释掉后测试立刻失败。
- 关键交互走两帧真实输入(注入指针 / 键盘事件),而不是只测状态机:`clicking_a_multi_enum_chip_adds_it` / `typing_into_a_key_field_*` / `combo_menu_pick_replaces_the_value` / `string_list_{up,down}_button_*`。

## [0.10.0] - 2026-09-20

> 本节把字段类型从 5 种扩到 9 种(**MINOR**):新增 `color` / `path` / `multi_enum` / `string_list` 四种控件,外加 `string` 上的 `secret` 掩码输入。全部为新增能力,既有 schema 无需任何改动 —— 按 SemVer「新增向后兼容特性」定为 MINOR。

### Added

- **`type: "color"` 颜色控件** —— 左侧色块按钮(点击展开完整取色器)+ 右侧 hex 输入框,两者写同一个值。输入框接受 `#RRGGBB` / `#RGB` / 颜色名,失焦后规范化成 `#RRGGBB` 显示。
  - **落盘值只读不写**:打开程序不改写存量值,`default: "red"` 就一直落盘 `"red"`,只有用户真的动了控件才写成 `#DC5050`。与 TOML 的「schema-managed 范围外不动」同一条原则。
  - **可选 `alpha`**(默认 `false`):为 `true` 时取色器多一个透明度滑块,落盘写成 8 位 `#RRGGBBAA`。位数由字段决定而非「看用户拖没拖过滑块」,否则同一个 schema 会写出两种形状的值,下游解析要同时兼容。
- **`type: "path"` 路径控件** —— 文本框 + 系统原生「选择文件…」/「选择目录…」按钮(`rfd` 是既有依赖,未引入新库)。
  - `path_kind`:`"file"`(默认)/ `"directory"` / `"save_file"`,另接受 `dir` / `folder` / `save` 别名。`path_filter` 限定文件对话框的扩展名。
  - 落盘原样保留用户写的内容 —— 不展开 `~`、不转绝对路径。
  - 弹窗落在 app 层(`poll_path_picks`)而非渲染路径:`render_item` 拿不到 session,且 rfd 对话框是阻塞的。队列机制复用 action 按钮那一套。
- **`type: "multi_enum"` 多选枚举** —— 横向 toggle 标签(`choices_style: "radio"` 时为纵向 checkbox 列表),值为字符串数组。
  - **落盘数组顺序恒与 `options` 一致**,而不是点击顺序 —— 否则同一组选择在不同人手里会写出顺序不同的数组,`git diff` 看着像改了配置。
  - 存量值不会被顺手重排;重复元素会让整项被丢弃(勾选框只有开/关两态,表达不了重复)。
  - 不支持 `option_values`(见下)。
- **`type: "string_list"` 字符串列表** —— 一行一条,行尾「删除」,底部「+ 添加一项」。不需要 `options`,元素不受约束;空列表与空条目都合法。只支持增删,不支持拖动排序。
- **`secret: true`** —— `string` 字段渲染成掩码输入框 + 「显示 / 隐藏」切换。**只防肩窥,不保密**:落盘仍是明文;「显示」状态不入 state 也不落盘。
- **`--validate` 的类型门控检查**(表驱动,见 `cli::TYPE_GATED_FIELDS`)—— 报出「只对某类型生效的字段写在了别的类型上」:`alpha`(仅 `color`)、`secret`(仅 `string`)、`path_kind` / `path_filter`(仅 `path`)、`option_values`(仅 `string_enum`)。这类字段 serde 照单全收,渲染路径却永远读不到,作者写完以为生效。
  - 另报出 `path_kind` 的**值**无法识别(会静默回退 `file`)、以及 `path_filter` 用在目录选择器上不生效。
- 内置示例 schema 增加 `theme.accent` / `theme.overlay` / `paths.export_file` / `features` / `allowed_hosts` 五个示例,并把 `network.tls.cert_path` 从 `string` 升级为 `path`。

### Changed

- `take_pending_pairs` 泛化为 `take_pending<T>`,action 点击队列与路径选择队列共用一份实现。
- `string_enum` / `multi_enum` 的 `options` 校验抽成 `non_empty_unique_options`。
- 内置 schema 里 `api_token` 的 `text_width` 从 480 改为 640 —— 两份示例文件与注释都写 640,只有代码是 480,三处不一致。

### Fixed

- **`color` 控件打开程序就会改掉用户的半透明颜色** —— `Color32` 内部是预乘 alpha,低 alpha 下 u8 精度不足以还原 RGB(实测 `[73,90,200,1]` 往返成 `[0,0,255,1]`)。无条件读回取色器会让「打开一次程序」就改写存量值,现已改为仅在 `changed()` 时读回。
- **`path` 控件的按钮会被挤出可视区域** —— `TextEdit` 的 `desired_width` 只受 `available_width` 截断,不会为后面还没排的按钮留位置;先排文本会把按钮推到 `max_rect` 之外,先用 `right_to_left` 把按钮推到行尾又会反过来把文本框挤没。两种都是"不报错但用户点不到/看不见"。现在显式扣掉按钮宽度,并有回归测试直接检查画布上两块文字的几何位置。
- **`string_list` 的「+ 添加一项」按钮不出现在界面上** —— `render_item` 的 body 是 left_to_right 布局(为了 `[label][控件]` 同行),在它下面连排多个兄弟控件会顺着同一行流出屏幕,egui 只是按 `clip_rect` 裁掉,不 panic 也不警告。现在整块包在一个 `ui.vertical` 里。
- 新增 `assert_painted_inside_screen` 测试辅助:断言控件各部分真的被画出来且在屏幕内 —— 上面两个 Fixed 都属于"不报错的失败",普通状态断言抓不到。

## [0.9.0] - 2026-09-20

> 本节是 `--validate` 的覆盖补齐(**MINOR**):它此前报不出两类「写了等于没写」的问题 —— group 顶层误用 item 专属字段、actions 条目被静默丢弃。同时收紧了告警口径:只报真正被丢掉的东西,不报默认值填充,以免警告沦为噪音。

### Added

- **`--validate` 补上两类此前报不出来的问题**:
  - **group 顶层误用 item 专属字段** —— serde 静默忽略这些字段,作者写完以为生效,实际毫无作用。此前只有运行时一条 `info!` 日志,而作者多半在 CI 里跑 `--validate`,根本看不到。原扫描逻辑重构成纯函数 `schema::find_group_field_misuse`,日志与校验器共用一份实现。
  - **actions 条目被丢弃**(空 label / 空命令)—— 按钮照常渲染,但永远不跑。

### Changed

- **`--validate` 的告警口径**:只报「用户写的东西被丢掉了」,不报「没写的字段被填上默认值」。`validate_output` 会把 `auto_save_interval_ms: None` 填成默认、`validate_actions` 会给每条 action 补 `timeout_ms` —— 拿「归一化前后整体是否相等」来判断,会把每个正常 schema 都报成一堆警告,而警告一旦变成噪音就等于没有。现在 output 只检测「整段被丢弃」、actions 只比对条目数,并由 `lint_stays_silent_on_a_plain_valid_schema` 锁住这条底线。

## [0.8.0] - 2026-09-20

> 本节是 0.7.0 之后的一轮交互打磨(**MINOR**):字段搜索 `Cmd/Ctrl+F`、Edit 菜单的「复制当前配置」,以及一处会丢数据的修复 —— 关窗时未保存的修改此前会静默消失(manual 模式丢全部未 Apply 的编辑,auto 模式丢 debounce 窗口内的最后一笔)。新增能力均向后兼容、既有 schema 无需改动,按 SemVer「新增向后兼容特性」定为 MINOR。

### Added

- **字段搜索 `Cmd/Ctrl+F`** — 按 label 或 key 过滤(大小写不敏感),`Esc` 或 `✕` 关闭;再按一次 `Cmd/Ctrl+F` 只是回到搜索框继续输入。过滤粒度是「顶层字段 + 整组」:组名或组内任一字段命中就让整组照常渲染,有意不做组内逐项过滤(那要给已有 7 个参数的 `render_group` 再加参数,而收益只是少看几行)。匹配逻辑在新增的 `src/schema/search.rs`(纯函数),覆盖了 `section_order` 交错渲染与 legacy 3 阶段两条路径的全部渲染点。搜索只影响显示,不改动任何值,也不影响 `output` 内容。
- **Edit → 「复制当前配置 (JSON)」** — 按 output 文件的结构复制到剪贴板,报问题、跟别人对比配置时不必再去翻 output 文件。渲染逻辑从 `write_output_json` 抽成 `render_output_json` 供两处共用,`io_test` 里有断言锁住剪贴板文本与写盘内容逐字一致。
- 帮助弹窗补上 `?` / `Cmd+S` / `Cmd+F` 三行 —— 它此前一个都没列,而 `?` 正是打开它的键。

### Fixed

- **关窗时未保存的修改会静默丢失** — 此前全仓库没有任何 `close_requested` 处理。`manual` 模式下改完不点 Apply 直接关窗,编辑内容消失;`auto` 模式下 debounce(默认 150ms)还没到就关窗,最后一笔改动同样丢。现在分两路:auto 模式关窗时同步落盘(那些改动本来就该写,只是 debounce 没到,不是用户的选择),manual 模式退回确认框(不能替用户决定丢不丢)。最近一次写盘失败遗留的数据(`last_save_error`)同样会拦下来,因为那也只在内存里。

### Changed

- `io::write_output_json` 拆成 `render_output_json`(纯渲染)+ 写盘两段,让剪贴板复制复用同一份实现,避免两处各自演化。

## [0.7.0] - 2026-09-20

> 本节主题是「分发给别人之前补上的四项缺口」(**MINOR**):CLI 旗标与 `--validate` 只校验模式、找不到 schema 时的明确告知、`?` 帮助快捷键、`pattern` 真正生效。另含一处行为反转 —— 「找不到 schema」从静默回退改为弹窗 + 常驻提示。全部为新增能力或既有 bug 修复,既有 schema 无需任何改动,按 SemVer「新增向后兼容特性」定为 MINOR。

### Added

- **CLI 旗标 `--schema` / `--manifest` / `--output`** — 此前 `main.rs` 只认 `args[1]` 的 `-v` / `-h`,其余参数一律 `exit(2)`,指定 schema 只能靠环境变量:Windows 快捷方式、多套配置并存、脚本启动都很别扭。实现在新增的 `src/cli.rs`(`parse_args` 是纯函数,不读环境、不做 IO)。
  - **显式旗标强制 legacy 单 schema 模式**:`--schema` / `--output` 会忽略 manifest —— 否则工作目录里存在 `manifest.json` 时 `--schema` 会被静默盖掉,用户看到的是「我传了参数却没生效」。`CONFIGEN_SCHEMA` 环境变量保留旧的「不强制」语义以向后兼容,help 里写明了两者差异。
  - 显式路径走 `load_schema_for` 而非 `load_schema_with_warning_from(Some(p), ..)` —— 后者把显式路径当成 env override 的一种,找不到时会继续回退 cwd / exe / home。配套地,`main` 在启动 `eframe` 之前先校验 `--schema` / `--manifest` 的文件存在性。
- **`--validate <路径>` 只校验模式** — 不开窗口,退出码 `0` 通过 / `1` schema 非法 / `2` 读不到文件,可放进 CI。它报的是运行时**会静默丢掉或改掉**的东西:非法配置项、路径冲突、被归一化的 `window` / `output` / `post_save`、写错的正则 —— 这些在 GUI 里都不会打扰你。**没有**复用 `parse_schema_with_warnings` 的 warnings:那条路径服务于「让程序跑起来」,会把非法 item 静默 `retain` 掉、把归一化差异全部吞掉。
- **`?` 帮助快捷键** — `main.rs` 的 `print_help()` 里一直写着「快捷键: ?」,但 `keyboard.rs` 从未实现过,帮助此前只能从菜单 View → 帮助打开。焦点在文本输入框时不触发(用户在 string 字段里打问号是常事);排除 `Cmd/Ctrl+?` 以免吃掉 macOS 系统级帮助快捷键。
- **找不到 schema 时明确告知**(`SchemaLoadWarningKind::NotFound`)— 弹窗说明「未找到 schema 文件」并列出查找过的目录;关掉弹窗后面板顶部仍有常驻警示条,它不受 `ui.hide_schema_path` 控制(schema 作者不该用那个开关隐藏「根本没加载到 schema」)。
- **`pattern` 真正生效** — 加载期编译正则(进程级 memo,同一 pattern 只编一次),字段值不匹配时在字段下方标红;正则本身写错则按「单项非法」契约丢弃该配置项。新增依赖 `regex`。

### Fixed

- **内置示例 schema 的 output 路径未展开 `~`** — `default_schema()` 直接构造 `OutputConfig`、不经过 `validate_output`,于是 `~/.config/...` 保持字面量;而 `io::write_output` 的 `create_dir_all` 不认 `~`,会在**进程当前目录**下建出一个字面 `~` 目录。现在内置 schema 也过 `validate_output`,与用户 schema 走同一条规范化路径。
- **内置示例 schema 启动即写盘** — `new_with_state` 在 auto 模式下把 session 标成 dirty,而内置 schema 正是 auto,于是用户双击启动、什么都没改,磁盘上就多出一个 output 文件。现在 `dirty_at_start` 对 `SchemaSource::Builtin` 恒为 false。**只抑制启动期是不行的**:`flush_if_dirty` 只看 dirty、不看来源,首帧之后照样会写,所以拦在 `dirty_at_start`。
- **`boot.rs` 里一条与代码相反的注释** — 「legacy 模式启动期不写盘」写于 `first_flush` 出现之前,之后没人更新。

### Changed

- **「找不到 schema」的行为反转**:从静默回退改成弹窗 + 常驻提示。旧行为注释里的理由(「首次运行的正常路径,不打扰用户」)前提是使用者就是开发者本人;分发给别人之后这个前提不成立 —— 对方看到一个功能完好的界面,却不知道自己编辑的是内置示例、也不知道 `schema.json` 该放哪。`tests/io_test.rs::load_schema_with_warning_returns_none_warning_when_no_file` 断言的正是被反转的旧契约,已改写并注明理由。
- **`pattern` 的提示措辞**:`格式: <pattern>` → `正则: <pattern>`。pattern 是**子串匹配**,写成「格式」容易被理解成整串格式,而用户输入 `xxsk-abcyy` 其实会通过。
- **两条 schema 加载路径的告警过滤条件统一**:`load_schema_for` 认三类、`load_schema_from_located` 只认两类(漏了 `FormatPathMismatch`),属历史漂移,抽成 `SURFACED_WARNING_KINDS` 常量。
- `--output` 覆盖 `schema.output` 而非事后塞 `session.output_path`:后者三个消费点(`output_path` / `format` / `create_parents`)都是从 `schema.output` 派生的,改一处三处自动一致。

## [0.6.0] - 2026-09-20

> 本节是 0.5.5 之后积累的未发布内容(**MINOR**)。主体是 Round 8「统一 Action 表」—— 把「按钮点击」与「保存成功」两条调用外部命令的路径收敛成一张 `[actions.<name>]` 表,并新增 `when` 条件、`retry` 重试、`env` / `cwd` / `stdin`、`parallel`、`timeout_ms` 等一批 opt-in 能力,占位符从 1 个 `output_path` 扩到 11 个。旧写法 `[post_save]` 与 `[[configs.actions]]` 完整保留为别名,既有 schema 无需修改 —— 按 SemVer「新增向后兼容特性」定为 MINOR 而非 PATCH。另含 Round 6 / 7 的重构收尾与 `trigger = "load"` 接线。

### Added

- **统一 Action 表 `[actions.<name>]`** — 「调用外部脚本」的三种触发时机收敛成**同一张表**,旧的 `[post_save]` 与 `[[configs.actions]]` 完全兼容,是它的别名:
  - **`trigger`**:`"click"`(字段按钮,默认)/ `"save"`(output 写盘成功后)/ `"load"`(schema 就位后一次)。
  - **执行条件 `when`**:`state`(与 `show_when` 同语法)/ `file_exists` / `file_missing` / `env_set` / `env_equals` + `all` / `any` / `not`。整批与单条命令各可写一份;在**触发那一刻、UI 线程上**求值。
  - **失败重试 `retry`**:`attempts` / `delay_ms` / `backoff`(`none` / `linear` / `exponential`),整批默认 + 单条内联覆盖。
  - **子进程环境**:`env`(注入环境变量)/ `cwd`(工作目录)/ `stdin`(写入子进程标准输入)。
  - **整批策略**:`parallel`(批内并行,与 `serial` 命令互斥,serial 优先)/ `stop_on_error` / `timeout_ms`。
  - **单条命令覆盖**:`commands[].timeout_ms` / `.retry` / `.when`,优先级均高于整批。
  - **`blocking` 子表**:存在即生效(等价于旧的 `blocking = true` + 4 个 `blocking_*` 平铺字段),仅 `save` 触发有意义。
  - **占位符从 1 个扩到 11 个**:原 `${output_path}` 之外新增 `${output_dir}` / `${output_file}` / `${output_stem}` / `${output_ext}` / `${manifest_title}` / `${schema_title}` / `${action_name}` / `${item_key}` / `${item_label}` / `${item_value}`。大小写不敏感;未识别的 `${ident}` 原样保留(因此 `${1}` 等 shell 位置参数不受影响);已知但无值的 token 替换为空串。解析入口收敛到 `ActionContext::resolve`(取代历史上三个只认 `${output_path}` 的私有函数)。
  - 实现落在 `src/schema/action/`(`mod.rs` 规格与计划 / `context.rs` 占位符 / `when.rs` 条件 / `lower.rs` 归一化),执行层在 `src/io.rs`。
- **`examples/schema.actions-unified.toml`** — 新写法专题画廊(条件 / 重试 / env / cwd / stdin / 并行 / 串行 / blocking / 占位符全表 / 新旧混用),由 `tests/schema_test.rs::gallery_actions_unified_toml_parses_without_warnings` 守护零告警解析。
- **ADR / 文档**:README 新增「统一 Action 表」章节(字段表 + 占位符表 + 等价关系);`docs/development.md` 新增「修改 Action 执行」;`docs/style-guide.md` §29 / §35 / §36 / §37 补新旧写法对照。

### Changed

- **唯一 action 派发入口**:`SchemaSession::trigger_action(TriggerSource)` 取代散落的 `run_action` / `run_post_save_async(item_action_post_save, ..)` 调用点。UI 线程把那一刻的 `AppState` / output 路径冻结成 `ActionPlan`,后台执行层只认这个结构(不再依赖 `ActionSpec` / `AppState`),因此 retry / parallel / env / cwd / stdin 全部可独立单测。
- **`ConfigSchema.actions` 成为 parse 阶段归一后的唯一注册表**:`ItemAction` 退化成纯粹的按钮渲染描述;新增执行能力一律加在 `ActionSpec` 上,不再往 `ItemAction` / `PostSaveConfig` / `ShellCommand` 加字段。
- **`${output_path}` 的替换范围不变但实现统一**:shell 模式只替换 `command` 整串、直接执行模式只替换 `args`;`cwd` / `env` 的值 / `stdin` / `when` 里的路径与环境变量名同样过替换。
- `docs/architecture.md` 的保存流程图改述 Round 8 之后的统一路径(原文仍在描述两条已删除的调用链)。

### Refactor

- **删除 Round 8 已取代的平行执行实现**(共 96 行生产代码):`io::run_post_save` / `io::run_post_save_with`(自带占位符替换 / 超时解析 / `stop_on_error` / 日志落盘的第二套实现)与 `io::item_action_post_save`(运行时把 `ItemAction` 翻译成 `PostSaveConfig` 的适配函数)。测试同步迁到活路径:断言 `ActionSpec::plan` 产出的 `plan.commands`,而不是注入 mock executor。
- **删除零读取数据**:`WriteResult.post_save`(每次自动保存都白克隆一份 `PostSaveConfig`)、`ActionPlan.action_name`(每次触发白克隆一个 `String`)、`ActionTrigger::as_str`、`ActionButton::align`(解析了但没有任何消费者 —— 按钮水平对齐是字段级 `actions_align`,egui 一行布局没法让同字段按钮各自左右分开)、`RetryPolicy::is_enabled`、`ActionSpec::to_post_save_config`。
- **去重**:`normalize_timeout_ms` 从两份副本收敛为 `schema::normalize_timeout_ms`;`EMPTY_ENV` 从 `LazyLock<BTreeMap>` 降为 `static`(`BTreeMap::new` 是 `const fn`)。
- **Round 8 生产代码净减 ~156 行**。
- **Round 6 review fixes — 消除 `schema/mod.rs` god file 拆分残留的重复 / 悬空结构**:
  - **`impl_shared_style_accessors!` macro 重新引入** (`src/schema/mod.rs`):Round 6 拆分时把原本的 `impl_color_value_getter!` macro 删了,留下 `background_color` / `border_color_value` / `accent_color` / `accent_width` / `border_width_value` / `radius_value` / `padding_lr_tb` / `margin_tb` / `width_strategy` / `preset_kind` 共 10 个访问器在 `ConfigItem` (`src/schema/config_item/enums.rs`) 与 `ConfigGroup` (`src/schema/mod.rs`) 两处手写 body 1:1 重复的 20 段代码.重新引入 macro 在两个类型上同时生成,单 body 来源,改一处自动同步,杜绝 drift.零行为差异(`cargo check` + 全套测试零回归).
  - **`src/schema/defaults.rs` 抽出 `PRESET_*` / `DEFAULT_ACCENT_WIDTH` / `DEFAULT_PRESET_RADIUS` / `DEFAULT_PRESET_BORDER_WIDTH`** 共 8 个常量:之前散落在 `src/schema/mod.rs:358-372`,把 `ConfigGroup` struct 定义与描述它的 section header (`src/schema/mod.rs:342-356`) 隔开了 20 行无关内容,正是 `5868eea` 清理的反模式(section header 描述 X 但 X 不紧接着定义).抽出后 section header 与 struct 直接相邻,常量有独立模块可审计,`schema/mod.rs` 通过 `pub use defaults::*;` 保持 `crate::schema::DEFAULT_ACCENT_WIDTH` 等顶层路径不变,下游零影响.
  - **合并 `theme_is_dark_inline` 到 `theme_is_dark`** (`src/schema/theme.rs`):之前 `theme_is_dark` (在 `view.rs`) 与 `theme_is_dark_inline` (在 `theme.rs`) body 完全相同,后者仅被 `theme_is_dark_with_manifest` 内部调用,docstring 方向不同但行为相同,深色白名单扩展时容易只改一处.统一调用 `crate::schema::theme_is_dark`,删除冗余副本,module doc 注释同步更新.零行为差异.

### Fixed

- **`trigger = "load"` 接线** — 此前 `TriggerSource::Load` 有分支无调用点,写 `trigger = "load"` 是完全静默的 no-op(不报错、不执行、日志里也没有痕迹)。现在三处 schema 就位路径都派发:`from_manifest_entry`(启动加载)、`ConfigApp::start_in_legacy_mode`(legacy 启动)、`poll_schema_reload_results`(外部改动触发的运行时重载),统一走新增的 `SchemaSession::fire_load_actions`——集中成一个落点,是为了避免将来再加一条加载路径时又漏接。
  - ⚠️ **升级后行为会变**:之前写了 `trigger = "load"` 但一直没生效的 action,从这个版本起会真的执行。若那份 schema 里挂的是有副作用的命令(写文件 / 调外部程序),升级前请先确认它的内容仍然是你想要的。
- **修掉 `tests/action_trigger_test.rs::build_session` 的启动竞态**(对照实测约 10~17% 概率失败,与本次 load 改动无关,是既有的) — 它只等**写盘落地**(`settle_startup_write` 盯 `write_in_progress`),但 save action 是在 `poll_write_results` 把 `write_in_progress` 翻 false **之后**才 spawn 的;于是 helper 返回时启动期那次 action 仍在后台跑,与测试自己触发的那一次并发写同一个输出文件。`recv` 拿到先完成那次的 summary 后立刻读文件,而另一次刚执行完 shell 的 `>` 截断、尚未写入 → 读到空内容。改为显式等到 `post_save_task_pending` 归位再返回(抽取方法见 `tests/action_trigger_test.rs:35`)。

## [0.5.5] - 2026-08-31

> 本节是历史上 [Unreleased] 区域在 0.5.5 发布时整体迁移的内容(PATCH),涵盖 Round 5 + Round 6 两轮 god file 拆分重构(`src/app/mod.rs` 与 `src/schema/mod.rs`)+ 字体 helper 去重 + 设计/计划文档,不引入新功能 / 不修 BUG / 不破坏 API.

### Refactor

- **Round 5 — 拆分 `src/app/mod.rs` god file**(原 ~2954 行 → 多模块协作,纯搬运 + 窄化可见性,不破坏 API):
  - **`src/app/viewport.rs`** (`f0dee2c`):抽出窗口 viewport 命令(set_max_size / set_min_size / set_window_size).
  - **`src/app/actions.rs`** (`0d5eac8`):抽出 item action 轮询(`run_action` / `poll_action_results`).
  - **`src/app/manifest_ops.rs`** (`2747e22`):抽出 manifest 增删(`add_to_manifest` / `remove_from_manifest`).
  - **`src/app/tabs.rs`** (`b0a6213`):抽出 session 访问与 tab 管理(`with_sessions_mut` / 切 tab / 关 tab).
  - **`src/app/watcher_dispatch.rs`** (`f4b115d`):抽出文件系统事件分发(`drain_and_process_watcher_events` 主体).
  - **`src/app/schema_reload.rs`** (`b6044c3`):抽出 schema 与 output 重载(`check_schema_reload` / `poll_schema_reload_results` / `poll_write_results_all_sessions` / `do_reload`).
  - **`src/app/commands.rs`** (`5d51bf5`):抽出写盘状态机与菜单动作入口(`execute_menu_action` 重做逻辑相关).
  - **`src/app/boot.rs`** (`94a1188`):抽出应用构造与启动(`new()` / `new_for_test()`).
  - **`src/app/form.rs`** (`2bd89ba`):抽出主表单渲染(`render_active_form` / `any_schema_load_warning`).
  - **`src/app/main_loop.rs`** (`85f84e1`):抽出 eframe 主循环(`ui()` 调度).
  - **清理孤儿 section 注释 + 收尾验证** (`5868eea`):移除 doc(hidden) boot.rs 残留等小幅清理,完成 Round 5 全套 853+ 测试 / clippy / fmt 验证.
- **Round 6 — 拆分 `src/schema/mod.rs` god file + 抽出 view 层** (`a72792a`):延续 Round 5 思路,把 schema 模块的混合导出 + 重新导出 god file 拆分到 schema 子目录,并把 item 视图派生独立成 view 子模块:
  - **`src/schema/config_item/mod.rs`** (`a72792a`):子模块入口 + 按职责拆 4 个文件的分组说明.
  - **`src/schema/config_item/core.rs`** (`a72792a`):`ConfigItem` struct 定义 + builder chain + 链式 setter;字段数量与顺序与拆分前 mod.rs 逐字段对齐,零字段漂移.
  - **`src/schema/config_item/display.rs`** (`a72792a`):label 字号 / 多行编辑行数 / label 颜色等"显示层"派生 helper.
  - **`src/schema/config_item/enums.rs`** (`a72792a`):8 个 enum (`Emphasis` / `AlignKind` / `ActionAlignKind` / `AccentPosition` / `WidthStrategy` / `ChoicesStyle` / `NumberFormat` / `NumberWidget`) + `AccentPosition` serde 自定义 Visitor(`IllegalValue` 严格拒绝,与文档声称的"宽容"语义不符,在 0.5.5 release 后已作为单独 BUG 跟踪).
  - **`src/schema/config_item/visibility.rs`** (`a72792a`):`ConfigItem::is_visible` / `ConfigGroup::is_visible`(持 AppState,pre-existing 边界模糊,Round 6 仅 1:1 迁移;后续 Round 6 review fix 留作独立 ticket).
  - **`src/schema/view.rs`** (`a72792a`):`compute_item_views` / `compute_group_views` / `theme_is_dark` / `parse_spacing_scale` 四个 schema → view 纯函数层.纯度已验证:无 `AppState` / `IO` / `egui::Context` 依赖,守住 schema-vs-app-layer 边界口诀.
- **`src/fonts.rs`**:合并重复的 `font_real_name_from_path` 到统一的 `handle_real_name` helper (`2fc9d6c`),消除两份几乎相同的字面量字符串解析代码.
- **反转 `docs-render` 工作流 — `{{VERSION}}` 占位符成为 source-of-truth** (`d758e17`):此前发布流程需 3 步手动同步版本号(VERSION + Cargo.toml + `sed` README 6 处),反转后 README 直接以 `{{VERSION}}` 占位符入 git,渲染仅生成 `target/docs-rendered/` 镜像或 stdout,`make check-docs-rendered` 强制镜像与 source-of-truth 一致.下个维护者 bump 版本只需 2 处(VERSION + Cargo.toml),CI 拦截源文件被直接 sed 改字面值的反模式.

### Documentation

- 新增 Round 5 `src/app/mod.rs` 拆分设计文档 (`434bb26`).
- 新增 Round 5 拆分实施计划,同步 spec 行数核算 (`ca0c585`).
- 修正 Task 7 行号自洽缺陷 + Task 1 方法计数 (`798e83e`).

## [0.5.4] - 2026-08-28

> 本节是历史上 [Unreleased] 区域在 0.5.4 发布时整体迁移的内容(PATCH),仅含 5 项性能优化(`fix/round4-perf` 分支 5 个 commit),不引入新功能 / 不修 BUG / 不破坏 API.

### Performance

- **PERF-2**(`src/ui.rs` `with_size`):每帧每项调用都做 `text_styles.clone()`(BTreeMap) + `spacing.clone()` 两份深克隆;即使 `effective_size` 等于当前 Body 字号(用户未配 `label_font_size` 时默认 13.0),`apply_size_to_style` 内的 5 个 spacing 字段 *= scale 改成后又被还原,整段调用是 no-op.改成在函数顶部比对 `sz` 与 `ui.style().text_styles[Body].size`,相等时直接 `f(ui)` 返回,跳过两份深克隆 + apply + 还原.预期 N=20~50 项 × 60fps 省下 2×N×M 次深克隆.
- **PERF-3**(`src/state.rs` + `src/io.rs` + `src/app/mod.rs` + 4 个 integration tests):`AppState.values` 从 `HashMap<String, Value>` 改为 `Arc<HashMap<String, Value>>`. 旧实现 ui.rs auto-width 测量 pass 每帧每项都做 `state.clone()`,而 `HashMap` clone 是 O(N) 深克隆 + 递归深克隆所有 `Value` 内部 `String/Vec/Map` —— 20-50 项 × 60fps × ~1KB/clone ≈ 1.2 MB/s 持续内存拷贝. 改造后:写路径(`set` / `set_with_undo` / `apply_undo_entry` / `retain_for_schema`)走 `Arc::make_mut`(single owner 0 拷贝,>1 owner 才 deep clone),测量 pass 的 `state.clone()` 从深克隆降为原子引用计数. 同步新增 `AppState::from_arc_values` / `AppState::values_mut()` 让 `spawn_write_job` 与测试适配新类型.
- **PERF-4**(`src/ui.rs` `render_group_items` + `src/app/mod.rs` 三处顶层循环):`render_post_divider` 是 fn call + matches! + 内部调 `render_horizontal_separator` 的薄包装,每帧每项调用一次(绝大多数 item 没配 divider 立即返回). 把 4 处 hot-path 调用点改为 inline `if matches!(item.divider_kind(), Some(DividerKind::Below)) { render_horizontal_separator(ui, item); }`;`render_horizontal_separator` 从 private 提到 `pub(crate)` 让 `app/mod.rs` 顶层循环可直接调,`render_post_divider` 函数保留作为 public API 向后兼容.
- **PERF-5**(`src/schema/style.rs` `ItemResolvedView` + `src/ui.rs` `labelled_with_key`):每帧每项跑 2 次 `as_deref().map(str::trim).map(|s| !s.is_empty())` 闭包链 + 2 次 `prefix_color_value` / `suffix_color_value`(`parse_color` 内部字符串 trim+lowercase+match + 可能的字符串分配). 把 `has_prefix` / `has_suffix` / `prefix_color` / `suffix_color` 4 个派生值预计算进 `ItemResolvedView.for_item_inner`(schema reload 时一次),渲染时 `view` 是 `Some` 时直接读 bool + Color32;`labelled_with_key` 加 `view` 参数透传,5 个 `render_*` 调用点(render_bool / render_enum / render_number / render_integer / render_string)同步更新.
- **PERF-6**(`src/schema/style.rs` `ItemResolvedView.item_frame` + 新增 `build_item_frame_from_style` helper + 删除 `src/ui.rs` 死代码 `build_item_frame`):`build_item_frame` 每帧每 item 跑 `Frame::new() + 链式 fill/stroke/corner_radius/inner_margin` 构造. `egui::Frame` 是 Copy 且所有字段是 Copy(`Margin` / `Color32` / `Stroke` / `CornerRadius`),把它存进 `view.item_frame` 不破坏 `Copy` 约束. `for_item_inner` 时一次预构建,`render_item` 用 `let frame = v.item_frame;` 代替链式构造. 新增 5 个 `perf6_item_frame_tests` 覆盖关键分支(view.item_frame 与 build_item_frame_from_style 字段一致 / flat preset 的 stroke == NONE / border_color 未指定回退灰 / padding 全零不设 inner_margin / 显式 padding 完整保留).

## [0.5.3] - 2026-08-27

> 本节是历史上 [Unreleased] 区域在 0.5.3 发布时整体迁移的内容(PATCH),涵盖 6 项已存在 main 的真实 BUG (process_watcher_event 写死 JSON 格式 / open_output_dialog filter / output 切换 watcher 不刷新 / session.output_path 未 canonicalize / epoch-mismatch 后 output_mtime 未同步 / parse_color 多字节 UTF-8 panic)、1 项 UX 数据丢失(从 manifest 移除 schema 时脏编辑静默丢弃),以及 2 项性能优化(with_size 改 style_mut 字段级快照 / schema reload 后未 refresh_views).

### Bug Fixes

- **Round 3a — 多维审查后的 9 项 BUG + 性能修复**:
  - **BUG-1**(`src/app/mod.rs` `process_watcher_event`):之前对所有 output watcher 事件硬编码 `OutputFormat::default()`(JSON),导致 schema 声明 `output.format = "toml"` 时,**TOML output 文件的外部修改永远走 JSON 解析失败 → 静默丢弃**,"Reload from disk" 功能对 TOML 用户完全失效.改为从 `schema.output.format` 读取,与兄弟函数 `accept_external_output_for` 行为对齐.
  - **BUG-2**(`src/app/mod.rs` `SchemaSession::open_output_dialog`):rfd 文件对话框 filter 之前写死 `add_filter("JSON", &["json"])`,用户声明 TOML output 时仍只能选 JSON 文件,与 schema intent 矛盾.改为根据 `schema.output.format` 动态选 TOML/JSON filter,沿用 `SCHEMA_FILE_EXTS` 常量的同款思路.
  - **BUG-3**(`src/app/mod.rs` `ConfigApp::open_dialog`):用户 File→Open 切换 output 路径后,**watcher 没切到新路径**,外部修改只能靠 5s mtime 兜底捡到(慢且不可预测).修复:snapshot 旧 output_path → `unwatch(old)` → `register_session_watchers(active_id)` 重新注册.
  - **BUG-4**(`src/app/mod.rs` + `src/watcher.rs`):`session.output_path` 之前从不 canonicalize,与 watcher event 路径(canonical)在 macOS 上(`/tmp` ↔ `/private/tmp`,`/var/folders` ↔ `/private/var/folders`)对不上,Reload 静默失效.修复:`canonicalize_path` 改为 `pub`;`from_manifest_entry` / `start_in_legacy_mode` / `open_output_dialog` / `do_write` 成功路径全部 canonicalize 输出路径.
  - **BUG-5**(`src/app/mod.rs` `SchemaSession::poll_write_results`):H-IO-4 epoch-mismatch 丢弃成功写盘结果时**没有同步 `output_mtime`**,下一帧 5s mtime 兜底会看到"磁盘 mtime ≠ session.output_mtime"→ 触发"output 被外部修改"伪报警.修复:从 `result.outcome` peek 出 Ok 的 mtime 同步,不读盘,免一次 syscall.
  - **BUG-6**(`src/schema/format.rs` `parse_color`):之前在多字节 UTF-8 输入(中文颜色名 / emoji / 全角空格)下,`hex.len() == 6` 分支的 `&hex[0..2]` 可能切到非字符边界 → **`byte index N is not a char boundary` panic** UI 线程.修复:前置 `is_ascii()` 守卫,非 ASCII 直接返回 None,hex 分支只对纯 ASCII 工作.
  - **UX-1**(`src/app/mod.rs` + `modals.rs`):从 manifest 移除 schema 时,对应 session 有未保存编辑的情况下,**之前直接 close_tab + retain + save_manifest,用户的本地输入静默丢弃**(commit 文档自己写了"本 PR 简化:不阻断,直接关闭"作为已知问题).修复:复用 `pending_action_confirms` 模式,新增 `pending_schema_removals` 字段 + `render_remove_schema_confirm` 弹二次确认;`confirm_remove_schema_from_manifest` 真正写盘.
  - **PERF-1**(`src/ui.rs` `with_size`):之前每帧每 item 走 "Arc clone + 内部 Style deep clone + Arc::new 重新包" 三次复制,Style 是大 struct (visuals / spacing / text_styles / interaction / animation_manager ...) 是渲染热路径上的大头.修复:`ui.style_mut()` 拿 `&mut Style`,只快照本函数真正改动的两个字段 (`text_styles` + `spacing`),其余走 Arc 共享,大幅减少每帧拷贝.
  - **PERF-6**(`src/app/mod.rs` `poll_schema_reload_results`):schema reload 替换了 `s.schema` 但**没调 `s.refresh_views()`**,新字段的 `item_views` / `group_views` 仍是旧 schema 的 key 集合 → 渲染走 `ItemResolvedView::for_item` fallback,**每帧重新 `parse_color` + 解析 preset**.修复:reload 后立即 `refresh_views()`.
  - **测试覆盖**:
    - `src/schema/format.rs` 新增 `parse_color_tests` (5 个):中文颜色名 / emoji / 中英混合 / 全角空格 / ASCII 命名色回归(锁死 BUG-6).
    - `src/watcher.rs` 新增 `canonicalize_path_tests` (2 个):文件存在 → canonical,文件不存在 → 退回原路径(锁死 BUG-4).
    - `tests/output_reload_test.rs` 新增 `app_process_watcher_event_toml_output_reseeds_state`:TOML output + clean session,OutputChanged 事件应被 TOML 解析 reseed(锁死 BUG-1).
    - 全套质量门全绿(234 lib + 全部 integration 测试零回归,clippy `-D warnings` 零警告,`cargo fmt --check` 无 diff).

- **修复后台 worker panic / 提前退出导致 UI 永久卡死 / 静默丢错** (3 处独立 BUG 同一根因):
  - **背景**:`spawn_write_job` / `run_post_save_blocking` / 串行 worker 三条后台写盘 / post_save 路径此前都没有 panic 兜底,任何 panic(OOM / 极端序列化失败 / 栈溢出等)都会让 mpsc `tx` 在 drop 时进入 Disconnected,而 UI 端 `poll_write_results` 与 `drain_post_save_summaries` 仅把 `Err(Disconnected)` 当"Empty"静默放过,导致:
    1. `spawn_write_job` panic 时 `last_save_error` 永远不变,用户在 UI 看到"已保存"但磁盘未更新;
    2. `run_post_save_blocking` panic 时 `post_save_task_pending` 永远 `true`,**`blocking = true` session 永久 UI 锁**(最严重,因为破坏实际使用);
    3. `SERIAL_WORKERS.lock().expect("mutex poisoned")` 在任一锁持有者 panic 时,**下一次 lock 直接 process abort**(整个 app 终止).
  - **修复 1**(`src/io.rs` `spawn_write_job` / `run_post_save_blocking`):两个后台线程都套 `std::panic::catch_unwind(AssertUnwindSafe(...))`,panic 负载转成 `Err("写盘线程 panic: <描述>")` 经 `tx.send(...)` 正常输出,UI 端走到与普通 Err 完全一致的错误反馈路径(toast / `last_save_error` / 错误历史).`panic_payload_to_string` helper 把 `Box<dyn Any+Send>` 负载(`&'static str` / `String` / 其它)转成可读字符串,兜底"未知".
  - **修复 2**(`src/app/mod.rs` `poll_write_results`):Disconnected 分支也写 `last_save_error`,防御 catch_unwind 没覆盖的边缘退出(线程初始化失败 / `or_insert_with` 闭包内早退).
  - **修复 3**(`src/app/mod.rs` `poll_write_results_all_sessions`):把 `Failed(err)` 通过 `show_toast_error` 推到 toast,与手动 Apply 路径行为对齐(auto-save 失败以前只在状态栏显示,现在持久弹 toast).
  - **修复 4**(`src/app/notifications.rs` `drain_post_save_summaries`):post_save_rx Disconnected 时清 pending 并补发 `failed=1` summary,让 `blocking=true` session UI 永远能解锁;同时累计 disconnect 计数,一次弹 persistent toast.
  - **修复 5**(`src/io.rs` `SERIAL_WORKERS` lock):`expect("mutex poisoned")` 改为 `unwrap_or_else(|p| { info!(...); p.into_inner() })` 恢复被 poison 的 mutex;`thread::Builder::new().spawn(...).ok()` 显式吞 spawn 失败;`sender.send(...)` 失败时通过 `SendError<SerialJob>` 拿回原 job,把 caller 的 `tx` 提给 UI 端发 `failed=1` summary,避免 `blocking=true` session 永久锁.
  - **新增 helper**(`src/io.rs`):`truncate_for_thread_name` 把任意字符串安全截短到 OS 线程名 15 字节上限(替换非 ASCII 为 `_`),用于 serial worker 的 `Builder::name(...)`.
  - **测试覆盖**:
    - `src/io.rs` 单元测试新增 8 个:`panic_payload_*` (3 个,三种 payload 类型)+ `spawn_write_job_panic_payload_becomes_outcome_err` + `spawn_write_job_happy_path_unchanged` + `truncate_for_thread_name_*` (3 个,长度/非 ASCII/保留字符).
    - 新增 `tests/write_job_panic_regression_test.rs`(5 个):`spawn_write_job_panic_payload_roundtrips_through_channel_as_err`、`panic_payload_to_string_handles_*`(3 个)、`post_save_summary_debug_includes_failed_count`.
    - 全套测试零回归(220 lib + 5 new + 596 已有 = 821 个测试全部 PASS,clippy `-D warnings` 零警告,`cargo fmt --check` 无 diff).

- **`write_atomic` / `save_manifest` 接入 fsync 兜底,断电 / OS 崩溃后 metadata 与内容错位防护**:
  - **背景**:之前 `write_atomic` / `save_manifest` 都是 `fs::write(tmp) → fs::rename(tmp, path)` 两步,既没 `File::sync_all()` 也没对 tmp 做 fsync。POSIX `rename(2)` 只保证文件名切换原子,不保证数据已落盘。用户按 Apply 后立刻强制关机时,新内容可能因 page cache 未刷而全丢;或者 `fs::rename` 后的目录 mtime 更新未刷盘,造成下次启动 `read_mtime` 读到旧 mtime 触发 watcher 误判外部修改。
  - **修复**(`src/io/output.rs` `write_atomic` / `src/io/manifest.rs` `save_manifest`):完整 POSIX 严格原子写盘:`fs::write(tmp) → fsync(tmp) → fs::rename(tmp, path) → fsync(parent)`。新增 `fsync_quietly` helper,失败仅记 info 日志,不阻塞写盘路径(`fsync` 失败通常意味着 OS 硬件故障,此时继续走 fsync 也无法修复,真实数据会通过 OS 内核尽力刷出)。
  - **测试覆盖**:`src/io.rs` 新增 `save_manifest_after_fsync_round_trip_bytes_unchanged` 守护 happy path 内容字节级一致 + 二次 save 在原文件已存在场景下覆盖成功(守护 Windows rename 行为)。全套测试零回归。

- **修复 schema 自动重载静默覆写用户本地编辑** (H-IO-6):
  - **背景**:`poll_schema_reload_results` 在收到 successful outcome 时执行
    `s.schema = new_schema` → `s.state.retain_for_schema(&s.schema)` → `s.mark_dirty()`,
    其中 `retain_for_schema` 会 discard 新 schema 中不再存在的字段值,`mark_dirty` 触发 auto-flush 把"retain 后的 state + 旧字段被 evict 的值"写回磁盘。用户用 `vim` 等外部编辑器修改 `schema.json` 期间在 Configen UI 里手输的字段值会被静默覆盖,而 UI 上**没有任何 toast / 告警**提示本地编辑被丢弃。
  - **修复**(`src/app/mod.rs` `poll_schema_reload_results`):在 `apply new_schema` 前先 snapshot
    `s.state.is_dirty() || s.dirty || s.manual_pending`,若值为 true 则 apply 后通过 `notifications::show_toast_error` 弹一条 persistent 红字 toast,明确告知"本地未保存编辑被覆盖(id=...)"。clean 路径不引入任何噪声 toast。
  - **测试覆盖**:新增 `tests/schema_reload_dirty_warning_test.rs`(2 个):
    `poll_schema_reload_warns_when_local_edits_pending` 验证 dirty session 弹 persistent 文案含 "本地未保存编辑被覆盖" 的 toast;
    `poll_schema_reload_does_not_warn_when_no_local_edits` 控制组验证 clean session 不弹 dirty warning toast。
  全套测试零回归,clippy 零警告,fmt 无 diff。

- **修复 `resolve_watched` 在文件首次 watcher 时漏报事件** (H-W-10):
  - **背景**:`WatcherHub::watch(path, target)` 用 `canonicalize_path(path)` 解析路径;`canonicalize_path` 在文件**不存在**时 `unwrap_or_else(|_| p.to_path_buf())` 退回到原路径,watched 表里存的是非 canonical fallback key。文件实际被外部程序创建后,`notify` 后台推送的事件 path 是 canonicalize 后的真实路径,与 watched key 字符串不等,导致 `resolve_watched` 直接 `HashMap::get(path)` 漏报;反向的 `parent` fallback 也只在 watched 是目录时有效,对单文件场景不可靠。这是"新创建的 output 文件首次 watcher 永久失效"的根因。
  - **修复**(`src/watcher.rs` `resolve_watched`):匹配顺序拓展为 4 步 — 直接相等 → parent 目录 → 双侧 canonical → 单侧 canonical(按 (parent, file_name) 元组匹配,专门覆盖 watched 时文件不存在的 race)。任一命中立即短路返回。
  - **测试覆盖**:`src/watcher.rs` 内 `#[cfg(test)] mod resolve_watched_tests` 新增 3 个守护:
    `resolve_watched_matches_canonical_event_against_noncanonical_watch`(主场景),
    `resolve_watched_falls_back_to_parent_dir`(目录级 fallback 不退化),
    `resolve_watched_handles_event_with_different_canonical_form_than_watch`(symlink 边界场景)。
  全套 830 个测试零回归,clippy 零警告,fmt 无 diff。

- **修复 `apply_now` 漏报 `state.dirty`,Cmd+S 静默失效** (H-IO-5):
  - **背景**:`apply_now` 之前在第 1 步用 `s.manual_pending || s.dirty` 判定"是否有未应用编辑",**漏掉了 `s.state.is_dirty()`** 这一第三态。用户在同帧内编辑 TextEdit / SelectableLabel + 按 Cmd+S 时,`set_with_undo` 已把 `state.dirty = true` 但 `session.dirty` 还没在 `render_active_form` 末尾被 flush,旧路径误判 has_unapplied = false → 弹"没有未应用的修改" toast → 本帧编辑被推迟到下一帧才被 flush。键盘党会觉得 Cmd+S 失效。
  - **修复**(`src/app/mod.rs` `apply_now`):第 1 步 dirty 判定改用 `SchemaSession::has_unsaved_changes` 这个统一 helper(`state.is_dirty() || self.dirty || self.manual_pending`),三态完整覆盖,不再漏报。
  - **测试覆盖**:新增 `tests/apply_now_dirty_state_test.rs`(4 个):
    `apply_now_writes_when_manual_pending_is_true`、`apply_now_writes_when_session_dirty_is_true`(守护不再回归)、
    `apply_now_reports_no_changes_when_all_clean`(控制组,clean session 仍弹原始 toast)、
    `has_unsaved_changes_tristate_contract`(直接契约断言)。
  全套 837 个测试零回归,clippy 零警告,fmt 无 diff。

- **`process_watcher_event` 自写识别加 30 秒宽限期**(H-W-9,Round 2):
  - **背景**:`process_watcher_event` 之前两个"自写"分支(`write_in_progress=true` 与 `mtime 相等`)都没有时间上限 —
    1. 异常长 spawn_write 期间(> 30s)用户在外部编辑 output,事件被无条件吞掉;
    2. 写盘完成后 mtime 与 session.output_mtime 相等,但同一秒内外部再写盘(APFS / FAT32 / SMB 等低精度 FS,以及 macOS 上巧合的同秒双写),事件被错误识别为自写。
  - **修复**(`src/app/mod.rs`):新增 `WRITE_IN_PROGRESS_GRACE` 与 `MTIME_EQUAL_GRACE` 两个常量(均 30s)卡死自写识别有效期;超过时间窗的事件不再被默认跳过,走 `apply_external_overrides` 正常路径。`write_in_progress=true && elapsed > GRACE` 时额外打 info 日志,提示后台写盘可能被阻塞。
  - **测试覆盖**:`tests/output_self_write_regression_test.rs` 新增 2 个守护:
    `process_watcher_event_does_not_skip_write_in_progress_past_grace`、`process_watcher_event_does_not_skip_mtime_match_past_grace`。
  全套测试零回归,clippy 零警告。

- **`spawn_write_job` 与 `poll_schema_reload_results` 新增 `schema_epoch`,防止旧 schema state 覆盖新 schema 期间的用户编辑** (H-IO-4,Round 2):
  - **背景**:`spawn_write_job` 在 t0 把 `self.schema.clone()` + `self.state.values.clone()` move 进后台线程;UI 线程在 t0+10ms 可能因为 watcher 事件 / 用户 reload 按钮改了 `self.schema` 和 `self.state.values`。后台线程在 t0+50ms 写盘用的是 t0 的快照 → 用户能看到 UI 是新 schema / 新 state,但下次启动 `read_output` 又把旧值加载回来,schema 改动仿佛没生效。
  - **修复**:
    - `SchemaSession` 新增 `schema_epoch: u64`,每次 `s.schema = new_schema` 时 `wrapping_add(1)`(`poll_schema_reload_results`)。
    - `WriteResult` 新增 `schema_epoch` 字段,与 `post_save` / `path` / `outcome` 同级。
    - `spawn_write_job` 加 `schema_epoch: u64` 入参,spawn 时快照写进 WriteResult。
    - `poll_write_results` 收到 WriteResult 时若 `result.schema_epoch != self.schema_epoch`,视为"reload race"——丢弃 WriteResult(不清 dirty、不更新 `last_save_at` / `output_mtime`、不跑 post_save),返回 `Failed` 并写 `last_save_error` 提示用户。
  - **测试覆盖**:`tests/schema_epoch_regression_test.rs` 新增 2 个守护:
    `poll_write_results_accepts_write_result_with_matching_epoch`(happy path 不退化)、
    `poll_write_results_discards_stale_epoch_result`(核心 race 路径)。
  既有 5 个直接构造 `SchemaSession` 的回归测试文件(bug_repro_test / output_reload_test / output_reverse_watch_regression_test / output_self_write_regression_test / state_test)同步加 `schema_epoch: 0` 字段。
  全套 835 个测试零回归,clippy 零警告,fmt 无 diff。

- **修复 x86 Mac 自动保存模式下错误弹出 "Reload from disk" 提示**:
  - **背景**:自动保存模式下,用户编辑 item 触发 `spawn_write_job` 后,后台线程写盘会经 `notify` 触发 `OutputChanged` 事件。x86 Mac 上 FSEvents 推送 DataWrite 事件经常比 mpsc 后台写盘结果更早到达 UI 线程,此时 `session.output_mtime` 还是 spawn 前的旧值,`cur_mtime` 已是磁盘新值,原 BUG1 修复的"mtime 一致 = 自写"判断失败 → `has_unsaved_changes() = true` 错误进入 dirty 分支 → 错误弹出 "output 被外部修改" toast 与 "↻ Reload from disk" 按钮,提示用户覆盖本地编辑(实际上 Configen 自己正在自动保存)。
  - **修复 1(`src/app/mod.rs` `process_watcher_event`)**:`spawn_write_job` 设置 `write_in_progress = true` 之后,任何 `OutputChanged` 事件都视为自写盘事件并跳过 `apply_external_overrides`,等 `poll_write_results_all_sessions` 回来再统一更新 `output_mtime`。这个窗口覆盖 `fs::write` 中、`fs::write` 完成但 `read_mtime` 未到、mpsc 未到达 UI 三个阶段,比 mtime 一致判断更早且更可靠。
  - **修复 2(`src/app/mod.rs` `ui()` 帧顺序)**:把 `poll_write_results_all_sessions` / `poll_schema_reload_results` 调到 `drain_and_process_watcher_events` 之前,大多数平台(mpsc 比 FSEvents 快)上 WriteResult 会被先消化,`output_mtime` 提前更新,drain 时 mtime 一致判断命中。两个修复正交,组合后无已知失效场景。
  - **测试覆盖**:`tests/output_self_write_regression_test.rs` 新增 3 个回归测试:核心场景(`write_in_progress=true` + dirty + mtime 变化 → 不进 pending_external_changes、不弹外部修改 toast、本地编辑保留)、控制组(`write_in_progress=false` + dirty + mtime 真变 → 仍正确排队)、`mtime` 一致路径(`write_in_progress=false` + mtime 一致 → 仍正确识别为自写)。全套测试零回归。

- **侧栏 `+` 按钮弹出的"选择 schema"对话框支持 `.toml` schema** (H-SCHEMA-1):
  - **背景**:`add_schema_via_dialog` (`src/app/mod.rs`) 写死 `add_filter("JSON", &["json"])` + 标题 `"选择 schema.json"`,导致用户在原生 dialog 里切不到 `.toml` schema。但后端 `parse_schema_with_warnings` (`src/schema/parse.rs:104-127`) 早已按 `source_path` 扩展名分发到 `serde_json::from_str` / `toml::from_str`,UI 能力落后于后端,等于"功能可用但用户不可达"。`manifest.lock_edits` 字段控制是否显示 `+` 按钮,与 filter 内容无关,即便 lock_edits=false 也走的是同一个错误 filter。
  - **修复**:
    - `src/app/mod.rs` 顶部 const 区域新增 `pub const SCHEMA_FILE_EXTS: &[&str] = &["json", "toml"]`,作为"UI 与后端能力契约"的单一来源。
    - `add_schema_via_dialog` 把 filter 改为 `add_filter("Schema", SCHEMA_FILE_EXTS)`,标题同步改为 `"选择 schema 文件"`,避免误导用户以为只能选 JSON。
    - `src/app/sidebar.rs` `+` 按钮 hover_text 从 `"添加 schema.json 到 manifest"` 改为 `"添加 schema 文件到 manifest"`,文案与新能力对齐。
  - **测试覆盖**:`tests/multi_session_test.rs` 新增 `add_schema_via_dialog_filter_includes_toml`,断言 `SCHEMA_FILE_EXTS` 同时含 `"json"` 与 `"toml"` 且扩展名不带前缀点(防有人误写成 `"*.json"`,rfd 会按字面量匹配)。
  - **不在本次范围**:`open_output_dialog` (`src/app/mod.rs:763-777`) 同样写死 JSON filter,output 文件确实也支持 TOML(见 `OutputFormat` 枚举);用户本次未报此 BUG,留作后续 PR 单独修,避免一次改动影响面过宽。
  全套测试零回归,clippy 零警告,fmt 无 diff。

- **`add_schema_path` 拒绝加载失败的 schema,不再静默添加** (H-SCHEMA-2,与 H-SCHEMA-1 同次修复合并):
  - **背景**:与 H-SCHEMA-1 同步审计发现,`add_schema_via_dialog` 此前写的是 `let _ = load_schema_for(&path);`,**完全丢弃加载结果**。坏 JSON / 坏 TOML(整体反序列化失败、文件不可读、配置路径冲突)会被静默 `push` 进 `manifest.schemas`,然后 `save_manifest` 落盘 + `activate(&id)` 激活新 tab —— 走完整个"成功添加"流程。等 UI 渲染才发现 `load_schema_for` 返回了 `default_schema()`,警告 toast 姗姗来迟。用户体验:看到"已添加 schema: foo" toast,但打开 tab 看到 default schema,既找不到自己刚选的配置项,又莫名奇妙多了个 manifest 条目。
  - **修复**(`src/app/mod.rs`):
    - 把 `add_schema_via_dialog` 拆成 IO + 逻辑两层:`add_schema_via_dialog()` 只负责 `rfd::FileDialog::pick_file()` + 调 `add_schema_path(path)`;新增 `add_schema_path(&mut self, path: PathBuf)` 承载"校验 + push + save + activate"逻辑,可被 integration test 直接调用(避开 native dialog)。
    - `add_schema_path` 在 push 之前检查 `load_schema_for` 返回的 `Option<SchemaLoadWarning>`:`Parse` / `Read` / `PathConflict` 视为致命警告,弹 toast `"schema 加载失败 ({:?}), 已拒绝添加到 manifest: <detail>"` 后直接 return,不进 push、不进 save。`FormatPathMismatch` 是用户故意写的 output.format vs path 扩展名不匹配,继续允许添加(UI 路径会自己弹软警告)。
  - **测试覆盖**:`tests/multi_session_test.rs` 新增 3 个守护:
    - `add_schema_path_rejects_unparseable_json`(坏 JSON 整体反序列化失败 → 拒绝);
    - `add_schema_path_rejects_unparseable_toml`(坏 TOML 整体反序列化失败 → 拒绝;H-SCHEMA-1 启用 toml 后这条更要紧);
    - `add_schema_path_accepts_well_formed_toml`(happy path:合法 toml schema 仍能正常 push + save,守护修复不能误伤合法路径)。
  - **额外收益**:`add_schema_path` 拆出来之后,任何想绕过 native dialog 自动化测试 schema 添加流程的代码(比如未来的 CI / fixture 注入)都有了干净的 Rust 入口。
  全套测试零回归,clippy 零警告,fmt 无 diff。

## [0.5.2] - 2026-08-25

> 本节是历史上 [Unreleased] 区域在 0.5.2 发布时整体迁移的内容,涵盖 `ShellCommand.serial` 串行执行模式、`PostSaveConfig.blocking` 阻塞执行模式与 4 个样式自定义字段,以及 `read_output` `groups.items` 读取 BUG 修复 (PATCH).

### Added (新功能)

- **`ShellCommand` 新增可选 `serial` 字段(命令串行执行模式)**:
  - **背景**:`post_save` / `actions[].commands` 的命令按 fire-and-forget 并发 spawn。用户快速切换 string_enum 选项(如灰色→蓝色→灰色)时,多个 `rsync` 进程并发跑同一文件,`stat` 与 `open` 之间的 rename 错位 + `is uptodate` 误判会让远端拿到不一致的快照。
  - **新增字段**:`serial: bool`,默认 `false`(并发 spawn,与历史行为一致),`post_save.commands` 与 `actions[].commands` 共用的 `ShellCommand` 类型自动获得支持,向后兼容。
  - **语义**:`serial = true` 时,所有相同 `command` 字符串的触发(auto-save / manual-save / ItemAction 点击 / 外部 reload 引起的 post_save)通过一个共享的后台 worker 按到达顺序串行执行,保证同一时刻只有一个该命令的实例在运行;同一列表里其他 `serial = false` 命令仍按 fire-and-forget 并发。
  - **实现位置**:`ShellCommand.serial` 位于 `src/schema/mod.rs`;`run_post_save_async`(`src/io.rs`) 拆出共享的 `run_post_save_blocking`,串行路径通过全局 `SERIAL_WORKERS: LazyLock<Mutex<HashMap<String, mpsc::Sender>>>` 表按 `command` 字符串路由到对应 worker(`serial_worker_loop` 永久阻塞 `recv`),并发路径保持原始 `thread::spawn` 零行为差异。
  - **测试覆盖**:`tests/io_test.rs` 新增 7 个守护测试:字段默认值 / PostSave 解析 / ItemAction 解析 / 串行 worker 发 Summary / 同名命令共享 worker(串行耗时)/ 不同命令独立 worker(并行耗时)/ `serial=false` 并发回归保护。全套 802 个测试零回归,clippy `-D warnings` 零警告。
- **`PostSaveConfig` 新增可选 `blocking` 字段(命令阻塞执行模式)及 4 个可选样式字段**:
  - **背景**:post_save 命令默认在后台线程 fire-and-forget 执行,界面从不等待。用户需要"保存后命令执行期间禁止整个界面操作、等待执行完毕"的同步场景,且常常需要定制居中提示的文案、背景色、文字颜色与字号。
  - **新增字段**:
    - `blocking: bool`,默认 `false`(异步,界面不阻塞,与历史行为一致),只作用于 `post_save` 块。
    - `blocking_text: Option<String>`(居中提示文案,缺省走内置"正在执行保存后命令…")。
    - `blocking_background: Option<String>`(背景色,支持 `#RRGGBB` / `#RRGGBBAA` / `none`,缺省走主题色)。
    - `blocking_color: Option<String>`(文字颜色,同背景色格式,缺省走主题文字色)。
    - `blocking_size: Option<f32>`(字号 px,缺省走 `body_size`)。
  - **语义**:`blocking = true` 时,写盘成功触发 post_save 后,整个界面(菜单栏 / 表单控件)被禁用并显示居中提示,直到所有命令执行完毕(成功或失败)才自动解锁;命令仍在后台线程执行,不卡死事件循环。提示文案与样式可自定义,全部缺省时保持默认外观。与 `commands[].serial` 正交,可组合使用。字段按钮 `actions[]` 无 blocking 概念,始终异步。
  - **实现位置**:`PostSaveConfig.blocking` 及样式字段位于 `src/schema/mod.rs`(`validate_post_save` 透传);UI 渲染层(`src/app/mod.rs` CentralPanel)根据 `post_save_task_pending && cfg.blocking` 用 `ui.disable()` 锁定整个界面并叠加居中提示(`trimmed_or_default` 取文案、`parse_color` 解析颜色、`RichText` 应用颜色字号、`Frame::fill` 渲染背景),`src/app/keyboard.rs` 保存快捷键同步短路。执行架构零改动,复用既有 `post_save_task_pending` / `drain_post_save_summaries` 状态。
  - **测试覆盖**:`tests/schema_test.rs` 新增 6 个解析测试(blocking 缺省 false / 显式 true 透传保留 / 样式字段缺省 None / 样式字段显式透传保留 / 默认值路径 / 自定义值路径);全套测试零回归。

### Bug Fixes

- **`read_output` 修复 `groups.items` 嵌套路径无法被读取的 BUG**(长期潜伏,本次 PATCH 修复):
  - **症状**:字段声明在 `[[groups.items]]` 时,从磁盘读 output 文件**永远**得到空 `overrides` HashMap — 冷启动后所有 group 内字段都被回退到默认值;`reload_policy = "on_change"` 外部修改也完全不触发响应.
  - **放大器**:`option_values` 功能让此 BUG 从"用户不太注意"变成"立刻可见" — state 持久化 mapped value 后,重启读不到就回退 default mapped value,UI 上反映为"选了绿色重启变回蓝色".
  - **根因**:`src/io/output.rs::read_output_json` / `read_output_toml` 的循环仅遍历 `&schema.configs`(顶层),未遍历 `schema.groups[].items`.`take_at_path` / `take_at_path_toml` 已正确处理 `.` 分隔的嵌套路径,只是上游循环的范围不对.
  - **修复**:两处循环统一改为 `for item in schema.all_items()`(顶层 configs + 所有 group.items,带去重).改动 5 行(2 处对称),与既有 `from_schema` / `from_schema_with_overrides` 已用的 `all_items()` 路径对齐.
  - **测试覆盖**:`tests/io_test.rs` 新增 4 个守护测试:`read_output_json_picks_up_groups_items_nested_keys` / `read_output_toml_picks_up_groups_items_nested_keys` / `read_output_json_picks_up_groups_items_with_option_values` / `read_output_key_at_top_level_can_look_like_group_path`.既有的 17 个测试套件全部 PASS(零回归).
  - **影响面**:仅影响"字段声明在 `[[groups.items]]` 且 output 是嵌套对象"的 schema.顶层 configs 路径完全不受影响 — 早已工作正常.

## [0.5.1] - 2026-08-25

> 本节是历史上 [Unreleased] 区域在 0.5.1 发布时整体迁移的内容,涵盖 [[groups]] hidden/show_when、`Cmd/Ctrl+S` Apply 快捷键、`section_order` 源序渲染、文档版本同步,以及 0.5.0 → 0.5.1 的 `read_output` `groups.items` 读取 BUG 修复 (PATCH).

### Added (新功能)

- **`[[groups]]` 顶层支持 `hidden` / `show_when`**:
  - 新增字段:`hidden: bool` (缺省 `false`) 与 `show_when: Option<ShowWhenSpec>` (缺省 `None`).
  - 语义与 `ConfigItem` 完全对称 — `hidden = true` 永远不渲染整组;`hidden = false` + `show_when` 不满足时整组跳过(header / accent / `description` / items / `empty_message` 全部不绘制、不占布局).
  - 支持三种条件形态:`Single` `{key, equals}` / `All` `{all: [...]}` / `Any` `{any: [...]}` — 与 `ConfigItem.show_when` 同.
  - group 内 item 的 `show_when` 与 group 的 `show_when` 各自独立判断:group 隐藏时 item 不会被遍历到;group 显示时 item 按自身条件决定.
  - state 中各 item 的值与 group 是否显示无关,output 仍写入全部 item.
  - 实现位置:`ConfigGroup::is_visible` 位于 `src/schema/mod.rs`(复用 `evaluate_show_when`),短路下放至 `src/ui.rs::render_group` 头部,与 `ConfigItem::is_visible -> render_item` 模式一致.
  - `[[groups]]` 顶层误用 item 专属字段(如 `type` / `divider` / `format` / `number_widget`)时,解析阶段发 `info!` 警告提示误用 — `src/schema/parse.rs` 新增 `GROUP_MISUSE_FIELDS` 常量 + `warn_group_field_misuse` 函数(TOML / JSON 双格式覆盖).
- **新增 `Cmd/Ctrl+S` 快捷键触发 Apply**:
  - 在 manual mode 下,`Cmd+S`(macOS)/ `Ctrl+S`(Win/Linux) 等价于点击 Apply 按钮,
    与既有 `Cmd/Ctrl+Enter` 并存(S 为主要路径,Enter 保留为 legacy 兼容).
  - Edit 菜单 Apply 项旁显示快捷键提示 `⌘S` / `Ctrl+S`,通过 `egui::Button::shortcut_text()` 实现,
    与现有按钮样式一致.
  - 焦点行为:始终生效(包括文本输入框获得焦点时),与浏览器/VSCode 一致.
  - 实现位于 `src/app/keyboard.rs` 的 `handle_keyboard_input`,
    与既有的撤销/重做/重置全部快捷键共用一次 `ctx.input` 快照(避免每帧多次穿过 input 状态机的 rwlock).
- **`section_order` 按源文件顺序渲染顶层 `configs` / `groups`**:
  - 解析阶段从 raw TOML/JSON 扫描顶层两个数组的相对出现顺序,存入
    `ConfigSchema.section_order: Option<Vec<SectionKind>>`(`#[serde(skip)]`,
    内部计算产物,作者无需关心).
  - 渲染单 dispatch 按该顺序交错渲染顶层 `ConfigItem` 与整组 `ConfigGroup`;
    组内 items 顺序仍由 `group.items` 数组控制.
  - 解决父开关字段写在 group 之后却要"渲染在 group 之下"的阅读顺序痛点:
    `[[groups]] experimental_block { items = [...] }` 后跟 `[[configs]] enable_experimental`
    现在会以"整组在前、父开关在后"渲染.
  - fallback 兼容:`default_schema()` / 程序构造的 `ConfigSchema` /
    raw 解析失败路径全部走既有 3 阶段渲染,`section_order == None` 不影响
    100% 向后兼容;`all_items()` / `state.ordered_pairs` 写盘顺序 /
    `run_action` 查找语义三者不变.
  - 顶层 `configs` 中 `group = Some(k)` 但 key 未在任何 `group.items` 的项
    (orphan)与同 key 已在 `group.items` 内的项都保持原渲染语义(group.items
    优先,与 `all_items()` 既有 dedup 一致).
  - 配套依赖:`toml` crate 启用 `preserve_order` feature(原本仅 `serde_json`
    启用),保证 `toml::Value::Table` 的 iteration order 与文件一致.

### Documentation

- **文档全面对齐当前版本 `0.5.1`**:
  - README.md / docs/index.md / docs/development.md / docs/architecture.md / docs/style-guide.md 顶部"当前版本:0.5.0" 措辞统一改为 `0.5.1`;`VERSION` 与 `Cargo.toml` 的 `[package].version` 同步升级;`docs/style-guide.md` §24 标题从"本文档对应 v0.5.0"改成"本文档对应 v0.5.1".
  - 全部文档中"vX.Y.Z 起 / 适用版本 / 本文档对应"措辞以 `VERSION` 为唯一锚点,版本变更时遵循 [[version-sync-rule]] 持久化记忆.

### Bug Fixes

- **`read_output` 修复 `groups.items` 嵌套路径无法被读取的 BUG**(见上方 [Unreleased] 段的详细描述):
  - 修复前:任何 field 在 `[[groups.items]]` 时冷启动读不到 + `reload_policy = "on_change"` 完全失效.
  - 修复后:`read_output_json` / `read_output_toml` 都改为遍历 `schema.all_items()`,与 `from_schema_with_overrides` 对齐.
  - 测试:4 个新守护(`tests/io_test.rs`)+ 既有的 17 个测试套件全部 PASS.

## [0.5.0] - 2026-08-18

> 本节是历史上 [Unreleased] 区域在 0.5.0 发布时整体迁移的内容.涵盖 `spacing_scale` / `motion` 设计系统 / TOML 输出 / manifest TOML 支持 / 字段样式累计能力 / motion hover 单位桥接修复 / 版本号统一来源等多个 minor bump.

### Added (新功能)

#### 设计系统字段:`spacing_scale`

- **新增 `spacing_scale` 顶层字段**:接受 `xs` / `sm` / `md` / `lg` / `xl`,
  对应 2 / 4 / 8 / 12 / 16 像素,作为未显式写 `padding` / `margin` 的项的归一化默认值.
  字段级 `padding` / `margin` 显式值优先级最高;未配置 / 非法字符串一律视为未配置,
  保持 `[0,0,0,0]` 历史行为,100% 向后兼容 — 老 schema 完全不受影响.
  详见 [docs/style-guide.md §9](docs/style-guide.md) 与
  [ADR 0003](docs/decisions/0003-spacing-scale-and-motion.md).
- **新增 `src/schema/spacing.rs` 子模块**:`SpacingScale` enum + `as_px` / `padding` /
  `margin` helpers,与 `src/schema/font.rs` 同构(独立文件便于将来扩展).
- **新增示例**: `examples/schema.spacing-demo.toml`
  + 配套 JSON 版,演示「整套 xl 间距 + 字段显式覆盖」组合.
  (该文件后来并入 [`examples/schema.style-gallery.toml`](examples/schema.style-gallery.toml))
- **新增 14 个测试**:`schema::spacing_scale_tests` 8 个 (5 取值 / 大小写 / 缺省 /
  非法 / trim / TOML roundtrip / compute_views 透传 / 缺省零 padding) +
  `resolved_view_tests` 3 个 (Lg 注入 12 px / 显式覆盖 / 旧 API 零回归) +
  `schema_test` 2 个 gallery 守护.

#### 设计系统字段:`motion`

- **新增 `motion` 顶层字段** ([`MotionConfig`](src/schema/motion.rs) struct):
  - `hover_ms` / `focus_ms` / `transition_ms` (毫秒,`Option<u32>`,缺省 None → 0 ms 瞬切)
  - `easing` (`linear` / `ease_in` / `ease_out` / `ease_in_out` / `cubic`,大小写不敏感 + trim + 非法 → `linear`)
  - v0.2.0 仅 `hover_ms` + `easing` 消费:用 egui 0.35 `animate_bool_with_time` +
    `Color32` lerp 实现 hover 背景色 / 边框色的平滑过渡.
  - `focus_ms` / `transition_ms` 字段先暴露,后续 PR 落地消费侧(egui
    `CollapsingHeader` / `set_visuals` 路径).
  - 100% 向后兼容 — 老 schema 零感知.
- **新增 `src/schema/motion.rs` 子模块**:`MotionConfig` struct + `EasingKind` enum
  (Copy) + `apply(t)` 缓动函数实现,无外部依赖.
- **新增示例**: `examples/schema.motion-demo.toml`
  + 配套 JSON 版,演示「hover 120 ms ease_out」组合 + 4 类 hover 场景.
  (该文件后来并入 [`examples/schema.style-gallery.toml`](examples/schema.style-gallery.toml))
- **新增 21 个 motion 单元测试**:`schema::motion_tests` 10 个 (TOML roundtrip /
  部分字段 / 缺省值 / easing 5 取值识别 / 大小写 / trim / 非法回退 /
  has_hover_animation / motion_config getter) + `motion.rs` 内部 `#[cfg(test)] mod`
  11 个 (apply_easing 5 个单调性测试 / from_str_kind 5 个 / builder / has_hover_animation)
  + `schema_test` 2 个 gallery 守护.

#### 渲染层集成

- `src/ui.rs::render_item` 接入 hover 进度计算:
  - 仅当 `v.motion_hover_ms > 0` 时用 `ctx.animate_bool_with_time(id, hovered, ms)`
    计算 0→1 进度,经 `v.motion_easing.apply()` 缓动后 lerp 背景色 / 边框色.
  - `motion_hover_ms == 0` 时走瞬切路径(零回归).
  - 新增 `lerp_color32(from, to, t)` 4 行手写(egui 0.35 无内置 Color32::lerp),
    不引入第三方依赖.
- `src/schema/style.rs::ItemResolvedView` 加 2 个 Copy 字段:`motion_hover_ms: u32`
  与 `motion_easing: EasingKind`.新增 `for_item_with_motion` / `for_group_with_motion`
  重载,让 motion 独立于 spacing_scale 传播.
- `src/app/mod.rs::compute_item_views` / `compute_group_views` 提取 schema 顶层 motion,
  与 spacing_scale 独立地注入到 view,实现「未设 spacing_scale 但设了 motion」的场景.
- `ConfigSchema::motion_config()` getter 方便外部消费.

### Documentation

- **新增 `docs/style-guide.md` §6–§13 设计系统 8 章**:设计原则 / 推荐调色板
  (5 套) / 字号梯度 / 间距栅格 / 暗色模式行为 / 动画原则 / 可访问性 / 快速入门
  8 个最小可复制片段.原 §6–§27 章节编号顺延至 §14–§35,原 §28 下沉为「附录 A:
  ItemResolvedView 缓存(内部)」.
- **新增 ADR**: [0003-spacing-scale-and-motion.md](docs/decisions/0003-spacing-scale-and-motion.md)
  — 背景 / 决策 / 权衡 / 后果.
- **`docs/index.md`** 加设计系统入门指引,style-guide.md 行注明「35 章 + 附录 A」.
- **`docs/architecture.md`** 新增「样式与设计系统」小节,描述字段级 +
  工作区级双层解析.
- **`docs/development.md`** 新增「修改样式系统」5 步流程 + 硬规则
  (spacing_scale / motion 不联动 toast / 状态栏).
- **`README.md`** 功能列表加 `spacing_scale` / `motion` 描述,「UI 样式定制」引导段加
  §6–§13 设计系统指引.
- **Cargo.toml 版本 bump 0.0.8 → 0.2.0**:首次 minor bump,标志顶层样式 token
  公开 schema 字段稳定.

- **修复 README `安全建议` 章节内容错位 BUG**:原 README 中 `### 安全建议` 标题下只剩 1 条 bullet,而 4 条真正的安全建议(`普通 CLI 优先使用直接执行模式` / `shell 模式引用` / `脚本路径绝对路径`)却错误地出现在 `### repaint_interval_ms` 章节尾部,成为无标题的孤儿列表.已统一归位到 `安全建议` 标题下.
- **新增 `docs/index.md`**:作为整个项目文档的导航中心,按"使用者 / 二次开发者 / 打包人员"三类角色给出"按需速查"路径,并列出全部文档清单与维护约定.
- **新增 `docs/decisions/` 目录 + 两份 ADR**:
  - [0001-schema-dotted-path-keys.md](docs/decisions/0001-schema-dotted-path-keys.md) — schema key 点号路径产生嵌套 JSON output 的设计决策.
  - [0002-toml-preserve-on-rewrite.md](docs/decisions/0002-toml-preserve-on-rewrite.md) — TOML output 走 preserve-on-rewrite 而非全量重建的权衡.
- **README 顶部新增目录与"第一次接触"引导**:30 秒快速开始入口 + 各章节直链.
- **`docs/style-guide.md` 新增目录**:28 个章节的快速跳转链接.
- **修复 README 锚点断链**:`[\`ShellCommand\`](#-post_save)` → `[\`ShellCommand\`](#post_save)`.
- **README 末尾"工程文档"小节扩展**:从 2 个链接扩展为 5 个(导航 / 架构 / 开发 / 样式 / 决策).

- **示例 schema 增字段覆盖 + TOML 全面注释**:`examples/schema.example.toml` / `examples/schema.example.json` 同步扩展:`align` / `width` / `format = hex` / `format = duration_seconds` / `preset = flat` / `choices_style = segmented` 等. 同时把 `choices_style` 从 radio 升级为 segmented 演示更直观的分段控制器. 字段数量 / 顺序 / `key` / `type` / `label` / `default` 仍与 `default_schema()` 严格对齐 (`default_schema_configs_match_example` 测试锁定).

### Added (新功能)

- **新增 5 个 schema 示例 + 守护测试**:
  - `examples/schema.cli.toml` + `examples/schema.cli.json` — CLI 工具(`ctool`)真实场景:8 个字段 + advanced group + post_save 钩子.
  - `examples/schema.dev-server.toml` — 本地开发服务器(`devserve`):server / network.tls / cache / logging 四组,演示 `show_when` 的 `Single` 与 `Compound(All)` 两种语法.
  - `examples/schema.theme-gallery.toml` — 视觉样式画廊:9 组共 30+ 字段,覆盖 7 种 `preset` / 4 种 `accent_position` / 3 种 `emphasis` / 3 种 `divider_style` / hover / 辅助文本独立颜色 / `align`+`width` / `multiline_label` / 容器细节.
  - `examples/schema.actions-gallery.toml` — Action 按钮画廊:7 组共 11 个动作,覆盖单按钮 / `confirm` 二次确认 / 多按钮 / `actions_align` / `timeout` + `stop_on_error` / shell 模式 / `${output_path}` 变量替换.
  - 新增 `tests/schema_test.rs::gallery_*_parses_without_warnings` 5 个测试守护:任何人删了字段 / 改了解析逻辑 / 改了类型签名都能立刻发现.

#### output TOML 可靠性与结构抛光

- output 格式与 `.json` / `.toml` 扩展名不一致时产生非阻断告警，实际格式仍以 `output.format` 为准。
- TOML 预检递归定位嵌套 `null` 与异构数组的完整 key；数组表位于 schema footprint 外时完整保留。
- `OutputWriteError` 统一中文诊断并提供稳定的类型判断；output IO 拆分为 manifest、output、TOML 转换和原子写盘模块。
- 降低 macOS 系统字体测试对本机字体元数据的依赖，补充非法 TOML、重复写盘、数组表与数字类型回归测试。

#### output 文件 TOML 支持(Phase 2 · preserve-on-rewrite)

- `OutputConfig` 新增 `format` 字段(`"json"` / `"toml"`),缺省 `"json"` 完全向后兼容,既有 schema 反序列化零感知。
- `format = "toml"` 时写盘走 `toml_edit::DocumentMut` 的 read-modify-write 路径,语义与 manifest / schema 的 TOML 输入一致:
  - **保留**:用户手写的注释、`# TODO` 一类空行、key 的原始顺序。
  - **保留** schema footprint 外的自定义表(例如 `[user_added_table]`、`[post_save_meta]`)。
  - **覆盖**:schema 声明的 leaf 永远是当前 state 值(等同 JSON 全量 overwrite 在 leaf 层)。
  - **清理**:schema-managed table 内、不在 schema leaf 集合内的 stale key 会被清除(JSON-equivalent overwrite 语义)。
- 写盘前预检:**拒绝 `null` 字段与 heterogeneous `Array`**,失败时返回 `OutputWriteError::UnsupportedType { key, reason }`,原文件不动。第一个非法 key 立即报错。
- `read_output` 签名加 `format: OutputFormat`,内部 dispatch 到 `read_output_json` / `read_output_toml`,读端与写端格式必须一致。
- 新增公开错误枚举 `OutputWriteError`(`Io` / `Parse` / `UnsupportedType`),与 `ManifestError` 风格一致。
- UI:顶部 `schema: <path>` 行末尾追加 `(format: json)` / `(format: toml)` 标签,始终显示当前生效的格式便于确认。
- `schema_footprint` + `prune_schema_scope` 内部 helpers,负责清理 schema-managed 范围内的 stale leaves,同时保留范围外的内容。
- `schema.rs` 新增 `take_at_path_toml` 用于 TOML 读端的 dotted-path 解析。
- `OutputFormat::default() = Json`,旧 schema 100% 零行为变化。

#### 示例

- 新增 `examples/schema.example.output-toml.toml`:最小 `format = "toml"` demo schema,作为"如何切换"的复制模板。
- 新增 `examples/output-with-comments.example.toml`:手写带注释 + 自定义表 + stale leaf 的 output 文件,用来演示保留语义。
- `examples/parse_only.rs` 同步按 path 扩展名调 `parse_schema_with_warnings`,错误信息中文化。

#### Dependencies

- **新增** `toml_edit = "0.25"`(当前 0.25.x,与 `toml` 1.1 spec 对齐;由 ordian / epage 维护)
- 其它依赖 Phase 2 **不**做升级,留待独立 "deps refresh" PR

#### manifest / schema 支持 TOML(Phase 1)

- manifest 与 schema 文件现在既能是 JSON 也能是 TOML:`.toml` 扩展名触发 TOML 解析,`.json` / 其它走 JSON。**JSON 优先** 与既存用户行为不变。
- 自动发现层(`default_manifest_paths` / `locate_legacy_schema`)在每级查找同时 push `.json` 与 `.toml`,JSON 排在前。
- 显式 `CONFIGEN_MANIFEST=...toml` / `CONFIGEN_SCHEMA=...toml` 环境变量按其自身扩展名解析。
- 新增 `src/io.rs::ConfigenFormat` 枚举 + `detect_format(path)` 辅助函数,Phase 2 扩展可直接复用。
- 新增示例:`examples/manifest.example.toml` 与 `examples/schema.example.toml`(与 JSON 版完全等价,展示注释 / `[table]` 风格优势)。

#### Dependencies

- **新增** `toml = "1.1"`(1.x 当前稳定 1.1.4;1.x 在本计划用到的 `toml::from_str` / `toml::to_string_pretty` 与 0.8 API 兼容)
- 其它依赖 Phase 1 **不**做升级,留待独立 "deps refresh" PR



### Added (新功能)

#### UI 样式定制(详细见 [`docs/style-guide.md`](docs/style-guide.md))

- **ConfigItem 新增 20 个可选样式字段**(全部向后兼容):
  - 文字类:`emphasis` (strong/normal/weak) / `tooltip` (自定义 hover,空串关闭)
  - 容器类:`background` / `border_color` / `border_width` / `radius` / `padding` / `margin` / `preset` / `align` (left/center/right) / `width` (fill/auto)
  - 强调类:`accent` (行左侧色条) / `accent_width`
  - 装饰类:`description` (控件下方辅助说明) / `prefix` / `suffix` (label 前后装饰) / `divider` (行间分隔线:above/below)
  - 校验类:`min` / `max` / `step` (数字字段范围 + 步长) / `placeholder` (string hint_text) / `pattern` (格式提示)
  - 状态类:`disabled` / `hidden` (原有)
  - 归属类:`group` (引用顶层 groups[] 项)
  - 控件类:`choices_style` (string_enum 控件样式:dropdown/radio/segmented)
  - 排版类:`multiline_label` (超长 label 自动换行)
  - **新增** v0.0.10:`accent_position` (色条位置: left/right/top/bottom)
  - **新增** v0.0.10:`hover_background` / `hover_border_color` (hover 状态视觉反馈)
- **新增** v0.0.11:`description_color` / `description_size` (description 文本可独立配色与字号)
- **新增** v0.0.11:`prefix_color` / `prefix_size` / `suffix_color` / `suffix_size` (label 装饰文本独立样式)
- **新增** v0.0.11:`divider_style` (`solid` / `dashed` / `thick` / `double` / `dotted`) + `divider_width` + `divider_color` (行间分隔线完全可定制)
- **新增** v0.0.11:`actions_align` (`left` / `right`) 命令按钮可排在控件左侧或右侧
- **新增** v0.0.11:`ConfigGroup.empty_message` 空 group 占位提示
- **新增** v0.0.11:`accented` preset (浅色卡片 + 圆角 + 宽 padding,搭配 `accent` 一行拿到视觉强调)
- **新增** v0.0.12:数值字段 `format` (`raw` / `hex` / `bytes` / `si_bytes` / `duration_seconds` / `duration_ms` / `percentage` / `seconds`),UI 上 DragValue 旁边显示人类可读 hint(如 `5 MB`、`1h30m15s`),**不影响输出文件的值**
- **新增** v0.0.13:`ConfigItem.show_when` 条件显示字段.语法支持单条件 `{key,equals}` / AND `{all:[..]}` / OR `{any:[..]}`.条件不满足时整段消失(state 中值仍保留).
- **新增** v0.0.14:数值字段 `number_widget` (`drag` / `slider` / `stepper`).`slider` 走 egui::Slider 需配 min/max;`stepper` 是 `[-] 数字 [+]` 自定义三段;`drag` 是历史默认 DragValue.
- **新增** v0.0.15:`ItemAction.confirm` / `confirm_message` 危险命令二次确认。点击后先显示居中确认弹窗，只有用户明确确认后才执行；默认关闭，保持旧 schema 行为。

- **9 种 preset** 快速样式:
  - `card` / `flat` / `underlined` / `bordered` / `minimal`
  - `ghost` (透明无边框) / `pill` (大圆角胶囊) / `outlined` (2px 粗边框)

- **ConfigGroup 分组容器** + 顶层 `groups[]` 数组:
  - 内嵌 items + 独立容器样式
  - `default_open` / `collapsible` / `description` 配置
  - 独立的 `accent` 色条 / `preset` / `background` / `border_*` / `radius` / `padding` / `margin`
  - 渲染顺序:无 group 的顶层 configs → groups(按数组顺序)→ 带 group 字段但未被引用的项

#### 校验与解析

- `parse_schema_with_warnings` 新增 default 越界自动 clamp:
  - `default < min` 或 `default > max` → 静默修正到边界值,日志记录
- `validate_item` 新增 3 个错误类型:
  - `InvalidRange { min, max }`: min > max
  - `InvalidStep { step }`: step <= 0
  - `InvalidPattern { detail }`: trim 后空字符串
- `min` / `max` 在非数字类型上被忽略(不阻断启动)
- `pattern` 不引入 regex-lite 依赖,只校验非空;严格 regex 留待后续扩展

#### 文档

- 新增 [`docs/style-guide.md`](docs/style-guide.md) (692 行):
  - §1 字段分类速览
  - §2 单字段样式详解
  - §3 分组容器
  - §4 完整组合示例
  - §5 常见模式速查
  - §6 Rust 链式 API
  - §7 兼容性与迁移
  - §8 字段装饰
  - §9 增强 preset 表格
  - §10 完整字段参考表
  - §11 范围与格式
  - §12 FAQ (8 个常见问题)
  - §13 性能与调试
- README.md 字段表格扩展为 35 行,覆盖所有新字段

### Changed (变更)

- `schema.rs` 中 `ConfigItem` 加 PartialEq 派生(用于 ConfigGroup 等的 PartialEq)
- `ItemAction` / `ShellCommand` 加 PartialEq 派生
- `ui.rs` 重构 render_item,加入 frame 包裹 / accent 色条 / emphasis / disabled / hidden / divider 等
- 新增 `render_group` / `render_post_divider` 公开函数
- `apply_size_to_style` 保留原行为,字号缩放逻辑搬到 frame.show 闭包内

### Test Coverage (测试覆盖)

- 新增 **70+ 个测试**:
  - `schema::style_tests` (21 个): preset / emphasis / align / tooltip / serdes
  - `schema::style_extension_tests` (13 个): composed_label / divider 4 种输入 / preset 8 种 roundtrip
  - `schema::validation_extension_tests` (16 个): min/max/step/pattern 校验 / clamped_default / full_hint
  - `schema::choices_style_tests` (7 个): dropdown/radio/segmented / multiline_label
  - `ui_test` (16 个新增): hidden / disabled / preset / accent / group / prefix-suffix / divider / choices_style / multiline_label / range / placeholder 渲染
- 总测试数: **498+** (lib 94 + 7 个集成测试套件)
- `cargo clippy --all-targets -- -D warnings` ✓
- `cargo fmt --check` ✓

#### 字体自定义(`font` 顶层字段)

- **新增 `font.face` 字段**:family 内精确 face 选择,关键字模糊匹配(`"Bold"` / `"Bold Italic"` / `"Light"` 等).算法基于 weight + style 推导的关键词集合(不读 PostScript name,跨厂商命名差异不影响匹配).失败回退 weight/style best_match.
- **用户自定义字体**:schema 和 manifest 顶层新增 `font` 字段,支持配置
  全局默认字体(`family` / `style` / `weight` / `path`)和 label 默认字号(`default_size`)/颜色(`default_color`)。
  `family` 支持**逗号分隔的多字体 fallback 链**(如 `"Helvetica Neue, Helvetica, sans-serif"`),
  font-kit 按顺序尝试。
  优先级:`manifest.font` > 首个 schema 的 `schema.font` > 现有默认 CJK fallback。
  找不到字体时按 warn + 自动 fallback,不阻断启动。
- **重构 `fonts` 模块**:`CjkFontLoader` 重命名为 `FontLoader`,
  `build_cjk_font_definitions` 升级为 `build_font_definitions(user_cfg)`,
  新增 `apply_default_size(ctx, size)` 用于把 `default_size` 写入所有 `TextStyle.size`
  并按比例缩放 spacing。
- 新增 `schema::FontConfig` / `FontStyle` 公共类型,字段级 `size` / `color` 仍可覆盖全局默认。

#### 兼容性

- 旧 schema/manifest 文件无需任何改动,所有字段都是 `Option`,缺省时走原行为。
- `FontLoader::spawn(None)` 与旧的 `CjkFontLoader::spawn()` 等价;`install_cjk` / `build_cjk_font_definitions`
  保留为 deprecated 兼容函数。

### Fixed (修复)

- **Stepper 按钮 BUG**:`number_widget: "stepper"` 的 `+` / `-` 按钮只修改了局部值，却因错误依赖中间 `DragValue` 的 `Response.changed()` 而未写回 `AppState`。现已显式合并按钮与数字框的变化状态，点击后按 `step` 正确更新并进入 undo 历史。

- **UI BUG1**:鼠标悬停带 `hover_background` / `hover_border_color` 的字段时,整个
  字段被暖黄色覆盖,内部 label / checkbox / description 等控件完全看不清。
  根因:`render_item` 之前用 `painter_at(...)` 在 frame **之外** 重画一层
  `rect_filled` / `rect_stroke`,刚好覆盖在所有内部 widget 之上。
  修复:改用 egui 0.35 `Frame::begin` / `Frame::end` 模式,hover 时在 frame
  闭包内修改 `prepared.frame.fill` / `prepared.frame.stroke`,由 frame 自身绘制。
  这样 hover 背景/边框作为 frame 的一部分,不覆盖内部 widget。
- **UI BUG2**:每个字段的 label 文本在 UI 中出现两次(如 "启用日志 启用日志")。
  根因:`render_item` 在 `accent_position` 改造时新增了一次 `labelled_with_key`
  调用,但 `render_bool` / `render_enum` / `render_number` / `render_integer`
  / `render_string` 内部本来就已经画了 label,造成重复绘制。
  修复:删除 `render_item` 内两处 `labelled_with_key` 调用(label 由 `render_*`
  函数统一负责)。
- 新增 2 个回归测试 `render_item_does_not_render_label_twice` /
  `render_item_with_hover_paints_via_frame_not_painter_at` 防止 BUG 再次出现。


### Documentation

- **examples/ 目录整理为 7 个文件**(18 → 7):合并 `theme-gallery` + `spacing-demo` +
  `motion-demo` 为 `schema.style-gallery.toml`(样式 token + 顶层 spacing_scale /
  motion 全在一处);合并 `cli.{json,toml}` + `dev-server.toml` 为
  `schema.scenario-gallery.toml`(CLI 工具 + 本地开发服务器两个场景);`window` 9 字段
  并入 `schema.example.{json,toml}` 顶层;删除 `output-with-comments.example.toml`、
  `schema.example.output-toml.toml`、`parse_only.rs`(功能保留为 `cargo run` 启动验证).
  整体保留 JSON + TOML 两种格式(主参考双格式,画廊单 TOML).
- **测试同步**:`tests/schema_test.rs` 的 `parse_gallery` 块从 11 个测试精简到 3 个
  (style-gallery / actions-gallery / scenario-gallery);`tests/ui_test.rs` 与
  `src/schema/mod.rs` 新增 `window` 9 字段断言(`schema_example_demonstrates_window_extensions`
  + `example_schema_window_matches_window_features_demo`).

### Performance (性能)

#### `ItemResolvedView` 渲染期解析结果缓存

`render_item` / `render_group` 每帧每项都要读 [`ConfigItem`] /
[`ConfigGroup`] 的若干派生字段(强调 / 对齐 / 宽度策略 / preset / accent
颜色 / hover 颜色 / `parse_color` 等).这些字段的最终值要么需要走字符串
`trim` + `lowercase` + `match`(`*_kind()` 系列),要么需要 `parse_color`,
在大 schema(几十个字段) × 60 fps 下每帧会做几百次相同解析.

新增 `schema::ItemResolvedView`(`Copy` + ~80 字节),把上述派生结果在
schema 加载/重载时**一次性**算好并缓存到 `SchemaSession.item_views` /
`group_views`(按 key 索引);UI 渲染期间 `render_item(..., Some(&view))`
直接消费 `Copy` 的 view,跳过所有 `*_kind()` 与 `parse_color` 调用.热
路径不再有字符串分配或 hex 解析.

`render_item` / `render_group` 仍接受 `Option<&ItemResolvedView>`,传
`None` 时回退到 `ItemResolvedView::for_item(item)` 实时计算,**完全向后
兼容** — 既有测试代码与 unit test 直接传 `None` 即可,无需改测试入口.

为给 `ItemResolvedView` 派生 `Default`(`for_group` 的 fallback 需要),
新增 `Default` impl:`Emphasis::Normal` / `AlignKind::Left` /
`ActionAlignKind::Right` / `WidthStrategy::Fill` / `ChoicesStyle::Dropdown`
/ `PresetKind::None`,与已有 `*_kind()` 非法字符串→默认值的语义一致.

新增公开 `app::compute_item_views(&schema)` 与 `app::compute_group_views(&schema)`,
以及 `SchemaSession::refresh_views()`,便于 schema 重载 / 测试手动刷新.

新增 6 个 lib 单元测试 (`schema::resolved_view_tests`):
- `for_item_matches_individual_kind_calls_for_default_item`:view 的每
  个字段必须**逐字段**等于 `item.*_kind()` / `parse_color(...)` 的结果.
- `for_item_parses_all_string_fields`:全字段 schema 一次性验证 22 个
  派生字段都生效.
- `for_group_returns_default_view_for_group_specific_fields`:
  `for_group` 仅填 group 专属字段,其余保持 `Default`.
- `view_is_copy_and_zero_sized_after_resolution`:类型层断言
  `ItemResolvedView: Copy`.
- `illegal_strings_silently_fall_back_to_defaults`:非法字符串仍然 →
  默认 enum,与 `*_kind()` 行为对齐.

新增 2 个 ui 渲染回归测试 (`ui_test::resolved_view_cache_tests`):
- `render_with_and_without_view_keeps_state_unchanged`:同时跑 lazy 与
  cache 两条路径,断言都不触发 `set_with_undo`,state 等于 schema 默认值.
- `for_item_is_not_slower_than_separate_calls`:50 项 × 100 轮的烟雾
  bench,断言 `for_item` 不超过"对每项手动调 8 个解析函数"基线的 3 倍.

#### 窗口配置扩展:`window` 新增 6 个字段

- **顶层 `window` 对象新增 6 个字段**(均向后兼容,缺省走默认值):
  - `min_width` / `min_height` — 窗口最小尺寸约束(像素).
    默认 `200` / `150`;有效范围 `[200, width]` / `[150, height]`,越界静默回退默认.
  - `resizable` — 用户能否通过拖拽窗口边缘/角缩放.
    默认 `true`;`false` 时窗口固定为初始大小(最大化按钮由 OS 决定).
  - `always_on_top` — 窗口是否始终置顶.
    默认 `false`;启动期通过 `ViewportBuilder::with_always_on_top()`,运行时通过
    `ConfigApp::set_window_always_on_top` 走 `ViewportCommand::WindowLevel`.
  - `position` — 启动期预设位置字符串,支持 `topleft` / `left` / `bottomleft` /
    `top` / `center` / `centre`(英美拼写别名)/ `bottom` / `topright` / `right` /
    `bottomright`;未知字符串静默回退 `center`.与 `x` / `y` 同时给时按需求以
    `position` 为准,`x` / `y` 被忽略.
  - `x` / `y` — 启动期窗口左上角屏幕坐标(像素);负数或非有限值视为非法,
    自动改为 `null`.仅在 `position` 为 `null` 时生效.
- **启动期接入**:`src/main.rs` 在 `NativeOptions` 阶段直接挂 `with_inner_size` /
  `with_min_inner_size` / `with_resizable` / `with_always_on_top`;preset 模式因
  启动期拿不到 monitor 尺寸,推迟到首帧由 `ConfigApp::apply_startup_window_position`
  根据 `egui::ViewportInfo::monitor_size` 推导屏幕坐标并发 `ViewportCommand::OuterPosition`.
- **运行时 API**:`ConfigApp` 公开 4 个方法(走与 `queue_window_size_change` 相同的
  `pending_viewport_cmds` 机制,下次 `ui()` 帧消费):
  - `set_window_min_size(w, h)` — 非法值静默忽略.
  - `set_window_resizable(b)`.
  - `set_window_always_on_top(b)` — 通过 `WindowLevel(AlwaysOnTop | Normal)` 切换
    (egui 0.35 没有独立 `AlwaysOnTop` 变体).
  - `set_window_position(WindowPositionUpdate)` — 接受 `MonitorDefault` /
    `Coords(x, y)` / `Preset(p)` 三种形式;`Preset` 同样推迟到首帧推导.
- **schema 重载时同步**: `handle_schema_reload` / `activate` / `close_tab` fallback
  在 `queue_window_size_change` 之后追加 3 个 `queue_window_*_change` 调用,把
  4 个 viewport 状态全部同步过去.
- **新增示例**: `examples/schema.window-features.example.json`
  + 配套 TOML 版,演示 `resizable=false + always_on_top=true + position=topright`
  + `min 480x360` 的组合.
  (该文件后来并入 [`examples/schema.example.json`](examples/schema.example.json) /
  [`examples/schema.example.toml`](examples/schema.example.toml) 的顶层 `window` 段)
- **新增 22 个 `window_config_tests`**:覆盖默认值 / 9 个 preset + `centre` 别名 /
  未知字符串归一为 None 后 validate 回退 Center / position-vs-coords 优先级 /
  负数 / NaN / Inf 坐标静默改为 None / min 越界 / 全字段 serde round-trip /
  部分字段缺省 serde 默认 / `position_from_preset` 9 preset + 大窗小 monitor clamp.
- **新增 8 个 `window_runtime_api_tests`**:覆盖 4 个运行时 set_* 方法的 viewport
  命令生成 + 非法输入静默忽略 + `Preset` 推迟 + `MonitorDefault` 不发命令.

详见 [ADR 0004](docs/decisions/0004-window-extensions.md) 与 [Schema 参考 §`window`](docs/schema.md#12-window).

## [0.0.8] - 2026-07-30

### Added

- CJK 字体后台加载

## [0.0.7] - 2026-07-24

### Added

- 嵌套路径处理 — O(n²) → O(n log n) + clone → take 优化

## [0.0.6] - 2026-07-23

### Added

- 点号路径嵌套 JSON 与路径冲突校验
