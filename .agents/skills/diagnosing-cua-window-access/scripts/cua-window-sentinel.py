#!/usr/bin/env python3
"""PostToolUse hook: detect the CUA window-access failure signature and inject a directive.

Why this exists: a skill description is only pre-loaded metadata, and whether the model
acts on it is probabilistic. This hook makes the TRIGGER deterministic — the harness
inspects every cmux-cua tool result and, when the result matches a known failure
signature, injects an instruction into the model's context at exactly that moment.

Reads the Claude Code hook JSON on stdin. Writes hook JSON on stdout, or nothing.

Wired up in settings.json as (see README in this directory):
    "PostToolUse": [{ "matcher": "mcp__cmux-cua__.*", "hooks": [
        { "type": "command", "command": "python3 <abs path>/cua-window-sentinel.py", "timeout": 10 }
    ]}]
"""

import hashlib
import json
import os
import re
import sys
import tempfile

SKILL = "diagnosing-cua-window-access"

BOUNDS_RE = re.compile(r'"bounds"\s*:\s*\{[^}]*\}')
APPNAME_RE = re.compile(r'"app_name"\s*:\s*"([^"]*)"')


def emit(context):
    print(json.dumps({
        "hookSpecificOutput": {
            "hookEventName": "PostToolUse",
            "additionalContext": context,
        }
    }, ensure_ascii=False))


def already_fired(session_id, signature):
    """Fire at most once per (session, signature) so a retry loop can't spam the context."""
    key = hashlib.sha1(f"{session_id}:{signature}".encode()).hexdigest()[:16]
    marker = os.path.join(tempfile.gettempdir(), f"cua-window-sentinel-{key}")
    if os.path.exists(marker):
        return True
    try:
        open(marker, "w").close()
    except OSError:
        pass
    return False


def detect(tool, blob):
    """Return (signature, message) or None. Conservative: only unambiguous signals fire."""
    if "background_occluded" in blob:
        return ("occluded", (
            "⛔ This click was refused with `background_occluded`: the driver resolved x,y against a "
            "PLACEHOLDER window rect, not the real window. Retrying pixel coordinates will keep failing.\n"
            f"→ Invoke the `{SKILL}` skill now (Step 3 gets the real window id)."
        ))

    if "unable to determine window" in blob or "window not found" in blob:
        return ("nowindow", (
            "⛔ The driver could not resolve that window id.\n"
            f"→ Invoke the `{SKILL}` skill now."
        ))

    if tool.endswith("get_window_state"):
        # The signature: a tree with the menu bar but no window node at all.
        if "AXMenuBar" in blob and "AXWindow" not in blob:
            return ("menubar-only", (
                "⛔ This accessibility tree contains no `AXWindow` — only the menu bar. That is the "
                "driver-failed-to-find-the-window signature, NOT proof that the app lacks accessibility "
                "support. Do not change app code or rebuild the app on the strength of this result.\n"
                f"→ Invoke the `{SKILL}` skill now and follow it from Step 1."
            ))

    if tool.endswith("list_windows"):
        bounds = BOUNDS_RE.findall(blob)
        apps = set(APPNAME_RE.findall(blob))
        if len(apps) >= 3 and bounds:
            top = max(set(bounds), key=bounds.count)
            if bounds.count(top) >= 3:
                return ("placeholder-bounds", (
                    f"⛔ This window list is degenerate: {bounds.count(top)} of {len(bounds)} windows, across "
                    f"{len(apps)} unrelated apps, report the IDENTICAL bounds {top}. Those are placeholder "
                    "rects, not real windows — the window you want is probably not in this list at all.\n"
                    f"→ Invoke the `{SKILL}` skill now (Step 3 gets the real window id from CoreGraphics)."
                ))

    return None


def main():
    try:
        payload = json.load(sys.stdin)
    except Exception:
        return

    tool = payload.get("tool_name", "") or ""
    if not tool.startswith("mcp__cmux-cua__"):
        return

    blob = json.dumps(payload.get("tool_response", {}), ensure_ascii=False)
    hit = detect(tool, blob)
    if not hit:
        return

    signature, message = hit
    if already_fired(payload.get("session_id", "unknown"), signature):
        return
    emit(message)


if __name__ == "__main__":
    main()
