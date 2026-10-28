# ADR 0005: 原生窗口几何的跨启动保留

## 状态

Accepted (2026-10-28).

## 背景

`[ui] remember_ui_state` 从 0.26.0 起管一份界面状态(滚动位置 / 分组折叠 / 内部窗口
几何),但**原生窗口**的尺寸与位置被明确排除在外:`main.rs` 的 `persist_window: false`
钉死,窗口几何只由 schema 的 `window` 段决定(ADR 0004).

后果是:绝大多数 schema 根本不写 `window` 段(那是给 kiosk / 监控类场景用的),于是
每次启动窗口都回到 `560×460` 居中.用户把窗口拉大、挪到顺手的位置,下次启动全丢 ——
与桌面应用的普遍预期相反,而且症状看起来像"`remember_ui_state` 没生效".

## 决策

**schema 没写 `window` 段时**,窗口几何(内框尺寸 + 外框位置)随
`remember_ui_state` 一起存进 eframe 存档;写了 `window` 段就整段归 schema.

三条配套决定:

1. **整段回退,不做逐字段回退**.写了 `window` 段里任何一个字段,整段归 schema.
   逐字段("width 没写就用上次的")需要在解析阶段留住每个字段的 presence,而
   `WindowConfig` 的字段带 `#[serde(default)]`、parse 阶段还会整体归一化 —— 为一条
   "记住窗口大小"的规则改一遍类型与全部消费点,不划算,语义也更难解释.
2. **复用 `remember_ui_state`,不新增开关**.理由与它当初 opt-in 的理由相同:这是往用户
   目录写 UI 状态,该由工作区作者明说.多一个开关只会让"两份状态、两种开关"更难解释.
3. **全局一份,不按 manifest 分开**.与 `egui` 那份状态一致 —— 同一台机器上的多个
   工作区共用一次窗口摆放,像大多数原生应用.

### 与 eframe `persist_window` 的关系

**不用它.** `persist_window` 在 0.36.2 里只 gate 写(`epi_integration::save`),
**读是无条件的**:`create_window` 里 `load_window_settings` 在 app 构造之前就应用了
`app.ron` 里的 `window` 键.也就是说"按条件打开 `persist_window`"过不了关:某个 schema
会话写下的几何,轮到下一个"schema 写了 `window` 段"的工作区时仍会被优先采用,而那时
没有任何钩子能拒绝.

所以自己存一个键(`configen.window`,RON,`WindowGeometry`),`restore_window_geometry`
在 `CreationContext` 阶段读、`save` 写,首帧经现有 `pending_viewport_cmds` 发
`InnerSize` / `OuterPosition` —— 与 `startup_window_preset` 同一条延迟路径.

### 屏幕外保护

存档记的是屏幕坐标.上次在副屏上的窗口,拔了副屏之后就落在屏幕外,而用户没有任何办法
把它拖回来.首帧拿 `available_monitors()` 之后:

- 尺寸缩到最大那块显示器的尺寸;
- 位置夹进"与窗口交集最大"的那个显示器;
- 与所有显示器都**不相交**时只恢复尺寸,位置交给默认摆放.

显示器信息拿不到(`Frame::winit_window` 为 `None`,离屏测试 / 异常环境)时不做判断,
原样恢复.

## 权衡

- **为什么位置也要,而不只是尺寸?** 尺寸单独记会在多显示器上把窗口甩到主屏左上角,
  用户仍要每次挪 —— 一半的解等于没解.
- **为什么不记最大化状态?** 首版只记尺寸与位置.最大化是 `ViewportCommand::Maximized`,
  egui 侧的上报时序与 winit 的还原状态要单独验,留作后续.
- **为什么首帧才应用,而不是在 `NativeOptions` 阶段?** 那时拿不到 `NativeOptions`
  之外的 app 状态(schema 是否写了 `window` 段要等 app 构造完),也拿不到显示器列表.
  窗口在首次出帧前是 hidden 的(`with_visible(false)` → `post_rendering` 才
  `set_visible(true)`),而命令在 `ui()` 里就发出去了,所以理论上不会看到尺寸跳变;
  这一条**只按代码路径推断,未在真机上逐帧验证**.

## 后果

- `ConfigSchema::window` 在**文件里没写这一整段**时保持 `None`.解析阶段不再归一化成
  `Some(DEFAULT_WINDOW)`;需要缺省尺寸的消费方(`main.rs` / `apply_startup_window_position`)
  自己 `validate_window(None)`.
- 新增 `src/app/window_geometry.rs`(`WindowGeometry` + `fit_into_monitors` 纯函数)与
  `tests/window_geometry_test.rs`.
- `docs/development.md` 里关于 `persist_window: false` 的旧说法("既不写也不读")已改准.
