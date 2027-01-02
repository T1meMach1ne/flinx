import { isMac, primary } from "../platform";
import { memo, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "motion/react";
import {
  AppWindow,
  ArrowUp,
  Bookmark,
  Calculator,
  ChevronRight,
  Clock,
  Code2,
  CornerDownLeft,
  Eye,
  File,
  FileCode2,
  Folder,
  FolderGit2,
  Globe,
  KeyRound,
  MoreHorizontal,
  Plus,
  Power,
  RefreshCw,
  Send,
  Sparkles,
  Terminal,
  Wifi,
} from "lucide-react";
import type {
  FilePreview,
  LauncherSearchResult,
  QuickUtilityResult,
  ScriptCommand,
  ScriptPreset,
  ScriptRunResult,
  Snippet,
} from "../types/flinx";

import { ActionMenu } from "./launcher/ActionMenu";
import { buildItemActions } from "./launcher/buildItemActions";
import { buildLauncherItems } from "./launcher/buildItems";
import { resolveLauncherKeyIntent } from "./launcher/keyboardRouter";
import { ScriptFormDrawer, SnippetFormDrawer } from "./launcher/InlineEditorDrawers";
import {
  HighlightedText,
  appMonogram,
  fileExtBadge,
  monogramHue,
  parentDirectoryQuery,
  parsePathBreadcrumbs,
} from "./launcher/helpers";
import { PreviewPane } from "./launcher/PreviewPane";
import {
  type BuiltinCmd,
  type LauncherViewProps,
  type UnifiedItem,
} from "./launcher/types";

const BUILTIN_ICON_MAP: Record<BuiltinCmd["icon"], { Icon: typeof Code2; color: string }> = {
  open_link: { Icon: Globe, color: "text-sky-300" },
  uuid: { Icon: KeyRound, color: "text-amber-300" },
  ts: { Icon: Clock, color: "text-sky-300" },
  pwd: { Icon: Sparkles, color: "text-emerald-300" },
  ip: { Icon: Wifi, color: "text-violet-300" },
  new_snippet: { Icon: Plus, color: "text-amber-300" },
  new_script: { Icon: Terminal, color: "text-emerald-300" },
  refresh: { Icon: RefreshCw, color: "text-zinc-300" },
};

const SIMPLE_KIND_STYLE: Record<
  "syscmd" | "ide" | "bookmark" | "project",
  { Icon: typeof Code2; shell: string; badge: string }
> = {
  syscmd: { Icon: Power, shell: "border-rose-500/25 bg-rose-500/12 text-rose-300", badge: "bg-rose-500/15 text-rose-300" },
  ide: { Icon: Code2, shell: "border-indigo-500/30 bg-indigo-500/15 text-indigo-300", badge: "bg-indigo-500/15 text-indigo-300" },
  bookmark: { Icon: Bookmark, shell: "border-cyan-500/30 bg-cyan-500/15 text-cyan-300", badge: "bg-cyan-500/15 text-cyan-300" },
  project: { Icon: FolderGit2, shell: "border-sky-500/25 bg-sky-500/12 text-sky-300", badge: "bg-sky-500/12 text-sky-300" },
};

const iconBox = (cls: string, child: ReactNode) => (
  <div className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${cls}`}>{child}</div>
);

const rowLayout = (
  icon: ReactNode,
  title: ReactNode,
  badges?: ReactNode,
  subtitle?: ReactNode,
  subtitleClass = "text-zinc-500",
  titleGap = "gap-2"
) => (
  <>
    {icon}
    <div className="min-w-0 flex-1">
      <div className={`flex items-center ${titleGap}`}>
        <span className="truncate text-sm font-medium text-zinc-100">{title}</span>
        {badges}
      </div>
      {subtitle && <div className={`truncate text-xs ${subtitleClass}`}>{subtitle}</div>}
    </div>
  </>
);

function renderStandardItemContent(item: Exclude<UnifiedItem, { kind: "utility" }>) {
  switch (item.kind) {
    case "syscmd":
    case "ide":
    case "bookmark":
    case "project": {
      const { Icon, shell, badge } = SIMPLE_KIND_STYLE[item.kind];
      const text = item.kind === "syscmd" || item.kind === "bookmark" ? item.data.title : item.data.name;
      const tag =
        item.kind === "syscmd" ? "系统指令" : item.kind === "ide" ? item.data.ide_label : item.kind === "bookmark" ? item.data.browser : "Git";
      const sub =
        item.kind === "syscmd" ? item.data.subtitle : item.kind === "bookmark" ? item.data.url : item.data.path;
      return rowLayout(
        iconBox(shell, <Icon className="h-3.5 w-3.5" />),
        <HighlightedText text={text} indices={item.data.matched_indices} />,
        <span className={`shrink-0 rounded px-1.5 py-0.2 text-xs ${badge}`}>{tag}</span>,
        sub
      );
    }
    case "window":
      return rowLayout(
        iconBox("border-violet-500/30 bg-violet-500/15 text-violet-300", <AppWindow className="h-3.5 w-3.5" />),
        <HighlightedText text={item.data.title} indices={item.data.matched_indices} />,
        <>
          {item.data.is_topmost && <span className="rounded bg-amber-500/20 px-1 py-0.2 text-xs text-amber-300">置顶</span>}
          <span className="shrink-0 rounded bg-violet-500/15 px-1.5 py-0.2 text-xs text-violet-300">窗口</span>
        </>,
        `${item.data.process_name} · PID ${item.data.pid}${item.data.is_minimized ? " · 已最小化" : ""}`,
        "text-zinc-500",
        "gap-1.5"
      );
    case "app":
      return rowLayout(
        item.data.icon_data_url ? (
          <img src={item.data.icon_data_url} alt="" className="h-7 w-7 shrink-0 rounded-md object-contain" />
        ) : (
          iconBox(`bg-gradient-to-br text-xs font-bold tracking-tight ${monogramHue(item.data.name)}`, appMonogram(item.data.name))
        ),
        <HighlightedText text={item.data.name} indices={item.data.matched_indices} />,
        <span className="shrink-0 rounded bg-white/6 px-1.5 py-0.2 text-xs text-zinc-400">{item.data.category === "system" ? "系统" : "应用"}</span>,
        item.data.path
      );
    case "file": {
      const badge = item.data.is_dir ? null : fileExtBadge(item.data.name);
      const icon = item.data.is_dir
        ? iconBox("border-amber-500/25 bg-amber-500/12 text-amber-300", <Folder className="h-3.5 w-3.5" />)
        : badge
        ? iconBox(`font-mono text-xs font-bold ${badge.color}`, badge.label.slice(0, 3))
        : iconBox("border-white/10 bg-white/[0.05] text-zinc-300", <File className="h-3.5 w-3.5" />);
      return rowLayout(
        icon,
        <HighlightedText text={item.data.name} indices={item.data.matched_indices} />,
        <span className="shrink-0 rounded bg-white/6 px-1.5 py-0.2 text-xs text-zinc-400">{item.data.is_dir ? "文件夹" : "文件"}</span>,
        item.data.path
      );
    }
    case "snippet":
      return rowLayout(
        iconBox("border-amber-500/25 bg-amber-500/12 text-amber-300", <FileCode2 className="h-3.5 w-3.5" />),
        <HighlightedText text={item.data.title} indices={item.data.matched_indices} />,
        item.data.keyword && <span className="rounded bg-amber-500/15 px-1.5 py-0.2 font-mono text-xs text-amber-300">{item.data.keyword}</span>,
        item.data.body.replace(/\s+/g, " "),
        "text-zinc-500",
        "gap-1.5"
      );
    case "script":
      return rowLayout(
        iconBox("border-emerald-500/30 bg-emerald-500/15 text-emerald-300", <Terminal className="h-3.5 w-3.5" />),
        <HighlightedText text={item.data.title} indices={item.data.matched_indices} />,
        <>
          {item.data.keyword && (
            <span className="rounded bg-emerald-500/15 px-1.5 py-0.2 font-mono text-xs text-emerald-300">
              {item.data.keyword}{item.data.args ? ` ${item.data.args}` : ""}
            </span>
          )}
          <span className="rounded bg-white/6 px-1.5 py-0.2 font-mono text-xs uppercase text-zinc-400">{item.data.shell}</span>
        </>,
        item.data.rendered_preview ?? item.data.script,
        "font-mono text-zinc-500",
        "gap-1.5"
      );
    case "builtin": {
      const { Icon, color } = BUILTIN_ICON_MAP[item.data.icon];
      return rowLayout(
        iconBox("border-white/10 bg-white/[0.05] text-zinc-300", <Icon className={`h-3.5 w-3.5 ${color}`} />),
        item.data.title,
        <span className="truncate text-xs text-zinc-500">{item.data.subtitle}</span>
      );
    }
    case "grep":
      return rowLayout(
        <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-amber-500/25 bg-amber-500/12">
          <FileCode2 className="h-4 w-4 text-amber-300" />
        </div>,
        item.data.file_name,
        <>
          <span className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.2 font-mono text-[11px] text-amber-300 tabular-nums">:{item.data.line_number}</span>
          <span className="truncate font-mono text-[11px] text-zinc-500">{item.data.rel_path}</span>
        </>,
        item.data.line_text,
        "font-mono text-zinc-300",
        "gap-1.5"
      );
    case "web":
      return (
        <>
          {iconBox("border-white/10 bg-white/[0.05] text-zinc-300", <Globe className="h-3.5 w-3.5 text-sky-300" />)}
          <div className="min-w-0 flex-1">
            <span className="text-sm text-zinc-200">
              在 {item.engineName} 搜索 <span className="font-medium text-amber-300">“{item.query}”</span>
            </span>
          </div>
        </>
      );
  }
}

interface LauncherItemRowProps {
  item: UnifiedItem;
  idx: number;
  isSelected: boolean;
  showHeader: boolean;
  setItemRef: (idx: number, el: HTMLDivElement | null) => void;
  onHover: (idx: number) => void;
  onExecute: (item: UnifiedItem, secondary: boolean) => void;
  onContextMenu: (idx: number, item: UnifiedItem, x: number, y: number) => void;
}

const LauncherItemRow = memo(function LauncherItemRow({
  item,
  idx,
  isSelected,
  showHeader,
  setItemRef,
  onHover,
  onExecute,
  onContextMenu,
}: LauncherItemRowProps) {
  const bindRef = (el: HTMLDivElement | null) => setItemRef(idx, el);
  const handleHover = () => onHover(idx);
  const handleContext = (e: React.MouseEvent) => {
    e.preventDefault();
    onContextMenu(idx, item, e.clientX, e.clientY);
  };

  if (item.kind === "utility") {
    const colorMatch = item.data.label.match(/#[0-9A-Fa-f]{6}/);
    const isMultiline = item.data.value.includes("\n");
    return (
      <div>
        {showHeader && <div className="flinx-section-label px-2 pb-1 pt-1.5 text-zinc-500">{item.section}</div>}
        <div
          ref={bindRef}
          onMouseEnter={handleHover}
          onClick={() => onExecute(item, false)}
          onContextMenu={handleContext}
          className={`flinx-pressable relative flex cursor-pointer items-center justify-between gap-4 rounded-2xl border px-4 py-3 ${
            isSelected
              ? "border-amber-400/45 bg-gradient-to-r from-amber-500/18 via-amber-500/8 to-transparent shadow-[0_8px_32px_-12px_rgba(245,158,11,0.45),inset_0_1px_0_rgba(255,255,255,0.12)]"
              : "border-white/8 bg-white/[0.03] hover:bg-white/[0.05]"
          }`}
        >
          <div className="flex min-w-0 flex-1 items-center gap-3.5">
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
              <div className="text-xs font-medium text-amber-300/85">{item.data.label}</div>
              {isMultiline ? (
                <pre className="mt-1 max-h-24 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-black/40 p-2 font-mono text-xs text-zinc-200 select-text">
                  {item.data.value}
                </pre>
              ) : (
                <div className="flinx-hero-value mt-0.5 truncate font-mono text-[22px] font-semibold text-zinc-50">
                  {item.data.value}
                </div>
              )}
              {item.data.subtitle && <div className="mt-0.5 truncate text-xs text-zinc-400">{item.data.subtitle}</div>}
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
    <div>
      {showHeader && (
        <div className="flinx-section-label px-2.5 pb-1 pt-3 first:pt-1 text-zinc-500">
          {item.section}
        </div>
      )}
      <div
        ref={bindRef}
        onMouseEnter={handleHover}
        onClick={() => onExecute(item, false)}
        onContextMenu={handleContext}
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
          {renderStandardItemContent(item)}
        </div>

        <div className="relative z-10 flex shrink-0 items-center gap-1.5">
          <button
            onClick={(e) => {
              e.stopPropagation();
              onContextMenu(idx, item, e.clientX, e.clientY);
            }}
            title={`更多操作 (右键 / ${primary}+K)`}
            className={`rounded-md p-1 text-zinc-400 transition hover:bg-white/12 hover:text-zinc-100 ${
              isSelected ? "opacity-100" : "opacity-0 group-hover:opacity-100"
            }`}
          >
            <MoreHorizontal className="h-3.5 w-3.5" />
          </button>

          {idx < 9 && (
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
});

export default function LauncherView({ query, onSetQuery, onNotify }: LauncherViewProps) {
  const [data, setData] = useState<LauncherSearchResult | null>(null);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [previewData, setPreviewData] = useState<FilePreview | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const previewSeqRef = useRef(0);
  const [showSnippetForm, setShowSnippetForm] = useState(false);
  const [editingSnippet, setEditingSnippet] = useState<Snippet | null>(null);
  const [showScriptForm, setShowScriptForm] = useState(false);
  const [editingScript, setEditingScript] = useState<ScriptCommand | null>(null);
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

  const items: UnifiedItem[] = useMemo(
    () =>
      buildLauncherItems({
        data,
        query,
        lastGenerated,
        isMac,
      }),
    [data, query, lastGenerated]
  );

  useEffect(() => {
    setSelectedIdx(0);
  }, [query]);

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
          case "utility":
            await copyValue(item.data.value, item.data.label);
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
            if (id === "open-link" && item.data.url) {
              await invoke("open_url", { url: item.data.url });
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
            } else if (id === "new_snippet") {
              setEditingSnippet(null);
              setShowScriptForm(false);
              setShowSnippetForm(true);
            } else if (id === "new_script") {
              setEditingScript(null);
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
          case "grep": {
            if (secondary) {
              await invoke("open_in_vscode", { path: item.data.path });
              onNotify(`正在用 VS Code 打开 ${item.data.file_name}`);
            } else {
              await invoke("open_file_entry", {
                path: item.data.path,
                reveal: false,
                query: qOpt,
              });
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
      onNotify,
      query,
    ]
  );

  const getActionsForItem = useCallback(
    (item: UnifiedItem) =>
      buildItemActions(item, {
        query,
        previewOpen,
        executeItem,
        copyValue,
        jumpPathToDialog,
        onNotify,
        onSetQuery,
        fetchLauncher,
        onTogglePreview: () => setPreviewOpen((v) => !v),
        onEditSnippet: (snippet) => {
          setEditingSnippet(snippet);
          setShowScriptForm(false);
          setShowSnippetForm(true);
        },
        onEditScript: (script) => {
          setEditingScript(script);
          setShowSnippetForm(false);
          setShowScriptForm(true);
        },
      }),
    [
      copyValue,
      executeItem,
      fetchLauncher,
      jumpPathToDialog,
      onNotify,
      onSetQuery,
      previewOpen,
      query,
    ]
  );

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

  const keyCtx = {
    items, selectedIdx, executeItem, showSnippetForm, showScriptForm,
    menuState, menuActions, openContextMenu, copyValue, query, onSetQuery,
  };
  const keyCtxRef = useRef(keyCtx);
  keyCtxRef.current = keyCtx;

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const ctx = keyCtxRef.current;
      const el = document.activeElement;
      const atInputEnd =
        !(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) ||
        (el.selectionStart === el.value.length && el.selectionEnd === el.value.length);

      const intent = resolveLauncherKeyIntent(
        {
          key: e.key,
          code: e.code,
          altKey: e.altKey,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          shiftKey: e.shiftKey,
        },
        {
          isMac,
          hasOpenDialog: Boolean(document.querySelector("dialog[open]")),
          formOpen: ctx.showSnippetForm || ctx.showScriptForm,
          menuOpen: Boolean(ctx.menuState),
          menuActionCount: ctx.menuActions.length,
          menuActiveIdx: ctx.menuState?.activeActionIdx ?? 0,
          itemCount: ctx.items.length,
          selectedIdx: ctx.selectedIdx,
          activeItem: ctx.items[ctx.selectedIdx] ?? null,
          query: ctx.query,
          atInputEnd,
        }
      );

      switch (intent.type) {
        case "noop":
          return;
        case "close_forms":
          e.preventDefault();
          e.stopPropagation();
          setShowSnippetForm(false);
          setEditingSnippet(null);
          setShowScriptForm(false);
          setEditingScript(null);
          return;
        case "menu_close":
          e.preventDefault();
          e.stopPropagation();
          setMenuState(null);
          return;
        case "menu_move":
          e.preventDefault();
          setMenuState((prev) => (prev ? { ...prev, activeActionIdx: intent.nextIdx } : null));
          return;
        case "menu_execute": {
          e.preventDefault();
          const act = ctx.menuActions[intent.actionIdx];
          setMenuState(null);
          if (act) act.run();
          return;
        }
        case "toggle_preview":
          e.preventDefault();
          e.stopPropagation();
          setPreviewOpen((v) => !v);
          return;
        case "navigate_parent_dir":
          e.preventDefault();
          e.stopPropagation();
          ctx.onSetQuery(intent.nextQuery);
          return;
        case "drill_into_dir":
          e.preventDefault();
          ctx.onSetQuery(intent.nextQuery);
          return;
        case "open_context_menu": {
          e.preventDefault();
          const active = ctx.items[ctx.selectedIdx];
          if (active) ctx.openContextMenu(active);
          return;
        }
        case "copy_path":
          e.preventDefault();
          ctx.copyValue(intent.path, "路径");
          return;
        case "execute_index": {
          const target = ctx.items[intent.index];
          if (target) {
            e.preventDefault();
            ctx.executeItem(target, intent.secondary);
          }
          return;
        }
        case "select_index":
          e.preventDefault();
          setSelectedIdx(intent.nextIdx);
          return;
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, []);

  const setItemRef = useCallback((idx: number, el: HTMLDivElement | null) => {
    itemRefs.current[idx] = el;
  }, []);

  const handleRowHover = useCallback((idx: number) => {
    setSelectedIdx((prev) => (prev === idx ? prev : idx));
  }, []);

  const handleRowContextMenu = useCallback(
    (idx: number, item: UnifiedItem, x: number, y: number) => {
      setSelectedIdx(idx);
      openContextMenu(item, x, y);
    },
    [openContextMenu]
  );

  const activeItem = items[selectedIdx] ?? null;

  const previewTargetPath = useMemo(() => {
    if (!activeItem) return null;
    if (
      activeItem.kind === "file" ||
      activeItem.kind === "grep" ||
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
      case "utility":
        return { primary: "↵ 复制结果", secondary: null };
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
      case "grep":
        return { primary: "↵ 打开文件", secondary: "⇧↵ VS Code 打开 · Ctrl+P 高亮预览" };
      case "snippet":
        return { primary: "↵ 展开粘贴", secondary: "⇧↵ 仅复制" };
      case "script":
        return { primary: "↵ 运行脚本", secondary: null };
      case "builtin":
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
      <SnippetFormDrawer
        open={showSnippetForm}
        editingItem={editingSnippet}
        onClose={() => {
          setShowSnippetForm(false);
          setEditingSnippet(null);
        }}
        onSaved={fetchLauncher}
        onNotify={onNotify}
      />

      {/* Inline Custom Script Creation / Edit Drawer */}
      <ScriptFormDrawer
        open={showScriptForm}
        editingItem={editingScript}
        scriptPresets={scriptPresets}
        onClose={() => {
          setShowScriptForm(false);
          setEditingScript(null);
        }}
        onSaved={fetchLauncher}
        onNotify={onNotify}
      />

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
            {pathBreadcrumbs.length > 0 && !query.includes(" grep ") && (
              <button
                type="button"
                onClick={() =>
                  onSetQuery(`${pathBreadcrumbs[pathBreadcrumbs.length - 1].target} grep `)
                }
                className="flinx-pressable ml-auto shrink-0 rounded-md bg-amber-500/15 px-2 py-0.5 text-[11px] text-amber-200 hover:bg-amber-500/25"
              >
                在此目录 grep
              </button>
            )}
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
            const showHeader = item.section !== lastSection;
            lastSection = item.section;
            return (
              <LauncherItemRow
                key={item.id}
                item={item}
                idx={idx}
                isSelected={idx === selectedIdx}
                showHeader={showHeader}
                setItemRef={setItemRef}
                onHover={handleRowHover}
                onExecute={executeItem}
                onContextMenu={handleRowContextMenu}
              />
            );
          })
        )}
      </div>

      {/* Inline Quick Preview Side Pane (Ctrl+P) */}
      <PreviewPane
        open={previewOpen}
        canPreview={canPreviewActive}
        activeItem={activeItem}
        previewTargetPath={previewTargetPath}
        previewData={previewData}
        previewLoading={previewLoading}
        previewError={previewError}
        highlightLine={activeItem?.kind === "grep" ? activeItem.data.line_number : null}
        onClose={() => setPreviewOpen(false)}
        onCopyValue={copyValue}
        onSetQuery={onSetQuery}
        onNotify={onNotify}
      />
      </div>

      {/* Floating Right-Click / Ctrl+K Context Action Menu */}
      <ActionMenu
        menuState={menuState}
        menuActions={menuActions}
        onHoverAction={(idx) =>
          setMenuState((prev) => (prev ? { ...prev, activeActionIdx: idx } : null))
        }
        onSelectAction={(act) => {
          setMenuState(null);
          act.run();
        }}
      />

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
          <span>{isMac ? "Finder" : "w 窗口"}</span>
          <span className="opacity-40">·</span>
          <span>p 项目</span>
          <span className="opacity-40">·</span>
          <span>bm 书签</span>
          <span className="opacity-40">·</span>
          <span>f 文件</span>
          <span className="opacity-40">·</span>
          <span>grep 代码</span>
          <span className="opacity-40">·</span>
          <span>{isMac ? "~/ 目录" : "Ctrl+G 跳转"}</span>
        </div>
      </div>
    </div>
  );
}
