import { isMac, primary } from "../platform";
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
  CornerDownLeft,
  Eye,
  File,
  FileCode2,
  Folder,
  FolderGit2,
  Globe,
  KeyRound,
  MoreHorizontal,
  Network,
  Plus,
  Power,
  RefreshCw,
  Send,
  Skull,
  Sparkles,
  Terminal,
  Timer,
  Wifi,
} from "lucide-react";
import type {
  FilePreview,
  LauncherSearchResult,
  PortInfo,
  QuickUtilityResult,
  ScriptCommand,
  ScriptFilterResult,
  ScriptPreset,
  ScriptRunResult,
  Snippet,
} from "../types/flinx";

import { ActionMenu } from "./launcher/ActionMenu";
import { buildItemActions } from "./launcher/buildItemActions";
import { buildLauncherItems } from "./launcher/buildItems";
import { CommandCheatsheet } from "./launcher/CommandCheatsheet";
import { isCheatsheetQuery } from "./launcher/cheatsheetData";
import { resolveLauncherKeyIntent } from "./launcher/keyboardRouter";
import { ScriptFormDrawer, SnippetFormDrawer } from "./launcher/InlineEditorDrawers";
import { ScriptFilterPanel } from "./launcher/ScriptFilterPanel";
import {
  HighlightedText,
  appMonogram,
  fileExtBadge,
  formatMemoryMb,
  monogramHue,
  parentDirectoryQuery,
  parsePathBreadcrumbs,
} from "./launcher/helpers";
import { PreviewPane } from "./launcher/PreviewPane";
import {
  type LauncherViewProps,
  type UnifiedItem,
} from "./launcher/types";

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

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
  const [editingSnippet, setEditingSnippet] = useState<Snippet | null>(null);
  const [showScriptForm, setShowScriptForm] = useState(false);
  const [editingScript, setEditingScript] = useState<ScriptCommand | null>(null);
  const [scriptPresets, setScriptPresets] = useState<ScriptPreset[]>([]);
  const cheatsheetActive = useMemo(() => isCheatsheetQuery(query), [query]);
  const [scriptOutput, setScriptOutput] = useState<{
    title: string;
    result: ScriptRunResult;
  } | null>(null);
  const [scriptFilterOutput, setScriptFilterOutput] = useState<{
    title: string;
    result: ScriptFilterResult;
    liveQuery: boolean;
    initialFilter: string;
    onRequery?: (nextQuery: string) => Promise<ScriptFilterResult>;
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
    if (isCheatsheetQuery(query)) {
      querySeqRef.current++;
      return;
    }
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

  const items: UnifiedItem[] = useMemo(
    () =>
      buildLauncherItems({
        data,
        query,
        showAllPorts,
        manualPorts,
        lastGenerated,
        isMac,
      }),
    [data, query, showAllPorts, manualPorts, lastGenerated]
  );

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
            const isPlugin = item.data.source === "plugin" && Boolean(item.data.plugin_id);
            const pluginId = item.data.plugin_id ?? "";
            const scriptId = item.data.id;
            const initialArgs = item.data.args ?? "";
            const isLiveQuery = Boolean(item.data.live_query);
            onNotify(`正在执行「${item.data.title}」...`);
            try {
              if (item.data.mode === "script_filter") {
                const result = isPlugin
                  ? await invoke<ScriptFilterResult>("run_plugin_script_filter", {
                      pluginId,
                      args: item.data.args ?? null,
                      query: qOpt,
                    })
                  : await invoke<ScriptFilterResult>("run_script_filter", {
                      id: scriptId,
                      args: item.data.args ?? null,
                      query: qOpt,
                    });
                const onRequery = isLiveQuery
                  ? (nextQuery: string) =>
                      isPlugin
                        ? invoke<ScriptFilterResult>("run_plugin_script_filter", {
                            pluginId,
                            args: nextQuery,
                            query: qOpt,
                          })
                        : invoke<ScriptFilterResult>("run_script_filter", {
                            id: scriptId,
                            args: nextQuery,
                            query: qOpt,
                          })
                  : undefined;
                setScriptOutput(null);
                setScriptFilterOutput({
                  title: item.data.title,
                  result,
                  liveQuery: isLiveQuery,
                  initialFilter: initialArgs,
                  onRequery,
                });
                onNotify(`插件返回 ${result.items.length} 条结果 (${result.duration_ms}ms)`);
              } else {
                const result = isPlugin
                  ? await invoke<ScriptRunResult>("run_plugin_script", {
                      pluginId,
                      args: item.data.args ?? null,
                      query: qOpt,
                    })
                  : await invoke<ScriptRunResult>("execute_script", {
                      id: scriptId,
                      args: item.data.args ?? null,
                      query: qOpt,
                    });
                setScriptFilterOutput(null);
                setScriptOutput({ title: item.data.title, result });
                onNotify(
                  result.exit_code === 0
                    ? `执行完成 (${result.duration_ms}ms)`
                    : `脚本退出码 ${result.exit_code}`
                );
              }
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
              setEditingSnippet(null);
              setShowScriptForm(false);
              setShowSnippetForm(true);
            } else if (id === "new_script") {
              setEditingScript(null);
              setShowSnippetForm(false);
              setShowScriptForm(true);
            } else if (id === "screen_ocr") {
              await invoke("capture_screen_quick_action", { qr: false });
            } else if (id === "screen_qr") {
              await invoke("capture_screen_quick_action", { qr: true });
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
      loadManualPorts,
      onTool,
      onNotify,
      onSetQuery,
      query,
      showAllPorts,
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
        onFileAction,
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
        onRequestKill: (target) => setPendingKill(target),
      }),
    [
      copyValue,
      executeItem,
      fetchLauncher,
      jumpPathToDialog,
      onFileAction,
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

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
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
          scriptFilterOpen: Boolean(scriptFilterOutput),
          formOpen: showSnippetForm || showScriptForm,
          cheatsheetActive,
          menuOpen: Boolean(menuState),
          menuActionCount: menuActions.length,
          menuActiveIdx: menuState?.activeActionIdx ?? 0,
          itemCount: items.length,
          selectedIdx,
          activeItem: items[selectedIdx] ?? null,
          query,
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
          const act = menuActions[intent.actionIdx];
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
          onSetQuery(intent.nextQuery);
          return;
        case "drill_into_dir":
          e.preventDefault();
          onSetQuery(intent.nextQuery);
          return;
        case "open_context_menu": {
          e.preventDefault();
          const active = items[selectedIdx];
          if (active) openContextMenu(active);
          return;
        }
        case "copy_path":
          e.preventDefault();
          copyValue(intent.path, "路径");
          return;
        case "execute_index": {
          const target = items[intent.index];
          if (target) {
            e.preventDefault();
            executeItem(target, intent.secondary);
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
  }, [
    items,
    selectedIdx,
    executeItem,
    scriptFilterOutput,
    showSnippetForm,
    showScriptForm,
    cheatsheetActive,
    menuState,
    menuActions,
    openContextMenu,
    copyValue,
    query,
    onSetQuery,
  ]);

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
      case "grep":
        return { primary: "↵ 打开文件", secondary: "⇧↵ VS Code 打开 · Ctrl+P 高亮预览" };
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

      {/* Script Filter Output Panel */}
      {scriptFilterOutput && (
        <ScriptFilterPanel
          title={scriptFilterOutput.title}
          result={scriptFilterOutput.result}
          liveQuery={scriptFilterOutput.liveQuery}
          initialFilter={scriptFilterOutput.initialFilter}
          onRequery={scriptFilterOutput.onRequery}
          onClose={() => setScriptFilterOutput(null)}
          onNotify={onNotify}
        />
      )}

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

      {/* Main Split Area: Command Cheatsheet OR Unified Command List + Optional Quick Preview Side Pane */}
      {cheatsheetActive ? (
        <CommandCheatsheet
          query={query}
          onSelectInsert={(text) => onSetQuery(text)}
          onNotify={onNotify}
        />
      ) : (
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
                            {item.data.source === "plugin" && (
                              <span className="rounded bg-sky-500/15 px-1.5 py-0.2 text-[11px] text-sky-300">
                                插件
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

                    {item.kind === "grep" && (
                      <>
                        <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-amber-500/25 bg-amber-500/12">
                          <FileCode2 className="h-4 w-4 text-amber-300" />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-sm font-medium text-zinc-100">
                              {item.data.file_name}
                            </span>
                            <span className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.2 font-mono text-[11px] text-amber-300 tabular-nums">
                              :{item.data.line_number}
                            </span>
                            <span className="truncate font-mono text-[11px] text-zinc-500">
                              {item.data.rel_path}
                            </span>
                          </div>
                          <div className="truncate font-mono text-xs text-zinc-300">
                            {item.data.line_text}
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
      )}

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
        {cheatsheetActive ? (
          <div className="flex items-center gap-2.5">
            <span className="font-medium text-amber-300">↵ 填入命令</span>
            <span className="text-zinc-600">·</span>
            <span className="text-zinc-300">↑↓ 选择</span>
            <span className="text-zinc-600">·</span>
            <span className="text-zinc-300">Esc 退出速查</span>
          </div>
        ) : (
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
        )}
        <div className="flex items-center gap-2 text-[10.5px] text-zinc-500 tabular-nums">
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onSetQuery("?");
            }}
            className={`flinx-pressable rounded-md px-1.5 py-0.5 transition ${
              cheatsheetActive
                ? "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/30"
                : "bg-white/[0.05] text-zinc-300 hover:bg-white/10 hover:text-amber-200"
            }`}
          >
            ? 速查
          </button>
          <span className="opacity-40">·</span>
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
          <span>grep 代码</span>
          <span className="opacity-40">·</span>
          <span>{isMac ? "~/ 目录" : "Ctrl+G 跳转"}</span>
        </div>
      </div>
    </div>
  );
}
