# Configen 文档导航

本文是 Configen 项目全部文档的入口.不同角色请按下面的"按需速查"选择对应的文档.

> **当前版本:`0.5.0`** — 版本号单一来源是 [`VERSION`](../VERSION);所有文档中"vX.Y.Z"的措辞必须与 `VERSION` 保持一致,任何字段 / 行为变更后需同步更新.详见 [`docs/development.md` 「当前版本」](./development.md#当前版本).

---

## 按需速查

### 我是使用者(schema 作者 / 终端用户)

想搭一个配置文件编辑器?按这个顺序看:

1. [README.md](../README.md) — 功能简介 / 快速开始 / schema 字段表 / **当前版本与离线打包说明**.
2. [docs/style-guide.md](./style-guide.md) — `configs[].*` / `groups[].*` 全部样式字段速查(包含 `emphasis` / `accent` / `preset` / `divider` / `actions` 等).**设计系统入门推荐先读 §6–§13**:设计原则 / 推荐调色板 / 字号梯度 / 间距栅格 / 暗色模式 / 动画 / 可访问性 / 快速入门.
3. [examples/](../examples/) — 复制可改的例子:
   - **主参考**: `schema.example.json` / `schema.example.toml`(覆盖全部字段类型 + UI 属性 + 顶层 `window` 9 字段).
   - **场景化**: `schema.scenario-gallery.toml`(CLI 工具 + 本地服务器两个场景合并).
   - **样式画廊**: `schema.style-gallery.toml` — `preset` / `accent` / `emphasis` / `divider` / `hover` 全套 + 顶层 `spacing_scale` / `motion` token.
   - **Action 画廊**: `schema.actions-gallery.toml` — 单/多按钮 / `confirm` 二次确认 / `timeout`.
   - **Manifest**: `manifest.example.json` / `manifest.example.toml`.

### 我是二次开发者(改源码 / 加字段)

想给 Configen 加新功能或修 BUG?按这个顺序看:

1. [README.md](../README.md) — 了解整个项目的功能边界.
2. [docs/architecture.md](./architecture.md) — 模块边界 / 启动数据流 / 保存流程 / post_save / Item Actions / UI 更新循环.
3. [docs/development.md](./development.md) — 环境 / 验证顺序 / 修改同步要求 / **版本同步规则** / **离线打包 Makefile 流程**.
4. [docs/decisions/](./decisions/) — 重大设计决策的 ADR,了解"为什么这样设计"而非"现在是什么样".

### 我是发布 / 打包人员

1. [README.md#当前版本](../README.md#当前版本) — 版本号同步表 + 离线打包约束.
2. [README.md#开发](../README.md#开发) — `make` 目标 / `make app-{arch}` / `make repack-{arch}` / `CONFIGEN_MANIFEST` 烘包.
3. [docs/development.md](./development.md) — 验证顺序 + 版本同步 + 离线打包 Makefile 章节.
4. [`Makefile`](../Makefile) — `help` 目标可列出全部 phony.

---

## 文档清单

| 文档 | 用途 | 受众 |
|---|---|---|
| [README.md](../README.md) | 项目门面 / 用户文档 / schema 字段参考 / **当前版本与离线打包** | 所有人 |
| [docs/architecture.md](./architecture.md) | 模块边界 / 数据流 / 设计约束 | 二次开发者 |
| [docs/development.md](./development.md) | 开发环境 / 验证顺序 / 修改同步要求 / **版本同步 + 离线打包** | 二次开发者 / 打包人员 |
| [docs/style-guide.md](./style-guide.md) | UI 样式定制完整手册(35 章 + 设计系统 8 章 + 附录 A) | schema 作者 / 二次开发者 |
| [docs/decisions/](./decisions/) | 重要设计决策记录(ADR) | 二次开发者 |
| [CHANGELOG.md](../CHANGELOG.md) | 每个版本的变更记录(遵循 [Keep a Changelog](https://keepachangelog.com/) + [SemVer](https://semver.org/)) | 所有人 |
| [examples/](../examples/) | 主参考 + 场景化 + 样式/Action 画廊,均可零告警解析(`gallery_*` 测试守护) | schema 作者 |

---

## 文档维护约定

- **新增功能时**:同时更新 README.md 的"功能"列表 + 对应章节(如 `actions` / `post_save`),并在 [CHANGELOG.md](../CHANGELOG.md) 的 `[Unreleased]` 区域加一行.
- **修改架构时**:更新 [docs/architecture.md](./architecture.md),并在 [docs/decisions/](./decisions/) 写一份 ADR 说明权衡.
- **修改验证流程时**:更新 [docs/development.md](./development.md).
- **新增样式字段时**:在 [docs/style-guide.md](./style-guide.md) 增加专门小节,README.md 的字段表同步更新.
- **修改版本号时(必做 3 步)**:
  1. 改 [`VERSION`](../VERSION)(手动唯一入口).
  2. 同步 [`Cargo.toml`](../Cargo.toml) 的 `[package].version`(`Makefile` 自动跟随,无需手动).
  3. 同步受影响文档里"vX.Y.Z 起 / 适用版本 / 本文档对应 vX.Y.Z"的措辞.

  详见 [`docs/development.md` 「当前版本」](./development.md#当前版本) 与 [[version-sync-rule]] 持久化记忆.

## 文档风格

- 中文为主,标点用英文半角以保持与代码片段展示一致.
- API / 字段 / 类型名 / 常量保留原始大小写(如 `ConfigItem` / `output.reload_policy` / `MANIFEST_VERSION`).
- 表格优先于长段落,字段表用 `字段 | 类型 | 默认 | 说明` 四列结构.
- 包含路径时用 `~/...` 而非 `${HOME}/...` 以匹配实际项目使用风格.
- 引用其他文档使用相对路径(如 `[architecture.md](./architecture.md)`).
- 版本号引用一律锚定到当前 [`VERSION`](../VERSION);禁止"v0.0.x"这类历史版本号出现在"适用版本 / 本文档对应"位置(只允许在"新增于 v0.0.x"字段史位置出现).
