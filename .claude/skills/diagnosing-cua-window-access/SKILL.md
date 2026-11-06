---
name: diagnosing-cua-window-access
description: Use when a computer-use driver (cmux-cua, AX-based CUA) cannot see an app that is visibly on screen — get_window_state returns only AXMenuBar with no AXWindow, list_windows reports identical placeholder bounds across unrelated apps, or clicks are refused with background_occluded. Especially egui/eframe, Tauri, Electron, and always-on-top windows (non-zero window layer). 症状：无障碍树里只有菜单栏、窗口位置明显不对、后台操控完全无效。
---

# Diagnosing CUA Window Access

> **先试一条不走 OS 这层的路**:如果这次只是要读 / 点某个 **egui/eframe app 自己的** UI,
> `make dev-inspect`(见 `background-gui-acceptance`)从进程内部直接取 AccessKit 树 ——
> layer、占位 bounds、`background_occluded` 全都不相关。**代价是窗口必须真的在画**
> (可以不在前台,不能隐藏 / 最小化 / 被完全遮挡)。本文管它也没辙的那部分:
> 打包产物(不带 `eframe/inspection` feature)、系统级界面、以及所有非 egui 的 app。

## Core principle

"Can't see the UI" has **two independent causes**. Split them before changing anything:

| Cause | Evidence | Fix |
|---|---|---|
| **App side** | No AX client can see the window | App code / feature flag |
| **Tool side** | A standard AX client sees it; the driver doesn't | Hand the driver the real window id |

Most such verdicts are tool-side; changing app code for one wastes the effort.

## Step 1 — Which side?

```bash
osascript -e 'tell application "System Events" to tell process "AppName" to get {count of windows, name of windows}'
```

| Result | Meaning |
|---|---|
| Returns a window | **Tool side. Stop touching app code.** |
| `-25211` | Terminal lacks Accessibility permission — grant it, retry |
| `-1728` | Process isn't running |

## Step 2 — Is the driver's window list a placeholder?

**Smell:** several *unrelated* apps report the **exact same bounds** — those are stubs.
Real example: a dozen apps sharing one rect.

**Root cause:** the window isn't in layer 0, and the driver enumerates only layer 0.
`always_on_top` puts a macOS window in the floating layer (**layer 3**).

## Step 3 — Get the real window id

```bash
scripts/cgwin.sh <OwnerSubstring>
```

Read `layer=` — **non-zero is the smoking gun**. Needs Xcode CLT.

## Step 4 — Hand the real id back to the driver

```
get_window_state(pid=<pid>, window_id=<real id>)   → full AX tree + correct screenshot
click(element_index=<N>, pid=<pid>, window_id=<real id>)
```

AX path: no foreground steal, no cursor movement — ordinary background control.

Window ids change when a window is recreated (restart, schema switch). **Re-run Step 3.**

## egui / eframe specifics

- **eframe**: `accesskit` is a **default** feature — a bare `eframe = "0.35"` already has it. Nothing to enable.
- **Bare egui** (no eframe): call `Context::enable_accesskit()` before running frames.
- Confirm it's compiled in: `grep -E '^name = "accesskit' Cargo.lock`
- Output is ordinary native AX (`AXButton`, `AXCheckBox`, `AXPopUpButton`).

## Common mistakes

| Mistake | Reality |
|---|---|
| Upgrade/rebuild the app first | A layer problem survives version bumps. |
| "egui has no accessibility" | eframe ships AccessKit by default; the tree is normally present. |
| Retry pixel coordinates | Placeholder rects resolve to the **wrong** screen point. |
| Front/focus the window to fix it | Activation doesn't change a window's layer. |
| Reuse a window id next session | Ids are per-window-instance. Re-probe. |

## Reference

`reference.md` — evidence chain, layer table, non-cmux drivers, and the install snippet for
`scripts/cua-window-sentinel.py`, which fires this skill automatically on the failure signature.
