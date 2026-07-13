# Configen

JSON 驱动的桌面配置编辑器(Rust + egui).读取 `schema.json` 动态生成表单,**实时**写入 output 文件.

## 特性

- **实时保存**(auto 模式,默认):控件变化 → 自动写 output 文件(150ms debounce,可通过 `output.auto_save_interval_ms` 调整)
- **手动保存**(manual 模式):控件变化 → 状态栏显示"unsaved";点 Apply(菜单/状态栏)才写盘
- **撤销/重做**:Cmd+Z / Cmd+Shift+Z(Windows 用 Ctrl+Z / Ctrl+Y),每字段最多 50 步
- **右键菜单**:单字段"重置为默认"
- **自动重载**:外部编辑器改 `schema.json` 后 UI 自动刷新(5s 检测一次)
- **快捷键帮助**:按 `?` 弹出
- **状态栏**:底部 `mode: auto/manual (Xms)` + 保存状态(`● saved at HH:MM:SS` / `● unsaved changes` / `● save failed`)+ manual 模式 Apply 按钮
- **保存模式**:schema `output.save_mode` = `auto`(默认,实时写盘)/ `manual`(点 Apply 才写盘)
- **CJK 字体**:启动时后台加载 STHeiti Medium.ttc(fast path ~10ms)
- **5 种类型**:`boolean` / `string_enum` / `integer` / `number` / `string`
- **自定义窗口尺寸**:在 schema 里指定
- **string 多行编辑**:`"multiline_rows": <N>`(N>0)开启多行 TextEdit 并指定默认显示行数
- **string 控件宽度**:`"text_width": <像素>` 控制 TextEdit 宽度(缺省占满行内剩余空间)
- **菜单栏**:顶部 File / Edit / View 三个下拉(macOS 风格)
- **主题由 schema 决定**:`"theme": "dark"` 启用暗色,缺省亮色
- **hover key 提示**:鼠标悬停 label 显示 `key: xxx`(方便复制给代码)
- **CONFIGEN_QUIET=1**:抑制启动期日志(适合 .app 静默启动)
- **打包成 .app**:`make app` → 同时输出 .app(4 MB)和 .dmg(2 MB)
- **保存后钩子**:在 schema 里声明 `post_save.commands`,每次成功保存后在后台线程顺序执行若干 shell 命令(支持多参数,`${output_path}` 占位符,超时,stop_on_error)

## 快捷键

| 键 | 动作 |
|---|---|
| Cmd+Z / Ctrl+Z | 撤销 |
| Cmd+Shift+Z / Ctrl+Y | 重做 |
| Cmd+Shift+R / Ctrl+Shift+R | 重置全部为默认 |
| Apply(菜单/状态栏) | manual 模式下应用未保存的修改 |
| 右键控件 | 重置该字段为默认 |

## 运行

推荐用 `make run-app`(host arch 一键 .app + open,走 sccache 缓存);
手动 `cargo run` 也走 sccache----所有 cargo 子命令自动享受编译缓存.

启动时按下列顺序查找 `schema.json`:

1. `$CONFIGEN_SCHEMA` 环境变量
2. 当前工作目录下的 `schema.json`
3. 可执行文件同目录的 `schema.json`
4. `~/configen/schema.json`

全部未找到或解析失败 → 使用内置默认 schema(与 `schema.example.json` 模版一致:5 种类型 + 自定义窗口 + output 路径).

## 常用工作流

所有命令都走 sccache 编译缓存(配置在 `.cargo/config.toml` 的 `[build].rustc-wrapper`),
**手动 `cargo` 和 `make` 同样享受缓存**;sccache 未装时 cargo 自动降级,不会卡构建.

| 场景 | 命令 | 说明 |
|------|------|------|
| 日常开发 | `make dev` | fmt + check + lint + test(提交前跑一次) |
| 跑应用(host arch)| `make run-app` | 编译 + cargo-bundle + open,最快路径 |
| 跑应用(开发模式)| `cargo run` | 手动 `cargo`,**也走 sccache** |
| 测体积/性能 | `cargo build --release` | 走 `[profile.release]`(size-first, ~7 MB) |
| 单 arch 打包 | `make app-arm64` / `make app-x86_64` | 仅本地测试用 |
| 发布(推荐)| `make release` | = `make release-universal`,胖二进制 .app + .dmg |
| 清空构建 | `make clean-all` | 删 target/,下次重建走 sccache 秒过 |
| 全部 help | `make help` | 列出所有 make 目标 |

完整发布流程,双架构 lipo 合成,.dmg 打包等见 [打包成 macOS APP](#打包成-macos-app) 一节.

## Schema 格式

```json
{
  "title": "我的应用配置",
  "window": { "width": 600, "height": 500 },
  "output": {
    "path": "./config.json",
    "create_parents": true,
    "save_mode": "auto",
    "auto_save_interval_ms": 200
  },
  "configs": [
    { "key": "启用日志",   "label": "是否开启",  "type": "boolean",     "default": true },
    { "key": "日志级别",   "label": "输出级别",  "type": "string_enum", "default": "info",
      "options": ["debug", "info", "warn", "error"] },
    { "key": "最大连接数", "label": "上限",     "type": "integer",     "default": 100 },
    { "key": "超时秒数",   "label": "秒",       "type": "number",      "default": 30.5 },
    { "key": "API Token",  "label": "鉴权",     "type": "string",      "default": "", "text_width": 500 },
    { "key": "自定义模板", "label": "多行内容",  "type": "string",      "default": "", "text_width": 600, "multiline_rows": 8 }
  ],
  "post_save": {
    "enabled": false,
    "timeout_ms": 30000,
    "stop_on_error": false,
    "commands": [
      { "command": "echo",                     "args": ["saved to ${output_path}"] },
      { "command": "osascript",                "args": ["-e", "display notification \"Config saved\""] },
      { "command": "echo config-saved >> ~/Desktop/cfg.log", "shell": true }
    ]
  }
}
```

注:`key` 字段支持任意 Unicode(不只是 ASCII).上面示例用中文 key 是合法的,output.json 会写出 `{"启用日志": true, ...}`.

| 字段 | 说明 |
|------|------|
| `title` | 可选;窗口标题栏显示(缺省 "Configen") |
| `window` | 可选;width/height 范围 [320, 8000] |
| `output.path` | 可选;output 文件路径(绝对,相对,或 `~/...` 都会被展开) |
| `output.create_parents` | 可选,默认 true;自动创建父目录 |
| `output.save_mode` | 可选,`auto`(默认,控件变化自动写盘)/ `manual`(点 Apply 才写盘) |
| `output.auto_save_interval_ms` | 可选,auto 模式下两次写盘最小间隔毫秒(1-60000,缺省 150) |
| `post_save` | 可选;保存成功后要执行的 shell 命令集合(见下).None 或 `enabled:false` → 不执行 |
| `configs` | 配置项列表 |

支持的 `type`:`boolean` / `string_enum` / `number` / `integer` / `string`.
`string_enum` 必须有非空 `options`,且 `default` 必须在其中.
`string` 可加 `"text_width": 500`(像素)控制 TextEdit 宽度;缺省时占满行内剩余空间(响应式跟随窗口).
`string` 可加 `"multiline_rows": N` 控制多行 TextEdit 默认显示行数(合并自原 `multiline: true`):
  - 未设置(None)→ 单行(TextEdit::singleline)
  - `0` → 单行(同未设置)
  - `1` → 多行,TextEdit 默认显示 1 行(可随用户输入扩展)
  - `N > 1` → 多行,TextEdit 默认显示 N 行

`post_save` 子字段:

| 字段 | 说明 |
|------|------|
| `enabled` | 可选,默认 `false`.`false` / 缺省 → 不执行任何命令 |
每条命令支持两种模式(用 `shell` 切换):

- **普通模式(`shell: false`,默认)**:`command` 是可执行路径,`args` 是参数数组.
  优点:参数安全(不会被 shell 解析),跨平台行为一致.
- **shell 模式(`shell: true`)**:把 `command` 整串交给 `/bin/sh -c`(Unix)/ `cmd /C`(Windows)执行.
  `args` 字段被忽略.能用 `>` / `|` / `&&` / `~` / `*` 等 shell 功能,但参数需要自己写引号转义.

| 字段 | 说明 |
|------|------|
| `command` | 普通模式:可执行路径或 `$PATH` 中的命令;shell 模式:要执行的 shell 命令字符串 |
| `args` | 普通模式:参数数组,支持任意 Unicode;shell 模式:忽略 |
| `shell` | 可选,默认 `false`.`true` → 把 `command` 交给 shell 解释(用于 `>` 重定向,`|` 管道等) |
| `timeout_ms` | 可选,单条命令最大执行时间;None / 0 → 30000;范围 [1, 600000],超出 → 静默回退默认 |
| `stop_on_error` | 可选,默认 `false`.`true` 时遇到失败立即停止后续命令 |

> 更详细说明(两种模式区别 / `${output_path}` 占位符 / 失败时怎么查 / 踩坑指南)见下方 [`post_save` 保存后钩子(详细说明)](#post_save-保存后钩子详细说明) 章节.

`args` 里的 `${output_path}` 会被替换成当前 output 文件的绝对路径字符串(多次出现都替换;不区分大小写).
命令在后台线程顺序执行,所以 UI 不会被阻塞;失败的命令会用一个红色 toast 汇报首条错误(仍不影响"已保存"的事实----output 文件已落盘).

非法项会被丢弃并打印警告到 stderr;其余项继续加载.

---

## `post_save` 保存后钩子(详细说明)

`post_save` 让配置 UI 不只是个"写 JSON 的工具". 每次成功保存 `output.path` 后,可以在后台自动跑任意命令:
- 通知正在运行的进程重新加载配置
- 把配置推送到远端 / 触发部署
- 在桌面弹一个系统通知
- 写一行日志到固定位置
- 调一个外部脚本做"应用新配置"的事

典型使用场景(对应你的 `~/Library/SampleApp/Customize/upload_product_config.sh`):

```json
"post_save": {
  "enabled": true,
  "timeout_ms": 30000,
  "stop_on_error": true,
  "commands": [
    {
      "command": "~/Library/SampleApp/Customize/upload_product_config.sh",
      "shell": true
    }
  ]
}
```

### 两种执行模式

每条命令用 `shell` 字段切换;**必须理解这两种模式的区别**,否则你会看到命令"没生效".

| | 普通模式(`shell: false`,默认) | shell 模式(`shell: true`) |
|---|---|---|
| `command` 含义 | 可执行文件路径(绝对/相对/`$PATH` 中的命令) | 整条 shell 命令字符串 |
| `args` 含义 | 按顺序传入的参数数组 | **忽略**(shell 只看 `command` 字符串) |
| 执行方式 | `std::process::Command::new(cmd).args(args).spawn()` | Unix `sh -c <cmd>` / Windows `cmd /C <cmd>` |
| 能用 `>` 重定向 | 否(被当作普通字符串) | 是 |
| 能用 `|` / `&&` / `~` / `*` / `$(...)` | 否 | 是 |
| 参数安全性 | 高(参数不经过 shell 解析) | 低(自己注意引号转义) |
| 跨平台一致性 | 高 | 一般(`sh` 在 Unix,`cmd` 在 Windows,语法不同) |

**什么时候该用 shell 模式?**
- 命令是脚本路径且需要 shell 展开 `~` / `$HOME` / `*` 等
- 需要重定向 (`>` `>>` `<`) 或管道 (`|`) 或串联 (`&&` `||`)
- 命令本身就是一个 shell one-liner(组合多条命令)
- 想在 args 里写 `${output_path}` 这样的占位符并用 shell 展开

**什么时候该用普通模式?**
- 调一个可执行文件 + 传若干参数(最常见,最安全)
- 不需要任何 shell 功能

例子对比:

```json
// 普通模式:不能重定向(> 被当成普通字符串传给 echo)
{ "command": "echo", "args": ["hello", ">", "/tmp/log"] }
// 结果: echo 打印 "hello > /tmp/log",文件不会被创建

// shell 模式:正确重定向
{ "command": "echo hello > /tmp/log", "shell": true }
// 结果: /tmp/log 文件被创建,内容是 "hello
"
```

```json
// shell 模式 + ${output_path} 占位符
{ "command": "deploy.sh --config ${output_path} --no-backup", "shell": true }
// ${output_path} 会在交给 sh 之前被替换成实际 output 文件的绝对路径
// 然后 sh 解释整条命令, --config /Users/example/config.json --no-backup 是 deploy.sh 的参数
```

### 字段一览

`post_save` 顶层字段:

| 字段 | 必填 | 默认 | 说明 |
|------|------|------|------|
| `enabled` | 否 | `false` | 总开关. `false` 或整段缺省 → 不执行任何命令 |
| `commands` | 是(启用时) | - | 命令列表. 启用但 `commands` 为空 → 不执行 |
| `timeout_ms` | 否 | `30000` | 单条命令最大执行毫秒. 范围 [1, 600000],None/0/越界 → 静默回退 30000 |
| `stop_on_error` | 否 | `false` | `true` 时遇到失败立即停止后续命令;`false` 继续跑完 |

每条 `command` 项的字段:

| 字段 | 必填 | 默认 | 说明 |
|------|------|------|------|
| `command` | 是 | - | 普通模式:可执行路径;shell 模式:shell 命令字符串 |
| `args` | 否 | `[]` | 普通模式:参数数组;shell 模式:忽略 |
| `shell` | 否 | `false` | `true` → 走 shell |

### `${output_path}` 占位符

`command` 或 `args` 里的 `${output_path}` 会被替换成当前 output 文件的**绝对路径字符串**:

- 多次出现都替换(`--config ${output_path} --out ${output_path}.bak` 也行)
- 不区分大小写,但**只在作为完整 token 出现时**替换;`$output_path` / `\${output_path}` 不会
- 普通模式只替换 `args`,shell 模式只替换 `command` 字符串
- 如果想引用 home 目录,普通模式用 `args: ["${HOME}/..."]`(由 OS 展开);shell 模式直接用 `~/...`

例子:
```json
// 普通模式 args 里替换
{ "command": "deploy", "args": ["--config", "${output_path}"] }
// 实际执行: deploy --config /Users/example/config.json

// shell 模式 command 里替换
{ "command": "scp ${output_path} user@server:/etc/app/config.json", "shell": true }
// ${output_path} 被替换为绝对路径后,sh 解释整条命令
```

### 什么时候会触发 / 不触发

- **会触发**:auto 模式 debounce 写盘后 / manual 模式点 Apply 后 / 启动时首次写盘 / File→Open 切路径后立即写盘
- **不会触发**:
  - schema 加载失败回退到内置默认时(没保存任何东西)
  - output 文件尚未设置时(用户没设 `output.path` 也没点 Open 选过)
  - 写盘本身失败时(命令白跑也意义不大,这种情况会先报"保存失败"红色 toast)
- **不会阻塞 UI**:命令在后台线程跑,主线程继续响应. 你的表单照常编辑,只是 200ms 后会有个红色 toast 汇报结果

### 失败时怎么知道 / 怎么查

`post_save` 命令执行**不会回滚**已写入的 output 文件(因为"output 已落盘"和"命令成功"是两件事). 失败时:

1. **红色 toast 一直挂着**(不自动消失),文字形如:
   ```
   post_save: 1/1 条失败 (首条: ~/Library/SampleApp/Customize/upload_product_config.sh 退出码 1: ...stderr head...)
   ```
2. **状态栏右侧红点** `● 1 error`(持续显示,不消失)
3. 点红点 → 打开 `post_save 错误历史` 窗口,看到每条失败的完整 stderr / stdout
4. 窗口里每条错误右上角有 **Open log** 按钮,点击 → Finder 弹出并高亮 `~/.configen/logs/post_save/<时间戳>_<命令名>.log`
5. log 文件里是**完整未截断**的 stderr / stdout,以及命令路径和退出码
6. toast 可点 `X` 或按 `ESC` 关闭;错误历史窗口也是 `X` / `ESC` / 窗口外点击关闭

成功时不弹任何东西,不打扰用户. 成功就是静默的.

### 常见问题(踩坑指南)

| 现象 | 原因 | 修法 |
|------|------|------|
| `exit 127` 或 `No such file or directory` | 路径不对(普通模式只看 `command` 字段,不会 shell 展开 `~` 或 `$HOME`) | 普通模式用绝对路径;或加 `"shell": true` 让 sh 展开 `~` |
| `Permission denied` | 脚本没 `+x` 权限 | `chmod +x script.sh`;或者用 `sh -c` shell 模式(sh 只要求文件可读,不需要可执行) |
| 命令在终端能跑,在 Configen 里不跑 | 环境变量 / PATH 差异(进程组可能不一样) | 用绝对路径;shell 模式用 `/usr/bin/env` 找命令;检查 log 文件里的 stderr |
| `~` 没展开 | 普通模式不展开 `~`,只有 shell 才展开 | 加 `"shell": true`;或用 `args: ["$HOME/..."]`(OS 展开) |
| `>` 没重定向 | 普通模式 `>` 是普通字符串 | 加 `"shell": true` |
| 窗口太小 toast 超出屏幕 | (已修) 改用 horizontal_wrapped 自动换行 | 升级到最新版本 |
| 错误一闪而过没看到 | (已修) 错误 toast 现在 persistent,带 X 按钮 | 升级到最新版本 |
| 看不到完整 stderr | 红色 toast 只显示前 120 字符 | 点状态栏红点 → Open log 看完整 log |

### 安全注意

- `post_save` 是 schema 里的固定声明,**不是用户输入**. 你在 schema 里写什么,Configen 就跑什么,不会注入用户输入
- 但因为 shell 模式会用 sh 解释整条命令字符串,如果你在 command 里用类似 `"$INPUT"` 这种变量,**要自己用引号包好**(如 `"$INPUT"`)防止 word splitting
- 不建议在 `command` 里直接拼用户编辑的 value;如果一定要传,优先用普通模式 + `args` 数组,这样即使 value 含空格 / 引号 / shell 元字符也不会被错误解析

### 日志位置

- 日志根目录: `$HOME/.configen/logs/post_save/`(macOS / Linux / Windows 统一)
- 文件名格式: `<unix 时间戳(秒)>_<命令名(ASCII 化,最多 40 字符)>.log`
- 不会自动清理;觉得多了手动 `rm ~/.configen/logs/post_save/*.log` 即可
- 写日志失败不会影响主流程(最多在 stderr 看到一行 info 日志)

---

## 启动行为

1. 加载 schema,读取 `output.path` 作为默认输出路径
2. 立即写入一次(创建文件 + 应用 schema 中的 default 值)
3. 打开窗口,显示配置项
4. 控件变化:
   - **auto** 模式 → 150ms(`auto_save_interval_ms`)debounce 后自动写盘
   - **manual** 模式 → 状态栏显示 "unsaved changes";点 Apply(菜单 / 状态栏按钮)才写盘
5. 外部编辑 `schema.json` → 5s 内自动重载 UI
6. 点 `open` → rfd 文件对话框选新路径 → 立即写一次到新路径

## 错误处理

- schema 找不到 → 回退内置默认,控制台打印原因(首次运行正常路径,**不**弹窗)
- schema 解析/读取失败 → 回退内置默认 + **弹窗提示**(含错误详情和文件路径,点 OK 关闭,不影响使用)
- 非法项 → 跳过 + stderr 警告
- 自动保存失败 → toast 红色提示 + **不**清 dirty(下次 debounce 后自动重试)+ 控制台打印 anyhow 错误链

## 打包成 macOS APP

提供两条构建路径,**推荐用 universal(双架构)做正式发布**:

### 单架构(host arch,最快,开发用)

```bash
make app         # cargo bundle --release → 单 arch .app(host arch)
make run-app     # 构建 + 启动 .app
open target/release/bundle/osx/Configen.app
```

输出位置(cargo-bundle 默认):
- `target/release/bundle/osx/Configen.app`(约 7.9 MB,arm64 only)
- `target/release/bundle/dmg/Configen.dmg`(约 2.0 MB,压缩后)

只构建当前 host 架构;本机是 M 系列 → 出 arm64 only .app,**Intel Mac 上无法运行**.

### 按架构灵活构建

每个架构都支持独立打包 `.app` 或 `.dmg`;universal = 两个架构合一个胖二进制.**推荐发布走 `make release-universal`(或简写 `make release`)**.

| `make` 目标 | 产物 | 输出位置 |
|---|---|---|
| `make app-arm64` | arm64-only `.app` | `target/aarch64-apple-darwin/bundle/osx/Configen.app` |
| `make dmg-arm64` | arm64-only `.dmg` | `target/aarch64-apple-darwin/bundle/dmg/Configen.dmg` |
| `make app-x86_64` | x86_64-only `.app` | `target/x86_64-apple-darwin/bundle/osx/Configen.app` |
| `make dmg-x86_64` | x86_64-only `.dmg` | `target/x86_64-apple-darwin/bundle/dmg/Configen.dmg` |
| `make app-universal` | 胖二进制 `.app`(两种 Mac 都原生跑) | `target/universal/bundle/osx/Configen.app` |
| `make dmg-universal` | 胖二进制 `.dmg`(通用安装器) | `target/universal/bundle/dmg/Configen.dmg` |
| `make build-universal` | 只合成胖二进制(不打包) | `target/Configen-universal` |
| `make release-arm64` | 一键:arm64 .app + .dmg | (上面两路径) |
| `make release-x86_64` | 一键:x86_64 .app + .dmg | (上面两路径) |
| `make release-universal` | 一键:universal .app + .dmg(**默认 release**) | (上面两路径) |
| `make release` | = `make release-universal` | (同上) |
| `make clean-arm64` / `clean-x86_64` / `clean-universal` / `clean-cross` | 清对应架构产物 | -- |

**用法示例:**

```bash
# 只给 Intel Mac 发布:
make release-x86_64
# → 产出 target/x86_64-apple-darwin/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 只给 M 系列发布:
make release-arm64
# → 产出 target/aarch64-apple-darwin/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 同时给两种 Mac 发布(一个 .app + 一个 .dmg 都支持):
make release
# → 产出 target/universal/bundle/{osx/Configen.app, dmg/Configen.dmg}

# 顺手本地试跑:
make run-arm64        # 仅本机 M 系列用
make run-x86_64       # 在 M 系列上用 Rosetta 跑(验证 .app 在 Intel Mac 上也能起)
make run-universal    # 通用起
```

**universal 选择建议**:

| 场景 | 推荐 |
|---|---|
| 本机 / 私用 | `release-universal`(一个 .app 跨所有 Mac) |
| 公开网盘分发 | `release-universal`(一个 .dmg 覆盖所有 Mac) |
| 只在自己 M 系列 Mac 跑 | `release-arm64`(体积小 ~3.8 MB .dmg) |
| 只在自己 Intel Mac 跑 | `release-x86_64`(体积小 ~4.3 MB .dmg) |
| App Store / Developer ID 正式分发 | 在 `universal` 上加 Developer ID 签名(后续 TODO) |

**前提**:rustup 已装两个 target std(用户本机已 OK):

```bash
rustup target list --installed    # 应能看到 aarch64-apple-darwin 和 x86_64-apple-darwin
```

没装的话:

```bash
rustup target add aarch64-apple-darwin
rustup target add x86_64-apple-darwin
```

跑 `make build-x86_64` 时会提示 missing linker;本项目无 C 依赖(eframe / egui / serde / font-kit / rfd / time 等都是纯 Rust + 系统 framework 自动绑定),跨编译 ≈45s～1m20s(首次),增量编译几秒.其它无 C 依赖的 Rust 项目同理.

### 为什么不用 cargo-bundle 出 universal?

[cargo-bundle](https://github.com/burrowers/cargo-bundle) 没有 first-class 双架构支持,只能为 host arch 出单 .app.本项目用 `lipo` 合成胖二进制 + 手动拼 .app 结构(`scripts/write_info_plist.py` 从环境变量读 metadata,python 的 plistlib 出**保证合法**的 XML plist),**不依赖 cargo-bundle**.

构造完成会自动 `codesign --force --deep --sign -` 做 **ad-hoc 签名**(Apple Silicon 上无障碍启动必备),个人/本机/小范围分发够用;要正式分发到别处再加 Developer ID 签名.

`Cargo.toml` 里已配 `[profile.release]` 体积优化(codegen-units=1 + lto=thin + opt-level=s + panic=abort + strip=symbols)和 `[package.metadata.bundle]`(macOS .app 元数据).

## 项目结构

```
src/
├─ main.rs    # eframe::run_native 入口
├─ app.rs     # ConfigApp + eframe::App(auto/manual 保存 + open 按钮 + 撤销/重做 + 状态栏 + schema 自动重载 + 快捷键帮助)
├─ schema.rs  # ConfigSchema / ConfigItem / ConfigType / WindowConfig / OutputConfig + 校验 + 默认 schema
├─ state.rs   # AppState(HashMap<String, Value>) + UndoStack
├─ io.rs      # load_schema / write_output / read_mtime / reveal_in_file_manager
├─ fonts.rs   # STHeiti Medium.ttc 快速路径(macOS)+ font-kit fallback
└─ ui.rs      # 控件渲染分发 + 右键重置菜单

tests/         # 集成测试(29 schema + 13 state + 9 io + 14 fonts = 65 个)
scripts/
└─ write_info_plist.py   # 给 universal .app 生成 Info.plist(Makefile 调用)
```

## 示例

仓库自带 `schema.example.json`:

```bash
cp schema.example.json schema.json
cargo run --release
# 启动后立即在当前目录看到 config.json
```

## 架构(简化)

```mermaid
flowchart TB
    A[main.rs] -->|load| B[ConfigApp::new]
    B -->|load_schema| C[io::load_schema]
    C -->|4级回退| D[schema.json]
    C -->|失败| E[default_schema]
    B -->|spawn| F[CjkFontLoader 后台]
    F -->|9.5ms warm| G[STHeiti fast path]
    B -->|State| H[AppState + UndoStack]
    
    A -->|run_native| I[eframe loop]
    I -->|update 每帧| J[中央面板]
    J -->|menu| K[File/Edit/View]
    J -->|status bar| L[模式+状态+时间]
    J -->|config items| M[render_item]
    M -->|boolean/enum/number/integer/string| N[widget]
    N -->|change| H
    H -->|set_with_undo| H
    I -->|150ms debounce| O[io::write_output]
    I -->|5s check| P[schema mtime]
    P -->|变了| C
```
