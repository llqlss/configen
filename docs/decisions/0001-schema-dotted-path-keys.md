# ADR 0001: Schema key 支持点号路径产生嵌套 JSON output

- **状态**:Accepted
- **日期**:2026-07-23
- **影响范围**:`schema::ConfigItem::key` / `output` 序列化 / 启动校验

## 背景

Configen 的 schema 是一个扁平的 `configs[]` 数组.每个 item 有一个 `key` 字段,默认就是 output JSON 顶层的字段名.

随着用户配置结构变复杂,出现两类需求:

1. 用户希望 schema 保持扁平声明(因为每个字段都是独立 UI 项),但希望 output 是嵌套 JSON(因为下游消费方是按层级解析的).
2. 一些用户已经在用 Configen 管理 `server.host` / `server.port` 这种语义层级的字段,需要继续兼容.

## 决策

从 v0.0.6 起,`configs[].key` 中出现 `.` 时被解释为 JSON 层级分隔符:

```json
{ "key": "server.host", "label": "Host", "type": "string", "default": "127.0.0.1" }
{ "key": "server.port", "label": "Port", "type": "integer", "default": 8080 }
```

写盘时:

```json
{ "server": { "host": "127.0.0.1", "port": 8080 } }
```

## 考虑过的方案

### 方案 A:保持扁平 key,output 也扁平

**优点**:
- 序列化最简单(扁平 map).
- 启动校验最简单.

**缺点**:
- 用户在 schema 写 `server.host` 也会被当成"包含点的字段名"原样输出,与"层级"语义不符.
- 已经习惯了 `server.host` 风格字段名的用户被迫改 key.
- 下游消费方仍要按层级解析,用户体验割裂.

### 方案 B:同时提供 `key` + `output_path` 两个字段

**优点**:
- 完全解耦 UI 标识和 output 路径.
- 灵活度最高.

**缺点**:
- schema 字段数翻倍,用户写起来繁琐.
- UI label 旁要悬停才能看到"实际 output 路径是什么",UX 不直观.
- 容易写错两边不一致.

### 方案 C (采用):点号路径自动嵌套

**优点**:
- 用户写起来"所见即所得" — key 长什么样,output 就是什么层级.
- 兼容老 schema(无点号的 key 行为不变).
- 不需要新增字段,schema 体积不变.

**缺点**:
- 必须做整 schema 的路径冲突校验(`server` 既是 item 又是前缀),否则会出现 `{"server": ..., "server": {...}}` 这种非法 JSON.
- UI 内部数据结构仍按扁平 key 处理,只在 output 序列化时折叠,代码路径有两套.

## 约束与设计

- **UI 仍按扁平 key 处理**:label 旁悬停提示显示完整 key(如 `server.host`),撤销栈 / 自动保存计时器 / 字段搜索 / 单字段重置等内部数据结构都不感知层级.
- **顺序按 schema 声明**:同一父对象内的兄弟字段按 `configs` 数组顺序写入,所以即便 schema 中 `server.port` 排在 `server.host` 之前,output 也保留这个顺序.
- **读取对称**:启动时从 output.json 读回已有值时,`read_output` 沿路径取叶子;中间节点不是 object、叶子类型不匹配、或路径缺失 → 该 key 不出现在结果中,UI 回退到 `default`.
- **整体校验**:路径冲突(完整路径重复、叶子与对象冲突、空路径段)直接判整个 schema 非法,回退默认 + 告警.

## 后果

- 写 schema 时不再需要为"嵌套"额外付出心智,所见即所得.
- 读 output 的代码(`read_output` / `take_at_path` / `take_at_path_toml`)需要同时支持扁平与嵌套两种 shape,测试覆盖两种边界.
- 启动校验多了一层"路径结构"的整体检查;失败的 schema 走静默回退,不阻断启动.
- 用户可以在一个 schema 内混合"顶层字段"和"嵌套字段"而不冲突.
