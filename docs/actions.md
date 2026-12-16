# Configen Action 参考

本文是「执行外部命令」的**唯一**参考文档.三种触发时机 —— 字段按钮点击 / 保存后 / 加载后 ——
收敛在同一张 `[actions.<name>]` 表上:

```toml
[actions.sync]                    # 一条名叫 sync 的 action
trigger = "save"                  # click(默认)/ save / load

timeout_ms = 30000                # 每条命令的默认超时,范围 1..=600000
stop_on_error = false             # 失败后是否停止后续命令
parallel = false                  # 批内并行;与 serial 命令互斥(serial 优先)
cwd = "${output_dir}"             # 工作目录,支持占位符与 ~/...
stdin = "y\n"                     # 写入子进程 stdin 的内容(写完即关闭)

[actions.sync.env]                # 注入子进程的环境变量(叠加在父进程环境之上)
TARGET = "prod"

[actions.sync.when]               # 整批的执行条件,不满足则整条跳过
file_exists = "${output_path}"

[actions.sync.retry]              # 默认重试策略
attempts = 3                      # 总尝试次数(含首次);1 = 不重试,上限 10
delay_ms = 100                    # 基准等待间隔,上限 60000
backoff = "exponential"           # none(默认)/ linear / exponential

[actions.sync.blocking]           # 执行期间禁用整个界面(仅 save 触发)
text = "正在同步配置…"

[[actions.sync.commands]]         # 命令列表,按数组顺序执行
command = "rsync"
args = ["-a", "${output_path}", "nas:/backup/"]
serial = true                     # 该命令的多次触发串行执行
timeout_ms = 1500                 # 单条覆盖整批

[[actions.sync.commands]]
command = "echo done"
shell = true
```

表名(如 `sync`)是这条 action 的**稳定名字**,用作日志与错误历史里的来源标签 `action:sync`.

> **旧写法**:[`[[configs.actions]]`](#configsactions-字段命令按钮) 与 [`[post_save]`](#post_save-保存后钩子)
> 是同一套机制的别名 —— 三种写法都归一到同一个注册表,运行时只有一条执行路径,因此超时 /
> 串行 / 阻塞语义完全一致.迁移对照见 [旧写法迁移](#12-旧写法迁移).

---

## 1. 触发时机(`trigger`)

| 值 | 何时执行 | 必填字段 |
|---|---|---|
| `"click"`(默认) | 字段旁的按钮被点击 | `item`(挂在哪个字段)+ `label`(按钮文字) |
| `"save"` | output 写盘成功后 | 无 |
| `"load"` | schema 加载 / 会话启动后一次 | 无 |

`click` 与 `save` 可以混用:同一份 schema 既挂按钮又配保存钩子时,注册表里是两条独立 action,
各自带独立 origin 标签,日志和错误历史可分别追溯.

`trigger = "load"` 在 schema 就位后跑一次:启动加载(有 manifest 与 legacy 两条路径)和外部改动
触发的 schema 重载,各派发一遍.输出路径此刻可能尚未确定(legacy 模式无 `output` 段),
`${output_*}` 系列占位符解析为空串而不是报错.

### `save` 在哪些时刻触发

- auto 模式完成 debounce 写盘.
- manual 模式点击 Apply 或按 `Cmd/Ctrl+Enter`.
- 启动时需要同步 output.

没有 output 路径 / 写盘失败 / action 未启用 / commands 为空,都不会执行命令.

## 2. action 字段

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `trigger` | string | `"click"` | 触发时机,见上表.⚠️ **拼错是硬错误**:`trigger` / `backoff` 这类枚举字段只认字面量,写错会让**整份 schema 解析失败**并回退到内置默认 schema(弹 Parse 告警),不是静默回退 |
| `label` | string | 无 | 展示名;`click` 必填(即按钮文字),trim 后为空则整条丢弃 |
| `item` | string | 无 | `click` 必填:按钮挂在哪个字段的 key 上 |
| `enabled` | boolean | `true` | `false` 时整条丢弃(与 `[post_save] enabled = false` 对齐) |
| `confirm` | boolean | `false` | 执行前弹模态二次确认(仅 `click`) |
| `confirm_message` | string | `确认要执行: <label> 吗?` | 确认弹窗文案;建议说明**后果**而非重复提问 |
| `commands` | array | 必填 | 命令列表;空 `command` 的项在 parse 阶段被丢弃,全部为空则整条丢弃 |
| `timeout_ms` | integer | `30000` | 每条命令的默认超时,范围 `1..=600000`,越界静默回退默认 |
| `stop_on_error` | boolean | `false` | 某条失败后是否停止执行后续命令 |
| `parallel` | boolean | `false` | 批内并行;任一条命令 `serial = true` 时本字段被强制回 `false` |
| `cwd` | string | Configen 进程 cwd | 工作目录,支持占位符与 `~/...` |
| `stdin` | string | 无 | 写入子进程 stdin 的内容(写完即关闭);`None` 时不重定向 |
| `env` | table | `{}` | 注入的环境变量,值支持占位符 |
| `when` | table | 无 | 执行条件,见 [执行条件](#5-执行条件when) |
| `retry` | table | 不重试 | 默认重试策略,可被单条命令覆盖 |
| `blocking` | table | 无 | **存在即锁定界面**(仅 `save` 触发),见 [阻塞执行](#7-阻塞执行blocking) |
| `pending_text` | string | `正在执行: <label>` | 触发瞬间 toast 文案 |
| `pending_background` | string | `#82B4E6`(浅蓝) | 触发瞬间 toast 背景色 |
| `success_text` | string | `已完成: <label>` | 全部成功后的 toast 文案(仅 `click`) |
| `success_background` | string | `#4FA85F`(绿色) | 全部成功后 toast 背景色(仅 `click`) |
| `size` / `color` / `background` | number / string / string | 无 | 按钮外观(仅 `click`):字号(pt)/ 文字色 / 填充色,hex 或命名色 |

> 按钮的**水平位置**是字段级属性 [`actions_align`](./style-guide.md#29-actions-按钮位置actions_align),
> 不是 action 级:egui 的一行布局没法让同一字段上的按钮各自左右分开.同一字段上 DSL 按钮之间
> 按表名字典序排列,旧 `[[configs.actions]]` 按钮先占位.

## 3. 命令字段(`commands[]`)

| 字段 | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `command` | string | 必填 | 可执行文件路径,或 `shell = true` 时交给 shell 的整串 |
| `args` | array | `[]` | 直接执行模式的参数列表;`shell = true` 时被忽略 |
| `shell` | boolean | `false` | `true` 时整串交给 `/bin/sh -c`(Windows:`cmd /C`) |
| `serial` | boolean | `false` | `true` 时该命令的多次触发串行执行,见 [串行执行](#6-串行执行serial) |
| `timeout_ms` | integer | 继承整批 | 单条超时覆盖,优先级:**单条 → 整批 → `30000`** |
| `when` | table | 无条件 | 单条执行条件,不满足则跳过这一条(其余照跑) |
| `retry` | table | 继承整批 | 单条重试覆盖,优先级:**单条 → 整批 → 不重试** |

## 4. 直接执行模式与 Shell 模式

### 直接执行模式(`shell` 缺失或 `false`)

`command` 是可执行文件名 / 路径,`args` 中每个元素都是一个独立参数:

```json
{
  "command": "echo",
  "args": ["config saved to ${output_path}"]
}
```

该模式**不解析** `>` / `|` / `&&` / `~` / glob 等 shell 语法 —— 不经过 shell 才能保留明确的参数边界,
适合脚本路径和普通 CLI 调用.下面这段**不会**重定向,因为 `> ~/Desktop/result.log` 只是 echo 的
第二个普通参数:

```json
{
  "command": "echo",
  "args": [
    "config saved to ${output_path}",
    "> ~/Desktop/result.log"
  ]
}
```

### Shell 模式(`shell: true`)

整个 `command` 字符串交给平台 shell:

- Unix / macOS:`/bin/sh -c`.
- Windows:`cmd /C`.

```json
{
  "command": "echo config saved to '${output_path}' > ~/Desktop/result.log",
  "shell": true
}
```

支持重定向 / 管道 / 条件执行 / `~` 展开和 glob.`args` 在 shell 模式下被忽略.路径可能包含空格时,
应在 command 字符串中正确引用 `${output_path}`.

## 5. 执行条件(`when`)

`when` 描述的是**触发那一刻的界面 / 进程状态**,在 UI 线程上求值(不是命令跑起来时才判断),
语义与 [`show_when`](./style-guide.md#33-条件字段显示show_when) 对齐.不满足时整条 action 或
单条命令**跳过**,`click` 触发会弹一次 `条件不满足,未执行: <label>` 的提示.

顶层多个字段之间是 **AND**;需要 OR 用 `any`,取反用 `not`:

```toml
[actions.deploy.when]
file_exists = "${output_path}"                  # 输出文件已存在
env_set = "DEPLOY_KEY"                          # 环境变量已设置且非空
state = { key = "enable_deploy", equals = true } # 与 show_when 完全同语法
env_equals = { key = "CONFIGEN_ENV", value = "prod" }

[actions.deploy.when.any]                       # 任一子条件成立
# ...
```

| 子条件 | 类型 | 说明 |
|---|---|---|
| `state` | table | 字段条件,语法与 `show_when` 一致 |
| `file_exists` / `file_missing` | string | 该路径存在 / 不存在(文件或目录),支持占位符 |
| `env_set` | string | 该环境变量存在且非空 |
| `env_equals` | `{ key, value }` | 该环境变量精确等于指定值(不做 trim / 大小写归一) |
| `all` / `any` / `not` | array / object | 全部成立 / 任一成立 / 取反;可嵌套 |

## 6. 串行执行(`serial`)

`commands[].serial: true` 时,该命令的所有触发(自动保存 / 手动 Apply / 按钮点击)通过共享后台
worker **按顺序串行执行**,保证同一时刻只有一个该命令的实例在运行;默认 `false`(并发执行,
历史行为).

适用场景是并发执行会与自身竞争的命令,例如 `rsync` 同步同一文件 —— 快速切换配置时并发多个
rsync 会让远端拿到不一致的快照:

```json
{
  "command": "/Users/me/scripts/sync-to-remote.sh",
  "shell": true,
  "serial": true
}
```

同一 `command` 字符串的所有 `serial: true` 命令共享一个 worker(跨 `post_save.commands` 与
`actions[].commands` 都算).列表里其他 `serial: false` 命令仍按 fire-and-forget 并发执行.

## 7. 阻塞执行(`blocking`)

`[actions.<name>.blocking]` **存在即生效**:该 action 执行期间整个界面(菜单栏 / 表单控件)被禁用
并显示居中提示,直到所有命令跑完(成功或失败)才解锁.仅 `save` 触发有此概念;异步 `click`
按钮不锁界面.

```toml
[actions.sync.blocking]
text = "正在同步配置…"      # 缺省 "正在执行保存后命令…"
background = "#1E1E2E"     # 缺省无背景
color = "#CDD6F4"          # 缺省主题前景色
size = 18                  # 缺省主题字号(px)
```

命令仍在后台线程执行(不卡死事件循环),`blocking` 只控制界面是否锁定,与 `commands[].serial`
正交,两者可组合.命令执行完毕(成功或失败)都会自动解锁,失败时照常展示错误 toast.

## 8. 占位符

`${...}` 在**触发那一刻**替换一次.替换范围:直接执行模式只替换 `args`,shell 模式只替换
`command` 整串;此外 `cwd` / `env` 的值 / `stdin` / `when` 里的路径与环境变量名同样会替换.

| 占位符 | 含义 |
|---|---|
| `${output_path}` | output 文件的绝对路径 |
| `${output_dir}` | output 文件所在目录 |
| `${output_file}` | output 文件名(带扩展名) |
| `${output_stem}` | output 文件名(不含扩展名) |
| `${output_ext}` | output 扩展名(带前导点,如 `.json`);无扩展名时为空串 |
| `${manifest_title}` | manifest 顶层 `title`;缺省回退到 schema 的 `title` |
| `${schema_title}` | schema 的 `title` |
| `${action_name}` | 本条 action 的表名(如 `sync`) |
| `${item_key}` | 触发字段的 key(仅 `click`) |
| `${item_label}` | 触发字段的 label(仅 `click`) |
| `${item_value}` | 触发字段的当前值(仅 `click`;字符串不加引号,数组 / 对象为紧凑 JSON) |

规则:

- **大小写不敏感**:`${OUTPUT_PATH}` 与 `${output_path}` 等价.
- 只认完整 `${ident}`(`ident` = `[A-Za-z_][A-Za-z0-9_]*`),所以 `${1}` / `${@}` 这类 **shell 位置参数原样保留**.
- **未识别**的 ident 原样保留(不报错、不置空),`awk '{print ${1}}'` 这类合法 shell 片段不会被误伤.
- **已识别但没有值**的 token 替换为空串 —— "此时确实没有值"与"名字拼错"语义不同.
- 单次线性扫描,替换结果里恰好含 `${...}` 不会被二次替换.

> 用户可控内容(schema 里的字段值经 `${item_value}` 进入命令)在 shell 模式下必须自行正确引用,
> 见 [安全建议](#10-信任边界与安全建议).Configen 不对占位符做转义 —— 由 schema 作者控制.

## 9. 校验与丢弃规则

以下情况会在 parse 阶段**静默丢弃整条 action**(只写 `info!` 日志,不弹告警,不影响同一份
schema 里的其他 action):

- `enabled = false`.
- `command` trim 后为空的命令(逐条丢弃);全部命令都被丢弃时整条丢弃.
- `trigger = "click"` 但缺 `label`(trim 后为空).
- `trigger = "click"` 但缺 `item`,或 `item` 指向的字段不存在.

`timeout_ms` / `retry` 的越界值静默回退默认;`parallel = true` 与 `serial` 命令同时出现时
`parallel` 被强制回 `false`(以 `serial` 为准,保证"同一命令同一时刻只有一个实例").

`configen validate` 在这两类行为之上多报两条 **error**(带位置):`command` 是空串、
`command` 含 `NUL(\0)` —— 前者启动后静默消失,后者要等到 spawn 才化作一条与真因无关的
「启动 …失败」.命令串没有长度上限:限值没有语义锚点,交由 shell 自己判断.

注意区分两类错误:上面这些是**宽容回退**(丢一条 / 回默认值);而**枚举字面量写错**(`trigger`
的非枚举值、`backoff` 的非枚举值)是**硬错误** —— 整份 schema 解析失败,应用回退到内置默认
schema 并在启动时弹 Parse 告警.

## 10. 信任边界与安全建议

- **隐式发现的 schema / manifest 默认不执行 `load` / `save` action**.cwd 是第二级查找位置;
  在不可信仓库里直接运行 `configen`,不会因为仓库里放了 `configen.json` 就自动执行命令.
  用户点击按钮的 `click` action 仍可运行(点击本身就是一次明确动作).
- 显式给 `--schema <path>` / `edit --schema` / `-m <manifest>` 时视为信任该来源;
  `--trust-actions` 可显式信任所有隐式发现的 schema,`CONFIGEN_TRUST_ACTIONS=1` 与它等价
  (适合打包后的 `.app` / 非交互入口);`--no-actions`(或 `CONFIGEN_NO_ACTIONS=1`)
  全局禁用所有 action(包括 click),优先级高于信任开关.
- `confirm` 只对 `click` 生效;`load` / `save` 是自动触发,不弹确认框,因此信任开关是它们
  唯一的前置门.确认框会显示展开后的 argv / shell(secret 已打码).
- 普通 CLI 优先使用直接执行模式;只有需要 shell 语法时才用 `shell: true`.shell 模式中的
  用户可控内容必须正确引用,避免命令注入.
- action 日志、成功/失败摘要和确认预览都会把该 action 用到的 secret 字段值替换成
  `******`;命令本身仍拿到真实值.不要把 secret 直接拼进命令之外的日志文本.
- 脚本路径建议使用绝对路径,避免 GUI 启动环境中的 PATH 差异.

## 11. 错误和日志

三种触发共用同一套反馈通道.命令失败时:

1. 界面底部显示常驻红色 toast(需手动关闭),窄窗口会自动换行.
2. 状态栏右侧显示红色错误入口和累计数量.
3. 点击错误入口可查看最近 50 条失败命令的完整 stderr / stdout.
4. 点击 `Open log` 可在文件管理器中定位对应日志.
5. toast 和错误窗口都支持 `X` 或 `ESC` 关闭.

每条记录都带来源标签:统一表写 `action:<name>`(如 `action:sync`),旧 `[post_save]` 写作 `post_save`
逐字保持(历史日志的标签不变).

按钮点击后的完整生命周期(每段 toast 都可用 `pending_text` / `pending_background` /
`success_text` / `success_background` 自定义):

| 阶段 | 表现 | 默认背景色 |
|---|---|---|
| 点击瞬间 | Info toast,3s 自动消失 | `#82B4E6`(浅蓝) |
| 全部成功 | Success toast,3s 自动消失 | `#4FA85F`(绿色) |
| 任一失败 | 红色 persistent toast | 复用已有错误 toast |

日志目录:

```text
~/.configen/logs/post_save/                 (macOS / Linux)
%USERPROFILE%\.configen\logs\post_save\     (Windows)
```

每个日志包含时间 / command / 退出码 / stderr 和 stdout.如果进程无法启动或超时,退出码显示为
空并在 stderr 中记录原因.

日志文件名是 `<本地日期>_<时分秒>_<命令>_<结果>.log`,例如
`2026-10-15_143012_upload.sh_fail.log` —— 日期时间直接可读,命令只留 basename
(路径前缀是名字里最不可读的一段),`_ok` / `_fail` 一眼分辨成功与失败.
同一秒里同名命令撞车时追加 `-2`、`-3`,后写的不覆盖先写的.

> 默认只在**失败**时留日志.**成功也留记录**要显式开
> `manifest.log.post_save.log_on_success = true`(见 [manifest 文档](manifest.md#6-log--日志落盘)):
> 开了之后每条成功的命令也在同一目录留一份 `_ok` 记录,并占用同一个 200 份上限.
> 无论开不开,成功都不会弹 toast、也不会进错误列表 —— 那一路始终是静默的.

> **保留最新 200 份**,每写一份日志就按修改时间清掉更旧的 —— 失败是会反复发生的(断网、
> 凭据过期、目标主机没起来),一次自动保存就能写一份.只删这个程序自己写出的文件
> (`<日期>_<时分秒>_<命令>_<ok|fail>.log`,以及改名前的 `<unix秒>_<命令>.log`),
> 同目录下别的东西不动.清理动作会写进日志.
> 想全清仍然可以 `rm -rf ~/.configen/logs/post_save/*.log`.
> Windows 上路径分隔符与上述示例一致,日志大小按 stderr / stdout 实际长度累加.

---

## 12. 旧写法迁移

两种旧写法仍然**完全兼容**,可以和新写法混用.它们 parse 之后归一到同一张注册表,所以不存在
"旧写法能力更弱"的问题 —— 只差在写法.

### `configs[].actions` (字段命令按钮)

在每个字段控件的右侧追加可点击的命令按钮,等价于 [`[actions.<name>] trigger = "click"`](#1-触发时机trigger)
加 `item`:

```json
{
  "key": "product_config",
  "label": "成品料号上传信息:",
  "type": "string_enum",
  "default": "819G-A928-K271",
  "options": ["819G-A928-K271", "819G-A928-K371"],
  "actions": [
    {
      "label": "上传",
      "size": 16.0,
      "color": "#0066CC",
      "background": "#E6F2FF",
      "timeout_ms": 15000,
      "commands": [
        {
          "command": "~/Library/Application Support/Configen/upload_product_config.sh",
          "shell": true
        }
      ]
    }
  ]
}
```

字段名与 `[actions.<name>]` 的同名字段含义一致:`label` / `size` / `color` / `background` /
`pending_text` / `pending_background` / `success_text` / `success_background` / `timeout_ms` /
`stop_on_error` / `commands`.它没有 `enabled`(点击本身就是触发器),也没有 `env` / `cwd` /
`stdin` / `when` / `retry` / `serial` / `blocking` —— 需要这些能力请改写统一表.

校验规则:空 `label` / 空 `commands` 的按钮会被静默丢弃,不影响其他按钮或整个 item;全部按钮
非法时 `actions` 等同未配置,UI 不渲染按钮.

> 点击按钮触发的"先保存"会顺带执行 `save` 触发的 action(若有),所以一次点击可能同时跑出
> "保存后钩子"和"按钮命令"两组后台任务.二者各自带独立 origin 标签,日志和错误历史可分别追溯.

### `[post_save]` (保存后钩子)

等价于 [`[actions.<name>] trigger = "save"`](#1-触发时机trigger),旧写法固定使用 `post_save`
这个名字:

```json
{
  "post_save": {
    "enabled": true,
    "timeout_ms": 30000,
    "stop_on_error": true,
    "commands": [
      {
        "command": "/Users/me/scripts/reload.sh",
        "args": ["--config", "${output_path}"]
      },
      {
        "command": "printf '%s\\n' 'saved ${output_path}' >> ~/.configen/save-history.log",
        "shell": true
      }
    ]
  }
}
```

字段对照 —— 大部分同名同义,只有 `blocking` 一族换了形状:

| `[post_save]` | `[actions.<name>]` | 说明 |
|---|---|---|
| `enabled` | `enabled` | 同名同义(旧写法默认 `false`,新写法默认 `true`) |
| `timeout_ms` | `timeout_ms` | 同名同义 |
| `stop_on_error` | `stop_on_error` | 同名同义 |
| `commands` | `commands` | 同名同义 |
| `blocking`(bool) | `blocking`(table) | 旧写法是开关,新写法**存在即生效** |
| `blocking_text` | `blocking.text` | 提示文案 |
| `blocking_background` | `blocking.background` | 提示背景色 |
| `blocking_color` | `blocking.color` | 提示文字颜色 |
| `blocking_size` | `blocking.size` | 提示字号(px) |

`enabled: false` / 空 commands / 所有 command 为空时,post_save 不执行.`timeout_ms` 为 `0` /
缺失或超过上限时使用 `30000`.

新写法也可以直接叫 `post_save`.两者同名时**显式写的新写法优先**,旧 `[post_save]` 块被忽略
(启动日志里会记一条),避免旧块的默认值悄悄盖掉新写法的命令 / 反馈 / blocking 配置.
