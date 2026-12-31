# AGENTS.md — Flinx 本地 Agent 协作规范

本文件定义了在 **Flinx** 仓库中与 AI 编程助手协作时的强制约定，所有助手（包括主 Agent 与子 Agent）必须遵守。

## 1. 语言规范（强制）

- **对话交流**：始终使用**简体中文**进行沟通、提问、解释方案和汇报结果。
- **Git 提交日志（Commit Message）**：所有 `git commit` 必须使用**简体中文**描述（保留常见类型前缀如 `feat:`、`fix:`、`refactor:`、`docs:`、`test:`、`chore:`，冒号后使用中文，例如 `feat: 新增代码全文检索功能`、`fix: 修复剪贴板多选焦点偏移`）。
- **更新日志与文档**：`CHANGELOG.md`、`README.md`、`docs/` 下的说明文档统一使用**简体中文**编写与维护。

## 2. 常用开发与验证命令

改动代码后，提交或交付前应确保以下命令全部通过：

```powershell
# 前端单元测试（Vitest）
pnpm test

# 前端类型检查与生产构建
pnpm build

# Rust 工作区全量单元测试
cargo test --workspace
```

## 3. 代码结构约定

- `crates/flinx-db/`：SQLite WAL + FTS5 持久化层（剪贴板、标签、片段、脚本、Frecency、同步包）。
- `crates/flinx-clipboard/`：AI 脱敏引擎、格式转换、全局文本展开钩子与剪贴板读写。
- `crates/flinx-launcher/`：拼音模糊搜索、全盘索引、Everything 加速、代码 `grep`、Script Filter 插件、窗口与系统集成。
- `src-tauri/src/`：Tauri v2 壳层与按域拆分的命令模块（`launcher_cmds.rs`、`clipboard_cmds.rs`、`sync_cmds.rs`、`quick_actions.rs`、`file_actions.rs`、`updater.rs`）。
- `src/`：React 19 + TypeScript + Tailwind v4 前端界面，复杂视图按子目录模块化拆分，纯逻辑配套 Vitest 单元测试。
