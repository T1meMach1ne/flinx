import { isMac, primary, primaryPressed, directoryQuery } from "../platform";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  AppWindow,
  ArrowUp,
  Bookmark,
  Calculator,
  ChevronRight,
  Clock,
  Code2,
  Columns2,
  Copy,
  CornerDownLeft,
  Edit3,
  ExternalLink,
  Eye,
  File,
  FileCode2,
  Folder,
  FolderGit2,
  FolderInput,
  FolderOpen,
  Globe,
  Hash,
  ScanText,
  ScanQrCode,
  KeyRound,
  Maximize2,
  MoreHorizontal,
  Network,
  Pin,
  Plus,
  Power,
  RefreshCw,
  Send,
  Shield,
  Skull,
  Sparkles,
  Terminal,
  Timer,
  Trash2,
  Wifi,
  X,
} from "lucide-react";
import type {
  AppEntry,
  BookmarkEntry,
  FileEntry,
  FilePreview,
  GitProject,
  IdeProject,
  LauncherSearchResult,
  ParsedTimerSpec,
  PortInfo,
  ProcessEntry,
  QuickUtilityResult,
  ScriptCommand,
  ScriptPreset,
  ScriptRunResult,
  Snippet,
  SystemCommandEntry,
  TransformAction,
  WindowEntry,
} from "../types/flinx";

import type { FileAction } from "./QuickActions";
import { type Tool, toolLabels, webAddress } from "./textCommands";

interface LauncherViewProps {
  onTool: (tool: Tool, value?: string) => void;
  onFileAction: (path: string, action: FileAction) => void;
  query: string;
  onSetQuery: (next: string) => void;
  onNotify: (msg: string) => void;
}

type BuiltinCmd = {
  id: string;
  title: string;
  subtitle: string;
  keywords: string;
  icon: "uuid" | "ts" | "pwd" | "ip" | "ports" | "processes" | "new_snippet" | "new_script" | "refresh" | "transform";
  transform?: TransformAction;
  tool?: Tool;
  url?: string;
};

const TEXT_ACTIONS: [TransformAction, string, string][] = [
  ["json_pretty", "JSON 格式化", "json pretty format 美化"],
  ["json_minify", "JSON 压缩", "json min minify compact"],
  ["base64_encode", "Base64 编码", "base64 b64 encode"],
  ["base64_decode", "Base64 解码", "base64 b64 decode"],
  ["url_encode", "URL 编码", "url encode 网址"],
  ["url_decode", "URL 解码", "url decode 网址"],
  ["trim_lines", "逐行去空白", "trim 清理 空格"],
  ["unique_lines", "按行去重", "uniq unique dedup 去重 重复行"],
  ["remove_blank_lines", "删除空行", "blank 空行 清理"],
  ["uppercase", "转为大写", "upper uppercase"],
  ["lowercase", "转为小写", "lower lowercase"],
  ["sha256", "SHA-256 摘要", "sha256 hash"],
  ["timestamp_to_date", "时间戳转日期", "timestamp date"],
  ["date_to_timestamp", "日期转时间戳", "date timestamp"],
];

const BUILTIN_COMMANDS: BuiltinCmd[] = [
  {
    id: "uuid",
    title: "生成 UUID v4",
    subtitle: "随机 128-bit 唯一标识并复制",
    keywords: "uuid guid id 随机",
    icon: "uuid",
  },
  {
    id: "ts",
    title: "当前 Unix 时间戳",
    subtitle: "获取秒/毫秒时间戳并复制",
    keywords: "timestamp ts now time 时间戳",
    icon: "ts",
  },
  {
    id: "pwd",
    title: "生成 20 位强密码",
    subtitle: "CSPRNG 随机密码并复制",
    keywords: "password pwd pass 密码",
    icon: "pwd",
  },
  {
    id: "ip",
    title: "查看本机局域网 IP",
    subtitle: "获取当前活动网卡 IPv4 并复制",
    keywords: "ip myip network 本机",
    icon: "ip",
  },
  {
    id: "ports",
    title: "查看本地监听端口",
    subtitle: "输入 :3000 可快速过滤并结束进程",
    keywords: "port ports netstat 端口 进程 kill",
    icon: "ports",
  },
  {
    id: "processes",
    title: "进程管理与内存排行 (ps / kill)",
    subtitle: "输入 ps 或 kill <名称> 按内存排序，确认后终止进程",
    keywords: "ps proc kill task process memory 进程 内存 杀进程",
    icon: "processes",
  },
  {
    id: "new_snippet",
    title: "新建快捷片段 / 全局自动展开词",
    subtitle: "支持 {{date}} {{uuid}} {{clipboard}} {{cursor}} 与全局 ;展开",
    keywords: "snippet template prompt expander 新建 片段 自动展开",
    icon: "new_snippet",
  },
  {
    id: "new_script",
    title: "新建自定义脚本命令（支持 {{arg}} 传参）",
    subtitle: isMac ? "Shell / Python 3" : "注册 PowerShell / CMD / Python 命令并一键套用开发者预设",
    keywords: "script command shell powershell python 新建 脚本 参数",
    icon: "new_script",
  },
  {
    id: "refresh",
    title: "刷新应用、IDE、书签与全盘文件索引",
    subtitle: "重新扫描应用、VS Code/Cursor/JetBrains、浏览器书签与全盘文件",
    keywords: "refresh reload reindex 刷新 索引",
    icon: "refresh",
  },
];

type UnifiedItem =
  | { kind: "timer"; id: string; section: string; score: number; data: ParsedTimerSpec }
  | { kind: "utility"; id: string; section: string; score: number; data: QuickUtilityResult }
  | { kind: "port"; id: string; section: string; score: number; data: PortInfo }
  | { kind: "process"; id: string; section: string; score: number; data: ProcessEntry }
  | { kind: "window"; id: string; section: string; score: number; data: WindowEntry }
  | { kind: "syscmd"; id: string; section: string; score: number; data: SystemCommandEntry }
  | { kind: "app"; id: string; section: string; score: number; data: AppEntry }
  | { kind: "ide"; id: string; section: string; score: number; data: IdeProject }
  | { kind: "project"; id: string; section: string; score: number; data: GitProject }
  | { kind: "bookmark"; id: string; section: string; score: number; data: BookmarkEntry }
  | { kind: "file"; id: string; section: string; score: number; data: FileEntry }
  | { kind: "snippet"; id: string; section: string; score: number; data: Snippet }
  | { kind: "script"; id: string; section: string; score: number; data: ScriptCommand }
  | { kind: "builtin"; id: string; section: string; score: number; data: BuiltinCmd }
  | {
      kind: "web";
      id: string;
      section: string;
      score: number;
      engineName: string;
      query: string;
      url: string;
    };

interface ContextAction {
  id: string;
  label: string;
  shortcut?: string;
  danger?: boolean;
  icon: typeof Copy;
  run: () => void | Promise<void>;
}

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function HighlightedText({ text, indices }: { text: string; indices?: number[] }) {
  if (!indices || indices.length === 0) {
    return <>{text}</>;
  }
  const set = new Set(indices);
  return (
    <>
      {Array.from(text).map((ch, i) =>
        set.has(i) ? (
          <span key={i} className="font-semibold text-amber-300">
            {ch}
          </span>
        ) : (
          <span key={i}>{ch}</span>
        )
      )}
    </>
  );
}

function appMonogram(name: string): string {
  const words = name.trim().split(/[\s\-_]+/).filter(Boolean);
  if (words.length >= 2) {
    return (words[0][0] + words[1][0]).toUpperCase();
  }
  return name.trim().slice(0, 2).toUpperCase();
}

function monogramHue(name: string): string {
  const palette = [
    "from-amber-400/25 to-orange-500/20 text-amber-300 border-amber-500/30",
    "from-sky-400/25 to-blue-500/20 text-sky-300 border-sky-500/30",
    "from-emerald-400/25 to-teal-500/20 text-emerald-300 border-emerald-500/30",
    "from-rose-400/25 to-pink-500/20 text-rose-300 border-rose-500/30",
    "from-violet-400/25 to-indigo-500/20 text-violet-300 border-violet-500/30",
  ];
  let hash = 0;
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) | 0;
  return palette[Math.abs(hash) % palette.length];
}

function fileExtBadge(name: string): { label: string; color: string } | null {
  const idx = name.lastIndexOf(".");
  if (idx <= 0 || idx === name.length - 1) return null;
  const ext = name.slice(idx + 1).toLowerCase();
  if (["rs", "toml"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-orange-300 bg-orange-500/15 border-orange-500/30" };
  if (["ts", "tsx", "js", "jsx"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-sky-300 bg-sky-500/15 border-sky-500/30" };
  if (["json", "yaml", "yml", "xml"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-amber-300 bg-amber-500/15 border-amber-500/30" };
  if (["md", "txt", "log"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-zinc-300 bg-white/8 border-white/15" };
  if (["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-rose-300 bg-rose-500/15 border-rose-500/30" };
  if (["png", "jpg", "jpeg", "webp", "svg", "gif"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-emerald-300 bg-emerald-500/15 border-emerald-500/30" };
  if (["zip", "7z", "rar", "tar", "gz"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-violet-300 bg-violet-500/15 border-violet-500/30" };
  if (ext.length <= 4)
    return { label: ext.toUpperCase(), color: "text-zinc-400 bg-white/6 border-white/10" };
  return null;
}

function formatMemoryMb(mb: number): string {
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB`;
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function formatModifiedTime(ms?: number | null): string | null {
  if (!ms) return null;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function parsePathBreadcrumbs(raw: string): { label: string; target: string }[] | null {
  const trimmed = raw.trim();
  if (isMac) {
    const root = trimmed.startsWith("~/") ? "~/" : trimmed.startsWith("/") ? "/" : null;
    if (!root) return null;
    const crumbs = [{ label: root, target: root }];
    let path = root;
    for (const label of trimmed.slice(root.length).split("/").slice(0, -1).filter(Boolean)) {
      path += label + "/";
      crumbs.push({ label, target: path });
    }
    return crumbs;
  }
  if (!/^[a-zA-Z]:[\\/]/.test(trimmed)) return null;
  const normalized = trimmed.replace(/\//g, "\\");
  const lastSep = normalized.lastIndexOf("\\");
  const dirPart = lastSep >= 2 ? normalized.slice(0, lastSep + 1) : `${normalized.slice(0, 2)}\\`;
  const parts = dirPart.split("\\").filter(Boolean);
  if (parts.length === 0) return null;
  const crumbs: { label: string; target: string }[] = [];
  let acc = "";
  for (let i = 0; i < parts.length; i++) {
    acc = i === 0 ? `${parts[0]}\\` : `${acc}${parts[i]}\\`;
    crumbs.push({ label: parts[i], target: acc });
  }
  return crumbs;
}

function parentDirectoryQuery(raw: string): string | null {
  const crumbs = parsePathBreadcrumbs(raw);
  if (!crumbs) return null;
  if (isMac) return crumbs.at(raw.trim().endsWith("/") ? -2 : -1)?.target ?? null;
  if (crumbs.length <= 1) return null;
  const normalized = raw.trim().replace(/\//g, "\\");
  // If user has typed a filter after trailing `\`, first clear filter to current dir; otherwise step up.
  if (!normalized.endsWith("\\")) {
    return crumbs[crumbs.length - 1].target;
  }
  return crumbs[crumbs.length - 2].target;
}

export default function LauncherView({ query, onSetQuery, onNotify, onFileAction, onTool }: LauncherViewProps) {
  const [data, setData] = useState<LauncherSearchResult | null>(null);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [showAllPorts, setShowAllPorts] = useState(false);
  const [manualPorts, setManualPorts] = useState<PortInfo[]>([]);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [previewData, setPreviewData] = useState<FilePreview | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const previewSeqRef = useRef(0);
  const [showSnippetForm, setShowSnippetForm] = useState(false);
  const [editingSnippetId, setEditingSnippetId] = useState<number | null>(null);
  const [snipTitle, setSnipTitle] = useState("");
  const [snipKeyword, setSnipKeyword] = useState("");
  const [snipCategory, setSnipCategory] = useState("dev");
  const [snipBody, setSnipBody] = useState("");
  const [showScriptForm, setShowScriptForm] = useState(false);
  const [editingScriptId, setEditingScriptId] = useState<number | null>(null);
  const [scriptTitle, setScriptTitle] = useState("");
  const [scriptKeyword, setScriptKeyword] = useState("");
  const [scriptShell, setScriptShell] = useState(isMac ? "sh" : "powershell");
  const [scriptWorkDir, setScriptWorkDir] = useState("");
  const [scriptBody, setScriptBody] = useState("");
  const [scriptPresets, setScriptPresets] = useState<ScriptPreset[]>([]);
  const [scriptOutput, setScriptOutput] = useState<{
    title: string;
    result: ScriptRunResult;
  } | null>(null);
  const [runningScript, setRunningScript] = useState(false);
  const [lastGenerated, setLastGenerated] = useState<QuickUtilityResult | null>(null);
  const [menuState, setMenuState] = useState<{
    item: UnifiedItem;
    x: number;
    y: number;
    origin: string;
    activeActionIdx: number;
  } | null>(null);
  const itemRefs = useRef<Array<HTMLDivElement | null>>([]);
  const querySeqRef = useRef(0);
  const [pendingKill, setPendingKill] = useState<{ name: string; pid: number; port?: number } | null>(null);
  const killDialog = useRef<HTMLDialogElement>(null);
  const killing = useRef(false);
  useEffect(() => {
    if (!pendingKill) return;
    const dialog = killDialog.current!;
    dialog.showModal();
    dialog.querySelector("button")?.focus();
    const clear = () => setPendingKill(null);
    window.addEventListener("blur", clear);
    return () => { window.removeEventListener("blur", clear); dialog.close(); };
  }, [pendingKill]);

  useEffect(() => {
    if (!isTauri()) return;
    if (isMac) return;
    invoke<ScriptPreset[]>("get_script_presets")
      .then(setScriptPresets)
      .catch(() => {});
  }, []);

  const fetchLauncher = useCallback(async () => {
    const seq = ++querySeqRef.current;
    if (!isTauri()) {
      setData({
        utilities: [],
        ports: [],
        apps: [],
        projects: [],
        ide_projects: [],
        bookmarks: [],
        windows: [],
        system_commands: [],
        snippets: [],
        files: [],
      });
      return;
    }
    try {
      const res = await invoke<LauncherSearchResult>("launcher_query", { query });
      if (querySeqRef.current === seq) {
        setData(res);
      }
    } catch {
      if (querySeqRef.current === seq) {
        setData(null);
      }
    }
  }, [query]);

  useEffect(() => {
    fetchLauncher();
    setMenuState(null);
    if (query.trim()) {
      setLastGenerated(null);
    }
  }, [fetchLauncher, query]);

  useEffect(() => {
    if (!data?.indexing_files) return;
    const timer = window.setInterval(() => {
      fetchLauncher();
    }, 1000);
    return () => window.clearInterval(timer);
  }, [data?.indexing_files, fetchLauncher]);

  const loadManualPorts = useCallback(async () => {
    if (!isTauri()) return;
    try {
      const ports = await invoke<PortInfo[]>("list_ports", { filter: null });
      setManualPorts(ports);
      setShowAllPorts(true);
      onNotify(`已加载 ${ports.length} 个本地监听端口`);
    } catch (e) {
      onNotify(String(e));
    }
  }, [onNotify]);

  const items: UnifiedItem[] = useMemo(() => {
    const list: UnifiedItem[] = [];
    const q = query.trim().toLowerCase();

    if (lastGenerated && !q) {
      list.push({
        kind: "utility",
        id: `gen-${lastGenerated.value}`,
        section: "即时结果",
        score: 9999,
        data: lastGenerated,
      });
    }

    if (data) {
      if (data.timer_spec) {
        list.push({
          kind: "timer",
          id: `timer-${data.timer_spec.seconds}-${data.timer_spec.label}`,
          section: "番茄钟与倒计时",
          score: 9700,
          data: data.timer_spec,
        });
      }

      if (data.web_match) {
        list.push({
          kind: "web",
          id: `web-kw-${data.web_match.keyword}-${data.web_match.query}`,
          section: "快捷网页搜索",
          score: 9500,
          engineName: data.web_match.engine_name,
          query: data.web_match.query,
          url: data.web_match.url,
        });
      }

      for (let i = 0; i < data.utilities.length; i++) {
        list.push({
          kind: "utility",
          id: `util-${i}-${data.utilities[i].value.slice(0, 24)}`,
          section: "即时计算与智能换算",
          score: 9000 - i,
          data: data.utilities[i],
        });
      }

      const activePorts = data.ports.length > 0 ? data.ports : showAllPorts ? manualPorts : [];
      for (const p of activePorts.slice(0, 15)) {
        list.push({
          kind: "port",
          id: `port-${p.protocol}-${p.port}-${p.pid}`,
          section: "本地监听端口",
          score: 8000,
          data: p,
        });
      }

      for (const proc of data.processes ?? []) {
        list.push({
          kind: "process",
          id: `proc-${proc.pid}`,
          section: q === "ps" || q === "proc" || q === "kill" ? "进程内存排行 (按占用降序)" : "匹配进程",
          score: 7900 + (proc.score ?? 0),
          data: proc,
        });
      }

      if (q) {
        const ranked: UnifiedItem[] = [];
        for (const w of data.windows ?? []) {
          ranked.push({
            kind: "window",
            id: `win-${w.hwnd}`,
            section: q === "w" || q.startsWith("w ") || q.startsWith("win") ? "当前打开窗口" : "最佳匹配",
            score: w.score ?? 500,
            data: w,
          });
        }
        for (const sc of data.system_commands ?? []) {
          ranked.push({
            kind: "syscmd",
            id: `sys-${sc.id}`,
            section: "最佳匹配",
            score: sc.score ?? 400,
            data: sc,
          });
        }
        for (const app of data.apps) {
          ranked.push({
            kind: "app",
            id: `app-${app.path}`,
            section: "最佳匹配",
            score: app.score ?? 0,
            data: app,
          });
        }
        for (const ide of data.ide_projects ?? []) {
          ranked.push({
            kind: "ide",
            id: `ide-${ide.ide}-${ide.path}`,
            section: q === "p" || q.startsWith("p ") || q.startsWith("ide") ? "IDE 最近项目" : "最佳匹配",
            score: ide.score ?? 0,
            data: ide,
          });
        }
        for (const proj of data.projects) {
          ranked.push({
            kind: "project",
            id: `proj-${proj.path}`,
            section: "最佳匹配",
            score: proj.score ?? 0,
            data: proj,
          });
        }
        for (const bm of data.bookmarks ?? []) {
          ranked.push({
            kind: "bookmark",
            id: `bm-${bm.url}`,
            section: q === "bm" || q.startsWith("bm ") ? "浏览器书签" : "最佳匹配",
            score: bm.score ?? 0,
            data: bm,
          });
        }
        for (const f of data.files ?? []) {
          ranked.push({
            kind: "file",
            id: `file-${f.path}`,
            section: (isMac ? q.startsWith("/") || q.startsWith("~/") : /^[a-z]:[\\/]/i.test(q)) ? "目录浏览" : "最佳匹配",
            score: f.score ?? 0,
            data: f,
          });
        }
        for (const s of data.snippets) {
          ranked.push({
            kind: "snippet",
            id: `snip-${s.id}`,
            section: "最佳匹配",
            score: s.score ?? 0,
            data: s,
          });
        }
        for (const sc of data.scripts ?? []) {
          ranked.push({
            kind: "script",
            id: `script-${sc.id}`,
            section: "最佳匹配",
            score: sc.score ?? 0,
            data: sc,
          });
        }
        ranked.sort((a, b) => b.score - a.score);
        list.push(...ranked.slice(0, (isMac ? q.startsWith("/") || q.startsWith("~/") : /^[a-z]:[\\/]/i.test(q)) ? 80 : 22));
      } else {
        for (const app of data.apps) {
          list.push({
            kind: "app",
            id: `app-${app.path}`,
            section: "常用应用",
            score: app.score ?? 0,
            data: app,
          });
        }
        for (const ide of (data.ide_projects ?? []).slice(0, 4)) {
          list.push({
            kind: "ide",
            id: `ide-${ide.ide}-${ide.path}`,
            section: "IDE 最近项目",
            score: ide.score ?? 0,
            data: ide,
          });
        }
        for (const proj of data.projects) {
          list.push({
            kind: "project",
            id: `proj-${proj.path}`,
            section: "Git 工作区",
            score: proj.score ?? 0,
            data: proj,
          });
        }
        for (const sc of data.scripts ?? []) {
          list.push({
            kind: "script",
            id: `script-${sc.id}`,
            section: "自定义脚本",
            score: sc.score ?? 0,
            data: sc,
          });
        }
        for (const s of data.snippets) {
          list.push({
            kind: "snippet",
            id: `snip-${s.id}`,
            section: "快捷片段",
            score: s.score ?? 0,
            data: s,
          });
        }
      }
    }

    const isSpecializedPrefix =
      (isMac ? q.startsWith("/") || q.startsWith("~/") : q === "w" || q.startsWith("w ")) ||
      q === "ps" ||
      q.startsWith("ps ") ||
      q === "proc" ||
      q.startsWith("proc ") ||
      q === "kill" ||
      q.startsWith("kill ") ||
      q === "bm" ||
      q.startsWith("bm ") ||
      q === "p" ||
      q.startsWith("p ") ||
      q.startsWith("f ") ||
      q.startsWith("file ") ||
      /^[a-z]:/i.test(q);

    if (!isSpecializedPrefix) {
      const words = q.split(/\s+/);
      const matches = (title: string, keywords: string) => {
        const haystack = (title + " " + keywords).toLowerCase();
        return words.every(word => haystack.includes(word));
      };
      if (q.length >= 2) {
        const actions: UnifiedItem[] = [];
        for (const [transform, title, keywords] of TEXT_ACTIONS) {
          if (!matches(title, keywords + " 剪贴板 转换 clip")) continue;
          actions.push({
            kind: "builtin", id: "transform-" + transform, section: "剪贴板动作", score: 100,
            data: { id: transform, transform, title, keywords, subtitle: "当前剪贴板文本", icon: "transform" },
          });
        }
        const explicit = ["json", "base64", "b64", "url", "sha256", "trim", "clip", "剪贴板", "转换", "去重", "空行", "uniq", "dedup"];
        if (words.some(word => explicit.includes(word)) ||
            actions.some(item => item.kind === "builtin" && item.data.title.toLowerCase() === q)) {
          list.unshift(...actions);
        } else {
          list.push(...actions);
        }
      }
      const address = data?.files.some(file => file.name.toLowerCase() === q) ? null : webAddress(query);
      const commands: [Tool, string[]][] = [
        ["sql", ["sql", "格式化sql", "sql格式化"]],
        ["regex", ["regex", "regexp", "正则", "正则测试"]],
        ["validate", ["json校验", "json验证", "jsoncheck", "校验json"]],
        ["generate", ["qr", "qrcode", "二维码", "生成二维码"]],
      ];
      for (const [tool, aliases] of commands) {
        if (!aliases.includes(q.replace(/\s+/g, "")) && !(address && tool === "generate")) continue;
        list.unshift({ kind: "builtin", id: "tool-" + tool, section: "快捷动作", score: 110,
          data: { id: tool, title: toolLabels[tool], tool, url: address ?? undefined, subtitle: address ?? "文本工具", keywords: "", icon: "transform" } });
      }
      if (address) list.unshift({ kind: "builtin", id: "open-link", section: "快捷动作", score: 120,
        data: { id: "open-link", title: "打开链接", url: address, subtitle: address, keywords: "", icon: "transform" } });
      const matchedBuiltins = BUILTIN_COMMANDS.filter(cmd => matches(cmd.title, cmd.keywords));
      for (const cmd of matchedBuiltins.slice(0, q ? 3 : 5)) {
        list.push({
          kind: "builtin",
          id: `builtin-${cmd.id}`,
          section: "内置命令",
          score: 100,
          data: cmd,
        });
      }
    }

    if (
      q.length >= 2 &&
      !isSpecializedPrefix &&
      !data?.web_match &&
      (data?.utilities.length ?? 0) === 0
    ) {
      const encoded = encodeURIComponent(query.trim());
      list.push({
        kind: "web",
        id: `web-google-${q}`,
        section: "网页搜索",
        score: 10,
        engineName: "Google",
        query: query.trim(),
        url: `https://www.google.com/search?q=${encoded}`,
      });
      list.push({
        kind: "web",
        id: `web-github-${q}`,
        section: "网页搜索",
        score: 9,
        engineName: "GitHub",
        query: query.trim(),
        url: `https://github.com/search?q=${encoded}`,
      });
    }

    return list;
  }, [data, query, showAllPorts, manualPorts, lastGenerated]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query, showAllPorts]);

  useEffect(() => {
    const el = itemRefs.current[selectedIdx];
    if (el) {
      el.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }, [selectedIdx]);

  const copyValue = useCallback(
    async (val: string, label?: string) => {
      try {
        if (isTauri()) {
          await invoke("copy_text", { text: val, redact: false, autoPaste: false });
        } else {
          await navigator.clipboard?.writeText(val);
        }
        onNotify(`已复制${label ? ` ${label}` : ""}: ${val.replace(/\s+/g, " ").slice(0, 42)}`);
      } catch (e) {
        onNotify(String(e));
      }
    },
    [onNotify]
  );

  const jumpPathToDialog = useCallback(
    async (path: string) => {
      try {
        const msg = await invoke<string>("jump_to_file_dialog", { path });
        onNotify(msg);
      } catch (e) {
        onNotify(String(e));
      }
    },
    [onNotify]
  );

  const executeItem = useCallback(
    async (item: UnifiedItem, secondary = false) => {
      const qOpt = query.trim() || null;
      try {
        switch (item.kind) {
          case "timer": {
            await invoke("start_countdown_timer", {
              seconds: item.data.seconds,
              label: item.data.label,
            });
            onNotify(`已启动 ${item.data.display} 倒计时：${item.data.label}`);
            onSetQuery("");
            break;
          }
          case "utility":
            await copyValue(item.data.value, item.data.label);
            break;
          case "port":
            if (secondary) {
              await copyValue(String(item.data.pid), "PID");
            } else {
              setPendingKill({ name: item.data.process_name, pid: item.data.pid, port: item.data.port });
            }
            break;
          case "process":
            if (secondary) {
              if (item.data.exe_path) {
                await invoke("reveal_in_explorer", { path: item.data.exe_path });
                onNotify(`已定位 ${item.data.name}`);
              } else {
                await copyValue(String(item.data.pid), "PID");
              }
            } else {
              setPendingKill({ name: item.data.name, pid: item.data.pid });
            }
            break;
          case "window": {
            const act = secondary ? "topmost" : "activate";
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: act,
            });
            onNotify(msg);
            if (secondary) fetchLauncher();
            break;
          }
          case "syscmd": {
            const msg = await invoke<string>("run_system_command", { cmdId: item.data.id });
            onNotify(msg);
            break;
          }
          case "ide": {
            if (secondary) {
              await invoke("open_in_terminal", { path: item.data.path });
              onNotify(`已在终端打开 ${item.data.name}`);
            } else {
              await invoke("open_ide_workspace", {
                path: item.data.path,
                ide: item.data.ide,
                ideLabel: item.data.ide_label,
                query: qOpt,
              });
              onNotify(`正在用 ${item.data.ide_label} 打开 ${item.data.name}`);
            }
            break;
          }
          case "bookmark": {
            if (secondary) {
              await copyValue(item.data.url, "书签链接");
            } else {
              await invoke("open_url", { url: item.data.url });
              onNotify(`正在打开书签：${item.data.title}`);
            }
            break;
          }
          case "project": {
            const tool = secondary ? "terminal" : "vscode";
            await invoke("open_git_project", { path: item.data.path, tool, query: qOpt });
            onNotify(`正在用 ${tool === "vscode" ? "VS Code" : "终端"} 打开 ${item.data.name}`);
            break;
          }
          case "app":
            await invoke("launch_app", { path: item.data.path, query: qOpt });
            onNotify(`正在启动 ${item.data.name}`);
            break;
          case "file":
            if (data?.active_file_dialog && !secondary) {
              await jumpPathToDialog(item.data.path);
            } else {
              await invoke("open_file_entry", {
                path: item.data.path,
                reveal: secondary,
                query: qOpt,
              });
              onNotify(secondary ? `已定位 ${item.data.name}` : `正在打开 ${item.data.name}`);
            }
            break;
          case "snippet":
            await invoke("paste_snippet", { id: item.data.id, autoPaste: !secondary });
            onNotify(
              secondary
                ? `已复制片段「${item.data.title}」`
                : `已展开并粘贴「${item.data.title}」`
            );
            break;
          case "script": {
            setRunningScript(true);
            onNotify(`正在执行「${item.data.title}」...`);
            try {
              const result = await invoke<ScriptRunResult>("execute_script", {
                id: item.data.id,
                args: item.data.args ?? null,
                query: qOpt,
              });
              setScriptOutput({ title: item.data.title, result });
              onNotify(
                result.exit_code === 0
                  ? `执行完成 (${result.duration_ms}ms)`
                  : `脚本退出码 ${result.exit_code}`
              );
            } finally {
              setRunningScript(false);
            }
            break;
          }
          case "builtin": {
            const id = item.data.id;
            if (item.data.tool) {
              onTool(item.data.tool, item.data.url);
            } else if (id === "open-link" && item.data.url) {
              await invoke("open_url", { url: item.data.url });
            } else if (item.data.transform) {
              await invoke("transform_clipboard", { action: item.data.transform, autoPaste: secondary });
              onNotify(secondary ? "已粘贴转换结果" : "已复制转换结果");
            } else if (id === "uuid") {
              const res = await invoke<QuickUtilityResult>("generate_uuid");
              setLastGenerated(res);
              await copyValue(res.value, "UUID");
            } else if (id === "ts") {
              const res = await invoke<QuickUtilityResult>("current_timestamp");
              setLastGenerated(res);
              await copyValue(res.value, "时间戳");
            } else if (id === "pwd") {
              const res = await invoke<QuickUtilityResult>("generate_strong_password", {
                length: 20,
              });
              setLastGenerated(res);
              await copyValue(res.value, "强密码");
            } else if (id === "ip") {
              const res = await invoke<QuickUtilityResult>("get_local_ip");
              setLastGenerated(res);
              await copyValue(res.value, "本机 IP");
            } else if (id === "ports") {
              if (showAllPorts) setShowAllPorts(false);
              else await loadManualPorts();
            } else if (id === "processes") {
              onSetQuery("ps ");
            } else if (id === "new_snippet") {
              setEditingSnippetId(null);
              setSnipTitle("");
              setSnipKeyword("");
              setSnipCategory("dev");
              setSnipBody("");
              setShowScriptForm(false);
              setShowSnippetForm(true);
            } else if (id === "new_script") {
              setEditingScriptId(null);
              setScriptTitle("");
              setScriptKeyword("");
              setScriptShell(isMac ? "sh" : "powershell");
              setScriptWorkDir("");
              setScriptBody("");
              setShowSnippetForm(false);
              setShowScriptForm(true);
            } else if (id === "refresh") {
              const [appsCount, projCount] = await invoke<[number, number]>(
                "refresh_launcher_index"
              );
              onNotify(`索引已刷新：${appsCount} 应用 · ${projCount} 项目，后台正在更新全盘文件`);
              fetchLauncher();
            }
            break;
          }
          case "web": {
            await invoke("open_url", { url: item.url });
            onNotify(`已在 ${item.engineName} 搜索「${item.query}」`);
            break;
          }
        }
      } catch (e) {
        onNotify(`执行失败: ${String(e)}`);
      }
    },
    [
      copyValue,
      data?.active_file_dialog,
      fetchLauncher,
      jumpPathToDialog,
      loadManualPorts,
      onTool,
      onNotify,
      onSetQuery,
      query,
      showAllPorts,
    ]
  );

  // Build Right-Click / Ctrl+K Context Actions for any item
  const allActionsForItem = useCallback(
    (item: UnifiedItem): ContextAction[] => {
      switch (item.kind) {
        case "window":
          return [
            {
              id: "activate",
              label: "切换并激活窗口",
              shortcut: "Enter",
              icon: AppWindow,
              run: () => executeItem(item, false),
            },
            {
              id: "topmost",
              label: item.data.is_topmost ? "取消窗口置顶" : "置顶窗口 (Always on Top)",
              shortcut: "Shift+Enter",
              icon: Pin,
              run: () => executeItem(item, true),
            },
            {
              id: "left",
              label: "贴靠左半屏",
              icon: Columns2,
              run: async () => {
                const msg = await invoke<string>("run_window_action", {
                  hwnd: item.data.hwnd,
                  action: "left",
                });
                onNotify(msg);
              },
            },
            {
              id: "right",
              label: "贴靠右半屏",
              icon: Columns2,
              run: async () => {
                const msg = await invoke<string>("run_window_action", {
                  hwnd: item.data.hwnd,
                  action: "right",
                });
                onNotify(msg);
              },
            },
            {
              id: "center",
              label: "居中 80% 尺寸",
              icon: Maximize2,
              run: async () => {
                const msg = await invoke<string>("run_window_action", {
                  hwnd: item.data.hwnd,
                  action: "center",
                });
                onNotify(msg);
              },
            },
            {
              id: "maximize",
              label: "最大化窗口",
              icon: Maximize2,
              run: async () => {
                const msg = await invoke<string>("run_window_action", {
                  hwnd: item.data.hwnd,
                  action: "maximize",
                });
                onNotify(msg);
              },
            },
            {
              id: "close",
              label: "关闭窗口",
              danger: true,
              icon: X,
              run: async () => {
                const msg = await invoke<string>("run_window_action", {
                  hwnd: item.data.hwnd,
                  action: "close",
                });
                onNotify(msg);
                fetchLauncher();
              },
            },
            {
              id: "kill",
              label: `强制结束进程 (${item.data.process_name})`,
              danger: true,
              icon: Skull,
              run: () => setPendingKill({ name: item.data.process_name, pid: item.data.pid }),
            },
          ];

        case "file": {
          const actions: ContextAction[] = [
            {
              id: "open",
              label: item.data.is_dir ? "打开文件夹" : "打开文件",
              shortcut: "Enter",
              icon: ExternalLink,
              run: async () => {
                await invoke("open_file_entry", {
                  path: item.data.path,
                  reveal: false,
                  query: query.trim() || null,
                });
              },
            },
            {
              id: "quick_switch",
              label: "发送路径至活动文件对话框",
              shortcut: "Ctrl+G",
              icon: Send,
              run: () => jumpPathToDialog(item.data.path),
            },
          ];
          const { name, path, parent, is_dir } = item.data;
          if (!is_dir && !isMac && /\.(png|jpe?g|webp|bmp)$/i.test(name)) {
            actions.splice(1, 0,
              { id: "ocr", label: "识别图片文字", icon: ScanText, run: () => onFileAction(path, "ocr") },
              { id: "qr", label: "识别二维码", icon: ScanQrCode, run: () => onFileAction(path, "qr") }
            );
          } else if (!is_dir && /\.(txt|md|log|json|jsonl|csv|tsv|xml|ya?ml|toml|ini|properties|sql|html?|css|[jt]sx?|vue|rs|java|py|go|sh|ps1|c|cpp|h|cs|env)$/i.test(name)) {
            actions.splice(1, 0, {
              id: "text", label: "文本快捷动作", icon: FileCode2, run: () => onFileAction(path, "text"),
            });
          }
          if (item.data.is_dir) {
            actions.push({
              id: "drill",
              label: "在 Flinx 内浏览此目录",
              shortcut: "→",
              icon: FolderInput,
              run: () => {
                const p = directoryQuery(item.data.path);
                onSetQuery(p);
              },
            });
          }
          actions.push(
            {
              id: "preview",
              label: previewOpen ? "关闭原地预览" : "原地预览内容",
              shortcut: `${primary}+P`,
              icon: Eye,
              run: () => setPreviewOpen((v) => !v),
            },
            {
              id: "reveal",
              label: "打开所在文件夹并选中",
              shortcut: "Shift+Enter",
              icon: FolderOpen,
              run: () => executeItem(item, true),
            },
            {
              id: "vscode",
              label: "用 VS Code 打开",
              icon: Code2,
              run: async () => {
                await invoke("open_in_vscode", { path: item.data.path });
                onNotify(`正在用 VS Code 打开 ${item.data.name}`);
              },
            },
            {
              id: "terminal",
              label: "在此处打开终端",
              icon: Terminal,
              run: async () => {
                await invoke("open_in_terminal", { path: item.data.path });
                onNotify(`已在终端打开所在目录`);
              },
            },
            {
              id: "copy_path",
              label: "复制完整路径",
              shortcut: `${primary}+Shift+C`,
              icon: Copy,
              run: () => copyValue(item.data.path, "路径"),
            },
            { id: "copy_name", label: "复制名称", icon: Copy, run: () => copyValue(name, "名称") },
            { id: "copy_parent", label: "复制父目录路径", icon: Folder, run: () => copyValue(parent, "父目录") }
          );
          if (!is_dir) actions.push({
            id: "sha256", label: "计算 SHA-256", icon: Hash, run: () => onFileAction(path, "sha256"),
          });
          return actions;
        }

        case "ide":
          return [
            {
              id: "open_ide",
              label: `用 ${item.data.ide_label} 打开`,
              shortcut: "Enter",
              icon: Code2,
              run: () => executeItem(item, false),
            },
            {
              id: "terminal",
              label: "在终端打开",
              shortcut: "Shift+Enter",
              icon: Terminal,
              run: () => executeItem(item, true),
            },
            {
              id: "quick_switch",
              label: "发送路径至文件对话框",
              shortcut: "Ctrl+G",
              icon: Send,
              run: () => jumpPathToDialog(item.data.path),
            },
            {
              id: "drill",
              label: "在 Flinx 内浏览文件",
              icon: FolderInput,
              run: () => onSetQuery(directoryQuery(item.data.path)),
            },
            {
              id: "copy_path",
              label: "复制项目路径",
              shortcut: `${primary}+Shift+C`,
              icon: Copy,
              run: () => copyValue(item.data.path, "项目路径"),
            },
          ];

        case "bookmark":
          return [
            {
              id: "open_bm",
              label: "在浏览器中打开书签",
              shortcut: "Enter",
              icon: ExternalLink,
              run: () => executeItem(item, false),
            },
            {
              id: "copy_bm",
              label: "复制书签 URL",
              shortcut: "Shift+Enter",
              icon: Copy,
              run: () => executeItem(item, true),
            },
          ];

        case "app": {
          const actions: ContextAction[] = [
            {
              id: "launch",
              label: "启动应用",
              shortcut: "Enter",
              icon: ExternalLink,
              run: () => executeItem(item, false),
            },
            {
              id: "admin",
              label: "以管理员身份运行",
              icon: Shield,
              run: async () => {
                await invoke("launch_app_as_admin", { path: item.data.path });
                onNotify(`正在以管理员身份启动 ${item.data.name}`);
              },
            },
          ];
          if (!item.data.path.startsWith("ms-")) {
            actions.push({
              id: "reveal",
              label: "打开文件所在位置",
              icon: FolderOpen,
              run: async () => {
                await invoke("reveal_in_explorer", { path: item.data.path });
              },
            });
          }
          actions.push({
            id: "copy_path",
            label: "复制路径",
            shortcut: `${primary}+Shift+C`,
            icon: Copy,
            run: () => copyValue(item.data.path, "路径"),
          });
          return actions;
        }

        case "project":
          return [
            {
              id: "vscode",
              label: "用 VS Code 打开",
              shortcut: "Enter",
              icon: Code2,
              run: () => executeItem(item, false),
            },
            {
              id: "cursor",
              label: "用 Cursor 打开",
              icon: Code2,
              run: async () => {
                await invoke("open_git_project", {
                  path: item.data.path,
                  tool: "cursor",
                  query: query.trim() || null,
                });
                onNotify(`正在用 Cursor 打开 ${item.data.name}`);
              },
            },
            {
              id: "terminal",
              label: "在终端打开",
              shortcut: "Shift+Enter",
              icon: Terminal,
              run: () => executeItem(item, true),
            },
            {
              id: "quick_switch",
              label: "发送路径至文件对话框",
              shortcut: "Ctrl+G",
              icon: Send,
              run: () => jumpPathToDialog(item.data.path),
            },
            {
              id: "drill",
              label: "在 Flinx 内浏览文件",
              icon: FolderInput,
              run: () => onSetQuery(directoryQuery(item.data.path)),
            },
            {
              id: "copy_path",
              label: "复制项目路径",
              shortcut: `${primary}+Shift+C`,
              icon: Copy,
              run: () => copyValue(item.data.path, "项目路径"),
            },
          ];

        case "snippet":
          return [
            {
              id: "paste",
              label: "展开变量并粘贴",
              shortcut: "Enter",
              icon: CornerDownLeft,
              run: () => executeItem(item, false),
            },
            {
              id: "copy",
              label: "仅展开并复制",
              shortcut: "Shift+Enter",
              icon: Copy,
              run: () => executeItem(item, true),
            },
            {
              id: "edit",
              label: "编辑片段",
              icon: Edit3,
              run: () => {
                setEditingSnippetId(item.data.id);
                setSnipTitle(item.data.title);
                setSnipKeyword(item.data.keyword ?? "");
                setSnipCategory(item.data.category);
                setSnipBody(item.data.body);
                setShowSnippetForm(true);
              },
            },
            {
              id: "delete",
              label: "删除片段",
              danger: true,
              icon: Trash2,
              run: async () => {
                await invoke("delete_snippet", { id: item.data.id });
                onNotify(`已删除片段「${item.data.title}」`);
                fetchLauncher();
              },
            },
          ];

        case "script":
          return [
            {
              id: "run_script",
              label: "立即运行脚本",
              shortcut: "Enter",
              icon: Terminal,
              run: () => executeItem(item, false),
            },
            {
              id: "edit_script",
              label: "编辑脚本",
              icon: Edit3,
              run: () => {
                setEditingScriptId(item.data.id);
                setScriptTitle(item.data.title);
                setScriptKeyword(item.data.keyword ?? "");
                setScriptShell(item.data.shell);
                setScriptWorkDir(item.data.working_dir ?? "");
                setScriptBody(item.data.script);
                setShowSnippetForm(false);
                setShowScriptForm(true);
              },
            },
            {
              id: "copy_script",
              label: "复制脚本内容",
              icon: Copy,
              run: () => copyValue(item.data.script, "脚本"),
            },
            {
              id: "delete_script",
              label: "删除脚本",
              danger: true,
              icon: Trash2,
              run: async () => {
                await invoke("delete_script", { id: item.data.id });
                onNotify(`已删除脚本「${item.data.title}」`);
                fetchLauncher();
              },
            },
          ];

        case "port":
          return [
            {
              id: "kill",
              label: `结束进程 ${item.data.process_name}`,
              shortcut: "Enter",
              danger: true,
              icon: Skull,
              run: () => executeItem(item, false),
            },
            {
              id: "copy_pid",
              label: `复制 PID (${item.data.pid})`,
              shortcut: "Shift+Enter",
              icon: Copy,
              run: () => copyValue(String(item.data.pid), "PID"),
            },
            {
              id: "copy_port",
              label: `复制端口号 (${item.data.port})`,
              icon: Copy,
              run: () => copyValue(String(item.data.port), "端口"),
            },
          ];

        case "process": {
          const actions: ContextAction[] = [
            {
              id: "kill",
              label: `结束进程 ${item.data.name}`,
              shortcut: "Enter",
              danger: true,
              icon: Skull,
              run: () => executeItem(item, false),
            },
          ];
          if (item.data.exe_path) {
            actions.push(
              {
                id: "reveal",
                label: "打开程序所在文件夹",
                shortcut: "Shift+Enter",
                icon: FolderOpen,
                run: () => executeItem(item, true),
              },
              {
                id: "copy_exe",
                label: "复制可执行路径",
                shortcut: `${primary}+Shift+C`,
                icon: Copy,
                run: () => copyValue(item.data.exe_path!, "路径"),
              }
            );
          }
          actions.push({
            id: "copy_pid",
            label: `复制 PID (${item.data.pid})`,
            icon: Copy,
            run: () => copyValue(String(item.data.pid), "PID"),
          });
          return actions;
        }

        case "utility":
          return [
            {
              id: "copy",
              label: "复制计算/转换结果",
              shortcut: "Enter",
              icon: Copy,
              run: () => executeItem(item, false),
            },
          ];

        default:
          return [
            {
              id: "run",
              label: "执行",
              shortcut: "Enter",
              icon: CornerDownLeft,
              run: () => executeItem(item, false),
            },
          ];
      }
    },
    [copyValue, executeItem, fetchLauncher, jumpPathToDialog, onNotify, onSetQuery, onFileAction, previewOpen, query]
  );

  const getActionsForItem = useCallback((item: UnifiedItem) => {
    const actions = allActionsForItem(item);
    return isMac ? actions.filter(({ id }) => id !== "admin" && id !== "quick_switch") : actions;
  }, [allActionsForItem]);

  const openContextMenu = useCallback(
    (item: UnifiedItem, clientX?: number, clientY?: number) => {
      const menuWidth = 244;
      const actionsCount = getActionsForItem(item).length;
      const menuHeight = actionsCount * 34 + 16;
      const winW = window.innerWidth;
      const winH = window.innerHeight;
      const rawX = clientX ?? winW - menuWidth - 20;
      const rawY = clientY ?? winH - menuHeight - 64;
      const x = Math.max(12, Math.min(rawX, winW - menuWidth - 12));
      const y = Math.max(12, Math.min(rawY, winH - menuHeight - 12));
      const horiz = rawX > winW - menuWidth - 12 ? "right" : "left";
      const vert = rawY > winH - menuHeight - 12 ? "bottom" : "top";
      setMenuState({ item, x, y, origin: `${vert} ${horiz}`, activeActionIdx: 0 });
    },
    [getActionsForItem]
  );

  useEffect(() => {
    const closeMenu = () => setMenuState(null);
    window.addEventListener("resize", closeMenu);
    return () => window.removeEventListener("resize", closeMenu);
  }, []);

  const menuActions = useMemo(
    () => (menuState ? getActionsForItem(menuState.item) : []),
    [menuState, getActionsForItem]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      if (showSnippetForm || showScriptForm) {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          setShowSnippetForm(false);
          setEditingSnippetId(null);
          setShowScriptForm(false);
          setEditingScriptId(null);
        }
        return;
      }

      if (menuState && menuActions.length > 0) {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          setMenuState(null);
        } else if (e.key === "ArrowDown") {
          e.preventDefault();
          setMenuState((prev) =>
            prev
              ? { ...prev, activeActionIdx: (prev.activeActionIdx + 1) % menuActions.length }
              : null
          );
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          setMenuState((prev) =>
            prev
              ? {
                  ...prev,
                  activeActionIdx:
                    (prev.activeActionIdx - 1 + menuActions.length) % menuActions.length,
                }
              : null
          );
        } else if (e.key === "Enter") {
          e.preventDefault();
          const act = menuActions[menuState.activeActionIdx];
          setMenuState(null);
          if (act) act.run();
        }
        return;
      }

      if (primaryPressed(e) && e.key.toLowerCase() === "p") {
        e.preventDefault();
        e.stopPropagation();
        setPreviewOpen((v) => !v);
        return;
      }

      if (
        (e.altKey && e.key === "ArrowLeft") ||
        (primaryPressed(e) && e.key === "Backspace")
      ) {
        const up = parentDirectoryQuery(query);
        if (up) {
          e.preventDefault();
          e.stopPropagation();
          onSetQuery(up);
          return;
        }
      }

      if (items.length === 0) return;

      if (e.key === "ArrowRight" && !e.altKey && !primaryPressed(e) && !e.metaKey) {
        const active = items[selectedIdx];
        const drillPath =
          active?.kind === "file" && active.data.is_dir
            ? active.data.path
            : active?.kind === "project" || active?.kind === "ide"
            ? active.data.path
            : null;
        if (drillPath) {
          const el = document.activeElement;
          const atInputEnd =
            !(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) ||
            (el.selectionStart === el.value.length && el.selectionEnd === el.value.length);
          if (atInputEnd) {
            e.preventDefault();
            const nextPath = directoryQuery(drillPath);
            onSetQuery(nextPath);
            return;
          }
        }
      }

      if (primaryPressed(e) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        const active = items[selectedIdx];
        if (active) openContextMenu(active);
        return;
      }

      if (primaryPressed(e) && e.shiftKey && e.key.toLowerCase() === "c") {
        const active = items[selectedIdx];
        if (
          active &&
          (active.kind === "file" ||
            active.kind === "app" ||
            active.kind === "project" ||
            active.kind === "ide")
        ) {
          e.preventDefault();
          copyValue(active.data.path, "路径");
        } else if (active?.kind === "process" && active.data.exe_path) {
          e.preventDefault();
          copyValue(active.data.exe_path, "路径");
        }
        return;
      }

      const digit = isMac ? e.code.replace(/^Digit/, "") : e.key;
      if (e.altKey && /^[1-9]$/.test(digit)) {
        const target = items[Number(digit) - 1];
        if (target) {
          e.preventDefault();
          executeItem(target, e.shiftKey);
        }
        return;
      }

      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((i) => (i + 1) % items.length);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((i) => (i - 1 + items.length) % items.length);
      } else if (e.key === "Home") {
        e.preventDefault();
        setSelectedIdx(0);
      } else if (e.key === "End") {
        e.preventDefault();
        setSelectedIdx(items.length - 1);
      } else if (e.key === "Enter") {
        e.preventDefault();
        const active = items[selectedIdx];
        if (active) {
          executeItem(active, e.shiftKey);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [
    items,
    selectedIdx,
    executeItem,
    showSnippetForm,
    showScriptForm,
    menuState,
    menuActions,
    openContextMenu,
    copyValue,
    query,
    onSetQuery,
  ]);

  const handleSaveScript = async () => {
    if (!scriptTitle.trim() || !scriptBody.trim()) {
      onNotify("请填写脚本标题和命令内容");
      return;
    }
    try {
      await invoke("upsert_script", {
        input: {
          id: editingScriptId,
          title: scriptTitle.trim(),
          keyword: scriptKeyword.trim() || null,
          shell: scriptShell,
          script: scriptBody,
          working_dir: scriptWorkDir.trim() || null,
        },
      });
      setEditingScriptId(null);
      setScriptTitle("");
      setScriptKeyword("");
      setScriptWorkDir("");
      setScriptBody("");
      setShowScriptForm(false);
      onNotify(editingScriptId ? "脚本已更新" : "脚本命令已保存");
      fetchLauncher();
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleSaveSnippet = async () => {
    if (!snipTitle.trim() || !snipBody.trim()) {
      onNotify("请填写片段标题和正文");
      return;
    }
    try {
      await invoke("upsert_snippet", {
        input: {
          id: editingSnippetId,
          title: snipTitle.trim(),
          keyword: snipKeyword.trim() || null,
          body: snipBody,
          category: snipCategory.trim() || "dev",
        },
      });
      setEditingSnippetId(null);
      setSnipTitle("");
      setSnipKeyword("");
      setSnipBody("");
      setShowSnippetForm(false);
      onNotify(editingSnippetId ? "快捷片段已更新（全局展开已同步）" : "快捷片段已保存");
      fetchLauncher();
    } catch (e) {
      onNotify(String(e));
    }
  };

  const activeItem = items[selectedIdx] ?? null;

  const previewTargetPath = useMemo(() => {
    if (!activeItem) return null;
    if (
      activeItem.kind === "file" ||
      activeItem.kind === "project" ||
      activeItem.kind === "ide"
    ) {
      return activeItem.data.path;
    }
    return null;
  }, [activeItem]);

  const canPreviewActive =
    previewTargetPath !== null ||
    activeItem?.kind === "snippet" ||
    activeItem?.kind === "script";

  useEffect(() => {
    if (!previewOpen || !previewTargetPath || !isTauri()) {
      setPreviewData(null);
      setPreviewLoading(false);
      setPreviewError(null);
      return;
    }
    const seq = ++previewSeqRef.current;
    setPreviewLoading(true);
    setPreviewError(null);
    const timer = window.setTimeout(() => {
      invoke<FilePreview>("preview_local_file", { path: previewTargetPath })
        .then((res) => {
          if (previewSeqRef.current === seq) {
            setPreviewData(res);
            setPreviewLoading(false);
          }
        })
        .catch((err) => {
          if (previewSeqRef.current === seq) {
            setPreviewData(null);
            setPreviewError(String(err));
            setPreviewLoading(false);
          }
        });
    }, 65);
    return () => window.clearTimeout(timer);
  }, [previewOpen, previewTargetPath]);

  const pathBreadcrumbs = useMemo(() => parsePathBreadcrumbs(query), [query]);

  const actionHint = useMemo(() => {
    if (!activeItem) return { primary: "Enter 执行", secondary: null as string | null };
    switch (activeItem.kind) {
      case "timer":
        return { primary: "↵ 启动倒计时", secondary: null };
      case "utility":
        return { primary: "↵ 复制结果", secondary: null };
      case "port":
        return { primary: "↵ 结束进程", secondary: "⇧↵ 复制 PID" };
      case "process":
        return { primary: "↵ 结束进程", secondary: "⇧↵ 定位程序" };
      case "window":
        return { primary: "↵ 切换窗口", secondary: "⇧↵ 置顶 / 右键分屏" };
      case "syscmd":
        return { primary: "↵ 执行系统指令", secondary: null };
      case "ide":
        return { primary: `↵ ${activeItem.data.ide_label} 打开`, secondary: "→ 浏览 · ⇧↵ 终端" };
      case "bookmark":
        return { primary: "↵ 打开书签", secondary: "⇧↵ 复制链接" };
      case "project":
        return { primary: "↵ VS Code", secondary: "→ 浏览 · ⇧↵ 终端" };
      case "app":
        return { primary: "↵ 启动应用", secondary: null };
      case "file":
        return {
          primary: data?.active_file_dialog ? "↵ 跳转至文件对话框" : "↵ 打开",
          secondary: activeItem.data.is_dir ? "→ 钻取 · ⇧↵ 定位" : "⇧↵ 定位文件夹",
        };
      case "snippet":
        return { primary: "↵ 展开粘贴", secondary: "⇧↵ 仅复制" };
      case "script":
        return { primary: "↵ 运行脚本", secondary: null };
      case "builtin":
        if (activeItem.data.transform) return { primary: "↵ 转换并复制", secondary: "⇧↵ 转换并粘贴" };
        return { primary: "↵ 执行命令", secondary: null };
      case "web":
        return { primary: "↵ 浏览器打开", secondary: null };
    }
  }, [activeItem, data?.active_file_dialog]);

  let lastSection = "";

  return (
    <div
      className="relative flex h-full flex-col"
      onClick={() => {
        if (menuState) setMenuState(null);
      }}
    >
      {pendingKill && (
        <dialog ref={killDialog} aria-label="确认结束进程" onCancel={() => setPendingKill(null)}
          onKeyDown={e => { e.stopPropagation(); if (e.repeat) e.preventDefault(); }}
          className="flinx-glass-popover fixed inset-0 m-auto w-96 rounded-xl p-5 text-zinc-200 backdrop:bg-black/50">
          <h2 className="flex items-center gap-2 font-semibold"><Skull size={18} className="text-rose-400" />确认结束进程？</h2>
          <p className="my-3 break-all font-mono text-sm">{pendingKill.name} · PID {pendingKill.pid}
            {pendingKill.port && ` · 端口 ${pendingKill.port}`}</p>
          <p className="text-xs text-zinc-400">未保存的更改可能丢失。</p>
          <div className="mt-5 flex justify-end gap-2 text-sm">
            <button className="rounded-md bg-white/10 px-4" onClick={() => setPendingKill(null)}>取消</button>
            <button className="flex items-center gap-1 rounded-md bg-rose-700 px-4 text-white" onClick={async () => {
              if (killing.current) return;
              killing.current = true;
              setPendingKill(null);
              try {
                onNotify(await invoke<string>("kill_port_process", { pid: pendingKill.pid, expectedName: pendingKill.name }));
              } catch (error) { onNotify(String(error)); }
              finally {
                killing.current = false;
                fetchLauncher();
                if (showAllPorts) loadManualPorts();
              }
            }}><Skull size={14} />结束进程</button>
          </div>
        </dialog>
      )}
      {/* Active File Dialog Quick Switch Banner */}
      {data?.active_file_dialog && (
        <div className="flex items-center justify-between border-b border-amber-400/25 bg-amber-500/12 px-4 py-1.5 text-xs text-amber-200">
          <div className="flex items-center gap-1.5">
            <Send className="h-3.5 w-3.5 text-amber-300" />
            <span>
              检测到活动的系统「打开/保存」文件对话框：搜索任意文件夹并按 <strong>Enter</strong> 即可一键直达！
            </span>
          </div>
          <span className="font-mono text-xs opacity-75">Quick Switch</span>
        </div>
      )}

      {/* Inline Snippet Creation / Edit Drawer */}
      {showSnippetForm && (
        <div className="border-b border-amber-500/25 bg-amber-500/[0.06] px-4 py-3 space-y-2">
          <div className="flex items-center justify-between text-xs font-medium text-amber-200">
            <span>
              {editingSnippetId ? "编辑快捷片段" : "新建快捷片段"}（支持 &#123;&#123;date&#125;&#125; · &#123;&#123;time&#125;&#125; · &#123;&#123;clipboard&#125;&#125; · &#123;&#123;cursor&#125;&#125;）
            </span>
            <button
              onClick={() => {
                setShowSnippetForm(false);
                setEditingSnippetId(null);
              }}
              className="rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
            >
              取消
            </button>
          </div>
          <div className="grid grid-cols-3 gap-2">
            <input
              value={snipTitle}
              onChange={(e) => setSnipTitle(e.target.value)}
              placeholder="标题，如常用邮箱"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
            />
            <input
              value={snipKeyword}
              onChange={(e) => setSnipKeyword(e.target.value)}
              placeholder="触发词（如 mail → 全局敲 ;mail+空格）"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
            />
            <input
              value={snipCategory}
              onChange={(e) => setSnipCategory(e.target.value)}
              placeholder="分类，如 ai / git"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
            />
          </div>
          <textarea
            value={snipBody}
            onChange={(e) => setSnipBody(e.target.value)}
            rows={2}
            placeholder="输入片段正文（可插入 {{cursor}} 自动定位光标）..."
            className="w-full rounded-lg border border-white/10 bg-black/50 p-2 font-mono text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
          />
          <div className="flex justify-end">
            <button
              onClick={handleSaveSnippet}
              className="rounded-lg bg-amber-500 px-3 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
            >
              {editingSnippetId ? "更新片段" : "保存片段"}
            </button>
          </div>
        </div>
      )}

      {/* Inline Custom Script Creation / Edit Drawer with Presets & Working Dir */}
      {showScriptForm && (
        <div className="border-b border-emerald-500/25 bg-emerald-500/[0.06] px-4 py-3 space-y-2">
          <div className="flex items-center justify-between text-xs font-medium text-emerald-200">
            <span>
              {editingScriptId ? "编辑自定义脚本" : "新建自定义脚本命令"}（支持 &#123;&#123;arg&#125;&#125; / &#123;&#123;1&#125;&#125; 动态传参）
            </span>
            <button
              onClick={() => {
                setShowScriptForm(false);
                setEditingScriptId(null);
              }}
              className="rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
            >
              取消
            </button>
          </div>

          {!editingScriptId && scriptPresets.length > 0 && (
            <div className="flex flex-wrap items-center gap-1 text-xs">
              <span className="text-zinc-400">一键套用预设：</span>
              {scriptPresets.map((pr) => (
                <button
                  key={pr.keyword}
                  type="button"
                  title={pr.description}
                  onClick={() => {
                    setScriptTitle(pr.title);
                    setScriptKeyword(pr.keyword);
                    setScriptShell(pr.shell);
                    setScriptBody(pr.script);
                  }}
                  className="rounded-md border border-emerald-500/25 bg-black/35 px-2 py-0.5 text-emerald-200 hover:bg-emerald-500/20"
                >
                  {pr.title}
                </button>
              ))}
            </div>
          )}

          <div className="grid grid-cols-4 gap-2">
            <input
              value={scriptTitle}
              onChange={(e) => setScriptTitle(e.target.value)}
              placeholder="标题，如 Ping 主机"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
            />
            <input
              value={scriptKeyword}
              onChange={(e) => setScriptKeyword(e.target.value)}
              placeholder="触发词（如 ping）"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
            />
            <select
              value={scriptShell}
              onChange={(e) => setScriptShell(e.target.value)}
              className="rounded-lg border border-white/10 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
            >
              {isMac ? <>
                <option value="sh">sh</option>
                {["powershell", "cmd"].includes(scriptShell) && <option value={scriptShell}>{scriptShell}（仅 Windows）</option>}
              </> : <>
                <option value="powershell">PowerShell</option>
                <option value="cmd">CMD</option>
              </>}
              <option value="python">Python</option>
            </select>
            <input
              value={scriptWorkDir}
              onChange={(e) => setScriptWorkDir(e.target.value)}
              placeholder="工作目录（可选）"
              className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 font-mono text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
            />
          </div>
          <textarea
            value={scriptBody}
            onChange={(e) => setScriptBody(e.target.value)}
            rows={2}
            placeholder={isMac ? "printf hello" : "输入脚本命令，如 ping -n 4 {{arg}} ..."}
            className="w-full rounded-lg border border-white/10 bg-black/50 p-2 font-mono text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
          />
          <div className="flex justify-end">
            <button
              onClick={handleSaveScript}
              className="rounded-lg bg-emerald-500 px-3 py-1 text-xs font-semibold text-zinc-950 hover:bg-emerald-400"
            >
              {editingScriptId ? "更新脚本" : "保存脚本"}
            </button>
          </div>
        </div>
      )}

      {/* Script Execution Output Panel */}
      <AnimatePresence>
        {(runningScript || scriptOutput) && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ type: "spring", bounce: 0, duration: 0.25 }}
            className="overflow-hidden border-b border-emerald-500/25 bg-black/45"
          >
            <div className="px-4 py-2.5 space-y-1.5">
              <div className="flex items-center justify-between text-xs">
                <div className="flex items-center gap-2">
                  <Terminal className="h-3.5 w-3.5 text-emerald-400" />
                  <span className="font-medium text-zinc-200">
                    {runningScript ? "正在执行脚本..." : scriptOutput?.title}
                  </span>
                  {scriptOutput && !runningScript && (
                    <span
                      className={`rounded px-1.5 py-0.2 font-mono text-xs tabular-nums ${
                        scriptOutput.result.exit_code === 0
                          ? "bg-emerald-500/20 text-emerald-300"
                          : "bg-red-500/20 text-red-300"
                      }`}
                    >
                      exit {scriptOutput.result.exit_code} · {scriptOutput.result.duration_ms}ms
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-1.5">
                  {scriptOutput && (
                    <button
                      onClick={() =>
                        copyValue(
                          scriptOutput.result.stdout || scriptOutput.result.stderr,
                          "脚本输出"
                        )
                      }
                      className="flinx-pressable rounded bg-white/10 px-2 py-0.5 text-xs text-zinc-200 hover:bg-white/15"
                    >
                      复制输出
                    </button>
                  )}
                  <button
                    onClick={() => setScriptOutput(null)}
                    className="flinx-pressable rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10"
                  >
                    关闭
                  </button>
                </div>
              </div>
              {scriptOutput && !runningScript && (
                <pre className="max-h-28 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-black/50 p-2 font-mono text-xs text-zinc-200 select-text">
                  {scriptOutput.result.stdout || scriptOutput.result.stderr || "（无输出）"}
                </pre>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Path Drill-Down Breadcrumb Bar */}
      {pathBreadcrumbs && (
        <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] bg-white/[0.025] px-4 py-1.5 text-xs">
          <div className="flex min-w-0 items-center gap-1 overflow-x-auto">
            {pathBreadcrumbs.length > 1 && (
              <button
                type="button"
                onClick={() => {
                  const up = parentDirectoryQuery(query);
                  if (up) onSetQuery(up);
                }}
                title={isMac ? "返回上级目录 (⌥+←)" : "返回上级目录 (Alt+←)"}
                className="flinx-pressable mr-1 flex shrink-0 items-center gap-1 rounded-md border border-white/10 bg-white/[0.05] px-1.5 py-0.5 text-zinc-300 hover:bg-white/10 hover:text-amber-200"
              >
                <ArrowUp className="h-3 w-3" /> 上级
              </button>
            )}
            {pathBreadcrumbs.map((c, i) => (
              <div key={c.target} className="flex shrink-0 items-center gap-1">
                {i > 0 && <ChevronRight className="h-3 w-3 text-zinc-600" />}
                <button
                  type="button"
                  onClick={() => onSetQuery(c.target)}
                  className={`flinx-pressable rounded px-1.5 py-0.5 font-mono transition ${
                    i === pathBreadcrumbs.length - 1
                      ? "bg-amber-500/15 font-medium text-amber-200"
                      : "text-zinc-400 hover:bg-white/8 hover:text-zinc-100"
                  }`}
                >
                  {c.label}
                </button>
              </div>
            ))}
          </div>
          <span className="shrink-0 font-mono text-[11px] text-zinc-500">→ 钻取 · {isMac ? "⌥" : "Alt"}+← 返回</span>
        </div>
      )}

      {/* Main Split Area: Unified Command List + Optional Quick Preview Side Pane */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
      <div className="flinx-scroll-mask min-w-0 flex-1 overflow-y-auto px-3.5 py-2.5 space-y-0.5">
        {items.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-xs text-zinc-500">
            <Sparkles className="mb-2 h-5 w-5 text-zinc-600" />
            <span>未找到匹配结果</span>
          </div>
        ) : (
          items.map((item, idx) => {
            const isSelected = idx === selectedIdx;
            const showHeader = item.section !== lastSection;
            lastSection = item.section;

            if (item.kind === "timer") {
              return (
                <div key={item.id}>
                  {showHeader && (
                    <div className="flinx-section-label px-2 pb-1 pt-1.5 text-zinc-500">
                      {item.section}
                    </div>
                  )}
                  <div
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    onMouseMove={() => setSelectedIdx(idx)}
                    onClick={() => executeItem(item, false)}
                    className={`flinx-pressable flex cursor-pointer items-center justify-between gap-4 rounded-2xl border px-4 py-3 ${
                      isSelected
                        ? "border-emerald-400/45 bg-gradient-to-r from-emerald-500/18 via-emerald-500/8 to-transparent"
                        : "border-white/8 bg-white/[0.03]"
                    }`}
                  >
                    <div className="flex items-center gap-3.5">
                      <div className="flex h-10 w-10 items-center justify-center rounded-xl border border-emerald-400/35 bg-emerald-500/15 text-emerald-300">
                        <Timer className="h-5 w-5" />
                      </div>
                      <div>
                        <div className="text-xs font-medium text-emerald-300">
                          {isMac ? "倒计时到期时显示 Flinx 提醒" : "后台倒计时提醒（到期弹出 Windows 通知）"}
                        </div>
                        <div className="text-[17px] font-semibold text-zinc-50">
                          {item.data.display} · {item.data.label}
                        </div>
                      </div>
                    </div>
                    <kbd className="flinx-keycap rounded-lg border border-emerald-400/35 bg-emerald-500/18 px-2.5 py-1 text-xs font-medium text-emerald-200">
                      ↵ 开始计时
                    </kbd>
                  </div>
                </div>
              );
            }

            if (item.kind === "utility") {
              const colorMatch = item.data.label.match(/#[0-9A-Fa-f]{6}/);
              const isMultiline = item.data.value.includes("\n");
              return (
                <div key={item.id}>
                  {showHeader && (
                    <div className="flinx-section-label px-2 pb-1 pt-1.5 text-zinc-500">
                      {item.section}
                    </div>
                  )}
                  <div
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    onMouseMove={() => setSelectedIdx(idx)}
                    onClick={() => executeItem(item, false)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setSelectedIdx(idx);
                      openContextMenu(item, e.clientX, e.clientY);
                    }}
                    className={`flinx-pressable relative flex cursor-pointer items-center justify-between gap-4 rounded-2xl border px-4 py-3 ${
                      isSelected
                        ? "border-amber-400/45 bg-gradient-to-r from-amber-500/18 via-amber-500/8 to-transparent shadow-[0_8px_32px_-12px_rgba(245,158,11,0.45),inset_0_1px_0_rgba(255,255,255,0.12)]"
                        : "border-white/8 bg-white/[0.03] hover:bg-white/[0.05]"
                    }`}
                  >
                    <div className="flex items-center gap-3.5 min-w-0 flex-1">
                      {colorMatch ? (
                        <div
                          className="h-11 w-11 shrink-0 rounded-xl border border-white/25 shadow-lg"
                          style={{ backgroundColor: colorMatch[0] }}
                        />
                      ) : (
                        <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl border border-amber-400/35 bg-amber-500/15 text-amber-300 shadow-[inset_0_1px_0_rgba(255,255,255,0.15)]">
                          <Calculator className="h-5 w-5" />
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="text-xs font-medium text-amber-300/85">
                          {item.data.label}
                        </div>
                        {isMultiline ? (
                          <pre className="mt-1 max-h-24 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-black/40 p-2 font-mono text-xs text-zinc-200 select-text">
                            {item.data.value}
                          </pre>
                        ) : (
                          <div className="flinx-hero-value mt-0.5 truncate font-mono text-[22px] font-semibold text-zinc-50">
                            {item.data.value}
                          </div>
                        )}
                        {item.data.subtitle && (
                          <div className="mt-0.5 truncate text-xs text-zinc-400">
                            {item.data.subtitle}
                          </div>
                        )}
                      </div>
                    </div>
                    <kbd className="flinx-keycap flex shrink-0 items-center gap-1.5 rounded-lg border border-amber-400/35 bg-amber-500/18 px-2.5 py-1.5 text-xs font-medium text-amber-200">
                      <CornerDownLeft className="h-3.5 w-3.5" /> 复制
                    </kbd>
                  </div>
                </div>
              );
            }

            return (
              <div key={item.id}>
                {showHeader && (
                  <div className="flinx-section-label px-2.5 pb-1 pt-3 first:pt-1 text-zinc-500">
                    {item.section}
                  </div>
                )}
                <div
                  ref={(el) => {
                    itemRefs.current[idx] = el;
                  }}
                  onMouseMove={() => setSelectedIdx(idx)}
                  onClick={() => executeItem(item, false)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setSelectedIdx(idx);
                    openContextMenu(item, e.clientX, e.clientY);
                  }}
                  className="flinx-pressable group relative flex cursor-pointer items-center justify-between gap-3 rounded-[13px] px-3 py-2"
                >
                  {isSelected && (
                    <motion.div
                      layoutId="launcher-active-row"
                      transition={{ type: "spring", bounce: 0, duration: 0.2 }}
                      className="pointer-events-none absolute inset-0 rounded-[13px] bg-white/[0.085] ring-1 ring-amber-400/30 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                    >
                      <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-gradient-to-b from-amber-300 to-orange-500 shadow-[0_0_8px_rgba(245,158,11,0.7)]" />
                    </motion.div>
                  )}

                  <div className="relative z-10 flex min-w-0 flex-1 items-center gap-3">
                    {item.kind === "window" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-violet-500/30 bg-violet-500/15 text-violet-300">
                          <AppWindow className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.title}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            {item.data.is_topmost && (
                              <span className="rounded bg-amber-500/20 px-1 py-0.2 text-xs text-amber-300">
                                置顶
                              </span>
                            )}
                            <span className="shrink-0 rounded bg-violet-500/15 px-1.5 py-0.2 text-xs text-violet-300">
                              窗口
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">
                            {item.data.process_name} · PID {item.data.pid}
                            {item.data.is_minimized ? " · 已最小化" : ""}
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "syscmd" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-rose-500/25 bg-rose-500/12 text-rose-300">
                          <Power className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.title}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-rose-500/15 px-1.5 py-0.2 text-xs text-rose-300">
                              系统指令
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">
                            {item.data.subtitle}
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "ide" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-indigo-500/30 bg-indigo-500/15 text-indigo-300">
                          <Code2 className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.name}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-indigo-500/15 px-1.5 py-0.2 text-xs text-indigo-300">
                              {item.data.ide_label}
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">{item.data.path}</div>
                        </div>
                      </>
                    )}

                    {item.kind === "bookmark" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-cyan-500/30 bg-cyan-500/15 text-cyan-300">
                          <Bookmark className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.title}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-cyan-500/15 px-1.5 py-0.2 text-xs text-cyan-300">
                              {item.data.browser}
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">{item.data.url}</div>
                        </div>
                      </>
                    )}

                    {item.kind === "app" && (
                      <>
                        {item.data.icon_data_url ? (
                          <img
                            src={item.data.icon_data_url}
                            alt=""
                            className="h-7 w-7 shrink-0 rounded-md object-contain"
                          />
                        ) : (
                          <div
                            className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border bg-gradient-to-br text-xs font-bold tracking-tight ${monogramHue(
                              item.data.name
                            )}`}
                          >
                            {appMonogram(item.data.name)}
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.name}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-white/6 px-1.5 py-0.2 text-xs text-zinc-400">
                              {item.data.category === "system" ? "系统" : "应用"}
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">{item.data.path}</div>
                        </div>
                      </>
                    )}

                    {item.kind === "project" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-sky-500/25 bg-sky-500/12 text-sky-300">
                          <FolderGit2 className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.name}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-sky-500/12 px-1.5 py-0.2 text-xs text-sky-300">
                              Git
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">{item.data.path}</div>
                        </div>
                      </>
                    )}

                    {item.kind === "file" && (
                      <>
                        {item.data.is_dir ? (
                          <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-amber-500/25 bg-amber-500/12 text-amber-300">
                            <Folder className="h-3.5 w-3.5" />
                          </div>
                        ) : (
                          (() => {
                            const badge = fileExtBadge(item.data.name);
                            return badge ? (
                              <div
                                className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border font-mono text-xs font-bold ${badge.color}`}
                              >
                                {badge.label.slice(0, 3)}
                              </div>
                            ) : (
                              <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-white/[0.05] text-zinc-300">
                                <File className="h-3.5 w-3.5" />
                              </div>
                            );
                          })()
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.name}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-white/6 px-1.5 py-0.2 text-xs text-zinc-400">
                              {item.data.is_dir ? "文件夹" : "文件"}
                            </span>
                          </div>
                          <div className="truncate text-xs text-zinc-500">{item.data.path}</div>
                        </div>
                      </>
                    )}

                    {item.kind === "snippet" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-amber-500/25 bg-amber-500/12 text-amber-300">
                          <FileCode2 className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.title}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            {item.data.keyword && (
                              <span className="rounded bg-amber-500/15 px-1.5 py-0.2 font-mono text-xs text-amber-300">
                                {item.data.keyword}
                              </span>
                            )}
                          </div>
                          <div className="truncate text-xs text-zinc-500">
                            {item.data.body.replace(/\s+/g, " ")}
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "script" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-emerald-500/30 bg-emerald-500/15 text-emerald-300">
                          <Terminal className="h-3.5 w-3.5" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.title}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            {item.data.keyword && (
                              <span className="rounded bg-emerald-500/15 px-1.5 py-0.2 font-mono text-xs text-emerald-300">
                                {item.data.keyword}
                                {item.data.args ? ` ${item.data.args}` : ""}
                              </span>
                            )}
                            <span className="rounded bg-white/6 px-1.5 py-0.2 font-mono text-xs uppercase text-zinc-400">
                              {item.data.shell}
                            </span>
                          </div>
                          <div className="truncate font-mono text-xs text-zinc-500">
                            {item.data.rendered_preview ?? item.data.script}
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "port" && (
                      <>
                        <div className="flex h-7 w-14 shrink-0 items-center justify-center rounded-lg border border-emerald-500/25 bg-emerald-500/12 font-mono text-xs font-semibold text-emerald-300">
                          :{item.data.port}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              {item.data.process_name}
                            </span>
                            <span className="font-mono text-xs text-zinc-500">
                              {item.data.protocol} · PID {item.data.pid} · {item.data.memory_mb} MB
                            </span>
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "process" && (
                      <>
                        <div
                          className={`flex h-7 w-[72px] shrink-0 items-center justify-center rounded-lg border font-mono text-xs font-semibold tabular-nums ${
                            item.data.memory_mb >= 512
                              ? "border-rose-500/30 bg-rose-500/15 text-rose-300"
                              : item.data.memory_mb >= 150
                              ? "border-amber-500/30 bg-amber-500/12 text-amber-300"
                              : "border-sky-500/25 bg-sky-500/10 text-sky-300"
                          }`}
                        >
                          {formatMemoryMb(item.data.memory_mb)}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              <HighlightedText
                                text={item.data.name}
                                indices={item.data.matched_indices}
                              />
                            </span>
                            <span className="shrink-0 rounded bg-white/6 px-1.5 py-0.2 font-mono text-xs text-zinc-400 tabular-nums">
                              PID {item.data.pid}
                            </span>
                          </div>
                          {(item.data.cmd_preview || item.data.exe_path) && (
                            <div className="truncate font-mono text-xs text-zinc-500">
                              {item.data.cmd_preview || item.data.exe_path}
                            </div>
                          )}
                        </div>
                      </>
                    )}

                    {item.kind === "builtin" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-white/[0.05] text-zinc-300">
                          {item.data.icon === "transform" && <Code2 className="h-3.5 w-3.5 text-sky-300" />}
                          {item.data.icon === "uuid" && <KeyRound className="h-3.5 w-3.5 text-amber-300" />}
                          {item.data.icon === "ts" && <Clock className="h-3.5 w-3.5 text-sky-300" />}
                          {item.data.icon === "pwd" && <Sparkles className="h-3.5 w-3.5 text-emerald-300" />}
                          {item.data.icon === "ip" && <Wifi className="h-3.5 w-3.5 text-violet-300" />}
                          {item.data.icon === "ports" && <Network className="h-3.5 w-3.5 text-emerald-300" />}
                          {item.data.icon === "processes" && <Activity className="h-3.5 w-3.5 text-rose-300" />}
                          {item.data.icon === "new_snippet" && <Plus className="h-3.5 w-3.5 text-amber-300" />}
                          {item.data.icon === "new_script" && <Terminal className="h-3.5 w-3.5 text-emerald-300" />}
                          {item.data.icon === "refresh" && <RefreshCw className="h-3.5 w-3.5 text-zinc-300" />}
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              {item.data.title}
                            </span>
                            <span className="truncate text-xs text-zinc-500">
                              {item.data.subtitle}
                            </span>
                          </div>
                        </div>
                      </>
                    )}

                    {item.kind === "web" && (
                      <>
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-white/[0.05] text-zinc-300">
                          <Globe className="h-3.5 w-3.5 text-sky-300" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <span className="text-sm text-zinc-200">
                            在 {item.engineName} 搜索{" "}
                            <span className="font-medium text-amber-300">“{item.query}”</span>
                          </span>
                        </div>
                      </>
                    )}
                  </div>

                  {/* Right quick actions + more menu trigger + Alt+1..9 */}
                  <div className="relative z-10 flex shrink-0 items-center gap-1.5">
                    {(item.kind === "port" || item.kind === "process") && (
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          executeItem(item, false);
                        }}
                        className="flex items-center gap-1 rounded-md bg-red-500/15 px-2 py-0.5 text-xs font-medium text-red-300 hover:bg-red-500/30"
                      >
                        <Skull className="h-3 w-3" /> 结束
                      </button>
                    )}

                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        setSelectedIdx(idx);
                        openContextMenu(item, e.clientX, e.clientY);
                      }}
                      title={`更多操作 (右键 / ${primary}+K)`}
                      className={`rounded-md p-1 text-zinc-400 transition hover:bg-white/12 hover:text-zinc-100 ${
                        isSelected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
                      }`}
                    >
                      <MoreHorizontal className="h-3.5 w-3.5" />
                    </button>

                    {idx < 9 && item.kind !== "port" && item.kind !== "process" && (
                      <span
                        className={`flinx-keycap rounded px-1.5 py-0.5 font-mono text-xs tabular-nums ${
                          isSelected
                            ? "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/25"
                            : "bg-white/5 text-zinc-500"
                        }`}
                      >
                        {isMac ? "⌥" : "Alt"}+{idx + 1}
                      </span>
                    )}
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Inline Quick Preview Side Pane (Ctrl+P) */}
      <AnimatePresence initial={false}>
        {previewOpen && canPreviewActive && activeItem && (
          <motion.aside
            initial={{ opacity: 0, width: 0 }}
            animate={{ opacity: 1, width: "44%" }}
            exit={{ opacity: 0, width: 0 }}
            transition={{ type: "spring", bounce: 0, duration: 0.24 }}
            className="flex h-full shrink-0 flex-col overflow-hidden border-l border-white/[0.08] bg-black/25"
          >
            {previewTargetPath ? (
              <div className="flex h-full min-w-0 flex-col p-3 gap-2">
                <div className="flex items-start justify-between gap-2 border-b border-white/[0.07] pb-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-sm font-medium text-zinc-100">
                        {previewData?.name ?? previewTargetPath.split(/[\\/]/).pop()}
                      </span>
                      {previewData?.language && (
                        <span className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[11px] text-amber-300">
                          {previewData.language}
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-zinc-400 tabular-nums">
                      {previewData && !previewData.is_dir && (
                        <span>{formatFileSize(previewData.size_bytes)}</span>
                      )}
                      {previewData?.is_dir && previewData.dir_total_count != null && (
                        <span>共 {previewData.dir_total_count} 项</span>
                      )}
                      {previewData?.line_count != null && (
                        <>
                          <span className="opacity-40">·</span>
                          <span>
                            {previewData.line_count}
                            {previewData.truncated ? "+" : ""} 行
                          </span>
                        </>
                      )}
                      {previewData?.image_width && previewData?.image_height && (
                        <>
                          <span className="opacity-40">·</span>
                          <span>
                            {previewData.image_width}×{previewData.image_height}
                          </span>
                        </>
                      )}
                      {formatModifiedTime(previewData?.modified_at) && (
                        <>
                          <span className="opacity-40">·</span>
                          <span>{formatModifiedTime(previewData?.modified_at)}</span>
                        </>
                      )}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    {previewData?.kind === "text" && previewData.text_content && (
                      <button
                        type="button"
                        onClick={() => copyValue(previewData.text_content!, "预览内容")}
                        title="复制预览文本"
                        className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                      >
                        <Copy className="h-3.5 w-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => setPreviewOpen(false)}
                      title={`关闭预览 (${primary}+P)`}
                      className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>

                {previewLoading ? (
                  <div className="flex flex-1 items-center justify-center text-xs text-zinc-500">
                    正在读取预览...
                  </div>
                ) : previewError ? (
                  <div className="flex flex-1 items-center justify-center px-3 text-center text-xs text-zinc-500">
                    无法预览：{previewError}
                  </div>
                ) : previewData?.kind === "text" ? (
                  <div className="flex min-h-0 flex-1 flex-col gap-1.5">
                    <pre className="min-h-0 flex-1 overflow-auto whitespace-pre rounded-xl border border-white/[0.07] bg-black/40 p-2.5 font-mono text-xs leading-relaxed text-zinc-200 select-text">
                      {(previewData.text_content ?? "").split("\n").map((line, i) => (
                        <div key={i} className="flex gap-2.5">
                          <span className="w-6 shrink-0 select-none text-right text-zinc-600 tabular-nums">
                            {i + 1}
                          </span>
                          <span className="min-w-0 flex-1 whitespace-pre-wrap break-all">
                            {line || " "}
                          </span>
                        </div>
                      ))}
                    </pre>
                    {previewData.truncated && (
                      <div className="text-[11px] text-zinc-500">
                        已截取前 120 行 / 32 KB · 按 Enter 用默认程序打开完整文件
                      </div>
                    )}
                  </div>
                ) : previewData?.kind === "image" && previewData.image_data_url ? (
                  <div className="flex flex-1 items-center justify-center rounded-xl border border-white/[0.07] bg-black/35 p-3">
                    <img
                      src={previewData.image_data_url}
                      alt={previewData.name}
                      className="max-h-full max-w-full rounded-lg object-contain shadow-md"
                    />
                  </div>
                ) : previewData?.kind === "dir" ? (
                  <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/30 p-2">
                    {previewData.dir_entries.length === 0 ? (
                      <div className="flex flex-1 items-center justify-center text-xs text-zinc-500">
                        空目录
                      </div>
                    ) : (
                      previewData.dir_entries.map((entry) => {
                        const isSubDir = entry.endsWith("/");
                        const cleanName = isSubDir ? entry.slice(0, -1) : entry;
                        const fullPath = directoryQuery(previewData.path) + cleanName;
                        return (
                          <button
                            key={entry}
                            type="button"
                            onClick={() => {
                              if (isSubDir) {
                                onSetQuery(directoryQuery(fullPath));
                              } else {
                                invoke("open_file_entry", {
                                  path: fullPath,
                                  reveal: false,
                                  query: null,
                                }).catch((e) => onNotify(String(e)));
                              }
                            }}
                            className="flinx-pressable flex items-center gap-2 rounded-lg px-2 py-1 text-left text-xs text-zinc-300 hover:bg-white/8 hover:text-zinc-100"
                          >
                            {isSubDir ? (
                              <Folder className="h-3.5 w-3.5 shrink-0 text-amber-300" />
                            ) : (
                              <File className="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                            )}
                            <span className="truncate font-mono">{cleanName}</span>
                          </button>
                        );
                      })
                    )}
                    {previewData.truncated && (
                      <div className="px-2 pt-1 text-[11px] text-zinc-500">
                        仅展示前 24 项 · 按 → 钻取全部内容
                      </div>
                    )}
                  </div>
                ) : previewData?.kind === "binary" ? (
                  <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-white/[0.07] bg-black/30 p-4 text-center">
                    <File className="h-8 w-8 text-zinc-500" />
                    <div className="text-xs font-medium text-zinc-300">
                      二进制文件，不支持文本预览
                    </div>
                    <div className="break-all font-mono text-[11px] text-zinc-500">
                      {previewData.path}
                    </div>
                  </div>
                ) : null}
              </div>
            ) : activeItem.kind === "snippet" || activeItem.kind === "script" ? (
              <div className="flex h-full min-w-0 flex-col gap-2 p-3">
                <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] pb-2">
                  <span className="truncate text-sm font-medium text-zinc-100">
                    {activeItem.data.title}
                  </span>
                  <button
                    type="button"
                    onClick={() => setPreviewOpen(false)}
                    title={`关闭预览 (${primary}+P)`}
                    className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
                <pre className="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl border border-white/[0.07] bg-black/40 p-2.5 font-mono text-xs leading-relaxed text-zinc-200 select-text">
                  {activeItem.kind === "snippet"
                    ? activeItem.data.body
                    : activeItem.data.rendered_preview ?? activeItem.data.script}
                </pre>
              </div>
            ) : null}
          </motion.aside>
        )}
      </AnimatePresence>
      </div>

      {/* Floating Right-Click / Ctrl+K Context Action Menu */}
      <AnimatePresence>
        {menuState && menuActions.length > 0 && (
          <motion.div
            key={`${menuState.item.id}-${menuState.x}-${menuState.y}`}
            initial={{ opacity: 0, scale: 0.92, filter: "blur(6px)" }}
            animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
            exit={{ opacity: 0, scale: 0.94, filter: "blur(4px)", pointerEvents: "none" }}
            transition={{ type: "spring", bounce: 0, duration: 0.22 }}
            style={{ left: menuState.x, top: menuState.y, transformOrigin: menuState.origin }}
            onClick={(e) => e.stopPropagation()}
            className="flinx-glass-popover fixed z-50 w-[244px] max-h-[calc(100vh-24px)] overflow-y-auto rounded-xl p-1.5"
          >
            {menuActions.map((act, idx) => {
              const Icon = act.icon;
              const active = idx === menuState.activeActionIdx;
              return (
                <button
                  key={act.id}
                  onMouseEnter={() =>
                    setMenuState((prev) => (prev ? { ...prev, activeActionIdx: idx } : null))
                  }
                  onClick={() => {
                    setMenuState(null);
                    act.run();
                  }}
                  className={`flinx-pressable flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs ${
                    active
                      ? act.danger
                        ? "bg-red-500/20 text-red-200"
                        : "bg-amber-500/18 text-amber-100"
                      : act.danger
                      ? "text-red-300/90 hover:bg-red-500/15"
                      : "text-zinc-200 hover:bg-white/8"
                  }`}
                >
                  <span className="flex items-center gap-2 truncate">
                    <Icon className="h-3.5 w-3.5 shrink-0 opacity-80" />
                    <span className="truncate">{act.label}</span>
                  </span>
                  {act.shortcut && (
                    <span className="shrink-0 font-mono text-xs text-zinc-400">
                      {act.shortcut}
                    </span>
                  )}
                </button>
              );
            })}
          </motion.div>
        )}
      </AnimatePresence>

      {/* Single Unified Contextual HUD Footer */}
      <div className="flex items-center justify-between border-t border-white/[0.075] bg-black/35 px-5 py-2 text-xs text-zinc-400">
        <div className="flex items-center gap-2.5">
          <span className="font-medium text-amber-300">{actionHint.primary}</span>
          {actionHint.secondary && (
            <>
              <span className="text-zinc-600">·</span>
              <span className="text-zinc-300">{actionHint.secondary}</span>
            </>
          )}
          <span className="text-zinc-600">·</span>
          <button
            onClick={(e) => {
              e.stopPropagation();
              if (activeItem) openContextMenu(activeItem);
            }}
            className="flinx-pressable rounded-md bg-white/[0.05] px-2 py-0.5 text-[10.5px] text-zinc-300 hover:bg-white/10 hover:text-amber-200"
          >
            右键 / {primary}+K 更多操作
          </button>
          {canPreviewActive && (
            <button
              onClick={(e) => {
                e.stopPropagation();
                setPreviewOpen((v) => !v);
              }}
              className={`flinx-pressable flex items-center gap-1 rounded-md px-2 py-0.5 text-[10.5px] ${
                previewOpen
                  ? "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/30"
                  : "bg-white/[0.05] text-zinc-300 hover:bg-white/10 hover:text-amber-200"
              }`}
            >
              <Eye className="h-3 w-3" /> {previewOpen ? "关闭预览" : `${primary}+P 预览`}
            </button>
          )}
        </div>
        <div className="flex items-center gap-2 text-[10.5px] text-zinc-500 tabular-nums">
          <span>ps 进程</span>
          <span className="opacity-40">·</span>
          <span>{isMac ? "Finder" : "w 窗口"}</span>
          <span className="opacity-40">·</span>
          <span>p 项目</span>
          <span className="opacity-40">·</span>
          <span>bm 书签</span>
          <span className="opacity-40">·</span>
          <span>f 文件</span>
          <span className="opacity-40">·</span>
          <span>{isMac ? "~/ 目录" : "Ctrl+G 跳转"}</span>
        </div>
      </div>
    </div>
  );
}
