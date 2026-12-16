# Configen 文档导航

本文是 Configen 项目全部文档的入口.不同角色请按下面的"按需速查"选择对应的文档.

> **当前版本**:见根目录 [`VERSION`](../VERSION) 文件.**版本号同步与变更流程**详见 [`docs/development.md` 「版本号同步」](./development.md#版本号同步).

---

## 按需速查

### 我是使用者(schema 作者 / 终端用户)

想搭一个配置文件编辑器?按这个顺序看:

1. [README.md](../README.md) — 项目简介 / 功能 / 安装 / 快速开始 / 文档导航.
   - [docs/cli.md](./cli.md) — 命令行完整参考:子命令 / 选项 / 退出码 / `validate` 输出.
   - [docs/interaction.md](./interaction.md) — 保存模式 / 快捷键 / 生成结果预览 / 界面缩放 / 字段搜索.
2. [docs/schema.md](./schema.md) — **写 schema 的主要参考**:顶层字段 / `window` / `output` / 12 种字段类型 / 点号路径 / 过滤字段.
3. [docs/style-guide.md](./style-guide.md) — `configs[].*` / `groups[].*` 全部样式字段(含 `emphasis` / `accent` / `preset` / `divider` / `actions`)+ 全局字体配置(§40).**设计系统入门推荐先读 §6–§13**:设计原则 / 推荐调色板 / 字号梯度 / 间距栅格 / 暗色模式 / 动画 / 可访问性 / 快速入门.
4. [docs/actions.md](./actions.md) — **执行外部命令**:`[actions.<name>]` 是三种触发时机(click / save / load)的唯一参考文档.旧写法 [`[[configs.actions]]`](./actions.md#configsactions-字段命令按钮) 与 [`[post_save]`](./actions.md#post_save-保存后钩子) 是它的别名,字段语义完全相同,迁移对照在该文 §12.
5. [docs/manifest.md](./manifest.md) — 一个进程管多份配置:manifest 字段 / 工作区级覆盖 / `validate` 能查出什么.
6. [examples/](../examples/) — 复制可改的例子(先读 [examples/README.md](../examples/README.md) 的选文件表与三条阅读路线):
   - **主参考**: `schema.example.json` / `schema.example.toml`(覆盖全部字段类型 + UI 属性 + 顶层 `window` 字段 + `profiles` 预设).
   - **场景化**: `schema.scenario-gallery.toml`(CLI 工具 + 本地服务器两个场景合并).
   - **样式画廊**: `schema.style-gallery.toml` — `preset` / `accent` / `emphasis` / `divider` / `hover` 全套 + 顶层 `spacing_scale` / `motion` token.
   - **Action 画廊**: `schema.actions-gallery.toml`(旧写法:单/多按钮 / `confirm` 二次确认 / `timeout`)+ `schema.actions-unified.toml`(新写法 `[actions.*]`:条件 / 重试 / env / cwd / stdin / 阻塞 / 串行).
   - **Manifest**: `manifest.example.json` / `manifest.example.toml`.

### 我是二次开发者(改源码 / 加字段)

想给 Configen 加新功能或修 BUG?按这个顺序看:

1. [README.md](../README.md) — 了解整个项目的功能边界.
2. [docs/architecture.md](./architecture.md) — 模块边界 / 启动数据流 / 保存流程 / 统一 action 派发 / UI 更新循环.
3. [docs/development.md](./development.md) — 环境 / 验证顺序 / 修改同步要求 / **多任务并行:git worktree** / **版本同步规则** / **本地构建与发布 Makefile 流程**.
4. [docs/decisions/](./decisions/) — 重大设计决策的 ADR,了解"为什么这样设计"而非"现在是什么样".

### 我是贡献者

1. [CONTRIBUTING.md](../CONTRIBUTING.md) — 问题反馈、本地开发与提交改动的约定.
2. [CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md) — 社区行为准则.
3. [SECURITY.md](../SECURITY.md) — 私下报告安全漏洞(请勿公开 issue).

### 我是发布 / 打包人员

1. [README.md#当前版本](../README.md#当前版本) — 版本号同步表 + 本地构建与发布约束.
2. [README.md#开发](../README.md#开发) — `make` 目标 / `make app-{arch}` / `make repack-{arch}` / `CONFIGEN_MANIFEST` 烘包.
3. [docs/development.md](./development.md) — 验证顺序 + 版本同步 + 本地构建与发布 Makefile 章节.
4. [`Makefile`](../Makefile) — `help` 目标可列出全部 phony.

---

## 文档清单

| 文档 | 用途 | 受众 |
|---|---|---|
| [README.md](../README.md) | 项目门面 / 功能 / 安装 / 快速开始 / 文档导航 | 所有人 |
| [docs/cli.md](./cli.md) | 命令行完整参考:子命令 / 选项 / 退出码 / `validate` 输出 | 所有用户 |
| [docs/interaction.md](./interaction.md) | 保存模式 / 快捷键 / 生成结果预览 / 界面缩放 / 字段搜索 | 所有用户 |
| [CONTRIBUTING.md](../CONTRIBUTING.md) | 贡献指南:问题反馈 / 本地开发 / 提交约定 | 贡献者 |
| [CODE_OF_CONDUCT.md](../CODE_OF_CONDUCT.md) | 社区行为准则 | 所有人 |
| [SECURITY.md](../SECURITY.md) | 私下报告安全漏洞的渠道 | 所有人 |
| [docs/schema.md](./schema.md) | schema 编写参考:顶层字段 / `window` / `output` / 12 种字段类型 / 点号路径 / 过滤字段 | schema 作者 |
| [docs/style-guide.md](./style-guide.md) | UI 样式定制完整手册(§1–§39)+ 全局字体配置(§40) | schema 作者 / 二次开发者 |
| [docs/actions.md](./actions.md) | 执行外部命令:统一 Action 表 / 条件 / 重试 / 占位符 + 旧写法迁移 | schema 作者 |
| [docs/manifest.md](./manifest.md) | 多 schema 管理:manifest 字段 / 工作区级覆盖 / `validate` | schema 作者 |
| [docs/architecture.md](./architecture.md) | 模块边界 / 数据流 / 设计约束 | 二次开发者 |
| [docs/development.md](./development.md) | 开发环境 / 验证顺序 / 修改同步要求 / **多任务并行:git worktree** / **版本同步 + 本地构建与发布** | 二次开发者 / 打包人员 |
| [docs/decisions/](./decisions/) | 重要设计决策记录(ADR) | 二次开发者 |
| [CHANGELOG.md](../CHANGELOG.md) | 每个版本的变更记录(遵循 [Keep a Changelog](https://keepachangelog.com/) + [SemVer](https://semver.org/)) | 所有人 |
| [examples/](../examples/) | 主参考 + 场景化 + 样式/Action 画廊,均可零告警解析(`gallery_*` 测试守护) | schema 作者 |

---

## 内容该放哪份文档

README 只留"从零上手到跑起来"需要的东西:简介 / 功能一览 / 安装 / 快速开始 /
常用命令 / 文档导航.命令行与保存交互的完整参考在专题文档,README 只留入口.

| 内容 | 去哪 |
|---|---|
| 命令行参数 / 退出码 / `validate` 输出 | [cli.md](./cli.md) |
| 保存模式 / 快捷键 / 生成结果预览 / 界面缩放 / 字段搜索 | [interaction.md](./interaction.md) |
| schema 顶层字段 / `configs[]` 字段 / 字段类型语义 | [schema.md](./schema.md) |
| 任何影响**外观**的字段(`color` / `padding` / `preset` / `divider` / `font` …) | [style-guide.md](./style-guide.md) |
| 执行外部命令的任何写法、任何触发时机 | [actions.md](./actions.md) |
| manifest 模式 / 多 session | [manifest.md](./manifest.md) |
| 模块边界与数据流 | [architecture.md](./architecture.md) |
| 构建、验证、打包流程 | [development.md](./development.md) |
| 为什么这样设计(而非现在是什么样) | [decisions/](./decisions/) |

判断标准很简单:**这份内容需要"从头读到尾"还是"按名字查"?** 前者留 README,
后者进专题文档.

## 文档维护约定

- **新增功能时**:更新 README.md 的"功能"列表 + 对应专题文档的章节,并在 [CHANGELOG.md](../CHANGELOG.md) 的 `[Unreleased]` 区域加一行.
- **新增 schema 字段时**:先记进 [docs/schema.md](./schema.md) 的字段表;若它是**样式**字段,再到 [docs/style-guide.md](./style-guide.md) 写专门小节,并补进 §18「完整字段参考表」(一个字段占一行).
- **新增执行外部命令的能力时**:一律加在 [docs/actions.md](./actions.md) 的 `[actions.*]` 上,并同步更新该文的字段表 / 占位符表;不要为旧写法 `[[configs.actions]]` / `[post_save]` 单独开字段 —— 它们只是别名,parse 之后没人再读.
- **修改架构时**:更新 [docs/architecture.md](./architecture.md),并在 [docs/decisions/](./decisions/) 写一份 ADR 说明权衡.
- **修改验证流程时**:更新 [docs/development.md](./development.md).
- **修改版本号时**:只改 [`VERSION`](../VERSION) 与 `Cargo.toml` 的 `[package].version`,**不要**在文档里手写版本字面 —— 见 [`docs/development.md` 「版本号同步」](./development.md#版本号同步).

## 文档守卫

`tests/docs_sync_test.rs` 会盯住下面这些,改文档时不用记,跑 `make test` 就知道:

- **同一份事实被抄成几个数**:`preset` 种类数、`ConfigItem` 键数在正文里的报数必须等于代码里的数量(现取,不手抄).
- **字段表与 struct 对不上**:manifest 顶层 / `schemas[]` 条目 / `ui` / schema 顶层 / §18 完整字段参考表,两个方向都查.
- **链接断没断**:文件路径、文档内锚点(按 GitHub 的 slug 规则算)、ADR 编号连续性.
- **示例文件之间还等价吗**:两份 manifest 示例必须解析成同一个 `Manifest`,且引用的 schema 都得在.

新增文档时**必须把它加进 `docs_sync_test.rs` 的 `USER_DOCS`** —— 否则上面那几条
"报数"类守卫在新文档上静默失效,等于没写.

## 文档风格

- 中文为主,标点用英文半角以保持与代码片段展示一致.
- API / 字段 / 类型名 / 常量保留原始大小写(如 `ConfigItem` / `output.reload_policy` / `MANIFEST_VERSION`).
- 表格优先于长段落,字段表用 `字段 | 类型 | 默认 | 说明` 四列结构.**一个字段占一行** —— 合并写(`| \`min\` / \`max\` |` 这种)会让字段表守卫看不见第二个键.
- 包含路径时用 `~/...` 而非 `${HOME}/...` 以匹配实际项目使用风格.
- 引用其他文档使用相对路径(如 `[architecture.md](./architecture.md)`).
- 版本号引用一律锚定到当前 [`VERSION`](../VERSION);"适用版本 / 本文档对应"位置不写死 X.Y.Z(只允许在"新增于 v0.x.y" 字段史位置出现历史版本号).
