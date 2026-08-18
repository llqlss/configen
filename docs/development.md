# Configen 开发指南

本文说明当前开发环境/验证顺序和常见修改的同步要求.

## 环境

- Rust stable.
- macOS 10.15 或更高版本.
- sccache,用于缓存 rustc 结果.
- lld,用于缩短 Darwin 链接时间.
- cargo-bundle,用于 host 架构 app 打包.

```bash
brew install sccache lld
cargo install cargo-bundle
```

## 日常命令

```bash
# 自动格式化
cargo fmt

# 快速类型检查
cargo check

# Clippy
cargo clippy --all-targets -- -D warnings

# 测试
cargo test -- --test-threads=1

# 运行
cargo run
```

`make dev` 顺序执行 fmt/check/lint 和 test.`make help` 可查看构建与打包目标.

## 修改 Schema 模型

增加或调整 schema 字段时,同步检查:

1. `src/schema.rs` 的 serde 结构和校验.
2. `schema.example.json` 的完整示例.
3. `README.md` 的字段表和示例.
4. `src/schema.rs` 中的内置默认 schema,如果字段影响默认界面.
5. `tests/schema_test.rs` 的合法 / 非法输入覆盖.
6. `src/app/mod.rs` / `src/ui.rs` 的运行时行为.

内置默认 schema 和示例 schema 的 title/window/output/theme/ui 以及核心 configs 由测试约束为一致.

## 修改保存逻辑

保存相关修改需要分别考虑:

- auto debounce.
- manual Apply.
- 启动同步.
- File -> Open 切换路径.
- 写盘失败后的 dirty 保留.
- 保存成功后的 post_save 触发.

`write_output` 应继续按 schema 顺序构造新 object,避免使用旧 output 作为写入基础.

## 修改 Post Save

post_save 同时包含进程管理/线程通信/错误展示和日志写入.修改时保持以下约束:

- UI 线程不得等待子进程.
- 超时后必须 kill 并回收子进程.
- shell=false 时 args 保持独立参数.
- shell=true 时 args 被忽略.
- `${output_path}` 在正确的执行字段中替换.
- 完整 stderr / stdout 同时进入错误列表和日志文件.
- 执行失败不得改变 output 保存成功状态.

优先在 `tests/io_test.rs` 使用 mock executor 验证参数和停止策略.只有 shell 解析行为需要启动真实 shell.

## 修改 Item Actions

字段命令按钮是 `post_save` 的简化版,行为约束基本一致,但需要额外注意:

- `ItemAction` 不含 `enabled` 字段:点击本身就是启用.校验时不要硬塞冗余开关.
- 校验函数 `validate_actions` 静默丢弃空 label / 空 commands,保证单条按钮配置错误不影响整个 item.
- 按钮点击通过 `egui::Memory` 临时槽传给 app 层 (`ACTION_CLICK_KEY`),不要改 `render_item` 签名.
- 新增 origin 字段后,`PostSaveError` / `PostSaveSummary` / 日志正文都要携带来源标签.
- toast 文案根据 origin 分支:`"post_save"` 显示为 `post_save:...`,其他显示完整 origin(例如 `action:product_config.upload:...`).

修改涉及 schema / io / ui / app 四层时,按 `tests/schema_test.rs` -> `tests/io_test.rs` -> `tests/ui_test.rs` 顺序验证.

## 修改 UI

egui 是 immediate mode UI,每帧都会重新执行渲染代码.注释应解释借用边界/样式恢复/popup id 和线程限制,不要记录开发过程.

字段 `size` 同时影响文字和控件 spacing.任何临时 style 必须在闭包结束后恢复.ComboBox popup 延迟渲染,需要单独应用 `StyleModifier`.

所有可关闭的临时窗口应支持标题栏 `X` 和 `ESC`.persistent toast 不自动过期,避免用户错过错误.

## 修改样式系统

新增顶层样式字段(如 `spacing_scale` / `motion`)时,按以下 5 步走:

1. 在 `src/schema/mod.rs` 的 `ConfigSchema` 加 `Option<...>` + `#[serde(default)]`.100% 向后兼容的硬约束.
2. 在 `src/schema/style.rs` 的 `ItemResolvedView` 加对应 `Copy` 字段(保持热路径零分配).
3. `for_item` / `for_group` 内部委托到 `for_item_in_schema(item, schema_ctx)` 重载,旧签名调用点零变化.
4. `compute_item_views` / `compute_group_views` 在 `src/app/mod.rs` 接收 `Option<&ConfigSchema>` 并透传.
5. 单元测试 + 至少 1 个 `tests/ui_test.rs` 回归覆盖 + `docs/style-guide.md` 新增专门小节 + `examples/schema.style-gallery.toml`(单一特性)或 `examples/schema.example.toml`(组合用法)加最小示例 + `CHANGELOG.md` `[Unreleased]` 加一行.

**硬规则**:`spacing_scale` / `motion` 不应该影响 toast / 状态栏 / 错误历史.这三块走硬编码色,本次及未来都不动.如发现需要联动,先开 issue 讨论,不要在样式字段里偷偷加 hook.

## 注释和文档规范

- 注释说明当前约束/原因和收益.
- 不记录版本编号/修复经过或被替换的实现.
- 可以比较同时存在的方案,例如 direct exec 与 shell mode.
- 对代码直接表达清楚的操作不添加重复注释.
- 中文说明使用英文标点,保持源码展示一致.
- README 面向使用者,architecture 面向模块边界,development 面向维护流程.

## 验证顺序

文档或示例修改:

```bash
python3 -m json.tool schema.example.json >/dev/null
cargo fmt --check
```

源码注释修改通常不需要 release 构建.涉及行为时按以下顺序验证:

```bash
cargo check
cargo test -- --test-threads=1
cargo clippy --all-targets -- -D warnings
```

只有准备分发包时才运行 release 或 universal 打包目标.
