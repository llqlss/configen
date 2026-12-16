---
name: background-gui-acceptance
description: "Use when a change must be verified on the real machine with a real process, real files or a real window, but the user must not be disturbed — choosing between headless / offscreen / background-window / foreground-window, launching a window in the background, or driving it with cmux-cua. Also covers the inspection channel (`make dev-inspect` + egui-mcp) for a running app whose window is visible but not frontmost, and cmux Computer Use usage pitfalls: element indices, clicking, and proving a click landed. 症状：要在本机开窗口验收、cmux Computer Use 怎么用、点了没反应、不想抢用户前台、agent 怎么读运行中 app 的界面。"
---

# 后台开窗验收(cmux-cua)

## 先按打扰程度选手段 —— 能不上窗口就别上

1. **完全不开窗(首选)**
   - `configen --validate <schema>`:只校验,不开窗口
   - `cargo test`:UI 侧走 `RunUiHeadless`
   - 纯外观:`cargo test --test offscreen_render_test -- --ignored --nocapture`,离屏出图到
     `target/render-snapshots/`
2. **窗口在屏幕上、只是不在前台** → 优先走 `make dev-inspect`(egui 0.37 自带的 inspection
   协议;仓库根 `.mcp.json` 登记了 egui-mcp 这个 MCP server)。读 AccessKit 树 / 点击 / 输入 /
   出图都从 app 自己的 framebuffer 拿,**不需要屏幕录制权限,也没有窗口坐标换算**。
   ⚠️ **前提是窗口真的在画**:可以不在前台,但 app 一旦停止出帧就**全线不可用**,连 `attach`
   都失败(`request timed out — the app is not painting`)。
   实测 2026-10-15:隐藏(Cmd+H)状态 5 个调用全 isError;可见但非前台全链路可用,且截图是活帧
   (后台点一下控件,前后两张 PNG 的 md5 不同)。最小化 / 被完全遮挡按同一机制(不画)同类推断,
   **未单独实测**。
3. **后台窗口** —— 需要真进程 / 真落盘 / 真窗口,**且窗口必须藏起来**时的答案,本文主体。
   `make dev-inspect` 顶不了这一档:它要窗口可见,而这一档的整个意义是把窗口藏掉。
4. **前台窗口** —— 只留给离屏渲染出不来的东西(系统弹窗、菜单栏交互、Stage Manager)

## 后台起窗口:三个坑

**坑 1:`open --args` 只对 bundle 生效.** 裸 Mach-O 上跑
`open -g -n ./target/release-dev/configen --args --manifest x`,启动后 `ps` 里只剩二进制路径,
参数全丢 —— app 回退到默认 schema 查找,验收对象根本不是你要验的那份配置(而且看起来
一切正常). 做法:包一个最小 .app(放 job 临时目录,不进仓库):

```
Contents/MacOS/Configen   ← cp 一份 target/release-dev/configen
Contents/Info.plist       ← CFBundleExecutable / CFBundleIdentifier(换个独立 id,免得
                            LaunchServices 认成同一个 app) / CFBundlePackageType=APPL /
                            LSMinimumSystemVersion / LSUIElement=true(免 Dock 图标)
```

启动:`open -g -n <app> --args --manifest <隔离 manifest> [--log <path>]`

**坑 2:`-g` 不保证不上前台.** 同一套命令实测两次:一次 `lsappinfo front` 变成了这个 app,
一次始终停在原前台 app. 它是**概率**行为 —— 短窗口可以接受,但别一边说"没打扰"一边真抢了.
判据:`lsappinfo info -only name $(lsappinfo front)`(不需要 TCC 权限).

**坑 3:manifest 必须显式隔离.** `--manifest <tmp>` 优先级最高(压过 `CONFIGEN_MANIFEST`);
`--schema` 反而强制 legacy 模式、根本不读 manifest. 忘了这条 = 直接写用户的真实 output 文件.

## 用 cmux-cua 驱动

**先问一句:这次验的是不是打包产物 / 系统级界面?** 打包目标(`app-*` / `build-*`)不带
`eframe/inspection` feature,所以 release-dev 的 `.app`、发布物上 inspection **完全用不了**;
打开 / 保存对话框、菜单栏、Stage Manager 这些也不在 app 的 AccessKit 树和 framebuffer 里。
这两种情况只能走下面这条路。

- **不要 `start_session`** —— 它给这次 run 画一个 agent cursor 覆盖层,那本身就是屏幕打扰.
  只有要录屏演示才需要它.
- `list_windows(pid)` 拿 `window_id`;`get_window_state(pid, window_id, include_screenshot:false,
  max_elements:25)` —— 默认会带一张截图且走完全部节点(实测 158 个,绝大多数是 `AXMenuItem`
  这类 token 噪音).
- `click(element_index, pid, window_id)` 走 AX 路径:**不抢焦点、不动可见鼠标**,窗口在后台
  或被遮住也能点到.
- **每轮先重新 `get_window_state`**:`element_index` 会被下一次快照整体替换.
- **点完必须回读验证**:`click` 返回 `effect: unverifiable` **不代表成功**. 可用判据示例:
  勾选后状态栏从 `○ not saved yet` 变 `● unsaved changes`.

拿不到窗口的 AX 树(只有 `AXMenuBar`、或窗口 bounds 明显是占位值)→ 不是本流程的问题,
走 `diagnosing-cua-window-access`(多半是窗口不在 layer 0).

## 实例(2026-10-15,验收 `--log` 落盘)

后台窗口跑 release-dev 包,一次拿到:毫秒 + 时区时间戳、`[configen]` / `[configen-font-loader]`
线程标签、两条启动分隔行、`--log` 压过 `manifest.log.system`(manifest 配置的那份文件
mtime 与大小均未变). 真进程 + 真落盘这一类无头测试验不了,只有这条路.

---

相关:`diagnosing-cua-window-access`(窗口看不见)、`docs/development.md` 的
「让 agent 驱动运行中的 app(`make dev-inspect`)」一节、仓库根 `AGENTS.md` 的 GUI 验收规则。
验收用的 manifest 要显式隔离(`--manifest <tmp>`),别覆盖用户的真实 output。
