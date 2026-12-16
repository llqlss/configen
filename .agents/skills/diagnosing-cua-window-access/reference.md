# Reference — evidence chain and details

Supporting material for `SKILL.md`. Read this when Step 1's split isn't obvious,
or when you need to justify the diagnosis to someone (or to a bug tracker).

---

## Observed baseline failure (what happens without this skill)

A real session driving an egui/eframe app (Configen, `always_on_top = true`) through
cmux-cua. Every intuitive hypothesis was tried first, and all were wrong:

| Attempt | Result | Why it misleads |
|---|---|---|
| `get_window_state` at depth 2, 4, 8 | Only `AXMenuBar`, zero UI elements | Looks exactly like "app has no accessibility support" |
| `MAX` window screenshot | Pure white | Looks like "window not rendering" |
| Check `Cargo.toml` for `accesskit` | Already a default feature | Feels productive, proves nothing |
| Check `Cargo.lock` | `accesskit_macos` present | Same |
| Rebuild/upgrade app 0.5.5 → 0.19.1 | **Zero change** | Version is a red herring |
| `bring_to_front` (real focus) | `{"activated":true}`, still no AX window | Kills the "needs focus to activate" theory |
| Pixel click, window-scoped | `background_occluded` naming an unrelated app | The safety net works, but the coordinates were wrong |

**Total cost: many turns.** The decisive command (`cgwin.sh`) takes 2 seconds.

### What actually resolved it

```
System Events  →  windows=1, AXWindow "配置V1.1.0", pos=908,38 size=820,548, children=5
CGWindowList   →  id=12555 layer=3 onscreen=1 bounds={X=908,Y=38,W=820,H=548}
cmux-cua       →  window_id=12555 → full 22-element AX tree, working background clicks
```

The `layer=3` was the whole answer.

---

## macOS window layers (CGWindowLayer)

| Layer | Level | Typical use |
|---|---|---|
| negative | ≤ -2147483624 | Desktop, wallpaper, Dock |
| **0** | `NSNormalWindowLevel` | **Ordinary app windows — what most drivers enumerate** |
| 3 | `NSFloatingWindowLevel` | **`always_on_top` / always-on-top panels** |
| 8 | `NSModalPanelWindowLevel` | Modal panels |
| 24 | `NSMainMenuWindowLevel` | Menu bar |
| 25 | `NSStatusWindowLevel` | Status items |
| 101 | `NSPopUpMenuWindowLevel` | Pop-up menus |

Anything that isn't layer 0 is a candidate for "invisible to the driver".

### How a window ends up at layer 3

- egui/eframe: `egui::WindowLevel::AlwaysOnTop` (there is no `AlwaysOnTop` viewport-command
  variant in egui 0.35 — it goes through `ViewportCommand::WindowLevel`)
- Tauri: `alwaysOnTop: true`
- Electron: `alwaysOnTop: true`
- Native: `window.level = .floating`

A schema/config-driven app may set this per-profile, so **the same binary can be drivable
in one config and invisible in another**. Check the config that's actually loaded.

---

## Why the placeholder rect is a convincing lie

The driver's window list returns a real-looking, plausible rect:

```json
{"app_name":"Configen","bounds":{"x":0,"y":617,"w":500,"h":500},"is_on_screen":false}
```

It is not a partial truth — it's a **placeholder shared by ~15 unrelated apps** on the same
machine (`MacUpdateGuard`, `WPS Office`, `备忘录`, `Ghostty`, `ChatGPT`, …). The only
tell is that they're *identical across unrelated apps*.

Do not build a heuristic on `is_on_screen: false` alone — that flag is also unreliable
here (it stayed `false` while the window was verifiably visible and clickable).

---

## Generalizing beyond cmux-cua

The two failures are tool-side patterns, not cmux-cua-specific:

1. **Layer-0-only window enumeration.** Any driver that lists windows from a
   `CGWindowListCopyWindowInfo` call filtered to `kCGWindowLayer == 0` (or the equivalent)
   will miss floating windows. If a driver exposes a window list, check whether
   non-zero-layer windows appear in it.
2. **Silent fallback to a degenerate result.** When the window lookup fails, returning
   *something* (a stub rect, or the app's menu bar) is worse than returning an explicit
   error — it reads as a capability limit of the target app.

`scripts/cgwin.sh` is the portable part: it talks to CoreGraphics directly and has no
dependency on any particular driver.

### DeepSeek Harness (dsh)

DSH ships its own AX-driven desktop toolset — `desktop_observe`, `desktop_screenshot`,
`desktop_find_text`, `desktop_click`, `desktop_windows` — instead of cmux-cua. Both failures
above apply unchanged:

- `desktop_observe` on a floating window returns the menu bar or an empty element list.
- No `desktop_*` tool accepts a `window_id`, so Step 4 has no direct equivalent. Bypass AX:
  screenshot by pid to read, `desktop_find_text` / `desktop_click(text=...)` (OCR) to locate,
  `global=true` + coordinates to deliver when OCR cannot name the target.
- `scripts/cgwin.sh` needs nothing but bash and Xcode CLT, so it runs unchanged inside DSH.
- Every command in the checklist below runs as-is in DSH's bash tool; only the sentinel hook
  has no counterpart.

---

## Verification checklist

Run all four; each answers a different question.

```bash
# 1. Is the app exposing an AX tree at all?  (independent AX client)
osascript -e 'tell application "System Events" to tell process "AppName" to get {count of windows}'

# 2. What layer is the window in?  (the decisive one)
scripts/cgwin.sh AppName

# 3. Is AccessKit compiled in?  (egui/eframe)
grep -E '^name = "accesskit' Cargo.lock

# 4. Does the driver accept the real id?
#    get_window_state(pid=<pid>, window_id=<id from step 2>)
```

If step 1 fails too, it's genuinely app-side — then step 3 and
`Context::enable_accesskit()` become relevant.

---

## Permissions

`osascript`-based AX queries require the **Accessibility** permission for the terminal
that runs them (`-25211` means it's missing). `cgwin.sh` needs no such permission —
window geometry is readable without it.

---

## Deterministic triggering (the sentinel hook)

### Why a description is not enough

Only a skill's `name` and `description` are pre-loaded. Everything else — including this
file — is read **after** the model decides the skill is relevant. So the description is
the entire model-side trigger surface, and model-side decisions are probabilistic. If you
need the skill to fire *reliably*, the trigger has to live in the harness, not the prompt.

`scripts/cua-window-sentinel.py` is a `PostToolUse` hook. The harness runs it on every
cmux-cua tool result; on a match it injects `additionalContext` into the model's context
at the exact moment the symptom appears.

### What it fires on

| Signature | Detected from |
|---|---|
| `AXMenuBar` present, `AXWindow` absent | `get_window_state` result |
| `background_occluded` | any cmux-cua result |
| ≥3 unrelated apps sharing identical `bounds` | `list_windows` result |

Fires at most once per (session, signature), and exits 0 even on malformed input — a hook
must never break the tool call it observes.

### Install

This repository already wires the hook in `.claude/settings.json`, using a path relative to
the repository root (`$CLAUDE_PROJECT_DIR`):

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "mcp__cmux-cua__.*",
        "hooks": [
          {
            "type": "command",
            "command": "python3 \"$CLAUDE_PROJECT_DIR/.agents/skills/diagnosing-cua-window-access/scripts/cua-window-sentinel.py\"",
            "timeout": 10
          }
        ]
      }
    ]
  }
}
```

To enable it in another project, copy `scripts/cua-window-sentinel.py` into that project
(for example `.claude/hooks/`) and point `command` at it with `$CLAUDE_PROJECT_DIR`.
**Add to** the existing `hooks` object; do not replace other entries.

Validate that the checked-in config parses and the entry landed:

```bash
jq -e '.hooks.PostToolUse[] | select(.matcher == "mcp__cmux-cua__.*")
       | .hooks[] | .command' .claude/settings.json
```

Exit 0 and the command printed = correct. Exit 4 = matcher mismatch. Exit 5 = malformed
JSON (which would silently disable **every** setting in that file — fix it).

Verify the script itself without waiting for a real failure:

```bash
echo '{"session_id":"t","tool_name":"mcp__cmux-cua__get_window_state",
       "tool_response":{"elements":[{"role":"AXMenuBar"}]}}' \
  | python3 .agents/skills/diagnosing-cua-window-access/scripts/cua-window-sentinel.py
```

Expected: one line of JSON containing `hookSpecificOutput` and the skill name.
Swap `AXMenuBar` for `AXWindow` and it must print nothing.

Reload: if the hook doesn't fire, open `/hooks` once or restart — the settings watcher
only watches directories that already had a settings file when the session started.

### Removing it

Delete the `PostToolUse` block. The skill still works; it just goes back to being
model-triggered rather than signature-triggered.

