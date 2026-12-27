# Changelog

All notable changes to **Flint** are documented in this file.

## [0.2.0] - 2026-12-27

### Added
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
- **Media Box Batch Queue & Screenshot OCR**:
  - Multi-image drag-and-drop & native file picker batch compression/WebP/EXIF stripping, plus one-click Windows Snipping Tool → WinRT Offline OCR.

## [0.1.0] - 2026-12-27

### Added
- Initial Rust + Tauri v2 + React 19 release combining Listary-style Launcher (Pinyin + native Windows icons + multi-drive local file search + right-click/`Ctrl+K` action menu), Smart Clipboard with SQLite FTS5 & AI Redaction, and pure-Rust Media Processing + Windows WinRT Offline OCR.
