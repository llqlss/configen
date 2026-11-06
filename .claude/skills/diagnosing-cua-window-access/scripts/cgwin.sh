#!/usr/bin/env bash
# cgwin.sh — list real CGWindowIDs for macOS windows, INCLUDING non-zero window layers.
#
# Why this exists: many CUA / accessibility drivers enumerate only layer-0 windows.
# Apps with `always_on_top` (egui/Tauri/Electron) live in the floating layer (layer 3)
# and are then invisible to the driver — it hands back a placeholder rect instead.
# This script uses CGWindowListCopyWindowInfo directly, which sees every layer.
#
# Usage:
#   cgwin.sh <owner-substring> [...]   # windows whose owner app name matches any substring
#   cgwin.sh --all                     # every window, all layers
#
# Output (tab-separated): id= layer= onscreen= pid= owner= bounds= name=
#
# Requires Xcode command line tools (xcrun swiftc). Compiles once, then caches.

set -euo pipefail

BIN="/tmp/cgwin-probe"
SRC="/tmp/cgwin-probe.swift"
# Rebuild when the binary is missing or when THIS script changed — comparing against $SRC
# would never fire, since $SRC is regenerated inside the branch below.
SELF="$0"

if [ $# -lt 1 ]; then
  echo "usage: cgwin.sh <owner-substring> [...] | --all" >&2
  exit 2
fi

if [ ! -x "$BIN" ] || [ "$SELF" -nt "$BIN" ]; then
  cat > "$SRC" <<'SWIFT'
import CoreGraphics
import Foundation

let args = Array(CommandLine.arguments.dropFirst())
let showAll = args.contains("--all")
let queries = args.filter { $0 != "--all" }

func str(_ v: Any?) -> String {
    if let d = v as? Double { return d == d.rounded() ? String(Int(d)) : String(d) }
    if let i = v as? Int { return String(i) }
    if let s = v as? String { return s }
    return "?"
}

let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []

var rows: [(layer: Int, id: Int, line: String)] = []

for w in list {
    let owner = (w[kCGWindowOwnerName as String] as? String) ?? ""
    guard showAll || queries.contains(where: { owner.localizedCaseInsensitiveContains($0) }) else {
        continue
    }
    let id = (w[kCGWindowNumber as String] as? Int) ?? -1
    let layer = (w[kCGWindowLayer as String] as? Int) ?? -1
    let pid = (w[kCGWindowOwnerPID as String] as? Int) ?? -1
    let onscreen = (w[kCGWindowIsOnscreen as String] as? Bool).map { $0 ? "1" : "0" } ?? "?"
    let name = (w[kCGWindowName as String] as? String) ?? ""
    let b = (w[kCGWindowBounds as String] as? [String: Any]) ?? [:]
    let geo = "\(str(b["X"])),\(str(b["Y"])) \(str(b["Width"]))x\(str(b["Height"]))"
    let line = "id=\(id)\tlayer=\(layer)\tonscreen=\(onscreen)\tpid=\(pid)"
        + "\towner=\(owner)\tbounds=[\(geo)]\tname=\(name)"
    rows.append((layer, id, line))
}

for row in rows.sorted(by: { $0.layer == $1.layer ? $0.id < $1.id : $0.layer < $1.layer }) {
    print(row.line)
}
SWIFT
  if ! xcrun swiftc -O -o "$BIN" "$SRC" 2>/tmp/cgwin-probe.err; then
    echo "cgwin.sh: swiftc failed — see /tmp/cgwin-probe.err" >&2
    exit 1
  fi
fi

exec "$BIN" "$@"
