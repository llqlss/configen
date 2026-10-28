# ADR 0002: TOML output 走 preserve-on-rewrite 而非全量重建

- **状态**:Accepted
- **日期**:2026-08-04
- **影响范围**:`io::write_output` / `OutputConfig::format` / `OutputFormat` / `OutputWriteError`

## 背景

从 v0.0.x 起 Configen 支持 `output.format = "toml"`.但用户实际用 TOML output 时,经常有手写的注释、`# TODO` 一类空行、用户自加的 `[user_added_table]`,甚至 `[post_save_meta]` 这种"我加的元信息"段.

如果用全量重建(JSON 的当前做法)写 TOML,这些信息全部丢失.用户被迫在 Configen 保存后再次手动加注释 / 自定义表,体验割裂.

## 决策

`format = "toml"` 时,写盘走 `toml_edit::DocumentMut` 的 read-modify-write 路径,有以下保留语义:

- **保留**:用户手写的注释、`# TODO` 一类空行、key 的原始顺序(`[server]` / `[server.tls]` 等)、用户自写的非 schema footprint 表(如 `[user_added_table]`).
- **schema-driven leaf**:schema 声明的所有 key 在保存时**永远**是当前 state 值(等同 JSON 全量 overwrite 在 leaf 层).
- **清理**:schema 管理的 table(`[server]` / `[server.tls]` 等)内,**不在** schema leaf 集合内的非 schema leaf key 会消失(等同 JSON overwrite 的"完整路径"清理语义).
- **范围外不动**:schema 完全不知道的表(如 `[extra_module]`)或顶层 key 全部保留,无论 schema 如何调整都不破坏.
- **拒绝非法数据**:遇到 `null` 字段或 heterogeneous `Array`(混合不同类型元素),写盘**在动盘前**报 `OutputWriteError::UnsupportedType { key, reason }`,原文件不被改动.

## 考虑过的方案

### 方案 A:TOML 也走全量重建(与 JSON 一致)

**优点**:
- 代码路径与 JSON 一样,实现最简单.
- 行为可预测(无 stale leaves 残留).

**缺点**:
- 用户手写注释 / 自定义表 / 空行 / `[[extra_module]]` 全部丢失,体验割裂.
- 与 TOML 这种"适合人手维护的格式"的设计哲学冲突.

### 方案 B (采用):read-modify-write,只覆盖 schema leaf

**优点**:
- 用户手写内容全部保留.
- 仍能在 schema 移除字段时清理对应 stale leaves(避免 stale data 越攒越多).
- 与 `toml_edit` 库的设计目标一致.

**缺点**:
- 实现复杂度高,需要计算 schema footprint(哪些 path 是 schema 管的).
- 测试覆盖边界多(嵌套表 / inline table / 数组表 / 注释 / 顺序).
- 性能比全量重建略差(每次写盘都要 parse 整文件).

### 方案 C:完全不写已有文件,只创建新文件

**优点**:
- 永远不会破坏原文件.

**缺点**:
- 用户改了字段后,新内容在新文件,旧文件需要手动合并,体验差.
- 配置工具的"原地保存"语义被破坏.

## 关键约束

1. **不破坏原文件**:检测到非法数据(null / heterogeneous array)时,write 路径在动盘**之前**就 fail,返回 `OutputWriteError::UnsupportedType`.
2. **与 JSON 等价清理**:schema 移除一个 leaf 时,TOML 也会清掉对应的 stale leaf,保证两种格式语义一致.
3. **范围外不动**:完全不认识的表(`[extra_module]`)或顶层 key 一律保留,即便 schema 大改.
4. **原子写盘**:走 `.tmp + rename`,中途失败不会破坏目标文件.
5. **JSON 优先**:同目录下 `manifest.json` 与 `manifest.toml`(或 `schema.json` 与 `schema.toml`)共存时,JSON 胜出,与历史行为完全一致.

## 后果

- TOML 用户可以放心手写注释 / 自定义表,Configen 保存时只覆盖 schema 声明的 leaf.
- 写盘逻辑分成 JSON / TOML 两条独立路径,`io::output` 内部按 `OutputFormat` dispatch.
- `OutputFormat` 与 `OutputWriteError` 成为公开 API,库使用者可以独立构造.
- 测试需要覆盖:nested null / heterogeneous array / 嵌套保留 / 数组表 / 注释保留 / 顺序保留 / atomic write / 跨格式互操作.
- 性能比 JSON 略差(每次要 parse 整文件),但用户的写盘频率通常 1-2 秒/次,可以接受.

## 后续待办

- 性能优化:大 TOML 文件(> 1MB)时 read-modify-write 的 parse 成本可能成为瓶颈.未来可考虑增量更新(DOM 复用).
