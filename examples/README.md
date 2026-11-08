# examples — 从哪份示例开始

这个目录不是“一堆 JSON/TOML 文件”，而是一条按难度排好的学习路线：

- **第一次用 Configen**：先复制 `schema.example.json`，只改 `title` 和几个字段。
- **要写自己的 schema**：读 `schema.example.toml` 的注释，再按需跳到专题画廊。
- **要写 action / 样式 / 多 schema 工作区**：直接看对应专题，不用从头读 kitchen-sink。
- **要改 Configen 源码**：这些文件也是回归夹具，改动后必须跑 `cargo test`。

> 所有 schema 示例都受测试守护：`gallery_*_parses_without_warnings` 要求零告警，
> `example_schema_toml_and_json_parse_equivalent` 要求主参考的 JSON / TOML 结构一致。
> 所以你可以放心把它们当“可执行文档”读，而不是可能过期的说明。

---

## 1. 一分钟选文件

| 你的目标 | 打开 | 说明 |
| --- | --- | --- |
| 先跑起来看界面 | `schema.example.json` | 覆盖全部字段类型，复制后就能改 |
| 想读带注释的版本 | `schema.example.toml` | 与 JSON 结构等价，注释逐段解释字段 |
| 学某个视觉字段 | `schema.style-gallery.toml` | 按“效果”分组，而不是按业务分组 |
| 学 action 按钮（旧写法） | `schema.actions-gallery.toml` | 单/多按钮、confirm、timeout、shell |
| 学统一 action 表（新写法） | `schema.actions-unified.toml` | `[actions.*]`、when、retry、env、cwd、stdin |
| 抄真实业务面板 | `schema.scenario-gallery.toml` | CLI 工具 + 本地 dev server 两个场景 |
| 管多份配置 | `manifest.example.json` / `.toml` | 多 tab、工作区级 theme/font/ui/log |

### 运行任意一个 schema

```bash
# 直接打开（会读写该示例自身的 output；想练手先 cp 一份）
cargo run -- edit examples/schema.example.toml

# 只解析、不启动 GUI
cargo run -- validate examples/schema.example.toml

# 只读查看字段清单 / 渲染后的完整配置
cargo run -- keys examples/schema.example.json
cargo run -- dump examples/schema.example.json

# 打开 manifest（多 tab 工作区）
cargo run -- edit --manifest examples/manifest.example.toml
```

> 示例里的 `output.path` 指向 `~/.config/configen/...`。这是有意为之：直接跑不会把
> 仓库弄脏；想观察写盘，去那个路径看。想保留示例原文件，先 `cp` 到临时目录再改。

### 文件关系（一眼看懂谁该先读）

```text
examples/
├── README.md                    ← 你在这里
├── schema.example.json          ← 主参考（无注释，适合复制）
├── schema.example.toml          ← 主参考（逐段注释，适合学习）
├── schema.actions-gallery.toml  ← 专题：旧写法按钮
├── schema.actions-unified.toml  ← 专题：新写法 [actions.*]
├── schema.scenario-gallery.toml ← 专题：两个真实业务场景
├── schema.style-gallery.toml    ← 专题：按视觉效果查字段
└── manifest.example.{json,toml} ← 多 schema / 多 tab 工作区
```

主参考先读 JSON 版建立“有哪些字段”的印象，再读 TOML 版理解每个字段为什么这样写；
专题文件不用按顺序读，带着问题查即可。

---

## 2. 三条阅读路线

### A. 我只想改配置（5 分钟）

1. 复制 `schema.example.json` 到你的项目，例如 `schema.json`。
2. 把 `title`、`output.path`、`window` 改成你的。
3. 保留 `configs` 里需要的字段，删掉不需要的；字段的 `key` 就是落盘时的点号路径。
4. `cargo run -- validate schema.json`，再 `cargo run`。

不要从 `schema.example.toml` 开始改——它字段太多，注释是给你“查”的，不是让你逐行读的。

### B. 我要写自己的 schema（30 分钟）

按这个顺序读，遇到需要的再跳转：

1. `schema.example.toml` 的 **第 1 节（顶层元数据）**：`title` / `window` / `output` / `font` / `ui`。
2. 同文件的 **第 2 节（configs）**：每个字段的 `key` / `label` / `type` / `default`，以及 `description` / `placeholder` / `min` / `max` / `pattern`。
3. 同文件的 **第 3 节（groups）**：什么时候该分组、`show_when` 怎么控制整组可见。
4. 需要按钮 → `schema.actions-gallery.toml` 第 1 组；需要新写法 → `schema.actions-unified.toml` 第 1 组。
5. 需要样式 → `schema.style-gallery.toml` 的“按效果找字段”表。
6. 需要多 tab → `manifest.example.toml`。

### C. 我要改 Configen 源码（先看约束）

- `schema.example.json` 的 `configs` **数量、顺序、key、type、label、default** 必须与
  `src/schema/mod.rs` 的 `default_schema()` 一致（`default_schema_configs_match_example`）。
- `.json` 与 `.toml` 主参考必须结构等价（`example_schema_toml_and_json_parse_equivalent`），
  但 `output.format/path` 故意不同：TOML 版演示 `toml_edit` 的 read-modify-write。
- 画廊文件必须零告警解析；删字段前先看 `tests/schema_test.rs` 的 `gallery_*` 测试。
- `schema.example.json` 的 `window` 字段（本例用 7 个；`x`/`y` 与 `position` 二选一）、`ui` 开关、`output.reload_policy` 被
  `tests/ui_test.rs` 与 `src/schema/mod.rs` 的测试锁定，不能随手删。

---

## 3. Schema 骨架（先记住这五块）

```jsonc
{
  "$schema": "../schema.schema.json",   // 可选；编辑器补全用
  "title": "应用配置",
  "theme": "light",
  "window": { "width": 720, "height": 560 },
  "output": { "path": "~/.config/app/config.json", "format": "json" },

  "configs": [                          // 顶层字段；按数组顺序渲染
    { "key": "server.host", "label": "服务器地址", "type": "string", "default": "127.0.0.1" }
  ],

  "groups": [                           // 可选：把字段收进可折叠卡片
    { "key": "server", "label": "服务器", "items": [ /* 字段同上 */ ] }
  ],

  "post_save": { "enabled": false }     // 可选：保存后跑命令（旧写法）
}
```

字段的 `key` 可以用点号表示嵌套输出：`server.host` → `{"server":{"host":"..."}}`。
`groups[].key` 只决定 UI 分组，不会自动给组内字段加前缀；组内字段的 key 要写完整路径。

### 最小可用 schema（10 行，先跑起来再扩展）

```json
{
  "title": "我的配置",
  "output": { "path": "~/.config/demo/config.json" },
  "configs": [
    { "key": "name", "label": "名称", "type": "string", "default": "" }
  ]
}
```

把它存成 `schema.json`，`cargo run -- validate schema.json` 通过后再逐步加字段；
不要一开始就复制整份 kitchen-sink。

---

## 4. 每个文件到底讲什么

### `schema.example.json` — 主参考（无注释版）

- 覆盖 12 种字段类型、UI 属性、`window` 常用字段（`position` 与 `x`/`y` 二选一）、`ui` 开关、`post_save` 四种执行模式、`profiles` 环境预设。
- 没有注释是 JSON 的语法限制；字段含义看同结构的 `.toml` 版。
- 适合直接复制；不适合从头逐行读。

### `schema.example.toml` — 主参考（详细注释版）

- 与 JSON 版结构等价；`output` 故意用 TOML，演示保留用户注释的写回。
- 文件里按 **顶层元数据 → configs → groups → post_save → profiles** 五块组织，每块开头有“看什么”。
- 第一次读建议只看每节开头的 5 行，再挑一个字段看完整注释。

### `schema.style-gallery.toml` — 视觉字段字典

- 按效果分组：`preset` 对比、`accent_position`、`emphasis`、`divider_style`、`hover`、
  `prefix/suffix`、`align/width`、容器组合、`spacing_scale`、`motion`。
- 每个 item 只演示一个视觉特性；要抄样式时按“效果”查，不要按业务查。

### `schema.actions-gallery.toml` — 旧写法 action 参考

- 7 组：基础按钮、多按钮、confirm、按钮位置、timeout/stop_on_error、shell 对比、占位符。
- 每条 item 只为展示一个 action 特性；真实用法请回主参考或场景画廊。

### `schema.actions-unified.toml` — 新写法 `[actions.*]` 参考

- 9 组：click、when 条件、env/cwd/stdin、整批策略、retry、save+blocking、load、占位符、混用。
- 文件开头有“旧写法 → 新写法”的三条差异；迁移时先读那一段。

### `schema.scenario-gallery.toml` — 业务场景组合

- `cli_tool`：CLI 工具的常见字段组合（枚举/路径/数值格式/actions）。
- `dev_server`：点号嵌套、group 容器样式、`show_when` Single + Compound、`post_save`。
- 想学“字段怎么组合成一个面板”，从这里抄结构；想学单字段语义，回主参考。

### `manifest.example.json` / `.toml` — 多 schema 工作区

- 四个 schema entry、工作区级 `theme` / `font` / `ui` / `log`。
- TOML 版有逐字段注释；JSON 版用于对比“同一份配置的两种写法”。
- 用 `configen edit --manifest <文件>` 打开；`schemas[].path` 相对 manifest 所在目录。

---

## 5. 常见任务索引

| 想做的事 | 看哪里 |
| --- | --- |
| 加一个布尔/字符串/枚举字段 | `schema.example.toml` 第 2 节，任选同类型字段 |
| 加一个可折叠分组 | 同文件第 3 节 `[[groups]]` |
| 按另一个字段控制显隐 | `schema.scenario-gallery.toml` 的 `show_when` |
| 加“保存后执行命令” | `schema.example.toml` 第 4 节，或 `schema.actions-unified.toml` 第 6 组 |
| 加按钮（旧写法） | `schema.actions-gallery.toml` 第 1 组 |
| 加按钮（新写法） | `schema.actions-unified.toml` 第 1 组 |
| 改颜色/间距/字体 | `schema.style-gallery.toml` |
| 多份配置切换 | `manifest.example.toml` |
| 用 `extends` 复用基础 schema | `../docs/schema.md` 的 `extends` 一节 |
| 用 `profiles` 做环境预设 | `schema.example.toml` 第 5 节 `[profiles.*]` |
| 用 `recipes` 做多字段操作 | `../docs/schema.md` 的 `recipes` 一节 |

---

## 6. 五个最常见坑

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| TOML 顶层字段“跑进”了 `[output]` | 顶层标量写在了表头之后 | 所有 `title` / `theme` / `repaint_interval_ms` 必须写在第一个 `[table]` 前 |
| `validate` 通过，但 GUI 里找不到字段 | `show_when` / `hidden` / 所在组折叠 | 先展开分组；再看同组控制字段的当前值 |
| output 写到了意料之外的目录 | 相对路径按 **schema 所在目录** 解析，不是 cwd | 用绝对路径，或确认 schema 与目标目录的相对关系 |
| 改了 schema，窗口没反应 | 只有文件源才热重载；内置/显式快照不会 | 用 `configen edit schema.json` 打开，并确认 5 秒内触发 |
| action 按钮点了没执行 | 隐式来源默认拒绝 load/save；click 也受 `--no-actions` 限制 | 用 `--trust-actions` 或显式 `--schema`；先 `doctor` 看 action 计数 |

> JSON 本身不支持注释；要写“为什么”就用 `.toml` 版，或把说明放进字段的
> `description` / `tooltip`，它们会直接显示在 UI 里。

---

## 7. 改动前先跑这些

```bash
# 零告警解析所有示例（最常跑）
cargo test --test schema_test gallery_

# 主参考 JSON/TOML 等价
cargo test --test schema_test example_schema

# 内置默认 schema 与示例同步
cargo test --lib default_schema

# 文档/示例链接与 manifest 等价
cargo test --test docs_sync_test

# 全量
cargo test
```

如果新增示例文件，文件名请用 `schema.<topic>.{json,toml}`，并确认它被
`schema_test` 的 `gallery_*` 范围覆盖；如果是主参考的变体，先看测试里锁定的字段。
