# Configen

JSON 驱动的桌面配置编辑器（Rust + egui）。读取 `schema.json` 动态生成表单，导出为 `output.json`。

## 运行

```bash
cargo run --release
```

启动时按下列顺序查找 `schema.json`：

1. `$CONFIGEN_SCHEMA` 环境变量
2. 当前工作目录下的 `schema.json`
3. 可执行文件同目录的 `schema.json`
4. `~/configen/schema.json`

全部未找到或解析失败 → 使用内置默认 schema（启用日志 / 日志级别），并打印原因到 stderr。

## Schema 格式

```json
{
  "window": { "width": 560, "height": 460 },
  "configs": [
    { "key": "a", "label": "A", "type": "boolean",    "default": true },
    { "key": "b", "label": "B", "type": "string_enum","default": "x",
      "options": ["x", "y", "z"] },
    { "key": "c", "label": "C", "type": "integer",    "default": 0 },
    { "key": "d", "label": "D", "type": "number",     "default": 0.0 },
    { "key": "e", "label": "E", "type": "string",     "default": "" }
  ]
}
```

支持的 `type`：`boolean` / `string_enum` / `integer` / `number` / `string`。
`window` 字段可选，width/height 范围 [320, 8000]。
`string_enum` 必须有非空 `options`，且 `default` 必须在其中。

非法项会被丢弃并打印警告到 stderr；其余项继续加载。

## 导出

点击 "导出配置" 或按 `Cmd+S`（macOS）/ `Ctrl+S`（其他）→ 选保存位置（默认 `output.json`） → 覆盖写入。
写出 JSON 按 schema 顺序、缩进 2 空格，**不残留 schema 中未声明的旧 key**。

## 快捷键

| 快捷键 | 动作 |
|--------|------|
| `Cmd/Ctrl + S` | 导出配置 |

## 测试

```bash
cargo test
```

## 错误处理

- schema 找不到/解析失败 → 回退内置默认，控制台打印原因
- 非法项 → 跳过 + stderr 警告
- 写入失败 → toast 红色提示 + 控制台打印 anyhow 错误链

## 项目结构

```
src/
├─ main.rs   # eframe::run_native 入口
├─ app.rs    # ConfigApp + eframe::App
├─ schema.rs # ConfigSchema / ConfigItem / ConfigType / WindowConfig
├─ state.rs  # AppState（HashMap<String, Value>）
├─ io.rs     # load_schema / write_output
└─ ui.rs     # 控件渲染分发
tests/       # 集成测试
```

## 示例

仓库自带 `schema.example.json`，复制为 `schema.json` 即可使用：

```bash
cp schema.example.json schema.json
cargo run --release
```
