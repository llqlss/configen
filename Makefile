# =============================================================================
# configen 构建 / 打包 Makefile
# -----------------------------------------------------------------------------
# 目标：
#   make app            构建 release + 打成 macOS .app（输出 target/release/bundle/osx/Configen.app）
#   make run-app        构建 + 直接启动 .app（不弹终端窗口）
#   make clean-app      删掉 bundle 产物
#   make install-bundler 一次安装 cargo-bundle（系统级 cargo subcommand）
#   make rebuild-app    清掉 bundle + release 二进制后重新打
#   make help           列出所有目标
# =============================================================================

# ---- 可调参数（命令行覆盖：make app BUNDLE_NAME=MyApp） ---------------------
BUNDLE_NAME ?= Configen
# cargo-bundle 默认输出路径（OSX 格式）
BUNDLE_DIR  := target/release/bundle/osx/$(BUNDLE_NAME).app
# .app 里的可执行文件路径（用于 size 检查 / linfo / etc.）
APP_BIN     := $(BUNDLE_DIR)/Contents/MacOS/$(BUNDLE_NAME)
# 主二进制（在 bundle 之前就构建好的那个）
RELEASE_BIN := target/release/$(BUNDLE_NAME)

.PHONY: help app run-app clean-app rebuild-app install-bundler

help: ## 列出所有目标及说明
	@echo "可用目标："
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | \
	  awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'

# -----------------------------------------------------------------------------
# 主体：先 cargo build --release，再用 cargo bundle 打成 .app
#
# 分两步显式分开的原因：
#   1. cargo bundle 自身也会调 cargo build，但默认走的是它自己的 profile 选择
#      逻辑；显式 build 一次可以保证我们用 Cargo.toml 里的 [profile.release]
#      优化（lto=thin, opt-level=s, strip=symbols）—— 体积从 ~14 MB → ~7 MB
#   2. build 失败时**不会**生成半成品 .app（先 build 后 bundle 让失败点明确）
# -----------------------------------------------------------------------------
app: $(RELEASE_BIN) ## 构建 release + 打成 .app
	@echo ">> 打包 .app ..."
	@cargo bundle --release
	@echo ""
	@echo "✓ .app 已生成: $(BUNDLE_DIR)"
	@if [ -d "$(BUNDLE_DIR)" ]; then \
	  du -sh "$(BUNDLE_DIR)"; \
	  echo ""; \
	  echo "直接启动:  open $(BUNDLE_DIR)"; \
	  echo "或者:      make run-app"; \
	fi

# 兜底规则：app 目标依赖主二进制存在；不存在时自动跑 cargo build
$(RELEASE_BIN):
	@echo ">> 构建 release 二进制 ..."
	@cargo build --release

run-app: app ## 构建并启动 .app（不会弹终端窗口）
	@echo ">> 启动 $(BUNDLE_DIR) ..."
	@open "$(BUNDLE_DIR)"

clean-app: ## 删除 bundle / release 产物
	@echo ">> 清理 bundle 产物 ..."
	@rm -rf target/release/bundle
	@cargo clean --release

rebuild-app: clean-app app ## clean + 重新打 .app

install-bundler: ## 一次安装 cargo-bundle（系统级 cargo subcommand）
	@echo ">> 安装 cargo-bundle ..."
	@cargo install cargo-bundle

# -----------------------------------------------------------------------------
# 辅助目标：测试 / lint / fmt（开发循环）
# -----------------------------------------------------------------------------

.PHONY: test test-release lint fmt fmt-check check ci dev quiet

test: ## 跑全套测试（--test-threads=1 兼容 io_test 的 env 隔离问题）
	@cargo test -- --test-threads=1

test-release: ## 跑 release 模式测试（编译慢但能发现 release-only 问题）
	@cargo test --release -- --test-threads=1

lint: ## clippy -D warnings（CI 等价）
	@cargo clippy --all-targets -- -D warnings

fmt: ## 自动格式化所有 .rs
	@cargo fmt --all

fmt-check: ## 仅检查格式不修改（CI 用）
	@cargo fmt --all -- --check

check: ## 快速过编译错误
	@cargo check --all-targets

ci: check lint test ## CI 风格：check + lint + test

dev: fmt check lint test ## 本地开发循环：fmt + check + lint + test

quiet: ## CONFIGEN_QUIET=1 跑一遍（验证 log 抑制）
	@CONFIGEN_QUIET=1 cargo run --quiet --release 2>&1 | head -5 || true
