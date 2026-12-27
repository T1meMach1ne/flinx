# Flint

> **一点即燃** — 基于 **Rust + Tauri v2 + React 19 + Tailwind v4** 的极速跨平台开发者桌面效率工具。

将 **Listary 级全盘文件与应用启动器（模块 C）**、**智能剪贴板 + AI 自动脱敏（模块 A）** 与 **本地媒体批处理盒 + Windows 原生离线 OCR（模块 B）** 融合在一个常驻系统托盘、毫秒唤出、用完即隐的悬浮命令面板中。

---

## 实机效果预览

### 1. 启动器主页 & 原生应用图标 + 首字母高亮
![Flint Launcher Apps](docs/screenshots/launcher-apps.png)
![Flint Fuzzy Search](docs/screenshots/launcher-vsc.png)

### 2. 全盘 13 万+ 本地文件秒搜 & 右键 / `Ctrl+K` 动作菜单
![Flint Local File Search & Context Menu](docs/screenshots/launcher-files-menu.png)

### 3. 设置中心（按键录制器 · 主题切换 · 自定义网页搜索关键词 · 脱敏规则）
![Flint Settings](docs/screenshots/settings.png)

---

## 核心功能

### 模块 C：Listary 级极速启动器 + 全盘文件检索 + 自定义脚本
- **多源应用与全盘本地文件索引**：
  - 覆盖开始菜单、桌面、Windows 注册表 `App Paths`、系统常用工具，并通过 Win32 Shell API 提取 **32×32 原生应用图标**。
  - 启动后台自动扫描全盘固定分区（跳过系统与构建噪音目录），支持 **本地持久化快照缓存（`file_index.cache`）** 实现冷启动秒搜，并配合 **`notify` 文件系统监听** 实时感知新建/下载文件。
- **中文拼音 + 首字母 + 自适应学习**：
  - 纯 Rust 离线拼音引擎：输入 `wx`/`weixin` 直达 **微信**，`jsq`/`calc` 直达 **计算器**，`vsc` 直达 **Visual Studio Code**，标题实时高亮命中字符。
  - SQLite 记录使用频次与关键词偏好（Frecency），越用越懂你。
- **丰富的搜索模式与动作菜单**：
  - **`f <关键词>`** 仅搜本地文件、`D:\` 实时浏览目录、多关键词组合搜文件（如 `flint cargo`）。
  - **右键 / `Ctrl+K` 动作面板**：打开文件/文件夹、Flint 内钻取子目录、打开所在文件夹（`Shift+Enter`）、用 VS Code / Cursor 打开、在此处打开终端、以管理员身份运行、复制完整路径（`Ctrl+Shift+C`）。
  - **自定义网页搜索关键词**：内置 `gh`（GitHub）、`g`（Google）、`bd`（百度）、`npm`、`crates`、`mdn`，可在设置页自由增删。
  - **自定义脚本命令（Script Commands）**：支持 PowerShell / CMD / Python，静默运行并在面板内直接查看与复制输出。
  - **开发者内联工具**：纯 Rust 算术求值器（`(128*4)+2^10` 自动附带 `HEX`）、`#f59e0b` 色块与 RGB/HSL 转换、`uuid`、`ts`、`ip`、`pwd`，以及 **`:3000` 本地端口查杀**。

### 模块 A：智能剪贴板 + AI 自动脱敏 + 瞬时转换
- **后台无感监听 & SQLite FTS5**：自动捕获文本、代码与截图图片，支持哈希去重、置顶保护与毫秒级中英文检索；自动忽略密码管理器（`1Password` / `Bitwarden` / `KeePass` 等）。
- **AI 时代一键脱敏粘贴（`Shift+Enter`）**：自动打码私钥块、API Key（`sk-`/`ghp_`/`AIza`/`AKIA`/`xox*`）、JWT、Bearer Token、含密码数据库 URL、内网 IP、邮箱与手机号，支持自定义正则。
- **隐私遮罩 + 内联编辑 + 右键菜单**：一键开启「隐私遮罩」防止投屏泄露密钥；支持修改后再粘贴、一键「存为快捷片段」以及 12 种开发快捷转换（JSON/Base64/URL/时间戳/SHA-256）。

### 模块 B：本地媒体批处理盒 + Windows 原生离线 OCR
- **多图批量处理**：支持原生多选弹窗或一次拖入多张图片，纯 Rust 批量无损压缩（`oxipng`）、转 WebP/PNG/JPEG、去 EXIF、等比缩放，可选自动写回剪贴板。
- **Windows 原生离线 OCR & 一键截屏 OCR**：基于 WinRT `Windows::Media::Ocr` 零模型离线识字；支持点击「截屏 OCR」直接框选屏幕并自动识别，一键复制或「脱敏复制」。

### 底座、跨设备同步与便携模式
- **备份与 WebDAV 跨设备同步**：支持一键导出/导入 JSON 备份，以及通过坚果云 / Nextcloud 等 WebDAV 服务一键上传/拉取并幂等合并设置、自定义脱敏规则、网页搜索引擎、快捷片段、自定义脚本与置顶剪贴板。
- **Apple Design 流体交互与主题**：临界阻尼弹簧分段控件与液态玻璃滑行高亮条、自定义全局快捷键（按键录制器 + 冲突警告）、深色 / 浅色 / 跟随系统主题、单实例锁、开机静默自启（`--silent`）、多显示器跟随鼠标弹出。
- **绿色便携模式（Portable）**：在 `flint.exe` 同目录放置空文件 `portable`（或传入 `--portable`），数据与缓存将完全保存在同级 `flint-data/` 目录中。

---

## 默认快捷键

| 快捷键 | 动作 |
| :--- | :--- |
| `Alt + Space` | 唤出 / 隐藏主面板（可在设置页按键录制修改） |
| `Alt + V` | 直达智能剪贴板模式 |
| `Alt + D` | 直达媒体处理盒模式 |
| `Tab` / `Ctrl + 1..4` | 切换模块 |
| `Ctrl + ,` | 打开设置 |
| `Alt + 1..9` | 启动器前 9 项一键直达 |
| `Ctrl + K` / 右键 | 打开当前项动作菜单 |
| `Ctrl + Shift + C` | 复制当前选中文件/应用/项目路径 |
| `Enter` / `Shift + Enter` | 主动作（打开/粘贴） / 次动作（定位文件夹/脱敏粘贴/终端打开） |
| `Esc` | 清空搜索词 / 关闭菜单 / 隐藏窗口 |

---

## 项目结构

```text
flint/
├── crates/
│   ├── flint-db/          # SQLite WAL + FTS5 剪贴板、片段、脚本、Frecency 与设置存储
│   ├── flint-clipboard/   # AI 脱敏引擎、12 种格式转换、系统剪贴板与 SendInput 粘贴
│   ├── flint-media/       # 纯 Rust 图像压缩/转码/去 EXIF + Windows WinRT 离线 OCR
│   └── flint-launcher/    # 拼音模糊搜索、全盘文件索引/快照/notify 监听、原生图标、端口查杀与脚本执行
├── src-tauri/             # Tauri v2 桌面壳层、托盘、动态全局热键、后台监听与 IPC
├── src/                   # React 19 + TypeScript + Tailwind v4 悬浮命令面板
└── docs/screenshots/      # 实机界面截图
```

---

## 本地开发与构建

```bash
# 安装前端依赖
pnpm install

# 启动开发环境（热重载）
pnpm tauri dev

# 运行全量 Rust 单元测试与前端生产构建
pnpm build
cargo test --workspace

# 打包 Windows 单文件 Release 可执行程序
pnpm tauri build --no-bundle
```
