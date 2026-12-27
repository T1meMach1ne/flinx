# Flint

> **一点即燃** — 基于 **Rust + Tauri v2 + React 19 + Tailwind v4** 的极速跨平台开发者桌面效率工具。

将 **智能剪贴板 + AI 脱敏（模块 A）**、**本地媒体处理盒 + 离线 OCR（模块 B）** 与 **极速启动器 + 快捷片段 + 端口查杀（模块 C）** 融合在同一个常驻系统托盘、用完即隐的毫秒级悬浮命令面板中。

---

## 核心功能

### 模块 A：智能剪贴板 + AI 自动脱敏 + 快捷转换
- **后台无感监听**：自动捕获文本、代码、截图图片并落盘至 SQLite（WAL 模式 + `FTS5` 全文检索），支持哈希去重、历史上限清理与置顶保护。
- **隐私排除列表**：Windows 下自动识别前台来源进程，默认忽略密码管理器（`1Password` / `Bitwarden` / `KeePass` 等，可在设置中自定义）。
- **AI 时代一键脱敏粘贴（`Shift+Enter`）**：自动检测并打码 API Key（`sk-` / `ghp_` / `AIza` / `AKIA` / `xox*`）、JWT、Bearer Token、私钥块、含密码数据库连接串、内网 IP、邮箱与手机号，并支持在设置中添加自定义正则规则。
- **瞬时格式转换**：自动识别并一键执行 JSON 美化/压缩、Base64 / URL 编解码、时间戳 ↔ 日期、SHA-256 哈希、去空行与大小写转换。
- **跨模块直通**：在剪贴板历史中选中任意截图，一键发送到「媒体盒」进行压缩、转码或离线 OCR。

### 模块 B：本地媒体处理盒 + 原生离线 OCR
- **拖拽与剪贴板直达**：支持直接将本地图片拖入窗口，或一键读取系统剪贴板截图。
- **纯 Rust 极速处理**：内置 `oxipng` 无损 PNG 压缩、JPEG 质量压缩、转 WebP/PNG/JPEG、去除 EXIF 隐私元数据、等比缩放，并可勾选自动写回剪贴板。
- **Windows 原生离线 OCR**：调用 WinRT `Windows::Media::Ocr`，无需下载模型、完全离线识别图片文字，支持一键复制或「脱敏复制」。

### 模块 C：极速启动器 + 片段模板 + 开发者内联工具
- **内联即时计算与工具**：在搜索框直接输入表达式（如 `(128 * 4) + 2^10`、`sqrt(144)`、`0xff + 1`）、`uuid`、`ts`、`ip`、`pwd`、`#f59e0b` 立即出结果并回车复制。
- **本地端口查杀**：输入 `:3000` 或 `port` 秒查监听端口、PID、进程名与内存占用，一键结束占用进程。
- **快捷片段与 Prompt 模板**：支持 `{{date}}`、`{{time}}`、`{{datetime}}`、`{{uuid}}`、`{{clipboard}}` 动态变量展开并自动粘贴。
- **应用与 Git 工作区索引**：自动索引本机应用与配置目录下的 Git 仓库，支持一键用 VS Code / 终端 / 资源管理器打开。

### 公共底座与绿色便携模式
- **单实例锁**、**开机静默自启（`--silent`）**、**跟随鼠标所在显示器居中弹出**、**失焦与 `Esc` 自动隐藏**。
- **绿色便携模式（Portable）**：在 `flint.exe` 同级目录放置空文件 `portable`（或 `flint.portable`），或启动时传入 `--portable`，数据库与图片缓存将直接保存在同级 `flint-data/` 目录中。

---

## 默认快捷键

| 快捷键 | 动作 |
| :--- | :--- |
| `Alt + Space` | 唤出 / 隐藏主面板（启动器模式） |
| `Alt + V` | 直达智能剪贴板模式 |
| `Alt + D` | 直达媒体处理盒模式 |
| `Tab` / `Ctrl + 1..4` | 切换模块 |
| `Ctrl + ,` | 打开设置 |
| `Enter` | 执行当前项 / 原样粘贴 |
| `Shift + Enter` | AI 脱敏后自动粘贴（剪贴板模式） |
| `Esc` | 隐藏窗口 |

---

## 项目结构

```text
flint/
├── crates/
│   ├── flint-db/          # SQLite WAL + FTS5 剪贴板、片段与设置存储
│   ├── flint-clipboard/   # AI 脱敏引擎、格式转换、系统剪贴板与 SendInput 粘贴
│   ├── flint-media/       # 纯 Rust 图片压缩/转码/去 EXIF + Windows WinRT 离线 OCR
│   └── flint-launcher/    # 算术求值器、端口查杀、应用/Git 索引与模板展开
├── src-tauri/             # Tauri v2 桌面壳层、托盘、全局热键、后台监听与 IPC
└── src/                   # React 19 + TypeScript + Tailwind v4 悬浮命令面板
```

---

## 本地开发与构建

```bash
# 安装前端依赖
pnpm install

# 启动开发环境（热重载）
pnpm tauri dev

# 运行全部 Rust 单元测试与前端生产构建
pnpm build
cargo test --workspace

# 打包桌面安装包
pnpm tauri build
```
