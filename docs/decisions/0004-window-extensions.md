# ADR 0004: `window` 顶层扩展(最小尺寸 / 可缩放 / 置顶 / 启动位置)

## 状态

Accepted (2026-08-18).

> **修订(v0.16.0)**:`x` / `y` 的**坐标模式此前从未真正生效过**,现已在实现侧
> 修好(见下文「字段表」的 `position` 行,那里记的是**当时**的设计意图,保留不改).
>
> 原因不在本 ADR 的决策,而在落地细节:结构体级的 `#[serde(default)]` 让缺省的
> `position` 取到 `Some(Center)`,而这里定的优先级是「position 优先于坐标」——两条
> 合起来,`position == None` 这个坐标模式的**前提条件永远不成立**.想用坐标反倒得
> 显式写一句 `"position": null` 才谈得上"不写 position",没人猜得到.
>
> 修法是给 `position` 单独挂一个字段级 `#[serde(default)]`(取 `Option::default`),
> 把「没写」和「写了 center」区分开.本 ADR 定的优先级与字段默认值**全部不变**,
> 变的只是"没写"在反序列化阶段怎么表示.
>
> 另外补了一条当时没定的:**坐标要成对**.只写 `x` 推不出 `y`,原先会产出
> `position: None, x: Some(_), y: None` 这种没有任何消费者能用的中间态
> (`main.rs` 要 `(Some, Some)` 才发 `with_position`,preset 路径又要求 `position`
> 是 `Some`),窗口位置于是听凭系统 —— 而字段表写的缺省是 `center`.现在缺一半就
> 整段回退 `center`,`configen validate` 也会提示.
>
> **再补一条(同批)**:下面「中性」里那句「`WindowPositionPreset::ALL` …
> 本 PR 暂不消费,后续可以加 `info!` 提示」已经兑现 —— 认不出的 `position` 字符串
> 现在会由 `find_unknown_window_position` 从 raw 文本里捞出来,启动期打 `info!`,
> `validate` 报给作者(含合法值清单).那个建议的文案「已回退 center」也改准了:
> `position` 落空**不等于**回退 center —— 要是 `x` / `y` 也在,落空反倒激活坐标模式,
> 与被忽略的正好相反.
>
> 顺带记一笔当时的判断为什么不够:那句「暂不消费」把 `ALL` 当成了纯粹的"预留常量",
> 但真正的问题是**认不出这件事在类型上丢了** —— `Option<WindowPositionPreset>` 里,
> 「写错了」和「没写」都是 `None`,越往后越分不出来,只能回到原始文本上找.留一个
> 常量等"以后的错误提示"用,不如当时就把这条信息留住.

> **修订(v0.20.0)**:下面「风险」里那条「未来若 egui 0.36 引入
> `with_always_on_top(bool)`,本路径需要更新一行」**没有发生**.0.36.2 里
> `ViewportBuilder::with_always_on_top(self)` 仍是无参数方法,`ViewportCommand`
> 也仍然只有 `WindowLevel(WindowLevel)`,没有独立的 `AlwaysOnTop` 变体 ——
> 升级到 0.36 时这两处一行都不用改.

## 背景

Configen 启动期只支持 `window.width` / `window.height` 两个字段.用户长期提出
4 类「一行开启整套窗口行为」的需求,目前要绕一圈组合才能做到:

1. **窗口最小尺寸**:无法限制用户拖拽下限,容易把窗口缩到不可用尺寸.
2. **可缩放权限**:临时工具 / kiosk 类 schema 需要「固定大小,不能改」,但
   schema 当前没有任何字段控制这一点.
3. **置顶窗口**:监控类 schema(状态面板 / 实时数据展示)需要「始终在最上层」,
   只能依赖 OS 行为或二次开发加补丁.
4. **启动位置**:每次都从屏幕左上角展开,与既有窗口习惯(放右下角便于边写
   边看)冲突.手动调整位置对配置文件编辑场景是冗余操作.

新增 4 类字段是「schema → UI」的最后一公里补完,不引入新依赖,也不破坏
既有 `width` / `height` 契约.

## 决策

`ConfigSchema.window` 新增 6 个可选字段,全部 `#[serde(default)]` — 老 schema
零感知,完全向后兼容.

### JSON 形状

扁平 + 平铺坐标(用户已确认推荐):

```json
{
  "window": {
    "width": 720,
    "height": 560,
    "min_width": 480,
    "min_height": 360,
    "resizable": false,
    "always_on_top": true,
    "position": "topright",
    "x": null,
    "y": null
  }
}
```

### 字段表

| 字段 | 类型 | 默认 | 校验 |
|---|---|---|---|
| `min_width` | f32 | `200.0` | ∈ `[200, width]` 且有限,否则回退 `200.0` |
| `min_height` | f32 | `150.0` | ∈ `[150, height]` 且有限,否则回退 `150.0` |
| `resizable` | bool | `true` | 缺省 `true`,非法字符串 serde 报错 |
| `always_on_top` | bool | `false` | 同上 |
| `position` | enum? | `Some(Center)` | 字符串不识别 → `None`(由 validate 在既无 preset 又无坐标时回退 `Center`);同时给 `position` + `x` / `y` 时以 `position` 为准 |
| `x` / `y` | f32? | `None` | 负数或非有限 → `None`;仅在 `position == None` 时生效 |

### `WindowPositionPreset` 枚举与字符串清单

```rust
pub enum WindowPositionPreset {
    TopLeft, Left, BottomLeft,
    Top, Center, Bottom,
    TopRight, Right, BottomRight,
}
```

字符串映射:

- `topleft` / `left` / `bottomleft`
- `top` / `center` / `centre` / `bottom` (`centre` 是 `Center` 的英美拼写别名)
- `topright` / `right` / `bottomright`

`serde(rename_all = "lowercase")` 配 `WindowPositionPreset::from_str_compat` 静态
方法自定义反序列化:未知字符串归一为 `None`(由 `validate_window` 在既无 preset
又无坐标时回退 `Center`).

### 启动期接入(`src/main.rs`)

`NativeOptions` 阶段:

- `with_inner_size([w, h])`
- `with_min_inner_size([min_w, min_h])`
- `with_resizable(resizable)`
- `with_always_on_top()` — egui 0.35 是无参数方法,只在 `always_on_top=true` 时调用
- `with_position(egui::pos2(x, y))` — **仅在坐标模式下**;preset 模式不发
- 标题 / IconData 同旧

### Preset 位置:首帧延迟策略

egui 0.35 在 `run_native` 调用前拿不到 monitor 信息,preset 模式无法在
`NativeOptions` 阶段直接给屏幕坐标.策略:

1. `ConfigApp` 新增字段 `startup_window_preset: Option<WindowPositionPreset>`,
   在 `ConfigApp::new()` 主路径 + `start_in_legacy_mode()` 末尾从
   `first_schema_or_default().window.as_ref().and_then(|w| w.position)` 提取.
2. `ui()` 首帧调用 `apply_startup_window_position(ctx)`:读取
   `ctx.input(|i| i.viewport().monitor_size)`,按 `position_from_preset` 推导
   屏幕坐标,发 `ViewportCommand::OuterPosition`,然后 `take()` 字段.
3. monitor_size 拿不到时(沙盒 / headless 测试)静默跳过 — 与"启动期缺日志"
   风格一致,不阻断启动.

### 运行时 API(`ConfigApp` 4 个公开方法)

> **后记(2026-11-05)**:这 4 个方法在仓库内没有任何调用方,已删除,
> `WindowPositionUpdate` 一并移除.本节保留为历史决策记录.

走与 `queue_window_size_change` 相同的 `pending_viewport_cmds` 机制,下次
`ui()` 帧消费:

| 方法 | viewport 命令 | 备注 |
|---|---|---|
| `set_window_min_size(w, h)` | `MinInnerSize` | 负数 / 非有限静默忽略 |
| `set_window_resizable(b)` | `Resizable(b)` | 直接发 |
| `set_window_always_on_top(b)` | `WindowLevel(AlwaysOnTop \| Normal)` | egui 0.35 没有独立 `AlwaysOnTop` 变体 |
| `set_window_position(WindowPositionUpdate)` | `OuterPosition` / 推迟 | `MonitorDefault` 不发命令;`Coords` 直接发;`Preset` 推迟到首帧 |

### schema 重载时同步

`handle_schema_reload` / `activate` / `close_tab` fallback 在
`queue_window_size_change` 之后追加 3 个 `queue_window_*_change` 调用,把
size / min_size / resizable / always_on_top 4 个 viewport 状态全部同步过去.
**保留**现有「首帧不主动 resize」的语义 — main.rs 启动期已设,只有后续切
schema 才主动发命令.

## 权衡

- **为什么用扁平 + 平铺坐标而不是嵌套子对象?**
  字段语义简单,扁平化让 schema 顶层一眼可读;嵌套对象(`position: { preset }`)
  会让用户写一个常用配置多敲 8 个字符,边际收益为负.

- **为什么 preset 字符串不暴露 `topLeft` / `top-left` 等驼峰 / 短横线?**
  egui 本身没有任何类似概念,Configen 也只在这一个枚举用到,引入新风格会
  让用户每次切换上下文都要重新对照清单.全小写无分隔最简单,且与现有
  `theme` / `reload_policy` / `save_mode` 等 enum string 字段保持一致风格.

- **为什么不支持「preset + offset」叠加?**
  YAGNI.preset 已经覆盖 9 宫格,九宫格不够用的用户应当精确坐标;混合模式
  会让优先级语义变复杂(preset 居中后用户再偏移多少像素?).

- **为什么 `min_width` / `min_height` 默认 `200` / `150` 而不是 `[320, width]`?**
  需求文档明示这两个默认值,与历史 `width` / `height` 范围 `[320, 8000]`
  不冲突 — 用户可以让一个 1024×768 的大窗口仍能缩到 200×150(不卡死),
  也可以反过来让 560×460 的小窗口不允许缩更小.

- **为什么 `resizable=false` 不顺手禁用最大化按钮?**
  egui 0.35 的 `ViewportCommand::Resizable(false)` 只控制边缘缩放手柄,不
  控制 OS 自带的最大化 / 最小化按钮.要禁用最大化按钮需要 `EnableButtons
  { maximize: false }`,而本字段语义偏「UX 锁」,混用会让 schema 作者困惑.
  后续 PR 可考虑加独立 `enable_maximize` 字段.

- **为什么 `WindowPositionUpdate::Preset` 也要走首帧延迟(运行时 API 也用)?**
  `set_window_position` 在 ui 上下文外被调用,拿不到 `egui::Context`.复用
  启动期同款 `startup_window_preset` 字段推迟到下次 `ui()` 帧生效,避免
  再开一条异步 channel;代价是 preset 模式的运行时变更延迟一帧,实际
  16ms 量级,人眼无感.

- **为什么不加 UI 切换按钮(本 PR)?**
  需求文档明示「以后再增加窗口内切换是否置顶的功能」;UI 入口的视图菜单
  设计、menu_bar 状态同步、kiosk 模式预设等都是独立议题.保留 Rust API
  入口即可让外部测试 / 嵌入式使用方立刻可用,UI 部分按需独立 PR.

## 后果

### 正面

- schema 作者多 6 个开关,涵盖最小尺寸 / 拖拽权限 / 置顶 / 启动位置四大类需求.
- `ConfigApp` 多 4 个公开 API,与既有 `set_window_size`(由
  `queue_window_size_change` 间接暴露)形态对称,易学易用.
- `position_from_preset` 是纯函数,9 preset × 任何尺寸组合都可单元测试.

### 风险

- `startup_window_preset` 推迟到首帧:如果 monitor 在 headless / 沙盒环境
  拿不到,preset 静默失效;`Position(Preset)` 运行时调用同样有这个问题.
  测试覆盖 `apply_startup_window_position` 的 None 跳过路径,生产环境
  应 100% 有 monitor.
- egui 0.35 `with_always_on_top()` 是无参数方法,启动期 `always_on_top=false`
  时不调用即可,但未来若 egui 0.36 引入 `with_always_on_top(bool)`,本路径
  需要更新一行代码 — 已经在代码注释里注明这一不变量.
- `handle_schema_reload` 多发 3 个 viewport 命令(共 4 个),原 `multi_session_test`
  断言「恰好 1 个」需要改成「至少 1 个 + 顺序断言」;本次 PR 同步更新了
  测试.

### 中性

- `WindowPositionPreset::ALL` 常量供启动期 warn 日志 / 未来错误提示用,
  但本 PR 暂不消费(启动期日志仍然只打一行 schema 路径).后续可以加
  `info!` 提示「未知 preset 字符串 X 已回退 center,合法值: ...」.

## 实施

- `src/schema/mod.rs`:`WindowConfig` 加 6 字段 + `Default` 实现 +
  `WindowPositionPreset` enum + `WindowPositionUpdate` 运行时 enum +
  `deserialize_position_opt` 自定义反序列化
- `src/schema/validate.rs`:`validate_window` 扩展 4 段校验 + 新增
  `position_from_preset` 纯函数 + `sanitize_xy` 私有 helper
- `src/main.rs`:`NativeOptions` 阶段挂 `with_inner_size` / `with_min_inner_size` /
  `with_resizable` / 条件 `with_always_on_top()` / 条件 `with_position`
- `src/app/mod.rs`:`ConfigApp` 加 4 个字段(`previous_min_size` /
  `previous_resizable` / `previous_always_on_top` / `startup_window_preset`),
  3 个构造函数同步初始化,新增 `queue_window_min_size_change` /
  `queue_window_resizable_change` / `queue_window_always_on_top_change` /
  `apply_startup_window_position` / `set_window_min_size` /
  `set_window_resizable` / `set_window_always_on_top` / `set_window_position`,
  `handle_schema_reload` / `activate` / `close_tab` fallback 各追加 3 个 queue 调用
- `tests/window_config.rs`(新,22 测试):默认值 / 9 preset + `centre` 别名 /
  未知字符串归一 / position-vs-coords 优先级 / 负数 / NaN / Inf / min 越界 /
  serde round-trip / 部分字段缺省 / `position_from_preset` 9 preset + 大窗小 monitor clamp
- `tests/window_runtime_api.rs`(新,8 测试):4 个 set_* 方法的 viewport 命令生成 +
  非法输入静默忽略 + `Preset` 推迟 + `MonitorDefault` 不发命令
- `tests/multi_session_test.rs`:`reload_schema_from_disk_queues_command_if_size_changed`
  改成断言 4 个 viewport 命令(顺序固定)+ 4 个 `previous_*` 状态字段
- `examples/schema.window-features.example.json` + 配套 `.toml`(新):演示
  `resizable=false + always_on_top=true + position=topright + min 480x360` 组合
- `README.md`:扩写 `### window` 章节,加字段表 + 多 session 行为 + 运行时 API 4 表格
- `CHANGELOG.md`:`[Unreleased]` 段新增「窗口配置扩展」条目(已含 22 + 8 测试 +
  示例 + 文档)
- ADR:本文件

## 决策时刻

- 触发问题:用户需求文档(2026-08-18)的窗口扩展 4 大类需求.
- 讨论记录:实施前的 brainstorming 在 IM 完成,推荐选项被用户全部采纳.
- 实施者:`@configen-dev` (2026-08-18, `feat/window-extensions` 分支).
