# Configen

JSON 驱动的桌面配置编辑器（Rust + egui）。读取 `schema.json` 动态生成表单，**实时**写入 output 文件。

## 特性

- **实时保存**：控件变化 → 自动写 output 文件（150ms debounce）
- **零按钮**：只保留一个 `open` 按钮用于切换 output 路径
- **CJK 字体**：自动加载系统中日韩字体（font-kit）
- **5 种类型**：`boolean` / `string_enum` / `integer` / `number` / `string`
- **自定义窗口尺寸**：在 schema 里指定

## 运行

```bash
cargo run --release
```

启动时按下列顺序查找 `schema.json`：

1. `$CONFIGEN_SCHEMA` 环境变量
2. 当前工作目录下的 `schema.json`
3. 可执行文件同目录的 `schema.json`
4. `~/configen/schema.json`

全部未找到或解析失败 → 使用内置默认 schema（与 `schema.example.json` 模版一致：5 种类型 + 自定义窗口 + output 路径）。

## Schema 格式

```json
{
  "window": { "width": 560, "height": 460 },
  "output": { "path": "./config.json", "create_parents": true },
  "configs": [
    { "key": "enable_logging", "label": "启用日志", "type": "boolean",     "default": true },
    { "key": "log_level",      "label": "日志级别", "type": "string_enum", "default": "info",
      "options": ["debug", "info", "warn", "error"] },
    { "key": "max_connections","label": "最大连接数", "type": "integer",   "default": 100 },
    { "key": "timeout_secs",   "label": "超时（秒）", "type": "number",    "default": 30.5 },
    { "key": "api_token",      "label": "API Token",  "type": "string",    "default": "" }
  ]
}
```

| 字段 | 说明 |
|------|------|
| `window` | 可选；width/height 范围 [320, 8000] |
| `output.path` | 可选；output 文件路径（相对或绝对）。缺失时启动后需点 `open` 选 |
| `output.create_parents` | 可选，默认 true；自动创建父目录 |
| `configs` | 配置项列表 |

支持的 `type`：`boolean` / `string_enum` / `integer` / `number` / `string`。
`string_enum` 必须有非空 `options`，且 `default` 必须在其中。

非法项会被丢弃并打印警告到 stderr；其余项继续加载。

## 启动行为

1. 加载 schema，读取 `output.path` 作为默认输出路径
2. 立即写入一次（创建文件 + 应用 schema 中的 default 值）
3. 打开窗口，显示配置项
4. 控件变化 → 150ms debounce 后自动写盘
5. 点 `open` → rfd 文件对话框选新路径 → 立即写一次到新路径

## 错误处理

- schema 找不到/解析失败 → 回退内置默认，控制台打印原因
- 非法项 → 跳过 + stderr 警告
- 自动保存失败 → toast 红色提示 + 控制台打印 anyhow 错误链

## 项目结构

```
src/
├─ main.rs   # eframe::run_native 入口
├─ app.rs    # ConfigApp + eframe::App（实时保存 + open 按钮）
├─ schema.rs # ConfigSchema / ConfigItem / ConfigType / WindowConfig / OutputConfig
├─ state.rs  # AppState（HashMap<String, Value>）
├─ io.rs     # load_schema / write_output
├─ fonts.rs  # font-kit CJK fallback
└─ ui.rs     # 控件渲染分发
tests/       # 集成测试
```

## 示例

仓库自带 `schema.example.json`：

```bash
cp schema.example.json schema.json
cargo run --release
# 启动后立即在当前目录看到 config.json
```
