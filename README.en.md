# Flinx

<p align="left">
  <a href="README.md">简体中文</a> | <strong>English</strong>
</p>

> **Spark at a single keystroke** — A blazing-fast Windows developer productivity launcher built with **Rust + Tauri v2 + React 19 + Tailwind v4**.

macOS source adaptation is pending native hardware verification. See [macOS Build, Permissions & Verification](docs/macos.md).

Flinx combines a **full-disk instant launcher with deep Windows integration** and a **smart clipboard + global text expander + automatic secret redaction** inside a single translucent obsidian-glass command palette that lives in your system tray, pops up in milliseconds, and disappears as soon as you're done.

---

## Real-App Screenshots

### 1. Launcher Home & Native App Icons + Fuzzy Highlighting
![Flinx Launcher Apps](docs/screenshots/launcher-apps.png)
![Flinx Fuzzy Search](docs/screenshots/launcher-vsc.png)

### 2. Instant Search Across 130,000+ Local Files & Right-Click / `Ctrl+K` Action Menu
![Flinx Local File Search & Context Menu](docs/screenshots/launcher-files-menu.png)

### 3. Settings (Hotkey Recorder · Themes · Global Text Expander · Auto-Updater · E2EE WebDAV Sync)
![Flinx Settings](docs/screenshots/settings.png)

---

## Core Features

### Module C: Full-Disk Instant Launcher + Deep Windows Integration + Inline Dev Engine
- **Multi-Source Full-Disk Indexing (Instant Cold Start)**:
  - Indexes installed apps (Start Menu, Desktop, Registry `App Paths`, native Win32 32×32 icons), full-disk local files (`file_index.cache` persistent snapshot + real-time `notify` watcher), Git workspaces, **VS Code / Cursor / JetBrains recent projects (`p`)**, and **Chrome / Edge / Brave browser bookmarks (`bm`)**.
  - **Directory Drill-Down & Inline Quick Preview**: Press `→` on any folder or project to browse subdirectories inline (clickable breadcrumb bar, `Alt+←` to step up); press `Ctrl+P` to toggle the split preview pane for code/text (with line numbers & language badge), image thumbnails, directory contents, or binary metadata.
  - Pure-Rust offline Chinese Pinyin fuzzy engine with SQLite Frecency ranking.
- **Deep Windows Integration**:
  - **File Dialog Quick Switch (`Ctrl+G`)**: Automatically detects active Windows Open/Save (`#32770`) dialogs, jumps straight to the active Explorer folder, or injects any Flinx-searched folder/project path directly into the dialog (`Enter` or Right-Click → Send to File Dialog).
  - **Live Window Switcher & Lightweight Tiling (`w <query>`)**: Instantly switch open windows, toggle **Always on Top** (`Shift+Enter`), or snap Left / Right / Center 80% / Maximize / Close / Force-Kill.
  - **System Commands & Pomodoro / Countdown Timer**: Lock screen, turn off display, empty Recycle Bin, toggle Windows Dark/Light mode, flush DNS, mute/volume, plus `pomodoro` and `timer 10m Break` with a live top-bar countdown pill and native Windows completion notification.
- **Zero-Prefix Inline Dev Converters, Process Manager & Script Filter Plugins**:
  - Automatic inline evaluation: **Unix timestamp ↔ date**, **5-field Cron parser** (`cron 0 9 * * 1-5` with next 5 runs), **offline JWT decoder**, **radix / byte / unit / CSS `px↔rem` converters** (`255 to hex`, `128mb to kb`, `24px to rem`), math expressions, `#HEX` color swatches, and `:3000` port lookup/kill.
  - **Process Manager (`ps` / `kill`)**: Lists running processes sorted by memory usage with command-line preview; terminate safely with confirmation or reveal executable directory (`Shift+Enter`).
  - **Parameterized Scripts, Script Filter & Local Plugins**: Supports `{{arg}}` / `{{query}}` / `{{1}}` arguments, custom working directory, and built-in developer presets (`netip`, `envlist`, `ssh`, `gitb`, `dockerps`). Enable **Script Filter** mode to turn JSON stdout (`{"items":[...]}` or JSON array) into an interactive filterable list with 220ms debounced live re-query, `copy` / `paste` / `open_url` / `open_path` actions, and `Shift+Enter` secondary actions. Place local plugins in `<data_dir>/plugins/<name>/manifest.json` with built-in diagnostics in Settings (see [Local Plugin Guide](docs/plugins.md)).
  - **Command Cheatsheet (`?`)**: Type `?` or `? <keyword>` in the launcher to browse all available prefix commands and shortcuts for your platform and press Enter to fill the prefix.
- **Code Content Search (`grep`) & Everything (`es.exe`) Boost**:
  - Run `grep <pattern>` across configured workspaces or `<dir>\ grep <pattern>` while browsing a directory (with a one-click breadcrumb shortcut). Uses `rg` (ripgrep) when installed and automatically falls back to pure-Rust UTF-8 search, with live line highlighting in the preview pane.
  - Optional Windows **Everything (`es.exe`)** integration in Settings accelerates `f <query>` file searches, seamlessly falling back to the built-in index when unavailable.

### Module A: Smart Clipboard + Global Text Expander + Secret Redaction
- **Virtualized List & SQLite FTS5**: Smooth 60fps search across thousands of clipboard items with **custom tags**, **source-app filtering**, **live CSS color swatches (`#HEX` / `rgb()` / `hsl()`)**, pinning, inline editing, and privacy mask mode.
- **Global Text Expander**: Low-level Win32 `WH_KEYBOARD_LL` background engine — type `;keyword + Space/Tab` in any app to expand snippets with `{{date}}`, `{{time}}`, `{{clipboard}}`, and `{{cursor}}` cursor repositioning (auto-muted in password managers).
- **Sequential Paste Stack (`Alt+Shift+V`)**: Record or enqueue multiple items into a FIFO paste queue for rapid form filling.
- **Clipboard Image Preview & Actions**: Thumbnail preview, pin, enqueue to paste stack, reveal in Explorer, copy file path, and drag-out support.
- **One-Key Secret Redaction Paste (`Shift+Enter`)**: Automatically redacts private keys, API keys, JWTs, Bearer tokens, database URLs with credentials, private IPs, emails, and phone numbers, with custom regex rules.

### Core Platform, E2EE Sync & Dual Packaging
- **WebDAV AES-256-GCM E2EE Auto-Sync**: Optional passphrase encrypts remote payloads with AES-256-GCM + PBKDF2-HMAC-SHA256, paired with 4-second debounced background auto-sync and one-click JSON backup export/import.
- **Window & Appearance**: Default `960×640` (min `840×560`), draggable titlebar, resizable edges, opacity slider (`70%–100%`), Light/Dark/System themes, interactive hotkey recorder, and live memory/index diagnostics.
- **Built-in Auto-Updater**: Silent GitHub Releases check on startup with mandatory SHA-256 verification, zero-config multi-mirror automatic fallback with last-working route memory, and remote `update-mirrors.json` self-healing; supports one-click update for Windows NSIS/Portable builds and DMG download on macOS.
- **Dual Distribution**: Standard Windows NSIS installer (`Flinx-*-x64-setup.exe`) and green portable archive (`Flinx-*-windows-portable.zip`).

---

## Quick Tools & Actions

| Launcher Input | Action |
| --- | --- |
| `sql` | Format SQL (SQL, MySQL, PostgreSQL, SQLite, Transact-SQL, PL/SQL) |
| `regex` | Test JavaScript regular expressions with `i`, `m`, `s`, `u` flags (top 100 matches, 1s timeout) |
| `json 校验` | Real-time JSON syntax validation with error location |
| `qr` | Generate and copy QR code locally (up to 2048 UTF-8 bytes) |
| HTTP / HTTPS URL | Open link or generate QR code (common bare domains default to HTTPS) |

- **File Search Filters**: `f report ext:xlsx,csv`, `f project type:dir`, `f config type:file`. Right-click / `Ctrl+K` for text tools, path copy, and streaming SHA-256 checksums.
- **Windows Selection / One-Step Screen OCR / QR**:
  - `Alt+Shift+A` opens quick actions for UI Automation selected text (skips password fields and ignored apps).
  - `Alt+Shift+O` (local Windows OCR) and `Alt+Shift+Q` (offline QR decoding) recognize clipboard images directly, or automatically launch a native full-screen region snip overlay when no image is in the clipboard. Also triggerable from the launcher (`ocr` / `扫码`).
- **Clipboard Multi-Select Merge & Diff**: Select multiple text items to merge-copy/paste in order, or select two items for side-by-side line diff (respects privacy mask).

---

## Default Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Alt + Space` | Toggle main palette (customizable in Settings) |
| `Alt + V` | Jump directly to Smart Clipboard |
| `Ctrl + G` | File Dialog Quick Switch |
| `Alt + Shift + V` | Pop & paste next item from Paste Stack |
| `Tab` / `Ctrl + 1..3` | Switch modules |
| `Ctrl + ,` | Open Settings |
| `Alt + 1..9` | Instant launch top 9 launcher items |
| `Ctrl + K` / Right-Click | Open item context action menu |
| `Ctrl + P` | Toggle inline preview side pane |
| `→` / `Alt + ←` | Drill into folder / step up to parent directory |
| `Ctrl + Shift + C` | Copy selected file / app / project / process path |
| `Enter` / `Shift + Enter` | Primary / secondary action (redacted paste, always-on-top, reveal folder, VS Code) |
| `Esc` | Clear query / close menu / hide window |

---

## Project Structure

```text
flinx/
├── crates/
│   ├── flinx-db/          # SQLite WAL + FTS5 persistence (clipboard, tags, snippets, scripts, frecency, sync)
│   ├── flinx-clipboard/   # Secret redaction engine, format transforms, global text expander & SendInput paste
│   └── flinx-launcher/    # Pinyin search, full-disk index, Everything boost, grep, Script Filter & Windows integration
├── src-tauri/             # Tauri v2 shell, tray, global shortcuts, E2EE sync & domain command modules
├── src/                   # React 19 + TypeScript + Tailwind v4 UI + Vitest unit tests
├── scripts/               # Offline MUI2 NSIS installer script & dual-artifact release bundler
└── docs/                  # macOS guide & real-app screenshots
```

---

## Local Development & Packaging

```bash
# Install frontend dependencies
pnpm install

# Start development server with hot reload
pnpm tauri dev

# Run frontend unit tests, production build & full Rust workspace tests
pnpm test
pnpm build
cargo test --workspace

# Build Windows NSIS installer + Portable ZIP
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1
```
