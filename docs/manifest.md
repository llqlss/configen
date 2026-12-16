# Configen 多 Schema 管理(manifest 模式)

Configen 可以在同一个实例里管理多份配置文件:写一份 `manifest.json` 注册它们,
左侧栏就会列出所有 schema,点击即可切换.

- 不知道 manifest 该放哪:见 [启动查找顺序](#8-启动查找顺序).
- 想确认写对了:`configen validate ~/configen/manifest.toml`,见 [用 `validate` 检查 manifest](#7-用-validate-检查-manifest).
- 想直接抄一份:见 [`examples/manifest.example.json`](../examples/manifest.example.json) 与
  [`examples/manifest.example.toml`](../examples/manifest.example.toml).

---

## 1. 最小可用的 manifest

```json
{
  "version": 1,
  "schemas": [
    {
      "id": "configen-main",
      "name": "Configen 主配置",
      "path": "~/Library/Application Support/Configen/schema.json"
    },
    {
      "id": "configen-quick",
      "name": "Configen 快速开关",
      "path": "~/Library/Application Support/Configen/quick_toggle.json"
    }
  ],
  "lock_edits": false
}
```

JSON 与 TOML 两种写法都支持,且**完全等价** —— 仓库里两份示例由测试守着这一点.

## 2. 顶层字段

| 字段 | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| `version` | `u32` | `1` | manifest 文件格式版本,与代码内 `MANIFEST_VERSION` 不一致时启动拒绝 |
| `schemas` | `Vec<ManifestEntry>` | `[]` | 所有声明的 schema,顺序即 UI 列表顺序 |
| `lock_edits` | `bool` | `false` | 是否锁定 manifest 编辑.见 [lock_edits](#4-lock_edits--锁定-manifest-编辑) |
| `title` | `string` | (无) | 工作区标题,所有 session 共用.优先级高于 schema.title,见下文 |
| `theme` | `"light"` / `"dark"` / `"night"` | (无) | 全局 UI 主题,所有 session 共用.深色白名单为 `"dark"` / `"night"`,其他字符串一律浅色.优先级高于 schema.theme |
| `repaint_interval_ms` | `u64` | (无) | 全局固定重绘心跳(毫秒),所有 session 共用.优先级高于 schema.repaint_interval_ms |
| `font` | `object` | (无) | 工作区级字体覆盖,结构与 schema 的 `font` 相同(见 [全局字体配置](./style-guide.md#40-全局字体配置font)).优先级高于 schema.font |
| `ui` | `object` | (无) | 工作区级 UI 覆盖,结构与 schema 的 `ui` 相同(见 [schema 的 `ui`](./schema.md#11-ui)).优先级高于 schema.ui.**界面语言 `language` 只在这里生效** —— 见下文 |
| `log` | `object` | (无) | 日志配置(系统日志 + post_save 日志).见 [`log` — 日志落盘](#6-log--日志落盘) |

## 3. `schemas[]` 条目字段

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | `string` | 稳定标识,tab / session 的键.**与文件路径解耦** —— 移动 schema 文件只需改 `path`.软件内 `+` 新增时自动生成(`<名称清洗后>-<路径哈希前 8 位>`,重名追加 `-2`);手写时**原样使用**,不做字符清洗 |
| `name` | `string` | 侧边栏与 tab 的显示名 |
| `path` | `string` | schema 文件路径.`~` 会展开;**相对路径按 manifest 所在目录解析**,与启动时的 CWD 无关 |

> **重复 `id`**:加载时会把后出现的重命名成 `id-2` / `id-3` … 并弹窗告知.
> 不改名的话侧边栏两个条目都列得出来,但后一个永远打不开 —— session 按 `id` 索引,
> 点击只会命中最先出现的那个,两行还会一起高亮.改名结果在下次写回 manifest 时落盘.

## 4. `lock_edits` — 锁定 manifest 编辑

把 `"lock_edits": true` 加到 manifest 顶层会让 Configen 在软件内隐藏所有会**修改 manifest
文件本身**的入口:

- 侧边栏右上 `+` 按钮 → 直接隐藏(不留占位)
- 侧边栏右键菜单"从 manifest 移除" → 直接隐藏(连同前面的分隔符一起)

> manifest 的修改只能通过侧边栏的 `+` 按钮 / 右键"移除"在软件内进行;
> File 菜单不再提供该入口.

如果用户绕过 UI 直接编辑 `manifest.json`,Configen 会在下次启动时按 lock_edits 字段重新加载.

仍然**允许**的操作:

- 切换 / 激活 / 关闭 tab(运行时状态,不属于 manifest 内容)
- 重载 schema(只是重读磁盘上的 schema.json 文件,manifest 不变)
- 修改并保存任何 schema 字段(每个 session 独立写自己的 output.json)

适用场景:运维同学把 manifest 作为"金科玉律"通过 Git / Ansible 推送到多台机器,普通用户
不应该能从 UI 改坏它.默认 `false` → 老用户行为完全不变.

## 5. 工作区全局覆盖

`title` / `theme` / `repaint_interval_ms` / `font` / `ui` 这五个字段在 manifest 顶层写出后,
**所有**注册到 manifest 的 schema session 都共享同一份值,不需要每个 schema.json 重复写.
优先级:**manifest > schema > default**.

```json
{
  "title": "我的工作区",
  "theme": "dark",
  "repaint_interval_ms": 1000,
  "schemas": []
}
```

- `title` — 所有 session 的窗口标题统一使用此值(`trim` 空串视为未设,自动回退)
- `theme` — `"light"` 或 `"dark"` 或 `"night"`(深色白名单),认不到的关键字视作 `"light"`
- `repaint_interval_ms` — 固定重绘心跳(毫秒),适合状态栏显示时钟 / 动画 / 轮询外部文件.范围 `[1, 3600000]`,越界值静默忽略
- `font` — 工作区级字体配置,结构与 schema 的 `font` 相同
- `ui` — 工作区级 UI 开关,结构与 schema 的 `ui` 相同
- `ui.language` — 界面语言:`"zh"`(默认)或 `"en"`,也认 `zh-CN` / `en-US` 这类带地区码的写法.
  这是 `ui` 段里**唯一只在 manifest 生效**的字段:schema 里写它不报错、不起作用,
  `validate` 会点名(菜单栏是全局的,跟着某个 schema 换语言会让它随 tab 跳).
  判定只在**启动时**做一次,规则是「manifest 里这个值**变了**就听 manifest,没变就听
  用户上次在菜单栏选的那个」—— 于是作者改配置,下次启动就能看到;而平时也不会被它
  反复拽回去.
  见 [schema 文档里的说明](./schema.md#11-ui)

> 上面三条"认不到就回落"的规则意味着**拼错等于没写**,而且盖住所有 schema 自己的值 ——
> `theme = "Dark"` 不报错、不生效、还让所有 schema 的 `theme` 一起作废;
> `language = "jp"` 同理(回落到中文).
> `configen validate` 会把这几个字段点名(见 [用 `validate` 检查 manifest](#7-用-validate-检查-manifest)).

其中 `theme` / `font` / `ui` 三个**整段接管**:manifest 里写了就以它为准,各 session
的 schema 里写的那一段被整段忽略 —— 不是逐字段合并.

没有 manifest 时(legacy 单 schema 模式),依然从单 schema 顶层 `title` / `theme` /
`repaint_interval_ms` 字段读取 —— 行为字节级一致,不破坏老用户.

## 6. `log` — 日志落盘

启动 / 运行期诊断日志与 action 失败日志都由这里配置.**没写这个段就是全默认**
(系统日志不开、post_save 日志照旧开),老 manifest 不需要改动.

```jsonc
{
  "log": {
    "system": {                      // 启动/运行期诊断日志(configen.log)
      "enabled": false,              // 默认 false:落盘是 opt-in 的
      "path": "~/.configen/logs/configen.log",   // 文件,不是目录
      "max_size_kb": 1024,           // 单文件上限,超过就轮转
      "keep_archives": 3,            // 轮转归档保留份数(.1 ~ .3)
      "rotate_on_write": true        // 每次写日志时也检查大小
    },
    "post_save": {                   // action 命令失败时的证据快照
      "enabled": true,               // 默认 true:现状就是一直在写
      "dir": "~/.configen/logs/post_save",       // 目录,不是文件
      "max_size_kb": 1024,           // 单份日志的**截断**上限
      "keep_archives": 200,          // 目录里保留多少个最新文件
      "rotate_on_write": true,       // 每次写完后按 mtime 清理
      "log_on_success": false        // 成功也留一份记录(默认 false)
    }
  }
}
```

客户端有两套日志,`keep_archives` 在**两节里语义不同**,别照抄:

| | `system` | `post_save` |
| --- | --- | --- |
| 落点 | 一个**文件** | 一个**目录** |
| 触发 | 大小超限 | 每次写完后 |
| 归档方式 | 改名 `.1` ~ `.N`,旧的后移 | 按 mtime 直接删最旧的 |
| `keep_archives` | 归档**份数** | 目录里保留的**文件数** |
| `max_size_kb` | **轮换阈值**(超了换文件) | **截断上限**(超了把正文切掉,仍是同一个文件) |
| 默认 `enabled` | `false` | `true` |

字段语义:

- `enabled` — 总开关.`system` 默认关(日志是诊断附属品,opt-in);`post_save` 默认开
- `path` / `dir` — 支持 `~`.空串视为未设
- `max_size_kb` / `keep_archives` — `0` 是非法值,回退默认并记一行日志,不会阻断启动
- `rotate_on_write` — `system` 侧 `false` 表示"只在启动时检查一次大小";`true` 表示每次
  写日志前也看一眼,兜住"某个 bug 在长时间运行期间刷屏".`post_save` 侧 `false` 表示
  不自动清理、保留全部
- `log_on_success`(`post_save` 专属)— 命令**执行成功**时是否也留一份记录,默认
  `false`.失败照写,不受这个开关影响.开了之后成功记录进**同一个目录**,与失败记录
  共用 `keep_archives` 上限(200 份是成功 + 失败一起算),文件名以 `_ok` 结尾(失败是
  `_fail`),正文首行不自称 `error log`.成功**不会**因此弹 toast 或多出错误记录 ——
  UI 那一路照旧静默,这个开关只管"要不要留证据"

`--log <路径>` 覆盖 `system.path` 并强制开启,其余参数照常从 manifest 合并 ——
"把日志开到别处但保留我配的 10 MB 上限"是成立的.谁在生效由启动时那一行
`日志写入 <路径> (来源: --log / manifest.log.system)` 回答.

> **日志配置只放 manifest,不放 schema.** schema 里写 `log` 段不会被读取,
> 启动时会有一条「schema 顶层键不会被读取」的告警点名它.
> 原因是 sink 开得越早能落的日志越多:manifest 读完就能开,而 schema 解析告警
> (日志里最大的一类)正是在那之后产生的;配置放在 schema 里的话,必须等 schema
> 读完才知道开不开,那一整类诊断就全丢了.

时间戳格式:`2026-10-15 10:00:00.123+08:00`.带时区偏移是有意的 —— 取不到本地时区时
会回退 UTC,那时偏移显示为 `+00:00`,一眼看得出来,不会与本地时间的行混在一起无法分辨.
`post_save` 日志**文件名**是 `<本地日期>_<时分秒>_<命令>_<结果>.log`,例如
`2026-10-15_143012_upload.sh_fail.log`:路径里的目录前缀被去掉(只留 basename),
参数跟在后面,结果后缀 `_ok` / `_fail` 让你在目录里一眼认出哪份是失败.命令里的中文
原样保留(标点折成 `_`),所以 `printf '连接超时,稍后重试\n'` 这类命令也认得出.
改名之前写下的 `<unix秒>_<命令>.log` 仍会被保留策略认领并清理,老文件不会因此永远
留在磁盘上.
`post_save` 日志正文单份超过 `max_size_kb` 时按 UTF-8 字符边界截断,末尾仍是
`--- end ---`(方便 grep 的既有契约);`configen.log` 的行还会带线程名
(`[configen]` 主线程 / `[configen-action]` action 执行 / `[configen-writer]` 后台写盘 /
`[configen-serial-*]` 串行 worker / `[configen-reload]` schema 重载 /
`[configen-font-loader]` 字体加载),交错输出时靠它认领.

## 7. 用 `validate` 检查 manifest

```bash
configen validate ~/configen/manifest.toml || exit 1
```

`validate` 传的是 schema 还是 manifest **由文件内容决定**(顶层出现 `version` /
`schemas` / `lock_edits` 就当 manifest).检查项:

- **顶层或条目上写了不存在的键** → error.`ManifestEntry` 同样没有
  `deny_unknown_fields`,写错的键被 serde 默默丢掉:早年被删掉的 `icon` 至今留在老
  manifest 里,加载一切正常,只是那一项少个图标.报的是 `schemas[N].icon` 这种坐标.
  这类键**没有"写对了但当前不该写"这一档** —— 要么是拼错,要么是历史遗留,
  都该清掉;报 warning 的话它能在 CI 一路绿灯的情况下潜伏好几年,正是因为没人在意过它.
- **`path` 指不到文件** → error.运行时那一项会退回内置示例 schema 并弹窗,而
  `validate` 能提前说,并且**报出解析后的绝对路径** —— 相对路径按 manifest 所在目录
  解析这件事,光看文件内容是看不出来的.
- **`path` 指向的是一份 manifest**(也许是这份 manifest 自己)→ warning.
  结构上完全合法,但后果不是无所谓:启动后那一项只会得到「空 schema + 警告」.判据
  是被指文件的顶层出现非空 `schemas` —— schema 永远没有这个顶层键.
- **`version` 不是当前格式版本** → error(启动时会拒绝整个 manifest).
- **重复 `id`** → warning(启动时后出现的那个会被改名).
- **工作区级覆盖层写了不生效的值** → warning.覆盖层是 `theme` / `repaint_interval_ms` /
  `font` / `ui.language`(以及已废弃的 `ui.hide_*` 两个键),它们会盖住每个 schema 自己的
  同名设置 —— 同一个错写在这里和写在 schema 里的后果不一样:写进 schema 只影响那一份,
  写进 manifest 影响全部,而改哪一份 schema 都没用.
  - `theme` 走"认不得就当浅色"的白名单匹配,`theme = "Dark"` 这种大小写错既不报错
    也不生效.
  - 越界的 `repaint_interval_ms` 是**整条禁用**固定重绘(不是夹到边界).
  - `font` 与 schema 侧同一份判据:`default_color` 在两个主题的面板底色上都要够看,
    `path` 指不到文件要报(见上一条).
  - `ui.language` 认不出的值(`"jp"` 这类)报 warning —— 它是覆盖层里唯一一个
    非 `bool` 的 `ui` 字段,也是唯一有"值写错了"这一档的.
- **`font.default_color` 在某个主题下几乎看不见** → warning.两个主题的面板底色都查,
  因为主题可能来自另一份文件 —— 按浅色面板挑的 `#222222` 在深色面板 `#1B1B1B` 上
  只有 1.1:1.
- **`font.path` 指不到文件** → warning.运行时 `load_user_font` 只打一行日志就回落,
  屏幕上没有任何提示,用户看到的是"配了字体但没变样".**只查绝对路径** —— 相对路径
  按进程当前目录解析,而 `validate` 未必从你启动应用的目录跑.

## 8. 启动查找顺序

跟 `schema.json` 完全对称的 4 级查找:

1. `$CONFIGEN_MANIFEST` 指定的文件(最高优先级,环境变量)
2. 工作目录下的 `manifest.json`
3. 可执行文件同目录下的 `manifest.json`
4. `~/configen/manifest.json`(兜底,常驻 manifest)

未找到 → 不创建空 manifest,直接回退到旧的单 schema 4 级查找(向后兼容).

**写入语义**:写到"实际加载成功"的路径(`在哪读就在哪改`).从未加载到 manifest 时不落盘.

**怎么知道命中了哪一级**:多 schema 模式下,侧边栏标题下方常驻一行 `manifest: <路径>`,
显示的就是实际加载成功的那份(见 [UI 行为](#9-ui-行为)).四级全都没命中时不创建 manifest,
界面退化成单 schema 布局(见 [完全向后兼容](#10-完全向后兼容))—— 连侧边栏一起不出现,
看不到那一行,本身就是"一级都没命中"的信号.

## 9. UI 行为

- 侧边栏标题下方常驻一行 `manifest: <路径>`,显示这个工作区**实际**挂在哪份 manifest 上 ——
  想知道上面 4 级查找命中了哪一级,看这一行.路径过长自动截断,悬停看全文;
  **双击**复制路径,**`⌘` 双击**在文件管理器中定位(与侧边栏每行、中央面板的
  `schema:` / `output:` 行同一套手势).没有 manifest 文件时(旧的单 schema 模式)整行不显示
- 左侧栏列出 manifest 所有 schema,点击切换/激活;同样支持双击复制路径 / `⌘` 双击定位
  (注意**双击的第一下仍然会激活那一行** —— 那是 egui 双击检测的顺序,拦不掉)
- 顶部 tab 列出当前打开的 session,可关闭.手动保存模式下,有未应用修改的 tab(以及侧边栏那一行)带黄色圆点,上次写盘失败的带红点
- 右上 `+` 按钮添加新 schema(弹文件选择对话框,写入 manifest 落盘;`lock_edits=true` 时整个按钮隐藏)
- 右键 schema 条目:重载 / 关闭 tab / 从 manifest 移除(`lock_edits=true` 时"移除"项整个隐藏,连同分隔符一起)
- 各 session 状态完全隔离:独立的 output / 自动保存计时器 / 撤销栈 / 后台任务

## 10. 完全向后兼容

如果 manifest 不存在,Configen 自动沿用旧的 4 级回退查找 `schema.json`,UI 退化为单页布局,
**所有现有用户无需任何改动**.已存在的 manifest 没写 `lock_edits` 字段时,按 `false`(允许编辑)处理.

## 11. 手动添加示例

运行 Configen → 左侧点 `+` → 选择 `~/configen/manifest.example.json` → 立即获得多 schema 工作区.
