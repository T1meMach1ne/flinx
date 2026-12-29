# Flinx

> **一点即燃** — 基于 **Rust + Tauri v2 + React 19 + Tailwind v4** 的极速 Windows 开发者桌面效率工具。

macOS 源码适配待实机验证。参见 [Mac 构建、权限与验收](docs/macos.md)。

将 **全盘极速启动器与 Windows 深度联动** 与 **智能剪贴板 + 全局文本展开 + AI 自动脱敏** 融合在一个常驻系统托盘、毫秒唤出、用完即隐的液态玻璃悬浮命令面板中。

---

## 实机效果预览

### 1. 启动器主页 & 原生应用图标 + 首字母高亮
![Flinx Launcher Apps](docs/screenshots/launcher-apps.png)
![Flinx Fuzzy Search](docs/screenshots/launcher-vsc.png)

### 2. 全盘 13 万+ 本地文件秒搜 & 右键 / `Ctrl+K` 动作菜单
![Flinx Local File Search & Context Menu](docs/screenshots/launcher-files-menu.png)

### 3. 设置中心（快捷键录制 · 主题切换 · 全局文本展开 · 自动更新 · E2EE WebDAV 同步）
![Flinx Settings](docs/screenshots/settings.png)

---

## 核心功能（v0.3.0）

### 模块 C：全盘极速启动器 + Windows 深度联动 + 开发者内联引擎
- **多源全盘索引（冷启动秒搜）**：
  - 覆盖应用（开始菜单、桌面、注册表 `App Paths`、Win32 32×32 原生图标）、全盘本地文件（`file_index.cache` 持久化快照 + `notify` 实时监听）、Git 工作区，以及 **VS Code / Cursor / JetBrains 最近项目（`p`）** 与 **Chrome / Edge / Brave 浏览器书签（`bm`）**。
  - **目录逐层钻取 & 文件原地轻量预览**：选中任意文件夹或项目按 `→` 原地钻取子目录（顶部可点击面包屑导航，`Alt+←` 返回上级）；按 `Ctrl+P` 展开右侧分栏，原地预览代码/文本（带行号与语言标签）、图片缩略图、文件夹内容或二进制文件信息。
  - 纯 Rust 离线拼音引擎：输入 `wx`/`weixin` 直达 **微信**，`vsc` 直达 **VS Code**，配合 SQLite Frecency 越用越准。
- **Windows 深度联动**：
  - **文件对话框路径直通（`Ctrl+G` Quick Switch）**：在任意软件弹出系统「打开/保存」对话框时，一键注入当前资源管理器路径，或在 Flinx 中搜到目标目录按 `Enter` 直达。
  - **实时窗口秒切 & 轻量分屏（`w <关键词>`）**：秒切打开的窗口，支持 `Shift+Enter` 置顶（Always on Top）以及右键「左半屏 / 右半屏 / 居中 / 最大化 / 关闭窗口 / 结束进程」。
  - **系统指令 & 番茄钟倒计时**：锁屏、熄屏、清空回收站、切换 Windows 深浅色、刷新 DNS、音量/静音，以及 `pomodoro` / `timer 10m 喝水`（顶栏实时倒计时 + 到期系统通知）。
- **零前缀开发者内联速查器、进程管理 & 带参脚本命令**：
  - 自动识别并转换：**Unix 时间戳 ↔ 日期互转**、**Cron 表达式中文解析 + 未来 5 次执行时间**（`cron 0 9 * * 1-5`）、**纯本地 JWT 解码**、**进制/字节/单位/CSS `px↔rem` 换算**（`255 to hex`、`128mb to kb`、`24px to rem`）、算术求值、`#HEX` 色块、`:3000` 端口查杀。
  - **进程查杀与内存排行（`ps` / `kill`）**：输入 `ps` 或 `kill <进程名/PID>` 按内存降序列出运行中进程及命令行参数，`Enter` 一键终止、`Shift+Enter` 定位程序目录。
  - **带参脚本命令（Parameterized Scripts）**：支持 `{{arg}}` / `{{1}}` 传参、工作目录配置与一键开发者预设（`ping`、`dns`、`curlhead`、`gitlog`、`bigfiles`）。

### 模块 A：智能剪贴板 + 全局文本自动展开 + AI 自动脱敏
- **虚拟滚动 & SQLite FTS5**：支持数千条剪贴板历史 60fps 丝滑检索，支持 **自定义标签/收藏夹** 分类筛选、置顶保护、内联编辑与隐私遮罩。
- **全局文本片段自动展开（Text Expander）**：在任意应用中输入 `;触发词 + 空格/Tab` 后台自动替换展开，支持 `{{date}}`、`{{time}}`、`{{clipboard}}` 与 `{{cursor}}` 光标定位，密码管理器中自动静默。
- **顺序粘贴栈（Paste Stack）**：开启录制或右键加入队列，按 `Alt+Shift+V` 依次吐出粘贴（填表神器）。
- **剪贴板图片预览与粘贴**：历史截图支持缩略图预览、置顶、加入顺序粘贴栈与一键粘贴。
- **AI 时代一键脱敏粘贴（`Shift+Enter`）**：自动打码私钥、API Key、JWT、Bearer Token、含密码数据库 URL、内网 IP、邮箱与手机号，支持自定义正则。

### 底座、端到端加密同步与双形态分发
- **WebDAV AES-256-GCM 端到端加密 + 自动同步**：填写可选加密口令即可全程密文上传至坚果云 / Nextcloud，支持修改后 4 秒防抖自动后台同步及 JSON 备份导入/导出。
- **窗口与外观**：默认 `960×640`，最小 `840×560`（小屏按可用工作区收限）。拖动顶栏移动窗口，拖动边缘或四角调整大小，点击右上角按钮最大化或还原。支持透明度、深浅色主题、全局按键录制与性能诊断。
- **内置自动更新**：启动时静默检测 GitHub Releases 新版本（支持设置页与托盘手动检查、SHA-256 完整性校验及可选国内下载镜像），支持 Windows 安装版/便携版一键更新重启与 macOS DMG 自动下载打开。
- **双形态分发**：支持标准 Windows NSIS 安装包（`Flinx-v0.1.0-x64-setup.exe`）与绿色便携包（`Flinx-v0.1.0-windows-portable.zip`）。

---

## 默认快捷键

| 快捷键 | 动作 |
| :--- | :--- |
| `Alt + Space` | 唤出 / 隐藏主面板（可在设置页录制修改） |
| `Alt + V` | 直达智能剪贴板模式 |
| `Ctrl + G` | 文件对话框路径直通（Quick Switch） |
| `Alt + Shift + V` | 顺序粘贴栈出栈粘贴 |
| `Tab` / `Ctrl + 1..3` | 切换模块 |
| `Ctrl + ,` | 打开设置 |
| `Alt + 1..9` | 启动器前 9 项一键直达 |
| `Ctrl + K` / 右键 | 打开当前项动作菜单 |
| `Ctrl + P` | 开启 / 关闭文件、目录、片段或脚本原地预览侧栏 |
| `→` / `Alt + ←` | 钻取选中目录 / 返回上级目录 |
| `Ctrl + Shift + C` | 复制当前选中文件/应用/项目/进程路径 |
| `Enter` / `Shift + Enter` | 主动作 / 次动作（脱敏粘贴、窗口置顶、定位文件夹、终端打开） |
| `Esc` | 清空搜索词 / 关闭菜单 / 隐藏窗口 |

---

## 项目结构

```text
flinx/
├── crates/
│   ├── flinx-db/          # SQLite WAL + FTS5 剪贴板、标签、片段、脚本、Frecency 与同步包
│   ├── flinx-clipboard/   # AI 脱敏引擎、12 种格式转换、全局文本展开 Hook 与 SendInput 粘贴
│   └── flinx-launcher/    # 拼音模糊搜索、全盘索引、窗口管理、对话框跳转、IDE/书签、Cron/JWT 换算
├── src-tauri/             # Tauri v2 壳层、托盘、4 组动态热键、AES-256-GCM 同步与 IPC
├── src/                   # React 19 + TypeScript + Tailwind v4 液态玻璃命令面板
├── scripts/               # 离线 MUI2 NSIS 安装脚本与双形态一键打包脚本
└── docs/screenshots/      # 实机界面截图
```

---

## 本地开发与双形态构建

```bash
# 安装前端依赖
pnpm install

# 启动开发环境（热重载）
pnpm tauri dev

# 运行全量 Rust 单元测试与前端生产构建
pnpm build
cargo test --workspace

# 一键产出 Windows NSIS 安装包 + 绿色便携 ZIP（自动通过国内镜像缓存 NSIS 3.13）
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1
```
