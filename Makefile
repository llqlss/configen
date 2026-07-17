# =============================================================================
# configen 构建 / 打包 Makefile
# -----------------------------------------------------------------------------
# 三种架构(arm64 / x86_64 / universal)× 两种产物(.app / .dmg) = 6 个组合,
# 每种都有一致的命令命名:`<verb>-<arch>` 是 phony 别名,复用对应文件规则.
# 共同构造 recipe 抽成 `build_app_recipe` / `build_dmg_recipe` 两个 define 宏.
#
#   ---- single-arch(host arch,最快;走 cargo-bundle)----
#     make app                 cargo bundle --release → 单 arch .app(host arch)
#     make run-app             build .app 后直接 open
#     make clean-app           删 single-arch bundle 产物
#     make rebuild-app         clean + 重打
#     make install-bundler     一次安装 cargo-bundle
#
#   ---- per-arch 独立构建(M 系列 / Intel Mac / 同时支持)----
#     arm64-only(M 系列 Mac):
#       make build-arm64       只编译 arm64 release 二进制
#       make app-arm64         arm64-only .app
#       make dmg-arm64         arm64-only .dmg(拖拽安装器)
#       make run-arm64         build + open arm64 .app
#       make release-arm64     一键:arm64 .app + .dmg
#
#     x86_64-only(Intel Mac):
#       make build-x86_64      只编译 x86_64 release 二进制
#       make app-x86_64        x86_64-only .app
#       make dmg-x86_64        x86_64-only .dmg
#       make run-x86_64        build + open x86_64 .app
#       make release-x86_64    一键:x86_64 .app + .dmg
#
#     universal(**一个 .app 同时支持 Apple Silicon 与 Intel Mac,原生运行无 Rosetta**):
#       make build-universal   lipo 合成 arm64 + x86_64 胖二进制(不进 .app)
#       make app-universal     胖二进制 .app
#       make dmg-universal     胖二进制 .dmg
#       make run-universal     build + open universal .app
#       make release-universal 一键:universal .app + .dmg
#
#   ---- 默认入口 + 清理 ----
#     make release             = make release-universal(公开分发 / 本机私用都推荐)
#     make clean-arm64         删 arm64 产物(.bin / .app / .dmg)
#     make clean-x86_64        删 x86_64 产物
#     make clean-universal     删 universal 产物
#     make clean-cross         删 arm64 + x86_64(保留 universal)
#     make clean-all         清空 target/ 全部产物(debug + release + release-dev + 各跨编译 target/)
#
#   ---- 开发循环 ----
#     make test / test-release / lint / fmt / fmt-check / check / ci / dev / quiet
#
# 列全部目标:make help
# 所有产物路径见脚本注释;产物体积大约:arm64/.dmg ≈ 3.8 MB/x86_64/.dmg ≈ 4.3 MB/
# universal/.dmg ≈ 7.9 MB(UDZO 压缩),其中 host=arm64 时 `make app` 单架构 ≈ 7.6 MB.
# =============================================================================

# ---- 可调参数(命令行覆盖:make app BUNDLE_NAME=MyApp) ---------------------
BUNDLE_NAME        ?= Configen
BUNDLE_ID          ?= io.github.llq-emoji.configen
BUNDLE_VERSION     ?= 0.3.1
COPYRIGHT          ?= Copyright (c) 2026 llq
OSX_MIN_VERSION    ?= 10.15
ICON_ICNS          ?= icon/icon.icns
# 烘进 .app/Contents/Info.plist 的 LSEnvironment:非空时让 launchd 把该路径注入到
# 双击/启动进程,作为 manifest 查找的最高优先级. 空 = 现状(走 ~/configen/manifest.json).
CONFIGEN_MANIFEST  ?=

# ---- 性能旋钮(命令行覆盖:make app CARGO_PROFILE=release) --------------------
#   CARGO_PROFILE   用哪个 profile(默认 release-dev=快档;分发时可改 release=体积优先)
#   注:编译缓存(sccache)已下沉到 .cargo/config.toml [build].rustc-wrapper,不在这里
CARGO_PROFILE      ?= release-dev

# 单架构(host arch / cargo-bundle)输出
# 注意:主二进制路径跟 profile 走 -- target/release/ 或 target/release-dev/
BUNDLE_DIR_SINGLE  := target/$(CARGO_PROFILE)/bundle/osx/$(BUNDLE_NAME).app
RELEASE_BIN_HOST   := target/$(CARGO_PROFILE)/$(BUNDLE_NAME)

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
ARM64_DMG          := $(ARM64_DIR)/bundle/dmg/$(BUNDLE_NAME).dmg
X86_DMG            := $(X86_DIR)/bundle/dmg/$(BUNDLE_NAME).dmg
UNIVERSAL_APP      := $(UNIVERSAL_DIR)/bundle/osx/$(BUNDLE_NAME).app
UNIVERSAL_DMG      := $(UNIVERSAL_DIR)/bundle/dmg/$(BUNDLE_NAME).dmg

# CFBundleVersion(发布构建号):UTC 日期时分
BUNDLE_BUILD       := $(shell date -u +%Y%m%d.%H%M%S)

# 检测 host arch(rustc host triple)
HOST_ARCH          := $(shell rustc -vV 2>/dev/null | sed -n 's|host: ||p')

# ---- Targets ----------------------------------------------------------------
.PHONY: help \
        app run-app clean-app rebuild-app install-bundler install-tools \
        build-arm64 build-x86_64 build-universal \
        app-arm64 app-x86_64 app-universal \
        run-arm64 run-x86_64 run-universal \
        dmg-arm64 dmg-x86_64 dmg-universal \
        release-arm64 release-x86_64 release-universal release \
        clean-arm64 clean-x86_64 clean-universal clean-cross clean-all \
        test test-release lint fmt fmt-check check ci dev quiet

help: ## 列出所有目标
	@echo "用法: make <target>"
	@echo ""
	@echo "单架构 (host arch, 最快,需要 cargo-bundle):"
	@echo "  make app               构建 + cargo bundle → 单 arch .app"
	@echo "  make run-app           build .app 后直接 open"
	@echo "  make clean-app         删 single-arch bundle"
	@echo "  make rebuild-app       clean + 重打"
	@echo "  make install-bundler   一次安装 cargo-bundle"
	@echo ""
	@echo "独立构建(按架构)--"
	@echo "  arm64:    make build-arm64 / app-arm64 / dmg-arm64 / release-arm64"
	@echo "  x86_64:   make build-x86_64 / app-x86_64 / dmg-x86_64 / release-x86_64"
	@echo "  universal: make build-universal / app-universal / dmg-universal / release-universal"
	@echo ""
	@echo "快捷入口--"
	@echo "  make app-arm64         arm64-only .app(M 系列 Mac 单架构)"
	@echo "  make app-x86_64        x86_64-only .app(Intel Mac 单架构)"
	@echo "  make app-universal     胖二进制 .app(arm64 + x86_64 一个 .app 同时支持)"
	@echo "  make dmg-arm64         arm64-only .dmg"
	@echo "  make dmg-x86_64        x86_64-only .dmg"
	@echo "  make dmg-universal     胖二进制 .dmg(通用安装器,**推荐用于发布**)"
	@echo "  make run-arm64         build + open arm64 .app"
	@echo "  make run-x86_64        build + open x86_64 .app"
	@echo "  make run-universal     build + open universal .app"
	@echo "  make release           一键发布(默认 = universal .app + .dmg)"
	@echo "  make clean-arm64       删 arm64 产物"
	@echo "  make clean-x86_64      删 x86_64 产物"
	@echo "  make clean-universal   删 universal 产物"
	@echo "  make clean-all         清空 target/(下次重建走 sccache 秒过)"
	@echo "  make clean-cross       删 arm64 + x86_64(保留 universal)"
	@echo ""
	@echo "开发循环:"
	@grep -E '^[a-z][a-z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | \
	  awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# =============================================================================
# 单架构(host arch)-- 通过 cargo-bundle
# -----------------------------------------------------------------------------
# 该路径用于快速开发和单架构测试.
# =============================================================================

app: $(RELEASE_BIN_HOST) ## cargo bundle --profile $(CARGO_PROFILE) → 单 arch .app
	@echo ">> 打包单架构 .app (profile=$(CARGO_PROFILE)) ..."
	@cargo bundle --profile $(CARGO_PROFILE)
	@echo ""
	@echo "✓ .app 已生成: $(BUNDLE_DIR_SINGLE)"
	@if [ -d "$(BUNDLE_DIR_SINGLE)" ]; then \
	  du -sh "$(BUNDLE_DIR_SINGLE)"; \
	  echo ""; \
	  echo "直接启动:  open $(BUNDLE_DIR_SINGLE)"; \
	  echo "或者:      make run-app"; \
	fi

# 兜底规则:app 目标依赖主二进制存在;不存在时自动跑 cargo build
$(RELEASE_BIN_HOST):
	@echo ">> 构建 $(CARGO_PROFILE) 二进制 (host: $(HOST_ARCH)) ..."
	@cargo build --profile $(CARGO_PROFILE)

run-app: app ## 构建并启动 .app(单架构)
	@open "$(BUNDLE_DIR_SINGLE)"

clean-app: ## 删除 single-arch bundle / release 产物(同时清 release 和 release-dev 目录)
	@echo ">> 清理 single-arch bundle 产物 ..."
	@rm -rf target/release/bundle target/release-dev/bundle
	@cargo clean --profile release --profile release-dev 2>/dev/null \
	  || (echo "(warn: cargo clean 部分 profile 跳过, 走 cargo clean)" && cargo clean)

rebuild-app: clean-app app ## clean + 重新打 single-arch .app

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

install-bundler: ## 一次安装 cargo-bundle(单架构 .app 路径依赖它)
	@echo ">> 安装 cargo-bundle ..."
	@cargo install cargo-bundle

# =============================================================================
# 双架构 universal(arm64 + x86_64)-- 推荐发布用
# -----------------------------------------------------------------------------
# 步骤:
#   1. cargo build --release --target aarch64-apple-darwin
#   2. cargo build --release --target x86_64-apple-darwin  (跨编译,rustup 已自带 std)
#   3. lipo -create → 胖二进制
#   4. 手动拼 .app 结构(cargo-bundle 暂不支持 universal;走它只会出 host-arch 单 .app)
#   5. codesign --force --deep --sign -  (ad-hoc,让 Apple Silicon 无障碍启动)
# =============================================================================

# File rules: per-arch binaries are real file targets so anything below
# (like \`make dmg-x86_64\` → X86_DMG → X86_APP → X86_BIN) auto-builds them.
$(ARM64_BIN):
	@echo ">> 构建 arm64 $(CARGO_PROFILE) ..."
	@cargo build --profile $(CARGO_PROFILE) --target $(ARM64_TARGET)
	@echo "✓ $(ARM64_BIN)"
	@file $(ARM64_BIN)

$(X86_BIN):
	@echo ">> 构建 x86_64 $(CARGO_PROFILE) ..."
	@cargo build --profile $(CARGO_PROFILE) --target $(X86_TARGET)
	@echo "✓ $(X86_BIN)"
	@file $(X86_BIN)

build-arm64: ## 只构建 arm64 release 二进制
	@$(MAKE) $(ARM64_BIN)

build-x86_64: ## 只构建 x86_64 release 二进制(Intel Mac 用,跨编译)
	@$(MAKE) $(X86_BIN)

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
#   $2 = .app 路径
#   $3 = 横幅标题
define build_dmg_recipe
	@echo ">> 构造 $3 ..."
	@rm -rf $1
	@mkdir -p $(dir $1)
	@DMG_STAGE=$$(mktemp -d -t configen-dmg) && \
	  cp -R $2 $$DMG_STAGE && \
	  ln -s /Applications $$DMG_STAGE/Applications && \
	  hdiutil create -volname "$(BUNDLE_NAME)" -srcfolder $$DMG_STAGE \
	    -ov -format UDZO -imagekey zlib-level=9 $1 >/dev/null && \
	  rm -rf $$DMG_STAGE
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
build-universal: ## 合成 arm64 + x86_64 胖二进制(不进 .app)
	@$(MAKE) $(UNIVERSAL_BIN)

app-arm64: ## arm64-only .app(M 系列 Mac 单架构)
	@$(MAKE) $(ARM64_APP)

app-x86_64: ## x86_64-only .app(Intel Mac 单架构)
	@$(MAKE) $(X86_APP)

app-universal: ## 双架构 .app(arm64 + x86_64,推荐用于发布/分发)
	@$(MAKE) $(UNIVERSAL_APP)

run-arm64: app-arm64 ## 构建 + 启动 arm64 .app
	@open "$(ARM64_APP)"

run-x86_64: app-x86_64 ## 构建 + 启动 x86_64 .app
	@open "$(X86_APP)"

run-universal: app-universal ## 构建 + 启动 universal .app
	@open "$(UNIVERSAL_APP)"

dmg-arm64: ## arm64-only .dmg
	@$(MAKE) CONFIGEN_MANIFEST="$(CONFIGEN_MANIFEST)" $(ARM64_DMG)

dmg-x86_64: ## x86_64-only .dmg(Intel Mac 单架构安装器)
	@$(MAKE) CONFIGEN_MANIFEST="$(CONFIGEN_MANIFEST)" $(X86_DMG)

dmg-universal: ## 双架构 .dmg(通用安装器,推荐用于发布/分发)
	@$(MAKE) CONFIGEN_MANIFEST="$(CONFIGEN_MANIFEST)" $(UNIVERSAL_DMG)

# 显式 prefix 的原因:dmg-* 走 sub-make,虽然 GNU make 默认通过 MAKEOVERRIDES
# 把父级命令行 override 传给子 make,但这是隐式行为. 显式写明不依赖默认,
# 即便 make 版本/标志变了也能稳定工作. make app 不在内——它走 cargo-bundle,
# 本路线不调 write_info_plist.py,详见 README.

release-arm64: app-arm64 dmg-arm64 ## 一键发布:arm64-only .app + .dmg
release-x86_64: app-x86_64 dmg-x86_64 ## 一键发布:x86_64-only .app + .dmg
release-universal: app-universal dmg-universal ## 一键发布:universal .app + .dmg(默认 release)
release: ## 一键发布:默认 = release-universal
	@$(MAKE) release-universal

clean-arm64: ## 删除 arm64 产物(.bin / .app / .dmg)
	@echo ">> 清理 arm64 产物 ..."
	@rm -rf $(ARM64_BIN) $(ARM64_DIR)
clean-x86_64: ## 删除 x86_64 产物(.bin / .app / .dmg)
	@echo ">> 清理 x86_64 产物 ..."
	@rm -rf $(X86_BIN) $(X86_DIR)
clean-universal: ## 删除 universal 产物(.bin / .app / .dmg)
	@echo ">> 清理 universal 产物 ..."
	@rm -rf $(UNIVERSAL_BIN) $(UNIVERSAL_DIR)
clean-cross: ## 同时清理跨编译产物(arm64 + x86_64 .bin/.app/.dmg;保留 universal)
	@$(MAKE) clean-arm64
	@$(MAKE) clean-x86_64

clean-all: ## 清空 target/ 全部产物(debug + release + release-dev + 跨编译 target/)
	@echo ">> 清理 target/ 全部产物 ..."
	@rm -rf target/
	@echo "✓ target/ 已清空(下次 cargo 重建会走 sccache 增量)"

# =============================================================================
# 辅助目标:测试 / lint / fmt(开发循环)
# =============================================================================

test: ## 跑全套测试(--test-threads=1 兼容 io_test 的 env 隔离问题)
	@cargo test -- --test-threads=1

test-release: ## 跑 $(CARGO_PROFILE) 模式测试(编译慢但能发现 release-only 问题)
	@cargo test --profile $(CARGO_PROFILE) -- --test-threads=1

lint: ## clippy -D warnings(CI 等价)
	@cargo clippy --all-targets -- -D warnings

fmt: ## 自动格式化所有 .rs
	@cargo fmt --all

fmt-check: ## 仅检查格式不修改(CI 用)
	@cargo fmt --all -- --check

check: ## 快速过编译错误
	@cargo check --all-targets

ci: check lint test ## CI 风格:check + lint + test

dev: fmt check lint test ## 本地开发循环:fmt + check + lint + test

quiet: ## CONFIGEN_QUIET=1 跑一遍(验证 log 抑制, 走 $(CARGO_PROFILE) 提速)
	@CONFIGEN_QUIET=1 cargo run --quiet --profile $(CARGO_PROFILE) 2>&1 | head -5 || true
