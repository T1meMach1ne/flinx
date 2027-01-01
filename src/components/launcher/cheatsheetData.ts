export type CheatsheetCategory = "search" | "dev" | "system" | "shortcut";

export interface CheatsheetEntry {
  id: string;
  prefix: string;
  label: string;
  description: string;
  example: string;
  category: CheatsheetCategory;
  insertText?: string;
  platforms?: ("windows" | "macos")[];
}

export const CHEATSHEET_CATEGORIES: { id: CheatsheetCategory; label: string }[] = [
  { id: "search", label: "搜索与定位" },
  { id: "dev", label: "开发与文本工具" },
  { id: "system", label: "系统与效率" },
  { id: "shortcut", label: "核心快捷键" },
];

export const COMMAND_CHEATSHEET: CheatsheetEntry[] = [
  // 搜索与定位
  {
    id: "cmd-file",
    prefix: "f / ext: / type:",
    label: "全盘文件搜索与过滤",
    description: "按文件名、扩展名（ext:）或类型（type:dir / type:file）快速检索本地文件",
    example: "f report ext:pdf",
    category: "search",
    insertText: "f ",
  },
  {
    id: "cmd-ide-project",
    prefix: "p",
    label: "IDE 最近项目",
    description: "搜索并直达 VS Code、Cursor、JetBrains 等 IDE 最近打开的项目",
    example: "p flinx",
    category: "search",
    insertText: "p ",
  },
  {
    id: "cmd-bookmark",
    prefix: "bm",
    label: "浏览器书签",
    description: "快速检索本地 Chrome / Edge 等浏览器书签并回车打开",
    example: "bm github",
    category: "search",
    insertText: "bm ",
  },
  {
    id: "cmd-window",
    prefix: "w",
    label: "窗口切换与管理",
    description: "搜索当前打开的桌面窗口，支持快速激活、置顶与左右分屏",
    example: "w vscode",
    category: "search",
    insertText: "w ",
    platforms: ["windows"],
  },
  {
    id: "cmd-grep",
    prefix: "grep",
    label: "代码全文检索",
    description: "在工作区或指定目录下进行代码全文搜索，并支持原地高亮预览",
    example: "grep useEffect",
    category: "search",
    insertText: "grep ",
  },

  // 开发与文本工具
  {
    id: "cmd-port",
    prefix: ":3000 / port",
    label: "端口占用查询与释放",
    description: "按端口号或进程名查看本机监听端口，回车确认即可结束占用进程",
    example: ":3000",
    category: "dev",
    insertText: ":",
  },
  {
    id: "cmd-cron",
    prefix: "cron",
    label: "Cron 表达式解析",
    description: "将 Cron 表达式解释为中文可读描述并展示后续触发时间",
    example: "cron 0 9 * * 1-5",
    category: "dev",
    insertText: "cron ",
  },
  {
    id: "cmd-sql",
    prefix: "sql",
    label: "SQL 格式化工具",
    description: "打开内联 SQL 格式化面板，一键美化与整理查询语句",
    example: "sql",
    category: "dev",
    insertText: "sql",
  },
  {
    id: "cmd-regex",
    prefix: "regex",
    label: "正则表达式测试",
    description: "打开正则测试工具，实时高亮匹配结果与捕获分组",
    example: "regex",
    category: "dev",
    insertText: "regex",
  },
  {
    id: "cmd-json",
    prefix: "json",
    label: "JSON 格式化 / 压缩 / 校验",
    description: "对当前剪贴板 JSON 执行美化/压缩，或输入 json校验 打开校验面板",
    example: "json",
    category: "dev",
    insertText: "json",
  },
  {
    id: "cmd-qr",
    prefix: "qr",
    label: "二维码生成",
    description: "将文本或网址生成二维码（粘贴 URL 时也会自动提示生成）",
    example: "qr",
    category: "dev",
    insertText: "qr",
  },
  {
    id: "cmd-inline-convert",
    prefix: "时间戳 / JWT / 进制 / 单位",
    label: "内联智能换算与解码",
    description: "直接输入 Unix 时间戳、JWT Token、十六进制、单位换算或算式即时出结果",
    example: "1700000000 / 0xff / 100km to mi",
    category: "dev",
    insertText: "0xff",
  },

  // 系统与效率
  {
    id: "cmd-process",
    prefix: "ps / kill",
    label: "进程内存排行与终止",
    description: "按内存占用降序列出本机进程，支持按名称筛选并确认结束",
    example: "ps node",
    category: "system",
    insertText: "ps ",
  },
  {
    id: "cmd-timer",
    prefix: "timer / pomodoro",
    label: "倒计时与番茄钟",
    description: "启动后台倒计时或 25 分钟番茄钟，到期自动弹出桌面提醒",
    example: "timer 25m 专注编码",
    category: "system",
    insertText: "timer 25m ",
  },
  {
    id: "cmd-ocr",
    prefix: "ocr / 扫码",
    label: "框选截图 OCR 与扫码",
    description: "框选屏幕区域调用系统离线 OCR 提取文字，或识别屏幕二维码",
    example: "ocr",
    category: "system",
    insertText: "ocr",
    platforms: ["windows"],
  },

  // 核心快捷键
  {
    id: "sc-launcher",
    prefix: "Alt+Space",
    label: "唤起 / 隐藏启动器",
    description: "全局呼出或隐藏 Flinx 主面板（macOS 默认 ⌘+Shift+Space）",
    example: "Alt+Space",
    category: "shortcut",
  },
  {
    id: "sc-clipboard",
    prefix: "Alt+V",
    label: "打开剪贴板历史",
    description: "直达剪贴板历史面板，支持全文检索、AI 脱敏与多选合并（macOS 默认 ⌘+Shift+V）",
    example: "Alt+V",
    category: "shortcut",
  },
  {
    id: "sc-quick-switch",
    prefix: "Ctrl+G",
    label: "文件对话框 Quick Switch",
    description: "将当前选中的文件夹路径一键发送到活动的系统打开/保存对话框",
    example: "Ctrl+G",
    category: "shortcut",
    platforms: ["windows"],
  },
  {
    id: "sc-paste-stack",
    prefix: "Alt+Shift+V",
    label: "顺序粘贴栈 (Paste Stack)",
    description: "连续复制多项内容后按顺序逐条粘贴（macOS 默认 ⌘+Shift+B）",
    example: "Alt+Shift+V",
    category: "shortcut",
  },
  {
    id: "sc-quick-capture",
    prefix: "Alt+Shift+A / O / Q",
    label: "划词动作 / 截图 OCR / 截图扫码",
    description: "A 触发选中文本快捷动作，O 框选截图 OCR 识字，Q 框选截图识别二维码",
    example: "Alt+Shift+O",
    category: "shortcut",
  },
  {
    id: "sc-action-menu",
    prefix: "Ctrl+K",
    label: "更多操作菜单",
    description: "打开当前选中项的上下文操作菜单（等同右键，macOS 为 ⌘+K）",
    example: "Ctrl+K",
    category: "shortcut",
  },
  {
    id: "sc-preview",
    prefix: "Ctrl+P",
    label: "切换原地预览面板",
    description: "在右侧展开或收起文件、代码命中行、片段与脚本的原地预览（macOS 为 ⌘+P）",
    example: "Ctrl+P",
    category: "shortcut",
  },
  {
    id: "sc-dir-nav",
    prefix: "→ / Alt+←",
    label: "目录钻取与返回上级",
    description: "选中文件夹或项目时按 → 进入浏览，按 Alt+←（macOS 为 ⌥+←）返回上级目录",
    example: "→ / Alt+←",
    category: "shortcut",
  },
  {
    id: "sc-copy-path",
    prefix: "Ctrl+Shift+C",
    label: "复制完整路径",
    description: "快速复制当前选中文件、应用、项目或进程的完整路径（macOS 为 ⌘+Shift+C）",
    example: "Ctrl+Shift+C",
    category: "shortcut",
  },
];

export function isCheatsheetQuery(raw: string): boolean {
  return raw.trimStart().startsWith("?");
}

export function filterCheatsheet(rawQuery: string, isMac: boolean): CheatsheetEntry[] {
  const platform = isMac ? "macos" : "windows";
  const visible = COMMAND_CHEATSHEET.filter(
    (entry) => !entry.platforms || entry.platforms.includes(platform)
  );
  const keyword = rawQuery.trimStart().replace(/^\?+/, "").trim().toLowerCase();
  if (!keyword) return visible;
  const terms = keyword.split(/\s+/);
  return visible.filter((entry) => {
    const haystack = `${entry.prefix} ${entry.label} ${entry.description} ${entry.example}`.toLowerCase();
    return terms.every((term) => haystack.includes(term));
  });
}
