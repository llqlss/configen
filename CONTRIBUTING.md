# 参与贡献 Configen

感谢你愿意帮 Configen 变得更好.报告问题、改进文档、补测试和提交代码都欢迎.

## 报告问题

- 先搜索 [现有 Issues](https://github.com/llqlss/configen/issues),避免重复.
- 用仓库的 Bug report 模板,附上 macOS 版本、Configen 版本(见 [`VERSION`](./VERSION))、最小 schema 和复现步骤.
- 功能设想用 Feature request 模板,说明使用场景和期望行为.
- 安全漏洞不要发公开 issue,按 [安全策略](./SECURITY.md) 私下报告.

## 本地开发

开发需要 Rust stable(最低 1.100)与 macOS(构建安装包还需要 Xcode Command Line Tools).完整依赖和环境说明见[开发指南](./docs/development.md).

```bash
git clone https://github.com/llqlss/configen.git
cd configen
make dev    # cargo fmt + clippy + test
make ci     # 本地主检查:格式、lint、版本同步、测试(CI 还跑 release 构建与 .app 打包)
```

改公开 API 或文档注释后,再跑一次 `make check-rustdoc`.

## 提交改动

- 从 `main` 建分支,一步只做一件事;说明改了什么、为什么改.
- 行为变化补测试;改 schema、字段、CLI 或界面时,同步更新对应文档与测试.文档入口见 [docs/index.md](./docs/index.md).
- 不要手写当前版本号;版本变更流程见 [docs/development.md](./docs/development.md#版本号同步).
- 本地通过 `make ci`,并在 PR 中写清验证命令与结果.

提交贡献即表示你同意按 [MIT 或 Apache-2.0](./LICENSE) 双许可发布.不需要额外签署 CLA.
