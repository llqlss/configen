# =============================================================================
# configen 构建 / 打包 Makefile
# -----------------------------------------------------------------------------
# 三种架构(arm64 / x86_64 / universal)对应四套产品线:
#
#   build-{arch}        只编译 $(CARGO_PROFILE) 二进制,无 .app / .dmg.
#   app-{arch}          .app(write_info_plist.py)+ .dmg(拖拽安装器)一站式产出.
#   app-bundle-{arch}   只产 .app(无 .dmg;headless-safe,不调 Finder / create-dmg) — CI / Release 用.
#   run-{arch}          build + 启动对应 .app.
#
# `make app-arm64` / `make app-x86_64` / `make app-universal` 默认既产 .app 也产 .dmg.
# `make app-bundle-{arch}` 只产 .app,可在没有 GUI 会话的 runner 上运行(CI / GitHub Release).
# `CONFIGEN_MANIFEST=path` 可选:非空时把该路径烘进 .app/Contents/Info.plist
# 的 LSEnvironment,launchd 在双击 / open 时把它注入子进程,作 manifest
# 查找最高优先级;同时写入 CONFIGEN_TRUST_ACTIONS=1 信任该 manifest 的 load/save action.
# 空(默认)= 不烘任何路径,运行时走 ~/configen/manifest.json.
#
# 开发辅助:make install-tools(lld + sccache).
# 清理粒度:clean-{arch} 删 target/{arch}/,clean-all 清空整个 target/.
# 完整列表:make help
# =============================================================================

# ---- 可调参数(命令行覆盖:make app BUNDLE_NAME=MyApp) ---------------------
BUNDLE_NAME        ?= Configen
BUNDLE_ID          ?= io.github.llqlss.configen
# BUNDLE_VERSION 走 VERSION 文件(cargo crates 不必发布也强一致).首次 clone 仓库
# 若 VERSION 不存在,fallback 到 0.0.0,但 check-version-sync 会报错提醒.
BUNDLE_VERSION     ?= $(shell cat VERSION 2>/dev/null || echo "0.0.0")
COPYRIGHT          ?= Copyright (c) 2026 llqlss
OSX_MIN_VERSION    ?= 10.15
ICON_ICNS          ?= icon/icon.icns
# .dmg 安装器窗口背景:逻辑 660x400 是**内容区**(不含标题栏),文件按 2x 存(1320x800,
# Retina 下 1:1),箭头终点对准 x=495 的 Applications 快捷方式.
# 换布局时图片尺寸、--window-size、--icon/--app-drop-link 坐标要一起改.
# 图必须带 144 DPI(pHYs);按 72 DPI 存时 Finder 把它当 1320x800 点铺,只露出左上角.
# --window-size 含标题栏(28pt),所以写 660 428 才能给背景留满 400pt 内容高度.
DMG_BG             ?= icon/dmg-background.png
# 烘进 .app/Contents/Info.plist 的 LSEnvironment:非空时让 launchd 把该路径注入到
# 双击/启动进程,作为 manifest 查找的最高优先级,并附带 CONFIGEN_TRUST_ACTIONS=1.
# 默认空 = 不烘任何路径(运行时走 ~/configen/manifest.json);不要提交个人路径.
CONFIGEN_MANIFEST  ?=

# ---- 性能旋钮(命令行覆盖:make app CARGO_PROFILE=release) --------------------
#   CARGO_PROFILE   用哪个 profile(默认 release-dev=快档;分发时可改 release=体积优先)
#   注:编译缓存(sccache)已下沉到 .cargo/config.toml [build].rustc-wrapper,不在这里
CARGO_PROFILE      ?= release-dev

# 各架构产物路径(per-arch .bin / .app / .dmg + universal)
ARM64_TARGET       := aarch64-apple-darwin
X86_TARGET         := x86_64-apple-darwin
ARM64_BIN          := target/$(ARM64_TARGET)/$(CARGO_PROFILE)/$(BUNDLE_NAME)
X86_BIN            := target/$(X86_TARGET)/$(CARGO_PROFILE)/$(BUNDLE_NAME)
UNIVERSAL_BIN      := target/$(BUNDLE_NAME)-universal

ARM64_DIR          := target/$(ARM64_TARGET)/$(CARGO_PROFILE)
X86_DIR            := target/$(X86_TARGET)/$(CARGO_PROFILE)
UNIVERSAL_DIR      := target/universal

ARM64_APP          := $(ARM64_DIR)/bundle/osx/$(BUNDLE_NAME).app
X86_APP            := $(X86_DIR)/bundle/osx/$(BUNDLE_NAME).app
ARM64_DMG          := $(ARM64_DIR)/bundle/dmg/$(BUNDLE_NAME)_V$(BUNDLE_VERSION)_arm64.dmg
X86_DMG            := $(X86_DIR)/bundle/dmg/$(BUNDLE_NAME)_V$(BUNDLE_VERSION)_x86_64.dmg
UNIVERSAL_APP      := $(UNIVERSAL_DIR)/bundle/osx/$(BUNDLE_NAME).app
UNIVERSAL_DMG      := $(UNIVERSAL_DIR)/bundle/dmg/$(BUNDLE_NAME)_V$(BUNDLE_VERSION)_universal.dmg

# CFBundleVersion(发布构建号):UTC 日期时分
BUNDLE_BUILD       := $(shell date -u +%Y%m%d.%H%M%S)

# ---- Targets ----------------------------------------------------------------
.PHONY: help \
        install-tools \
        build-arm64 build-x86_64 build-universal \
        app-arm64 app-x86_64 app-universal \
        app-bundle-arm64 app-bundle-x86_64 app-bundle-universal \
        run-arm64 run-x86_64 run-universal \
        repack-arm64 repack-x86_64 repack-universal \
        clean-arm64 clean-x86_64 clean-all \
        check-version-sync check-rustdoc \
        test lint fmt fmt-check check ci dev quiet dev-inspect doctor

help: ## 列出所有目标
	@echo "用法: make <target>"
	@echo ""
	@echo "产品线(每种架构各四系列):"
	@echo "  arm64:    make build-arm64   / app-arm64   / app-bundle-arm64   / run-arm64"
	@echo "  x86_64:   make build-x86_64  / app-x86_64  / app-bundle-x86_64  / run-x86_64"
	@echo "  universal: make build-universal / app-universal / app-bundle-universal / run-universal"
	@echo ""
	@echo "  make app-{arch}  产 .app(write_info_plist.py)+ .dmg(拖拽安装器),一站式."
	@echo "  make app-bundle-{arch} 只产 .app(无 .dmg;headless-safe,不调 Finder,CI / GitHub Release 用)."
	@echo "  make build-{arch} 只编译二进制,不产 .app."
	@echo "  make run-{arch}   build + open 启动."
	@echo "  make repack-{arch} 显式重打 .app + .dmg(改 CONFIGEN_MANIFEST 后用,不删 binary)"
	@echo ""
	@echo "工具 + 清理:"
	@echo "  make install-tools  一次装 lld + sccache(brew 加速)"
	@echo "  make clean-arm64    删 target/aarch64-apple-darwin/"
	@echo "  make clean-x86_64   删 target/x86_64-apple-darwin/"
	@echo "  make clean-all      清空整个 target/"
	@echo ""
	@echo "配置 hook:"
	@echo "  CONFIGEN_MANIFEST=/path/to/manifest.json  烘进 .app 启动 env(默认空,不烘任何路径)."
	@echo "    烘入时同时写入 CONFIGEN_TRUST_ACTIONS=1,信任该 manifest 的 load/save action."
	@echo "    例: make app-arm64 CONFIGEN_MANIFEST=/path/to/manifest.json"
	@echo "    留空(默认)等价于不烘(运行时走 ~/configen/manifest.json)."
	@echo ""
	@echo "开发循环(从下方 ## 注释自动聚合):"
	@grep -E '^[a-z][a-z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | \
	  awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# -----------------------------------------------------------------------------
# 装 lld + sccache(macOS 加速工具,一次性)
#
#   lld      LLVM 链接器(brew 装完即得 ld.lld),比系统 ld 快 50%+
#            (在 .cargo/config.toml 里通过 linker = "ld.lld" 启用)
#   sccache  编译结果共享缓存,切分支/冷启快 20-40%
#            (在 .cargo/config.toml 的 [build].rustc-wrapper 启用,所有 cargo 子命令自动生效)
#
# 为什么是 lld 不是 zld?
#   - zld 不在 Homebrew 公式库,需要手动下二进制
#   - lld 是 LLVM 官方,brew install lld 即可,同档性能
# -----------------------------------------------------------------------------
install-tools: ## 一次性安装 lld + sccache(macOS 加速工具)
	@command -v ld.lld >/dev/null 2>&1 \
	  || (echo ">> 安装 lld ..." && brew install lld) \
	  || (echo "✗ lld 安装失败" && exit 1)
	@command -v sccache >/dev/null 2>&1 \
	  || (echo ">> 安装 sccache ..." && brew install sccache) \
	  || (echo "✗ sccache 安装失败" && exit 1)
	@echo "✓ 加速工具就绪: ld.lld=$$(command -v ld.lld), sccache=$$(command -v sccache)"

# =============================================================================
# 双架构 universal(arm64 + x86_64)-- 推荐发布用
# -----------------------------------------------------------------------------
# 步骤(由 build_universal_bash / build_app_recipe / build_dmg_recipe 协作):
#   1. cargo build --profile $(CARGO_PROFILE) --target aarch64-apple-darwin
#   2. cargo build --profile $(CARGO_PROFILE) --target x86_64-apple-darwin   (跨编译)
#   3. lipo -create → 胖二进制 $(UNIVERSAL_BIN)
#   4. 拼 .app 结构(手工 recipe,内嵌 binary + icns)
#   5. codesign --force --deep --sign -  (ad-hoc,让 Apple Silicon 无障碍启动)
#   6. 构造 .dmg(vendored scripts/create-dmg:窗口布局 + 背景图 + /Applications 快捷方式)
# =============================================================================

# File rules: per-arch binaries are real file targets so anything below
# (e.g. ARM64_DMG → ARM64_APP → ARM64_BIN) auto-builds them.
# 跟踪 src/*.rs + Cargo.toml 当作 .BIN 的 prerequisites. 改源码 → cargo 真 rebuild
# (修前 bug: .BIN 无 prereq → 'is up to date' 但 cargo 不跑; 用 FORCE 后又让 dmg
# chain 触发 .APP 重做 → cargo stdout 出现两次, 用户以为跑了两次全量编译).
RUST_SRCS := $(shell find src -type f -name '*.rs' 2>/dev/null)

$(ARM64_BIN): $(RUST_SRCS) Cargo.toml
	@echo ">> 构建 arm64 $(CARGO_PROFILE) ..."
	@cargo build --profile $(CARGO_PROFILE) --target $(ARM64_TARGET)
	@echo "✓ $(ARM64_BIN)"
	@file $(ARM64_BIN)

$(X86_BIN): $(RUST_SRCS) Cargo.toml
	@echo ">> 构建 x86_64 $(CARGO_PROFILE) ..."
	@cargo build --profile $(CARGO_PROFILE) --target $(X86_TARGET)
	@echo "✓ $(X86_BIN)"
	@file $(X86_BIN)

build-arm64: check-version-sync $(ARM64_BIN) ## 只构建 arm64 release 二进制
	@$(MAKE) $(ARM64_BIN)

build-x86_64: check-version-sync $(X86_BIN) ## 只构建 x86_64 release 二进制(Intel Mac 用,跨编译)
	@$(MAKE) $(X86_BIN)

# 共享 recipe 宏:run-* 共用,把"先关后开"逻辑收敛在一处.
# macOS `open` 默认在 .app 已运行时只聚焦窗口不重启进程——改了源码跑
# make run-arm64 会看到的是老进程. 所以先 SIGTERM 关旧实例,等 0.3s 让
# cleanup 完成,再 open 新的. pkill -x 严格按可执行文件名匹配,无匹配返
# 回非 0,用 || true 吃掉,让"未运行就启动"也是合法状态.
define close_and_open_recipe
	@pkill -x $(BUNDLE_NAME) 2>/dev/null || true
	@sleep 0.3
	@open "$1"
endef

# 共享 recipe 宏:所有架构 .app 都用一份代码(arm64 / x86_64 / universal).
#   $1 = .app 路径
#   $2 = 内嵌的二进制路径
#   $3 = 横幅标题(如 "arm64 .app"),用于 echo
define build_app_recipe
	@echo ">> 构造 $3 ..."
	@rm -rf $1
	@mkdir -p $1/Contents/MacOS $1/Contents/Resources
	@cp $2 $1/Contents/MacOS/$(BUNDLE_NAME)
	@cp $(ICON_ICNS) $1/Contents/Resources/icon.icns
	@BUNDLE_NAME="$(BUNDLE_NAME)" BUNDLE_ID="$(BUNDLE_ID)" BUNDLE_VERSION="$(BUNDLE_VERSION)" \
	  BUNDLE_BUILD="$(BUNDLE_BUILD)" OSX_MIN_VERSION="$(OSX_MIN_VERSION)" COPYRIGHT="$(COPYRIGHT)" \
	  CONFIGEN_MANIFEST="$(CONFIGEN_MANIFEST)" \
	  python3 scripts/write_info_plist.py $1/Contents/Info.plist
	@chmod +x $1/Contents/MacOS/$(BUNDLE_NAME)
	@echo ">> ad-hoc codesign(让 .app 在 Apple Silicon 上无障碍启动)..."
	@codesign --force --deep --sign - $1 >/dev/null
	@echo ""
	@echo "✓ .app: $1"
	@du -sh $1
	@file $1/Contents/MacOS/$(BUNDLE_NAME)
	@echo ""
	@echo "直接启动:  open $1"
endef

# 共享 recipe 宏:把 .app 包成 .dmg(拖拽安装器).
#   $1 = .dmg 路径
#   $2 = .app 路径(其父目录的整个内容会被拷进镜像)
#   $3 = 横幅标题
# 走 vendored scripts/create-dmg:窗口尺寸/图标坐标/背景图靠 AppleScript 驱动
# Finder 写进 .DS_Store,hdiutil 本身没有这些参数. 代价是打包期间会弹一次
# Finder 窗口,且必须有 GUI 会话(纯 SSH / 无头环境跑不了).
define build_dmg_recipe
	@echo ">> 构造 $3 ..."
	@rm -rf $1
	@mkdir -p $(dir $1)
	@scripts/create-dmg/create-dmg \
	  --volname "$(BUNDLE_NAME)" \
	  --volicon $(ICON_ICNS) \
	  --background $(DMG_BG) \
	  --window-pos 200 120 \
	  --window-size 660 428 \
	  --icon-size 128 \
	  --icon "$(BUNDLE_NAME).app" 165 190 \
	  --hide-extension "$(BUNDLE_NAME).app" \
	  --app-drop-link 495 190 \
	  --no-internet-enable \
	  --overwrite \
	  $1 $(dir $2)
	@echo ""
	@echo "✓ .dmg: $1"
	@du -h $1
endef

# ---- 三个架构 + 两种产出 = 6 个文件规则 -------------------------------------
$(UNIVERSAL_BIN): $(ARM64_BIN) $(X86_BIN)
	@echo ">> 合成 universal binary(lipo arm64 + x86_64)..."
	@mkdir -p $(dir $(UNIVERSAL_BIN))
	@lipo -create -output $(UNIVERSAL_BIN) $(ARM64_BIN) $(X86_BIN)
	@echo ""
	@echo "✓ 胖二进制: $(UNIVERSAL_BIN)"
	@du -h $(UNIVERSAL_BIN)
	@lipo -info $(UNIVERSAL_BIN)

$(ARM64_APP): $(ARM64_BIN) $(ICON_ICNS)
	$(call build_app_recipe,$(ARM64_APP),$(ARM64_BIN),arm64 .app)

$(X86_APP): $(X86_BIN) $(ICON_ICNS)
	$(call build_app_recipe,$(X86_APP),$(X86_BIN),x86_64 .app)

$(UNIVERSAL_APP): $(UNIVERSAL_BIN) $(ICON_ICNS)
	$(call build_app_recipe,$(UNIVERSAL_APP),$(UNIVERSAL_BIN),universal .app)

$(ARM64_DMG): $(ARM64_APP)
	$(call build_dmg_recipe,$(ARM64_DMG),$(ARM64_APP),arm64 .dmg)

$(X86_DMG): $(X86_APP)
	$(call build_dmg_recipe,$(X86_DMG),$(X86_APP),x86_64 .dmg)

$(UNIVERSAL_DMG): $(UNIVERSAL_APP)
	$(call build_dmg_recipe,$(UNIVERSAL_DMG),$(UNIVERSAL_APP),universal .dmg)

# ---- 便捷 phony 别名(一个文件规则可能被多个 phony 调用)---------------------
build-universal: check-version-sync ## 合成 arm64 + x86_64 胖二进制(不进 .app)
	@$(MAKE) $(UNIVERSAL_BIN)

# app-* 用文件作 prereq(而非 sub-make),让 make 一次推导整个依赖图: dmg → app → bin.
# 之前两个 sub-make 各自推导依赖图,dmg chain 触发 .APP 重做时又触发 .BIN rebuild,
# stdout 显示两次 'cargo build' (第二次实际是 cache hit, 但 UX 上像跑了两遍).
app-arm64: check-version-sync $(ARM64_APP) $(ARM64_DMG) ## arm64-only .app + .dmg(单架构发布一站式)
	@echo "✓ $(ARM64_APP)"
	@echo "✓ $(ARM64_DMG)"

app-x86_64: check-version-sync $(X86_APP) $(X86_DMG) ## x86_64-only .app + .dmg(单架构发布一站式)
	@echo "✓ $(X86_APP)"
	@echo "✓ $(X86_DMG)"

app-universal: check-version-sync $(UNIVERSAL_APP) $(UNIVERSAL_DMG) ## 双架构 .app + .dmg(单架构发布一站式,推荐分发)
	@echo "✓ $(UNIVERSAL_APP)"
	@echo "✓ $(UNIVERSAL_DMG)"

# 只产 .app,不产 .dmg —— headless-safe(不走 create-dmg / AppleScript / Finder).
# CI 与 GitHub Release workflow 用这一组;本地要 .dmg 仍用 app-{arch}.
app-bundle-arm64: check-version-sync $(ARM64_APP) ## 仅产 arm64 .app(无 .dmg;headless-safe,CI 用)
	@echo "✓ $(ARM64_APP)"

app-bundle-x86_64: check-version-sync $(X86_APP) ## 仅产 x86_64 .app(无 .dmg;headless-safe,CI 用)
	@echo "✓ $(X86_APP)"

app-bundle-universal: check-version-sync $(UNIVERSAL_APP) ## 仅产 universal .app(无 .dmg;headless-safe,CI/Release 用)
	@echo "✓ $(UNIVERSAL_APP)"

run-arm64: check-version-sync app-arm64 ## 构建 + 关闭旧实例 + 启动 arm64 .app
	$(call close_and_open_recipe,$(ARM64_APP))

run-x86_64: check-version-sync app-x86_64 ## 构建 + 关闭旧实例 + 启动 x86_64 .app
	$(call close_and_open_recipe,$(X86_APP))

run-universal: check-version-sync app-universal ## 构建 + 关闭旧实例 + 启动 universal .app
	$(call close_and_open_recipe,$(UNIVERSAL_APP))

# 显式重打 .{arch} 的 .app + .dmg,无视上次 build 的产物.
# 普通 make app-{arch} 只在 src/icon 变化时 rebuild, 不感知 CONFIGEN_MANIFEST
# 这种 build-time-only 变量 —— 改它后用 repack-{arch} 强制重打, Info.plist 的
# LSEnvironment 会用现在 env 重新写一遍. 也用于 .icns 改动后 / debug 包结构场景.
# 注意不删 binary, Cargo 内部 cache 让 cp + write_info_plist + codesign 极快.
repack-arm64: check-version-sync ## 显式重打 arm64 .app + .dmg(改 CONFIGEN_MANIFEST 后用)
	@rm -rf $(ARM64_APP) $(ARM64_DMG)
	@$(MAKE) app-arm64

repack-x86_64: check-version-sync ## 显式重打 x86_64 .app + .dmg
	@rm -rf $(X86_APP) $(X86_DMG)
	@$(MAKE) app-x86_64

repack-universal: check-version-sync ## 显式重打 universal .app + .dmg
	@rm -rf $(UNIVERSAL_APP) $(UNIVERSAL_DMG)
	@$(MAKE) app-universal

clean-arm64: ## 删 target/aarch64-apple-darwin/(该 arch 全部产物)
	@rm -rf $(ARM64_DIR)
clean-x86_64: ## 删 target/x86_64-apple-darwin/(该 arch 全部产物)
	@rm -rf $(X86_DIR)

clean-all: ## 清空整个 target/(universal + host default build 也一起删)
	@echo ">> 清理 target/ ..."
	@rm -rf target/
	@echo "✓ target/ 已清空(下次 cargo 重建会走 sccache 增量)"

# =============================================================================
# 辅助目标:测试 / lint / fmt(开发循环)
# =============================================================================

# 并行跑,不用 `--test-threads=1`.
# 这条限制 2026-07-05 引入时是为了兜住两个**改进程级全局状态**的测试(io_test 改 HOME、
# app_test 改 HOME/CONFIGEN_*/cwd)——同进程内 libtest 多线程跑,它们会串味到别的测试.
# 现在那两个测试各自改成不动全局状态(io_test 把 HOME= 写进 shell 命令串;app_test 那条
# 挪进 tests/env_isolated_test.rs,独占一个进程),所以限制可以去掉.
# 若将来又要加进程级 env/cwd 的测试:给它单开一个 tests/*.rs(每个文件是独立进程),
# **不要**把 `--test-threads=1` 加回来 —— 那会让整套测试陪跑.
test: check-version-sync ## 跑全套测试(并行)
	@cargo test

lint: check-version-sync ## clippy -D warnings(CI 等价)
	@cargo clippy --all-targets -- -D warnings

fmt: check-version-sync ## 自动格式化所有 .rs
	@cargo fmt --all

fmt-check: check-version-sync ## 仅检查格式不修改(CI 用)
	@cargo fmt --all -- --check
check: check-version-sync ## 快速过编译错误(clippy 已含这一步, 只想要编译结果时用它)
	@cargo check

# `check` 不在这两条链路里:clippy 跑的是同一个 rustc 前端 + 额外 lint, 是 `cargo check`
# 的严格超集 —— 能过 clippy 就必然能过 check.而 `cargo clippy` 是 RUSTC_WORKSPACE_WRAPPER,
# 指纹跟 `cargo check` 不同,两者不共享缓存,串起来 = 把同一遍类型检查跑两次.
# 实测(2026-09-21, target/debug/deps 清理后): check 1.5s + clippy 2.4s,
# 省掉的是纯重复的一遍.
ci: check-version-sync fmt-check lint test ## 本地主检查:fmt-check + lint + test(CI 还跑 release 构建与 .app 打包)

dev: fmt check-version-sync lint test ## 本地开发循环:fmt + lint + test(clippy 已含 check)

quiet: check-version-sync ## CONFIGEN_QUIET=1 跑一遍(验证 log 抑制, 走 $(CARGO_PROFILE) 提速)
	@CONFIGEN_QUIET=1 cargo run --quiet --profile $(CARGO_PROFILE) 2>&1 | head -5 || true

# =============================================================================
# dev-inspect —— 让 agent 直接驱动运行中的 app(egui 0.36 自带的 inspection 协议)
# -----------------------------------------------------------------------------
# 开了之后 app 在 127.0.0.1:5719 监听,外部的 egui-mcp(MCP server)可以读 AccessKit
# 树、对着控件点击/输入、要一张 app 自己 framebuffer 出的 PNG.
#
# **这个 feature 只走这一个入口**.`eframe/inspection` 不是默认 feature,`app-*` /
# `build-*` 打包目标一律不带它 —— 它是一条**能往进程里注入输入**的本地通道,而本项目的
# action 能执行 shell,发布物里绝不该有.
#
# 顺带的红线:握手只有 magic + 版本号,**没有鉴权**.默认绑 127.0.0.1 是安全的,
# **别为了远程调试改成 0.0.0.0**(那等于把输入注入开给整个网络).
# =============================================================================
dev-inspect: check-version-sync ## 带 inspection 通道启动(供 agent 驱动;仅本机, 不进打包产物;ARGS 透传给 configen)
	@EGUI_INSPECTION=1 cargo run --features eframe/inspection -- $(ARGS)

# =============================================================================
# doctor —— 环境体检
# -----------------------------------------------------------------------------
# 起因是 2026-09-21 那次「make dev 莫名 11 分钟」.真凶不是代码,也不是测试写法,
# 而是 target/debug/deps/ 里累积的 466,067 个 `.rcgu.o`(增量编译漏出来的).
#
# 它不只是占地方 —— macOS 的 `CFBundleGetMainBundle` 会在**每次 notify unwatch**
# 时 readdir 扫一遍 main bundle 目录,而 test 二进制的那个目录就是 target/debug/deps/.
# 结果是 47 万条目下,一条本该 0.01s 的测试要跑 5.9s,`cargo check` 也要 25s
# (其中 32s 是 sys time,全在目录 I/O).而且**退化是超线性的**,不能按条目数线性外推.
#
# 那条线索当时查了很久.所以这里放个便宜的探测器:命令「莫名变慢」时先跑
# `make doctor`,几秒内排除掉环境因素,不必从头再查一遍.
#
# 阈值可用 `make doctor DEPS_WARN_THRESHOLD=20000` 覆盖(健康态在万以内).
#
# 2026-12-22:Rust 1.100 起 Cargo 换了 build 目录布局 —— 中间产物不再平铺在
# target/<profile>/deps/,而在 target/<profile>/build/<crate>/<hash>/out/.
# 下面改成 `find target -type d -path '*/build/*/*/out'` 扫所有 out 目录:
# 健康态约 965 个目录 / 2300 条目 / 170 个 .rcgu.o(最大 19 条目),所以只打汇总
# 和超阈值的目录,不逐个刷屏.
# =============================================================================
DEPS_WARN_THRESHOLD ?= 50000

doctor: ## 体检: 命令"莫名变慢"时先跑它(中间产物膨胀 / 增量编译被打开 / 磁盘)
	@echo "=== configen doctor ==="
	@echo ""
	@echo "-- target/*/build/*/*/out 条目数(阈值 $(DEPS_WARN_THRESHOLD))--"
	@bad=0; dirs=0; total=0; rcgu=0; worst=0; worstdir=""; \
	for d in $$(find target -type d -path '*/build/*/*/out' 2>/dev/null); do \
	  set -- "$$d"/* "$$d"/.[!.]* "$$d"/..?*; \
	  n=0; r=0; \
	  for f in "$$@"; do \
	    [ -e "$$f" ] || [ -L "$$f" ] || continue; \
	    n=$$((n + 1)); \
	    case "$$f" in *.rcgu.o) r=$$((r + 1));; esac; \
	  done; \
	  dirs=$$((dirs + 1)); total=$$((total + n)); rcgu=$$((rcgu + r)); \
	  if [ "$$n" -gt "$$worst" ]; then worst=$$n; worstdir="$$d"; fi; \
	  if [ "$$n" -gt $(DEPS_WARN_THRESHOLD) ]; then \
	    printf "  \033[31m✗\033[0m %-58s %8s 条目 (.rcgu.o %s)\n" "$$d" "$$n" "$$r"; \
	    bad=1; \
	  fi; \
	done; \
	if [ "$$dirs" -eq 0 ]; then \
	  echo "  (没找到 out 目录 —— 还没构建过,或 target/ 已清空)"; \
	elif [ "$$bad" -eq 0 ]; then \
	  printf "  \033[32m✓\033[0m %s 个 out 目录, 共 %s 条目 (.rcgu.o %s); 最大 %s 条目: %s\n" "$$dirs" "$$total" "$$rcgu" "$$worst" "$$worstdir"; \
	else \
	  printf "  %s 个 out 目录, 共 %s 条目 (.rcgu.o %s); 最大 %s 条目: %s\n" "$$dirs" "$$total" "$$rcgu" "$$worst" "$$worstdir"; \
	fi; \
	if [ "$$bad" -eq 1 ]; then \
	  echo ""; \
	  echo "  超阈值.膨胀几乎总是增量编译往 out/ 漏 .rcgu.o 造成的 ——"; \
	  echo "  先确认下面「增量编译」一节是 ✓,再清掉积压(不用全量重建):"; \
	  echo "      find <上面标 ✗ 的目录> -maxdepth 1 -name '*.rcgu.o' -delete"; \
	  echo "  清完立刻见效,下次构建会自己补上缺的东西."; \
	fi
	@echo ""
	@echo "-- 增量编译 (泄漏的源头) --"
	@if [ -n "$$CARGO_INCREMENTAL" ]; then \
	  printf "  \033[31m✗\033[0m CARGO_INCREMENTAL=%s 已导出\n" "$$CARGO_INCREMENTAL"; \
	  echo "    它**覆盖** Cargo.toml 的 profile 设置,增量会被重新打开."; \
	  echo "    2026-09-21 实测(sccache 0.16.0)这一次构建直接失败并报"; \
	  echo "      sccache: incremental compilation is prohibited: Unset CARGO_INCREMENTAL"; \
	  echo "    —— 但**别指望它一定拦得住**:历史上 sccache 在配好的情况下增量照样"; \
	  echo "    跑过.唯一可靠做法是 unset 掉这个变量."; \
	elif grep -qE '^[[:space:]]*incremental[[:space:]]*=[[:space:]]*false' Cargo.toml; then \
	  echo "  ✓ Cargo.toml [profile.dev] incremental = false,且环境变量未覆盖"; \
	else \
	  printf "  \033[31m✗\033[0m Cargo.toml 里找不到 [profile.dev] incremental = false\n"; \
	  echo "    泄漏会从这里重新开始,见 Cargo.toml 里那段注释"; \
	fi
	@echo ""
	@echo "-- 磁盘 / 体积 --"
	@df -h / | awk 'NR==2 {printf "  \033[32m✓\033[0m 可用 %s / %s (已用 %s)\n", $$4, $$2, $$5}'
	@printf "  ✓ target/ 共 %s\n" "$$(du -sh target 2>/dev/null | cut -f1)"

# ---- 版本号一致性校验 ------------------------------------------------------
# release 前必跑:确保 VERSION 文件与 Cargo.toml [package].version 完全一致,
# 防止「改了 VERSION 但忘了同步 Cargo.toml」或反之.集成在 `make ci` 流程.
# 注意:仅同步 VERSION ↔ Cargo.toml;Makefile 自身从 VERSION 读,自动跟随.
#
# 任何「产出版本化产物 / 验证代码」的目标都隐式依赖此检查 —— 防止有人直接
# `make app-arm64` 跳过 release-time 一致性门.被排除的只有 help / install-tools /
# clean-* / check-version-sync 本身(它们与版本无关).
#
# 实现:不用静态模式规则,因为 GNU Make 合并多条规则的 prereq 时按文件位置
# 顺序拼接——静态模式写在底部会把 check-version-sync 追加到末尾,造成「先编译
# dmg 才检查」的错误顺序.改用「每个目标的 prereq 列表首位写 check-version-sync」,
# 顺序语义清晰且与 `.PHONY` 协同一致.
check-version-sync: ## VERSION 文件与 Cargo.toml [package].version 一致性校验
	@V=$$(cat VERSION); \
	  CV=$$(awk -F'"' '/^version[[:space:]]*=/{print $$2; exit}' Cargo.toml); \
	  if [ "$$V" != "$$CV" ]; then \
	    echo "✗ VERSION ($$V) != Cargo.toml ($$CV)"; \
	    echo "  改 VERSION 后记得同步 Cargo.toml 的 [package].version."; \
	    exit 1; \
	  fi; \
	  echo "✓ VERSION ($$V) == Cargo.toml ($$CV)"

# rustdoc 检查:断链 + doc 注释里未转义的 HTML 标签.
#
# 独立目标,**不并入 `make ci`**:它要重编一遍文档(半分钟级),而日常改代码时
# 这类问题一次 `cargo doc` 就能看完.发版前 / 改公开 API 时跑一次即可.
check-rustdoc: ## rustdoc 断链与 HTML 标签检查(不并入 ci)
	@RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -q
	@echo "✓ rustdoc 无警告"

# 文档占位符 {{VERSION}} 渲染 (2026-08-31 工作流反转;现 docs 改为当前版本指向 VERSION).
#
# 现在 README / docs 描述当前版本时指向根目录 VERSION 文件,不写死版本字面,也不依赖占位符.
# docs-render 保留为兼容工具:遇到 {{VERSION}} 就替换,没有占位符的文档原样输出(no-op);
# 产物只打印到 stdout 或 target/docs-rendered/,不改 git 跟踪文件.
# check-docs-rendered 仍随 check-version-sync 运行:拦 docs 里写死当前 VERSION 字面值.
#
# 文档之外的源码 / 测试注释里的 v0.X.Y 字符串(描述历史 anchor)仍然是有意保留,
# docs-render 不替换,git blame / 历史 anchor 的可读性保持.
#
# 用法:
#   make docs-render                    # 从 VERSION 读取,渲染到 stdout(不动源文件)
#   make docs-render DOCS_RENDER_VERSION=0.5.2  # 临时指定渲染版本覆盖
#   make docs-render-to-dir             # 渲染到 target/docs-rendered/<file>(适合 release 流水线)
DOCS_RENDER_VERSION ?= $(BUNDLE_VERSION)
DOCS_FILES := README.md docs/index.md docs/development.md docs/architecture.md docs/style-guide.md docs/schema.md
DOCS_RENDER_OUTDIR ?= target/docs-rendered
.PHONY: docs-render docs-render-to-dir check-docs-rendered
docs-render: ## 渲染 docs 里的 {{VERSION}} 占位符 → $(DOCS_RENDER_VERSION) 到 stdout(无占位符的文档原样输出)
	@for f in $(DOCS_FILES); do \
	  if [ -f "$$f" ]; then \
	    echo "==> $$f (渲染预览):"; \
	    sed "s|{{VERSION}}|$(DOCS_RENDER_VERSION)|g" "$$f"; \
	    echo; \
	  fi; \
	done

docs-render-to-dir: ## 把渲染产物写入 $(DOCS_RENDER_OUTDIR)/<file>(适合 release pipeline 拷到分发包)
	@mkdir -p $(DOCS_RENDER_OUTDIR); \
	for f in $(DOCS_FILES); do \
	  if [ -f "$$f" ]; then \
	    out="$(DOCS_RENDER_OUTDIR)/$$f"; \
	    mkdir -p $$(dirname "$$out"); \
	    sed "s|{{VERSION}}|$(DOCS_RENDER_VERSION)|g" "$$f" > "$$out"; \
	    echo "  ✓ $$f → $$out"; \
	  fi; \
	done; \
	echo "✓ 渲染产物目录: $(DOCS_RENDER_OUTDIR)/"

check-docs-rendered: ## docs 不能含当前 VERSION 字面(当前版本请指向 VERSION 文件,或使用 {{VERSION}} 占位符)
	@bad=0; \
	  current=$$(cat VERSION); \
	  for f in $(DOCS_FILES); do \
	    if [ -f "$$f" ]; then \
	      hits=$$(grep -nF "$$current" "$$f" 2>/dev/null || true); \
	      if [ -n "$$hits" ]; then \
	        echo "✗ $$f 含 $$current 字面 — 不要写死当前版本(指向 VERSION 文件,或用 {{VERSION}} 占位符);"; \
	        echo "$$hits" | sed 's/^/    /'; \
	        bad=1; \
	      fi; \
	    fi; \
	  done; \
	  if [ $$bad -ne 0 ]; then \
	    echo; echo "  docs 反模式回潮:写死当前版本字面会让 bump 后文档漂移;请改用 VERSION 相对表述或 {{VERSION}} 占位符."; \
	    exit 1; \
	  fi; \
	  echo "✓ docs 干净 (无 $$current 字面;当前版本指向 VERSION 文件)"

# 把 check-docs-rendered 自动并入 check-version-sync:
# VERSION 改了 → Cargo.toml 没同步 → 红;或者 docs 里写死了当前 VERSION 字面 → 红.
# docs-render 自身不要 check-version-sync 入口依赖(否则两个目标互相等待形成循环).
check-version-sync: check-docs-rendered
