# Configen 架构说明

本文描述 Configen 的当前模块边界 / 数据流和关键设计约束.

> **当前版本**:见根目录 [`VERSION`](../VERSION) 文件.任何字段 / 行为变更需同步更新本文件与 [`docs/development.md`](./development.md).详见 [版本号同步规则](./development.md#版本号同步).

## 目标

Configen 将 schema 定义 / 运行时值 / 文件写入和界面渲染分离.这种结构让 schema 校验与 IO 可以独立测试,同时保持 egui 更新循环简洁.

## 模块

按依赖层次从入口往下列.新增模块时同步本表 —— `tests/docs_sync_test.rs` 的
`architecture_module_table_covers_every_source_file` 要求 `src/` 下每个源文件都在这儿
出现过(整目录粗粒度写 `src/xxx/` 也算),漏了就报红.

### 入口与基础设施

| 模块 | 职责 |
|---|---|
| `src/main.rs` | 进程入口:CLI 分发 / 窗口尺寸 / eframe 启动;`form` 模式在 eframe 返回后写 stdout 并决定退出码 |
| `src/cli/mod.rs` | 命令行参数解析(clap 多级子命令:`edit` / `form` / `validate` / `completion` / `keys` / `dump` / `check` / `set` / `doctor` / `diff` / `merge` / `history` / `init` / `meta-schema` / `test` / `mcp` / `install-cli` / `version`)与无 GUI 子命令的 IO.`lint_schema` 是纯函数;`parse_args` 的 `Run` 分支会做启动前路径校验(best-effort 预读 schema/manifest),不是纯函数 |
| `src/cli/query.rs` | 只读查询命令 `keys` / `dump` / `check`:前两者复用 GUI 的「默认值 + output 回填」合并逻辑,`check` 反过来找出配置文件里**不会生效**的键与值;都不写盘、不触发 action |
| `src/cli/diff.rs` | `configen diff`:把两份 JSON/TOML 递归拍平成点号路径,按 schema key 并集比较;secret 值显示 `<redacted>`;`--exit-code` 供 CI 使用 |
| `src/cli/mcp.rs` | 只读 MCP stdio server:JSON-RPC `initialize` / `tools/list` / `tools/call`;三个工具只读,secret 值打码,不执行 action |
| `src/cli/merge.rs` | `configen merge`:按 schema key 并集逐字段选择 mine/theirs,数组按整体处理,未知 key 丢弃;输出格式按 `--output` 扩展名(JSON/TOML) |
| `src/cli/history.rs` | `configen history`:列出/恢复 `.configen-history/` 备份;恢复前先备份当前 output(可回滚),再原子写回,并保护被选中的备份不被 limit 裁剪 |
| `src/cli/doctor.rs` | `configen doctor`:只读诊断 schema 来源、manifest、lint、output 可写/可解析、history 目录/备份数、action 静态可执行性与信任状态、时区与版本;不执行 action |
| `src/cli/install.rs` | `configen install-cli` / 菜单「安装命令行工具…」:把当前 `.app` 内的二进制链接到 `/usr/local/bin/configen`.路径门槛(非 `.app/Contents/MacOS`、挂载卷)与 shell / AppleScript 两层转义都在这里;提权走 `osascript ... with administrator privileges`,取消不报错 |
| `src/cli/init.rs` | `configen init`:从现有 JSON/TOML 配置反推 schema,标量按类型映射、字符串数组 → `string_list`、对象递归拍平,对象数组/null 跳过并报告 |
| `src/cli/meta.rs` | `configen meta-schema`:输出或落盘 schema 文件的 JSON Schema 2020-12 元规范 |
| `src/cli/set.rs` | `configen set`:无头写入,按字段类型解析 `k=v` / `--set-json`,读现有 output 后原子写;`--dry-run` / `--check`(按 `create_parents` 规则检查父目录) / `--force` / `--run-actions` |
| `src/cli/test.rs` | `configen test`:读取 `version = 1` 的案例 TOML,逐例求值可见性/输出/`min`/`max`/`step`/`pattern` 以及哪些 action 会被触发;只读,判定但不执行 action |
| `src/lib.rs` | 公共 API + re-export,供 examples / 集成测试引用 |
| `src/i18n.rs` | 界面文案的中英查表:`Lang` 枚举 + `t()`,文案在 [`locales/*.toml`](../locales/) 里 **编译期嵌入**(无运行期文件 IO).语言是 `ConfigApp` 的字段而不是全局状态,理由见模块头 |
| `src/info.rs` | 由 [`build.rs`](../build.rs) 编译期注入版本号 / BUNDLE_ID 等元信息 |
| `src/log.rs` | 日志设施:`info!` 的 stderr / 文件两通道、`manifest.log` 的生效值解析、两套轮换机制(按大小归档 / 按 mtime 清理) |
| `src/telemetry.rs` | 启动阶段耗时统计 |

### schema 层(纯数据,不依赖 egui)

| 模块 | 职责 |
|---|---|
| `src/schema/mod.rs` | schema 顶层容器 `ConfigSchema` / `ConfigItem` / `ConfigGroup` 的类型定义与默认值 |
| `src/schema/parse.rs` | TOML / JSON 解析与归一化;`*_keys()` 系列是文档守卫的"事实源" |
| `src/schema/meta.rs` | 生成 schema 文件的 JSON Schema 2020-12 meta-schema;字段集合复用 `config_item_keys()` / `schema_top_level_keys()` |
| `src/schema/test_case.rs` | `configen test` 的案例数据模型与纯函数求值:可见性、输出子集/全量、min/max/pattern、action 触发集合 |
| `src/schema/validate.rs` | 字段级 / 路径级合法性校验(点号路径冲突等) |
| `src/schema/config_item/mod.rs` | `ConfigItem` / `ConfigGroup` 的方法实现按职责拆到下面四个文件 |
| `src/schema/config_item/core.rs` | 构造与链式 setter(`with_*`) |
| `src/schema/config_item/display.rs` | 展示层 getter:字符串字段 → UI 直接消费的形式(`Color32` 等) |
| `src/schema/config_item/enums.rs` | 字符串字段 → 强类型枚举的 `*_kind()` 方法,以及那些 enum 的定义 |
| `src/schema/config_item/visibility.rs` | `is_visible(state)`:集中处理 `hidden` 与 `show_when` 两类"不该渲染" |
| `src/schema/action/mod.rs` | 统一 action 规格:三种触发时机归一成 `ActionSpec` / `ActionPlan`,含 `[actions.*]` DSL 与校验 |
| `src/schema/action/context.rs` | 占位符解析(`ActionContext::resolve`,11 个 token 的唯一入口) |
| `src/schema/action/when.rs` | action 执行条件(`ActionWhen` + `evaluate_action_when`,注入式环境查询) |
| `src/schema/action/lower.rs` | 归一化降级 pass:旧 `[post_save]` / `[[configs.actions]]` → `ActionBook`,DSL click → `ItemAction` |
| `src/schema/style.rs` | `ItemResolvedStyle` / `ItemResolvedView` 缓存(preset + padding/margin/motion 合并) |
| `src/schema/view.rs` | schema → 视图层的纯函数 |
| `src/schema/spacing.rs` | `SpacingScale` enum + 像素换算(`spacing_scale` 顶层字段) |
| `src/schema/motion.rs` | `MotionConfig` struct + `EasingKind` enum + `hover_ms_seconds()` 桥接 |
| `src/schema/font.rs` | 顶层 `font` 字段 family chain / face 精确选择 |
| `src/schema/theme.rs` | `theme` 顶层字段(含 `THEMES` 白名单) |
| `src/schema/contrast.rs` | 对比度:WCAG 相对亮度 + 由主题推出的次级文字色 |
| `src/schema/output.rs` | `output` 顶层字段(路径 / 保存模式 / reload_policy) |
| `src/schema/format.rs` | output 格式选择(JSON / TOML)+ 数值显示格式 + divider 样式 |
| `src/schema/manifest.rs` | `Manifest` 多 schema 注册 |
| `src/schema/log_config.rs` | manifest 的 `log` 段(系统日志 / post_save 日志配置类型) |
| `src/schema/show_when.rs` | 条件字段显示(`show_when` 单条件 / AND / OR) |
| `src/schema/pattern.rs` | `pattern` 字段的正则编译与匹配 |
| `src/schema/search.rs` | 字段搜索的匹配判断(不依赖 egui / 用户输入事件) |
| `src/schema/defaults.rs` | 默认值常量 |

### 状态与 IO

| 模块 | 职责 |
|---|---|
| `src/state.rs` | 运行时 values / dirty 标志和撤销 / 重做 |
| `src/io/mod.rs` | schema 定位 / manifest 定位 / 文件 IO 入口 |
| `src/io/manifest.rs` | manifest 读写 |
| `src/io/output.rs` | output 读取与写盘调度 |
| `src/io/toml_output.rs` | TOML 输出的保留语义(改一个键不动其余格式) |
| `src/watcher.rs` | notify-based 文件监听(output reload_policy + schema mtime) |

### 渲染与 app 层

| 模块 | 职责 |
|---|---|
| `src/ui.rs` | 单个配置项的控件渲染 / 样式作用域和字段命令按钮 |
| `src/fonts.rs` | 用户字体(`schema.font` / `manifest.font`)的后台解析与主线程安装;缺字形交给 egui 系统字体兜底 |
| `src/app/mod.rs` | `ConfigApp` 本体与共享类型(`SchemaSession` / `TriggerSource` / `Toast` / `BlockingOverlayView`) |
| `src/app/boot.rs` | 启动构造(`new` / `new_with` / `new_for_test`) |
| `src/app/main_loop.rs` | `impl eframe::App`:每帧 `ui()` 的调用顺序 |
| `src/app/session.rs` | 单个 schema 会话的状态与生命周期(dirty / 写盘 debounce / 触发 action) |
| `src/app/tabs.rs` | 多 session 的激活 / 关闭 / 查找 |
| `src/app/form.rs` | 表单区渲染(含分组折叠与滚动定位) |
| `src/app/commands.rs` | app 级命令:关闭请求 / 复制配置 / 写入 flush |
| `src/app/actions.rs` | action 派发与各类点击队列(`run_action` / `poll_action_clicks` / `poll_action_confirms` / `poll_path_picks`) |
| `src/app/schema_reload.rs` | schema / output 重载的检查与结果回收 |
| `src/app/watcher_dispatch.rs` | 文件事件分发到对应 session |
| `src/app/manifest_ops.rs` | manifest 增删(侧边栏 `+` / 右键移除) |
| `src/app/preview.rs` | 「生成结果预览」窗口 |
| `src/app/inspector.rs` | 开发者检查器窗口(egui 的 `style_ui` / `inspection_ui` / `Style::debug` 叠加;仅 debug 构建) |
| `src/app/viewport.rs` | 把 schema / 存档的窗口设置翻译成 `ViewportCommand`,外加每帧记录窗口几何 / 首帧把存档里的几何发出去 |
| `src/app/window_geometry.rs` | 窗口几何的存档结构与"收进显示器范围"的纯函数(schema 没写 `window` 段时才用) |
| `src/app/keyboard.rs` | 快捷键分发(含 `Cmd/Ctrl+W`:关当前 tab,没有别的 tab 时退出) |
| `src/app/menu.rs` | 顶部菜单 |
| `src/app/modals.rs` | 帮助窗口 + 各决策弹窗(告警 / 确认框,`egui::Modal`) + 「检查 schema」窗口 |
| `src/app/status_bar.rs` | 保存状态和错误入口 |
| `src/app/notifications.rs` | toast 生命周期、错误历史窗口与渲染队列 |
| `src/app/dialog.rs` | 内部弹窗的统一尺寸策略(宽度按内容与屏幕取小,高度给上下限,内容短时也保住最小体量) |
| `src/app/sidebar.rs` | manifest 模式下 schema 列表侧边栏 |
| `src/app/path_actions.rs` | 路径文字上的统一手势(hover 出全文 / 双击复制 / `⌘` 双击在文件管理器中定位) |
| `src/app/tab_bar.rs` | 多 session tab 渲染 |
| `src/app/repaint.rs` | `repaint_interval_ms` 强制心跳逻辑 |
| `src/app/copy_config.rs` | 系统剪贴板快捷键(`Cmd/Ctrl+C`:没有选中文字、焦点也不在输入框时复制整份配置) |
| `src/app/test_frame.rs` | 测试跑一帧 egui 的入口(替 `run_ui` 补掉纹理增量,epaint 0.36 起不清会 panic) |
| `src/app/test_support.rs` | 测试辅助:从 egui shape 里收集文本 / 位置 |

## 启动数据流

```text
locate_schema
  -> load_schema_with_warning
  -> parse_schema_with_warnings
  -> validate window / output / post_save / config items (含 actions)
  -> validate_action_book + build_action_book ([actions.*] DSL 与旧写法归一)
  -> read_output
  -> AppState::from_schema_with_overrides
  -> ConfigApp
  -> eframe update loop
```

schema 查找失败时使用内置默认值.已定位文件但读取或解析失败时,告警信息进入 UI,应用仍使用默认 schema 保持可用.

## Schema 和 State

`ConfigSchema` 决定字段顺序/控件类型/默认值和输出结构.`AppState` 只保存 schema 中合法 key 的运行时值.

从已有 output 加载时,只有类型匹配的值会覆盖 default.未在 schema 中声明的 key 被忽略,因此 schema 始终是输出结构的唯一来源.

`AppState::dirty` 只表示 values 是否变化.自动保存/manual pending 和 debounce 由 `ConfigApp` 管理.这种分层可避免渲染帧被误判为用户修改.

## 保存流程

```text
widget change
  -> AppState::set_with_undo
  -> ConfigApp::mark_dirty
  -> auto debounce or manual Apply
  -> write_output_from_cfg
  -> clear dirty state
  -> SchemaSession::trigger_action(TriggerSource::Save)
       -> ActionBook::specs_for(Save) -> ActionSpec::plan -> io::spawn_plan

field action button click
  -> ConfigApp::run_action
  -> SchemaSession::trigger_action(TriggerSource::Click)
  -> write_output_from_cfg (save-if-dirty)
  -> ActionBook::click_specs(item_key) -> ActionSpec::plan -> io::spawn_plan
```

`SchemaSession::trigger_action` 是**唯一**的 action 派发入口:按钮点击与保存成功
两种来源都走同一条「查注册表 → 冻结成 `ActionPlan` → `spawn_plan`」的路径,差别只在
谁来调它.旧写法(`[post_save]` / `[[configs.actions]]`)在 parse 阶段被归一进同一本
注册表(`ConfigSchema::actions`),因此运行时不存在第二条路径.

`TriggerSource` 有三个变体:`Click` / `Save` / `Load`,三条都在生产路径上接线 ——
`Click` 来自字段按钮,`Save` 来自写盘成功(`poll_write_results`),`Load` 来自 schema
就位.`Load` 有三处调用点:启动加载(`from_manifest_entry`)、legacy 启动
(`ConfigApp::start_in_legacy_mode`)、运行时重载(`ConfigApp::poll_schema_reload_results`),
统一调 `SchemaSession::fire_load_actions`,免得将来再加一条加载路径时漏接.加新的触发
时机只加 `TriggerSource` 变体,不要另开调度路径.

写盘按 schema 顺序生成新的 JSON object,因此 output 不会保留 schema 未声明的 key.保存失败时 dirty 状态保持不变,临时权限/磁盘或锁定问题恢复后可以继续重试.

## 撤销和重做

每次字段变化记录一个 `UndoEntry { key, old_value }`.撤销时将当前值写入 redo 栈,再恢复 old_value.重做使用相同的数据结构执行反向过程.

单字段 delta 让每一步的内存开销与 schema 总字段数无关.栈容量固定为 50,避免高频编辑导致无界增长.

**同一字段、800ms 内的连续改动并成一步**(`UNDO_COALESCE_WINDOW`):文本控件每敲一个字符、滑块每拖一帧都会写一次 state,不合并的话"粘一个长路径"就能把 50 格填满,把之前每一步别的编辑挤出栈外.合并后栈顶那条记的是这轮连续编辑**开始前**的值 —— 正好是"一次连续输入 = 一步".`undo` / `redo` 会断开合并链,撤销之后的那一笔必须是新的一步.

## Post Save

post_save 只在 output 写入成功后启动.命令在后台线程顺序执行,执行汇总通过 mpsc channel 返回 UI.

该流程遵守以下边界:

- 文件保存与外部命令互不回滚.
- 每条命令使用独立超时.
- `stop_on_error` 决定失败后是否继续.
- UI 线程只做非阻塞 `try_recv`.
- 完整错误写入 `~/.configen/logs/post_save/`(开了 `log_on_success` 时成功记录也写这里,
  文件名以 `_ok` 结尾),该目录只保留最新 200 份(按 mtime).
- 内存错误列表最多保留 50 条.

直接执行模式通过 `std::process::Command` 保持参数边界.shell 模式只在需要重定向/管道或变量展开时使用平台 shell.

## Item Actions

字段旁的命令按钮(`ConfigItem::actions`)与保存钩子共用同一份执行与错误通道
(Round 8 起两者都归一为 `ActionSpec`,只是 `trigger` 不同).差异点:

- 触发时机:用户点击按钮 → `SchemaSession::trigger_action(TriggerSource::Click)` 先 `do_write` 保存再后台执行.
- 来源标签:`origin = "action:<item_key>.<label>"`,UI 用它区分 toast 与错误历史中的来源.
- 按钮无 `enabled` 字段;点击即为启用.
- `ItemAction::commands` 直接是 `Vec<ShellCommand>`,不需要 `enabled` / `stop_on_error` 的嵌套包装层.
- toast 文案与背景色完全可配置:`pending_text` / `pending_background` / `success_text` / `success_background`,缺省走 helper 函数 `effective_pending_text` / `effective_success_text` 等.

Toast 颜色与文案传递:

- `trigger_click` 解析 `pending_text` / `pending_background` 用于立即的浅蓝 Info toast.
- `ActionSpec::plan` 把 `success_text` / `success_background` 的缺省值补进 `ActionPlan`,执行完成后随 `PostSaveSummary` 回到 UI.
- `try_recv` 收到 summary 时按 origin 区分:post_save 静默,action 弹带自定义背景色的 Success toast.
- `Toast` 结构有 `background: Option<egui::Color32>` 字段,`render_toast` 优先用它,缺省走 kind 默认色.

按钮点击通过 `egui::Memory` 临时槽传给 app 层(避免改 `render_item` 签名).每帧 `poll_action_clicks` 取出并清空,保证一次点击只触发一次.

`type: "path"` 的「选择…」按钮走同一套机制(`PATH_PICK_KEY` → `poll_path_picks`):`render_item`
拿不到 session,而 rfd 的对话框是阻塞的 —— 放在渲染路径里会把一帧拉长到用户关掉对话框为止.
队列里只放 item key,对话框种类与扩展名过滤由 app 层从 schema 反查,避免同一份信息编码两遍.
两个队列共用泛型 `take_pending<T>`.

## UI 更新循环

每帧按以下顺序处理:

1. 安装已完成的用户字体.
2. 处理文件对话框请求.
3. 处理快捷键.
4. 应用 schema 主题.
5. 检查 schema mtime.
6. 渲染状态栏/菜单和配置项.
7. 处理字段命令按钮点击(`poll_action_clicks`)→ 触发 `run_action`.
8. 接收 post_save 执行结果.
9. 执行自动保存和 toast 生命周期管理.
10. 渲染帮助/告警和错误列表.

egui 要求 Panel 在 CentralPanel 之前创建.字体 `set_fonts` 也由主线程调用,因此后台线程只构建 `FontDefinitions`.

## 字体策略

只管**用户声明的字体**(`manifest.font` > 首个 session 的 `schema.font`):`path` 直接读文件,
`family` 走 `font-kit` 的系统字体匹配.构建发生在后台线程,窗口可以先显示;结果到达后由
update loop 安装到 egui Context.都没配时保留 egui 内置字体.

缺字形(CJK / 彩色 emoji / 非拉丁文字)不在 configen 侧预加载:egui 0.37 的
`system_fonts` provider 在渲染时按需从系统字体兜底(`eframe` 默认开启).旧版的
STHeiti 快速路径与 CJK 候选链已随 0.37 升级删除 —— 它们只是把同一件事提前到启动期做,
还要自己维护候选表.

## 样式与设计系统

样式解析分两层:

- **字段级**:`ItemResolvedStyle::merge_item` 合并 preset 默认值与字段显式值(详见 [`src/schema/style.rs`](../src/schema/style.rs)).每个字段独立决定自己的 padding / margin / 颜色 / preset.
- **工作区级**:`ConfigSchema.spacing_scale` (顶层 enum) 在 `ItemResolvedView` 缓存里推导未显式写 padding / margin 的项;`ConfigSchema.motion` (顶层 struct) 提供动画时长与缓动函数,供 `render_item` 用 `egui::AnimationManager` 做颜色 lerp.

新字段不引入新依赖.详见 [`docs/decisions/0003-spacing-scale-and-motion.md`](./decisions/0003-spacing-scale-and-motion.md) 与 [`docs/style-guide.md` §9 / §11](./style-guide.md).

### Motion 单位桥接(v0.5.0)

`motion.hover_ms` 在 schema 层是**毫秒**(`u32`),egui `animate_bool_with_time` 第三个参数单位是**秒**(`f32`).v0.2.0 直接把毫秒当秒喂,导致 hover 动画在视觉上从 0→1 被压缩到几乎瞬切.

v0.5.0 修复路径:

1. [`src/schema/motion.rs`](../src/schema/motion.rs) 暴露 `MotionConfig::hover_ms_seconds() -> f32` 单一入口,内部做 `hover_ms as f32 / 1000.0`.
2. [`src/ui.rs`](../src/ui.rs) 调用处改用 `hover_ms_seconds()` 而不是直接拿 `hover_ms`.
3. 配套单元测试 `hover_ms_seconds_converts_ms_to_seconds_for_egui` 钉死 ms→s 桥接,任何人改回旧 API 都会被这条测试抓住.

`motion.transition_ms` 走同一条桥接思路,但签名是 `transition_ms_seconds() -> Option<f32>` —— **多一层 `Option` 是因为「没写」与「写了 0」必须区分**:前者要保持 egui 内置的 `Style::animation_time`(0.2 s),后者才设 0.合二为一会让所有老 schema 的 group 折叠动画从「有」变「无」.

消费侧落在 [`src/app/mod.rs`](../src/app/mod.rs) 的 `apply_theme`(与 `set_visuals` 同一处,同样受 `theme_applied` 幂等开关控制,因此切 tab / schema reload 后会自动重跑).`animation_time` 只被 egui 的容器动画读 —— 0.36 里是 `collapsing_header.rs` / `panel.rs` / `scroll_area.rs` / `area.rs` 四处,全是容器,正好对上「容器展开 / 折叠」的语义.

`motion.focus_ms` 走同一条「configen 自己实现过渡」的路,但落点在 [`src/app/sidebar.rs`](../src/app/sidebar.rs) 的 `selected_row_fill`:侧边栏选中行高亮是 configen 自己 `rect_filled` 画的,所以能拿到 0→1 的中间态做 `lerp_color32`(那个 helper 与 `hover_ms` 共用,见 [`src/ui.rs`](../src/ui.rs)).`focus_ms_seconds()` 返回 `f32` 而不是 `Option` —— 这个字段此前从未被消费过,缺省瞬切就是既有观感,没有需要保留的外部值.

顶部 tab 条那处用 egui 内置的 `selectable_label`,它的选中态(`Style::interact_selectable`)是瞬切且无注入口子,所以不受 `focus_ms` 影响.这与 `transition_ms` 拿不到自定义缓动是同一类边界.

## 测试边界

`tests/` 下每个文件是一个**独立的测试二进制**,由 `make test` 并行跑.
这里挑主要的列出来,完整清单以目录为准.

| 测试 | 覆盖 |
|---|---|
| [`schema_test.rs`](../tests/schema_test.rs) | 解析 / 默认值 / 边界和非法项过滤 |
| [`state_test.rs`](../tests/state_test.rs) | 状态恢复 / dirty 和撤销 / 重做 |
| [`io_test.rs`](../tests/io_test.rs) | schema 定位 / output 读写 / 文件定位和 post_save |
| [`ui_test.rs`](../tests/ui_test.rs) | 控件样式 / popup 隔离 / 文本属性 |
| [`cli_test.rs`](../tests/cli_test.rs) | CLI 纯函数层:参数解析 + schema 校验 |
| [`cli_e2e_test.rs`](../tests/cli_e2e_test.rs) | CLI 进程级:真跑二进制,验退出码与输出 |
| [`multi_session_test.rs`](../tests/multi_session_test.rs) | manifest 多 session:独立 output / round-trip / 重复 id 改名 |
| [`window_config.rs`](../tests/window_config.rs) | `window` 字段校验(尺寸范围 / preset 位置 / 坐标优先级) |
| [`schema_action_test.rs`](../tests/schema_action_test.rs) | 统一 action:占位符 / DSL 解析 / 归一化 / `when` 条件 |
| [`action_trigger_test.rs`](../tests/action_trigger_test.rs) | 触发点收敛:`SchemaSession::trigger_action` 的集成测试 |
| [`io_action_test.rs`](../tests/io_action_test.rs) | 统一执行层(计划冻结 / 串行 worker / 重试) |
| [`output_reload_test.rs`](../tests/output_reload_test.rs) | 反向 watch 的 session 级行为(干净 reseed / 脏则排队) |
| [`docs_sync_test.rs`](../tests/docs_sync_test.rs) | **文档守卫** —— 盯住哪些东西见 [文档导航的「文档守卫」](./index.md#文档守卫) |
| [`telemetry_test.rs`](../tests/telemetry_test.rs) | 启动统计格式 |
| [`accesskit_label_test.rs`](../tests/accesskit_label_test.rs) | 每个控件的无障碍名 = 字段 label(`labelled_by` 关系) |

以 `*_regression_test.rs` 结尾的每个文件都对应一个**曾经真实发生过**的缺陷,文件头的
`//!` 注释里写着当时的现象与修法.改到那块代码前值得扫一眼.

需要修改全局环境变量或工作目录的测试会**污染同进程的其他测试**,这类统一放
[`env_isolated_test.rs`](../tests/env_isolated_test.rs) —— 它是唯一一个独占进程的测试
二进制,新增同类测试请加进那里,而不是给全仓加 `--test-threads=1`.
