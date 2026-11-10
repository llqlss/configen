# 本仓库的 agent 约定

## GUI 验收：能不开窗就别开窗

按打扰程度递增，够用就停：

1. **不开窗（首选）**：`cargo test`、`--validate`、离屏出图。
2. **窗口可见、不在前台**：`make dev-inspect` 从进程内部读 egui UI。窗口必须真的在画——可以不在前台，不能隐藏/最小化/被完全遮挡。
3. **后台窗口**：最小 `.app` + `open -g -n`。`-g` 不保证不上前台，开完用 `lsappinfo info -only name $(lsappinfo front)` 核对。
4. **前台窗口**：只留给系统弹窗、菜单栏、Stage Manager 这类离屏做不出来的东西。

两条硬规则：

- `open --args` 只对 bundle 生效，直接跑裸二进制传不了参数。
- 验收用的 manifest 用 `--manifest <tmp>` 显式隔离，否则会覆盖用户真实的 output。

AX 驱动看不到明明在屏幕上的窗口时，按 `diagnosing-cua-window-access` 排查：System Events 确认窗口存在 → 看 bounds 是不是占位值 → `cgwin.sh` 读 `layer=`（非 0 就是真因）。
