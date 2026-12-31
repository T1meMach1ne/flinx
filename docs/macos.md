# Flinx for macOS

当前为待原生验证的源码。以 macOS 14.0 为部署基线，兼顾 [Tailwind 4 的 Safari 16.4 要求](https://tailwindcss.com/docs/compatibility) 和当前依赖。尚未实测最低可运行版本。保留 Windows 的独立配置。

## 本机构建

准备 Mac、Xcode 命令行工具和 macOS 14 或更新的 SDK、Rust stable、Node 24 和 pnpm 10。用 `rustup target list --installed` 确认对应的 Rust 目标已安装。建议使用隔离的测试账户，避免触及日常剪贴板和索引。每种架构单独构建和验收。

```bash
pnpm install --frozen-lockfile
cargo test --locked --workspace --lib -- --skip math_edge_cases_and_live_system_scanners --skip lists_processes_and_previews_files_safely
bash scripts/build-macos.sh arm64
bash scripts/build-macos.sh x86_64
```

脚本使用 [Tauri 原生打包](https://v2.tauri.app/distribute/dmg/)，在 `target/<目标>/release/bundle/` 下生成 `macos/Flinx.app` 和 `dmg/*.dmg`，检查时间、架构和磁盘映像。目标分别为 `aarch64-apple-darwin` 和 `x86_64-apple-darwin`。本流程不发布、不安装，无通用包承诺。外部分发仍须完成 [签名与公证](https://v2.tauri.app/distribute/sign/macos/) 和干净系统验收。

## 验收

1. 用本机架构打开应用，检查菜单栏、原生缩放、最小 840×560、默认 960×640、关闭后重新唤出、退出。测试 Command+Shift+Space、Command+Shift+V 和 Command+Shift+B，有冲突时在设置改键。测试登录启动和关闭登录启动。
2. 测试 /Applications、~/Applications、~/Projects 与含空格、中文的文件夹。检查 Finder 定位、面包屑、右方向键、Command+P 预览和缺失 IDE 的报错。受系统保护的文件夹可能需要在“隐私与安全性”单独授权，拒绝后索引可能不完整。
3. 在隔离账户用测试文本和图片验证复制、手动片段、遮罩、共享引用、置顶、清空与重启。自动粘贴需[允许辅助功能](https://support.apple.com/guide/mac-help/allow-accessibility-apps-to-access-your-mac-mh43185/mac)，拒绝时应提示并保留栈项。允许后从文本编辑器唤出 Flinx，检查发送到目标应用，切换目标或剪贴板后应取消。系统[发出事件](https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:))后仍需核对目标实际接收。
4. 排除项填写 Bundle ID。后台按[剪贴板变化计数](https://developer.apple.com/documentation/appkit/nspasteboard/changecount)读取，结合[前台应用](https://developer.apple.com/documentation/appkit/nsworkspace/frontmostapplication)判断来源。快速切换应用或后台写入时可能误判，排除规则不能保证敏感数据隔离。
5. 默认目录为 `~/Library/Application Support/dev.flinx.desktop`。可在可写独立目录中放置 Flinx.app 和同级 `flinx.portable` 标记，数据在同级 `flinx-data`。不要直接从只读 DMG 做便携测试。验证退出重开后目录、草稿保存、遮罩和缓存回收，确认应用包未改写。不要在同一目录混用多个实例。

## 平台差异

没有启用全局文本展开钩子、Windows 窗口操作、系统控制、管理员启动、文件对话框跳转、Everything (`es.exe`) 文件加速以及 Windows 本地截图 OCR / 二维码识别。手动片段、Script Filter 插件、代码全文检索 (`grep`) 与剪贴板增强均跨平台保留。脚本使用 sh 和 PATH 可见的 python3，不把 PowerShell 或 CMD 脚本当作 sh 执行。此版面向普通桌面分发，未申请 App Sandbox 特权。
