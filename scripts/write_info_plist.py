#!/usr/bin/env python3
# =============================================================================
# write_info_plist.py —— 给 universal .app 生成 Info.plist
# -----------------------------------------------------------------------------
# 用法（Makefile 调用）：
#   python3 scripts/write_info_plist.py <output_path>
#
# 从环境变量读取元数据：
#   BUNDLE_NAME       CFBundleName / CFBundleDisplayName / CFBundleExecutable
#   BUNDLE_ID         CFBundleIdentifier
#   BUNDLE_VERSION    CFBundleShortVersionString
#   BUNDLE_BUILD      CFBundleVersion（发布构建号）
#   OSX_MIN_VERSION   LSMinimumSystemVersion
#   COPYRIGHT         NSHumanReadableCopyright
#
# 用 python3 + plistlib（macOS 自带）生成**保证合法的 XML plist**，不会出引号转义错。
# 比 Makefile heredoc / echo -e 更可靠。
# =============================================================================
import os
import plistlib
import sys


def get(name: str, default: str = "") -> str:
    v = os.environ.get(name)
    return v if v is not None else default


def main() -> int:
    if len(sys.argv) != 2:
        print(f"用法: {sys.argv[0]} <output_path>", file=sys.stderr)
        return 2

    out_path = sys.argv[1]
    os.makedirs(os.path.dirname(out_path), exist_ok=True)

    plist = {
        "CFBundleDevelopmentRegion":     "English",
        "CFBundleDisplayName":           get("BUNDLE_NAME"),
        "CFBundleExecutable":            get("BUNDLE_NAME"),
        "CFBundleIconFile":              "icon.icns",
        "CFBundleIdentifier":            get("BUNDLE_ID"),
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName":                  get("BUNDLE_NAME"),
        "CFBundlePackageType":           "APPL",
        "CFBundleShortVersionString":    get("BUNDLE_VERSION"),
        "CFBundleVersion":               get("BUNDLE_BUILD"),
        "LSApplicationCategoryType":     "public.app-category.developer-tools",
        "LSMinimumSystemVersion":        get("OSX_MIN_VERSION"),
        "NSHighResolutionCapable":       True,
        "NSHumanReadableCopyright":      get("COPYRIGHT"),
        "NSPrincipalClass":              "NSApplication",
    }

    with open(out_path, "wb") as f:
        plistlib.dump(plist, f)
    print(f"✓ Info.plist: {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
