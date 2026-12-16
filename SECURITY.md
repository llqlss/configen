# 安全策略

## 支持范围

只对最新发布版本与 `main` 分支的最新提交提供安全修复.旧版本不做保证.

## 私下报告漏洞

请不要在公开 issue、PR 或 discussions 中披露漏洞细节.请使用 GitHub 的[私密漏洞报告](https://github.com/llqlss/configen/security/advisories/new).

报告请附上:

- 受影响的版本或提交;
- macOS 版本;
- 最小复现步骤和 schema(可脱敏)及实际影响;
- 已知的修复建议(可选).

我们会在确认报告后尽快给出初步评估,并和你约定修复与披露时间.

## 范围说明

Configen 是本地运行的桌面工具,不会自动上传用户配置.由 schema 的 [`actions`](./docs/actions.md) 配置执行外部命令是文档化功能;执行这些 action 本身不算漏洞.权限/隔离绕过、注入或路径越权等问题欢迎报告.
