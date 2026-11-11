#!/usr/bin/env python3
# 为 universal .app 生成合法的 XML Info.plist.
#
# 用法(Makefile 调用):
#   python3 scripts/write_info_plist.py <output_path>
#
# 元数据由环境变量提供:
#   BUNDLE_NAME       CFBundleName / CFBundleDisplayName / CFBundleExecutable
#   BUNDLE_ID         CFBundleIdentifier
#   BUNDLE_VERSION    CFBundleShortVersionString
#   BUNDLE_BUILD      CFBundleVersion(发布构建号)
#   OSX_MIN_VERSION   LSMinimumSystemVersion
#   COPYRIGHT         NSHumanReadableCopyright
#   CONFIGEN_MANIFEST 非空时写入 LSEnvironment 让 launchd 注入到双击/启动进程;
#                     同时写 CONFIGEN_TRUST_ACTIONS=1,把打包者指定的 manifest 视为可信来源
#
# plistlib 负责 XML 编码和转义,避免手工拼接 plist 产生无效包元数据.
import os
import plistlib
import sys
import tempfile


def get(name: str, default: str = "") -> str:
    v = os.environ.get(name)
    return v if v is not None else default


def build_plist() -> dict:
    """构造 plist dict. 可注入 LSEnvironment(若 CONFIGEN_MANIFEST 非空)."""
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

    # 烘 manifest 路径进 .app:CONFIGEN_MANIFEST 非空(且不只是空白)时写 LSEnvironment,
    # 让 launchd 在 Finder 双击 / open .app 时把 env 注入子进程. 空字符串 / 未设 = 不写,等价于现状.
    # 同时写 CONFIGEN_TRUST_ACTIONS=1:打包者显式指定的 manifest 应被视为可信来源,
    # 否则隐式发现会拒绝 load/save action.
    configen_manifest = get("CONFIGEN_MANIFEST").strip()
    if configen_manifest:
        plist["LSEnvironment"] = {
            "CONFIGEN_MANIFEST": configen_manifest,
            "CONFIGEN_TRUST_ACTIONS": "1",
        }

    return plist


def selftest() -> int:
    """不落盘的回归校验:3 个 case 覆盖注入 / 未注入 / 全空白. 失败返回非零退出码."""

    # 隔离外部 env:本地开发者可能在 shell 里预存了 CONFIGEN_MANIFEST,
    # 这会让"未设"case 误失败,所以进入循环前先清干净.
    os.environ.pop("CONFIGEN_MANIFEST", None)

    cases = [
        # (env 覆盖字典, 期望行为描述, 断言函数)
        (
            {"CONFIGEN_MANIFEST": "/tmp/x/manifest.json", "BUNDLE_NAME": "T"},
            "CONFIGEN_MANIFEST 非空 -> LSEnvironment 同时注入 manifest 与 trust",
            lambda p: p.get("LSEnvironment")
            == {
                "CONFIGEN_MANIFEST": "/tmp/x/manifest.json",
                "CONFIGEN_TRUST_ACTIONS": "1",
            },
        ),
        (
            {"BUNDLE_NAME": "T"},  # 不传 CONFIGEN_MANIFEST
            "CONFIGEN_MANIFEST 未设 -> 不出现 LSEnvironment 键",
            lambda p: "LSEnvironment" not in p,
        ),
        (
            {"CONFIGEN_MANIFEST": "   ", "BUNDLE_NAME": "T"},  # 全空白,等同未设
            "CONFIGEN_MANIFEST 全空白 -> 不出现 LSEnvironment 键",
            lambda p: "LSEnvironment" not in p,
        ),
    ]

    failed = 0
    for env_overrides, desc, check in cases:
        # 直调用 build_plist() 而不落盘,避免 CI 对临时目录的依赖
        saved = {k: os.environ.get(k) for k in env_overrides}
        try:
            os.environ.update({k: v for k, v in env_overrides.items()})
            plist = build_plist()
        finally:
            # 还原 env(包括删除原未设的键)
            for k, v in saved.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v

        if check(plist):
            print(f"✓ {desc}")
        else:
            print(f"✗ {desc}", file=sys.stderr)
            print(f"  实际 plist: {plist!r}", file=sys.stderr)
            failed += 1

    # 额外:序列化往返确认 XML 编码无误(用干净 env,跟 LSEnvironment 行为正交)
    for k in ("CONFIGEN_MANIFEST",):
        os.environ.pop(k, None)
    raw = plistlib.dumps(build_plist())
    plistlib.loads(raw)
    print("✓ plistlib dumps/loads 序列化往返无误")

    # 裸文件名(无目录部分)不能崩:脚本头部用法就允许直接传 Info.plist.
    with tempfile.TemporaryDirectory() as d:
        cwd = os.getcwd()
        os.chdir(d)
        try:
            write_plist("Info.plist")
        finally:
            os.chdir(cwd)
        assert os.path.isfile(os.path.join(d, "Info.plist"))
    print("✓ 裸文件名输出路径可用")

    if failed:
        print(f"\n✗ FAILED ({failed}/{len(cases)})", file=sys.stderr)
        return 1
    print(f"\n✓ LSEnvironment 注入:全部 {len(cases)} 个 case 通过")
    return 0


def write_plist(out_path: str) -> None:
    """把 plist 写到 out_path;裸文件名没有目录部分,跳过 makedirs."""
    out_dir = os.path.dirname(out_path)
    if out_dir:
        os.makedirs(out_dir, exist_ok=True)
    with open(out_path, "wb") as f:
        plistlib.dump(build_plist(), f)


def main() -> int:
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test":
        return selftest()

    if len(sys.argv) != 2:
        print(f"用法: {sys.argv[0]} <output_path>", file=sys.stderr)
        print(f"  或 {sys.argv[0]} --self-test  跑内置回归校验", file=sys.stderr)
        return 2

    out_path = sys.argv[1]
    write_plist(out_path)
    print(f"✓ Info.plist: {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
