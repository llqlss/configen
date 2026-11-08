# ADR 0006: CLI 与 GUI 的相对 `output.path` 统一按 schema 目录解析

- **状态**:Accepted
- **日期**:2026-11-09
- **影响范围**:`OutputConfig::path` / GUI 启动 / `check` / `dump` / `set` / `history` / `doctor` / 显式 `--output`

## 背景

同一份 schema 在不同目录启动时,`output.path` 的相对路径曾出现两套答案:

- GUI 在 `SchemaSource` 上解析;早期实现直接按进程 cwd 拼路径。
- CLI 的 `set` / `history` / `check` / `doctor` 则按 schema 文件所在目录解析。

于是从项目根目录启动 GUI、从 `scripts/` 启动 CLI,会把同一份配置写到两个地方。
`--output` 是另一类东西:它是用户在命令行上显式给出的目标,天然相对 cwd。

## 决策

1. **schema 里的 `output.path`**:
   - 绝对路径原样使用;
   - `~/...` 展开到 home;
   - 其余相对路径**按 schema 所在目录**解析,与启动 cwd 无关。
2. **CLI 显式参数**(`--schema`、`--file`、`--output`、`history --restore`、`merge` 的
   left/right 等)按**进程 cwd** 解析,并统一展开 `~`。
3. `--output` 只按 cwd 解析;GUI 启动时若它与 schema / manifest 指向同一文件则拒绝启动,
   避免把 schema 写成配置。
4. `check` / `dump` / `history` / `doctor` 与 GUI 共用同一套 schema 相对解析;`doctor`
   展示的是解析后的绝对路径。

## 考虑过的替代方案

- **全部按 cwd**:实现最简单,但 GUI 双击启动、从桌面启动、从不同目录调用 CLI
  会得到不同结果,相对路径失去"跟着 schema 走"的可移植性。
- **全部按 schema 目录,包括 `--output`**:用户无法用一条命令把结果写到当前目录,
  且与常见 CLI 直觉冲突。
- **禁止相对路径**:会破坏已有 schema,也丢失"配置随仓库走"的能力。

## 后果

- 同一 schema 从任何 cwd 启动 GUI / CLI,都读写同一份输出。
- `configen init` 生成的 schema 若输出与 schema 同目录,写相对文件名;跨目录时写绝对路径,
  避免解析到错误位置。
- `configen dump` / `check` 不会再把别的目录下的同名文件当成本 schema 的输出。
- `doctor` 增加 history 目录与可执行位诊断后,路径也遵循同一规则;`--output` 仍是 cwd 相对。
- 回归守卫:`tests/output_relative_path_test.rs`、`tests/cli_set_test.rs`、
  `tests/cli_history_test.rs`、`src/cli_doctor.rs` 单元测试与 `tests/schema_test.rs` 的示例校验。
