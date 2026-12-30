# Changelog

All notable changes to **Flinx** are documented in this file.

## [0.2.0] - 2026-12-30

### Added
- Filter files by extension or type and highlight multiple search terms. File actions include text tools, path copying and SHA-256 checksums.
- Merge clipboard entries in selection order, compare two texts and clean duplicate or empty lines.
- On Windows, use `Alt+Shift+A` for selected text, `Alt+Shift+O` for local OCR and `Alt+Shift+Q` to read QR codes.
- Format SQL, test regular expressions, validate JSON and generate QR codes locally. Use system voices for read-aloud and open translation or search in the browser on request.

### Changed
- Confirm process termination from port, process and window results. Cancel is selected by default.
- Fixed keyboard focus in dialogs and unintended selection changes after a search.

### Earlier development notes (2026-12-27)

- **Direction A — Windows Deep Integration**:
  - **File Dialog Quick Switch (`Ctrl+G`)**: Automatically detects active Windows Open/Save (`#32770`) dialogs, jumps straight to the active Explorer folder, or sends any Flinx-searched folder/project path directly into the dialog (`Enter` or Right-Click → 发送路径至文件对话框).
  - **IDE Recent Projects (`p <query>`)**: Read-only local scanner for **VS Code**, **Cursor** (`state.vscdb`), and **JetBrains IDEs** (`recentProjects.xml`) with direct launch and terminal/Quick Switch actions.
  - **Browser Bookmarks (`bm <query>`)**: Local JSON indexing of **Chrome**, **Edge**, and **Brave** bookmarks with Chinese Pinyin fuzzy search.
  - **Window Switcher & Lightweight Tiling (`w <query>`)**: Search and activate open Windows desktop windows, toggle **Always on Top** (`Shift+Enter`), snap **Left / Right / Center 80% / Maximize**, close window, or force-kill process.
  - **System Commands & Pomodoro / Countdown Timer**: Lock screen, turn off display, empty Recycle Bin, toggle Windows Dark/Light mode, flush DNS, mute/volume controls, 25m Pomodoro, and freeform `timer 10m 喝水` / `timer 30s` with top-bar live countdown pill and native Windows notification upon completion.
- **Direction B — Clipboard × Snippets × OCR Workflows**:
  - **Global Text Expander**: Low-level Win32 `WH_KEYBOARD_LL` background engine — type `;keyword + Space/Tab` in any app to auto-expand snippets with `{{date}}`, `{{time}}`, `{{datetime}}`, `{{clipboard}}`, and `{{cursor}}` cursor repositioning (automatically muted in Flinx & password managers).
  - **Sequential Paste Stack (`Alt+Shift+V`) & Clipboard Tags**: Record or enqueue multiple clipboard items into a FIFO paste stack for form filling; organize clipboard history with persistent SQLite tags and tag filter pills.
- **Direction C — Zero-Prefix Inline Converters & Parameterized Scripts**:
  - **Smart Inline Converters**: Bidirectional Unix timestamp ↔ date conversion, pure-Rust 5-field **Cron expression parser** (`cron 0 9 * * 1-5` with Chinese summary + next 5 trigger times), **local offline JWT decoder** (header/payload + expiration check), radix (`255 to hex`, `0b1010`), byte units (`128mb to kb`), CSS `px`/`rem`, length, mass, and temperature converters.
  - **Parameterized Script Commands**: Support `{{arg}}`, `{{args}}`, `{{1}}..{{n}}` dynamic arguments (`<keyword> <args>`), live command preview, configurable working directory, and 5 built-in developer script presets (`ping`, `dns`, `curlhead`, `gitlog`, `bigfiles`).
- **Direction D — E2EE WebDAV Sync, Performance & Offline Packaging**:
  - **End-to-End Encrypted WebDAV Auto-Sync**: Optional sync passphrase encrypts remote payloads with **AES-256-GCM + PBKDF2-HMAC-SHA256** (100,000 iterations), paired with 4-second debounced background auto-sync and sync status tracking.
  - **Virtualized Clipboard List, Glass Opacity & Live Diagnostics**: Virtualized master list renders thousands of clipboard items at 60fps; live panel opacity slider (`70%–100%`); real-time RSS memory (`MB`) and file-index duration telemetry in Settings & HUD.
  - **Dual-Artifact Offline Release Pipeline**: Added Windows NSIS installer and portable ZIP packaging.
- **Backup & Cross-Device Sync**:
  - One-click JSON backup export/import (`.json` via native file dialog) for portable settings, custom redaction rules, web search engines, snippets, custom script commands, and pinned clipboard items.
  - Built-in **WebDAV Push / Pull Sync** (supports Jianguoyun, Nextcloud, Synology, etc.) with idempotent merging and automatic runtime reload.
- **Apple Design + Forged Obsidian Glass Redesign**:
  - Upgraded to `840×560` translucent obsidian-ember glass with micro-grain texture, top specular catch-light, and crisp Light/Dark/System themes.
  - Critically damped spring physics (`motion/react`) for the segmented mode switcher pill, gliding active list row highlight with left ember accent, origin-anchored context action popovers, and Apple-style toggle switches.
  - Scroll-edge fade masks, optical typography (`tabular-nums`), and full `prefers-reduced-motion` / `prefers-reduced-transparency` / `prefers-contrast` accessibility support.
- **Persistent File Index Snapshot & Live Watcher**:
  - `file_index.cache` snapshot enables instant cold-start search across 130,000+ local files, backed by real-time `notify` filesystem watching.
- **Custom Script Commands (Script Runner)**:
  - Register PowerShell / CMD / Python scripts with silent execution (`CREATE_NO_WINDOW`) and inline stdout/stderr output inspection.
- **Interactive Hotkey Recorder & Conflict Warnings**:
  - Record custom global shortcuts directly in Settings with automatic conflict detection.
- **Clipboard Inline Edit, Privacy Mask & Context Menu**:
  - Inline edit text/code before pasting, privacy mask toggle for screen sharing, right-click menu, and one-click save to snippets.

## [0.1.0] - 2026-12-27

### Added
- Initial Rust + Tauri v2 + React 19 release combining an instant Launcher (Pinyin + native Windows icons + multi-drive local file search + right-click/`Ctrl+K` action menu), Smart Clipboard with SQLite FTS5 & AI Redaction, and pure-Rust Media Processing + Windows WinRT Offline OCR.
