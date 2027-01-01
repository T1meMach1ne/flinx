import { isMac, primary, primaryPressed, stackKey } from "../platform";
import ClipboardDiff from "./ClipboardDiff";
import {
  type ClipboardKindFilter,
  extractCssColor,
  extractSourceApps,
  filterClipboardItems,
} from "./clipboardHelpers";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "motion/react";
import {
  BookmarkPlus,
  Check,
  Code2,
  Copy,
  Edit3,
  Eye,
  EyeOff,
  FileText,
  FileDiff,
  FolderOpen,
  Image as ImageIcon,
  Layers,
  ListChecks,
  ScanText,
  ScanQrCode,
  Pin,
  PinOff,
  Play,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import type {
  ClipboardItem,
  ImageMetadata,
  PasteStackSnapshot,
  RedactResult,
  TransformAction,
  TransformOption,
} from "../types/flinx";

interface ClipboardViewProps {
  onTools: (text: string) => void;
  onRecognize: (id: number, kind: "qr" | "ocr") => void;
  query: string;
  initialPrivacyMask?: boolean;
  onNotify: (msg: string) => void;
  onRefreshStatus?: () => void;
}

const KIND_FILTERS: { id: ClipboardKindFilter; label: string }[] = [
  { id: "all", label: "全部" },
  { id: "text", label: "文本" },
  { id: "code", label: "代码" },
  { id: "image", label: "图片" },
  { id: "link", label: "链接" },
  { id: "color", label: "颜色" },
];

const QUICK_TAGS = ["工作", "代码", "SQL", "Prompt", "常用"];
const ROW_HEIGHT = 56;
const OVERSCAN = 6;

const SENSITIVE_PREVIEW_RE =
  /(sk-(?:proj-|ant-|live-|test-)?[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{16,}|AIza[0-9A-Za-z_-]{20,}|AKIA[0-9A-Z]{16}|eyJ[A-Za-z0-9_-]{8,}\.eyJ|Bearer\s+[A-Za-z0-9._~+/=-]{12,}|(?:postgres|mysql|redis|mongodb)[^@\s]+@|1[3-9]\d{9}|[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,})/gi;

function maskPreviewText(preview: string): { masked: string; hasSecret: boolean } {
  let hasSecret = false;
  const masked = preview.replace(SENSITIVE_PREVIEW_RE, () => {
    hasSecret = true;
    return "••••••••";
  });
  return { masked, hasSecret };
}

function formatRelativeTime(ms: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 60) return "刚刚";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)}m 前`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)}h 前`;
  return `${Math.floor(diffSec / 86400)}d 前`;
}

export default function ClipboardView({
  onTools,
  onRecognize,
  query,
  initialPrivacyMask = false,
  onNotify,
  onRefreshStatus,
}: ClipboardViewProps) {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [kindFilter, setKindFilter] = useState<ClipboardKindFilter>("all");
  const [tagFilter, setTagFilter] = useState<string>("all");
  const [sourceAppFilter, setSourceAppFilter] = useState<string>("all");
  const [tags, setTags] = useState<string[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [marked, setMarked] = useState<number[]>([]);
  const [multi, setMulti] = useState(false);
  const [comparing, setComparing] = useState(false);
  const first = marked.length === 2 ? items.find(item => item.id === marked[0]) : undefined;
  const second = marked.length === 2 ? items.find(item => item.id === marked[1]) : undefined;
  const cancelMulti = () => {
    setComparing(false);
    setMarked([]);
    setMulti(false);
  };
  const [separator, setSeparator] = useState("\n");
  const loadSeq = useRef(0);
  const transformSeq = useRef(0);
  const toggleMark = (id: number) => {
    setComparing(false);
    setMulti(true);
    setMarked(prev => prev.includes(id) ? prev.filter(n => n !== id) : [...prev, id]);
  };
  const [privacyMask, setPrivacyMask] = useState(initialPrivacyMask);
  const [redactPreview, setRedactPreview] = useState<RedactResult | null>(null);
  const [showRedacted, setShowRedacted] = useState(false);
  const [transforms, setTransforms] = useState<TransformOption[]>([]);
  const [transformedOutput, setTransformedOutput] = useState<string | null>(null);
  const [editingContent, setEditingContent] = useState<string | null>(null);
  const [imageMeta, setImageMeta] = useState<ImageMetadata | null>(null);
  const [saveSnippetItem, setSaveSnippetItem] = useState<ClipboardItem | null>(null);
  const [snipTitle, setSnipTitle] = useState("");
  const [snipKeyword, setSnipKeyword] = useState("");
  const [tagEditItem, setTagEditItem] = useState<ClipboardItem | null>(null);
  const [tagInput, setTagInput] = useState("");
  const [pasteStack, setPasteStack] = useState<PasteStackSnapshot>({ recording: false, items: [] });
  const [showStackDrawer, setShowStackDrawer] = useState(false);
  const [ctxMenu, setCtxMenu] = useState<{ item: ClipboardItem; x: number; y: number } | null>(null);

  // Virtualized scroll state for buttery 60fps with 1,000+ clipboard items
  const listRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(400);

  useEffect(() => {
    const closeMenu = () => setCtxMenu(null);
    window.addEventListener("resize", closeMenu);
    return () => window.removeEventListener("resize", closeMenu);
  }, []);

  useEffect(() => {
    setPrivacyMask(initialPrivacyMask);
  }, [initialPrivacyMask]);

  const loadTags = useCallback(async () => {
    try {
      const list = await invoke<string[]>("list_clipboard_tags");
      setTags(list);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  const loadPasteStack = useCallback(async () => {
    try {
      const snap = await invoke<PasteStackSnapshot>("get_paste_stack");
      setPasteStack(snap);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  const loadItems = useCallback(async () => {
    const seq = ++loadSeq.current;
    try {
      const list = await invoke<ClipboardItem[]>("list_clipboard", {
        query: query.trim() || null,
        kindFilter:
          kindFilter === "all" || kindFilter === "link" || kindFilter === "color"
            ? null
            : kindFilter,
        tagFilter: tagFilter === "all" ? null : tagFilter,
        limit: 2000,
      });
      if (seq !== loadSeq.current) return;
      const available = new Set(list.filter(item => item.kind !== "image").map(item => item.id));
      setMarked(prev => prev.filter(id => available.has(id)));
      setItems(list);
      setSelectedIdx((prev) => (list.length === 0 ? 0 : Math.min(prev, list.length - 1)));
    } catch {
      // ignore in browser preview
    }
  }, [query, kindFilter, tagFilter]);

  useEffect(() => {
    cancelMulti();
    setSelectedIdx(0);
    loadItems();
    loadTags();
    loadPasteStack();
  }, [loadItems, loadTags, loadPasteStack]);

  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    setViewportHeight(el.clientHeight || 400);
    const ro = new ResizeObserver(() => {
      if (listRef.current) setViewportHeight(listRef.current.clientHeight || 400);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return;
    }
    const unlistenClip = listen("flinx://clipboard-updated", () => {
      loadItems();
      loadPasteStack();
    });
    const unlistenStack = listen<PasteStackSnapshot>("flinx://paste-stack-updated", (e) => {
      if (e.payload) setPasteStack(e.payload);
    });
    return () => {
      unlistenClip.then((fn) => fn());
      unlistenStack.then((fn) => fn());
    };
  }, [loadItems, loadPasteStack]);

  const sourceApps = useMemo(
    () => extractSourceApps(filterClipboardItems(items, kindFilter, "all")),
    [items, kindFilter]
  );
  const displayItems = useMemo(
    () => filterClipboardItems(items, kindFilter, sourceAppFilter),
    [items, kindFilter, sourceAppFilter]
  );

  useEffect(() => {
    if (sourceAppFilter !== "all" && !sourceApps.includes(sourceAppFilter)) {
      setSourceAppFilter("all");
    }
  }, [sourceApps, sourceAppFilter]);

  useEffect(() => {
    if (selectedIdx >= displayItems.length) {
      setSelectedIdx(Math.max(0, displayItems.length - 1));
    }
  }, [displayItems.length, selectedIdx]);

  const selected = displayItems[selectedIdx] ?? null;

  useEffect(() => {
    let current = true;
    ++transformSeq.current;
    setTransformedOutput(null);
    setEditingContent(null);
    setShowRedacted(privacyMask);
    setImageMeta(null);
    setRedactPreview(null);
    setTransforms([]);

    if (!selected) {
      setRedactPreview(null);
      setTransforms([]);
      return;
    }

    if (selected.kind === "image") {
      setRedactPreview(null);
      setTransforms([]);
      invoke<ImageMetadata>("inspect_clipboard_image", { path: selected.content })
        .then(meta => { if (current) setImageMeta(meta); })
        .catch(() => {});
      return () => { current = false; };
    }

    invoke<RedactResult>("redact_preview", { input: selected.content })
      .then(result => { if (current) setRedactPreview(result); })
      .catch(() => {});

    invoke<TransformOption[]>("detect_transforms", { input: selected.content })
      .then(result => { if (current) setTransforms(result); })
      .catch(() => {});
    return () => { current = false; };
  }, [selected?.id, selected?.content, selected?.kind, privacyMask]);

  // Keep keyboard-selected row visible in virtualized list
  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const itemTop = selectedIdx * ROW_HEIGHT;
    const itemBottom = itemTop + ROW_HEIGHT + 2 * parseFloat(getComputedStyle(el).paddingTop);
    if (itemTop < el.scrollTop) {
      el.scrollTop = itemTop;
    } else if (itemBottom > el.scrollTop + el.clientHeight) {
      el.scrollTop = itemBottom - el.clientHeight;
    }
  }, [selectedIdx, viewportHeight]);

  const handlePaste = useCallback(
    async (item: ClipboardItem, redact: boolean, autoPaste: boolean) => {
      try {
        const msg = await invoke<string>("paste_clipboard_item", {
          id: item.id,
          redact,
          autoPaste,
        });
        onNotify(msg);
      } catch (e) {
        onNotify(`操作失败: ${String(e)}`);
      }
    },
    [onNotify]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      if (saveSnippetItem || tagEditItem || editingContent !== null) {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          setSaveSnippetItem(null);
          setTagEditItem(null);
          setEditingContent(null);
        }
        return;
      }
      if (ctxMenu && e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setCtxMenu(null);
        return;
      }
      if (e.key === "Escape" && multi) {
        e.preventDefault();
        e.stopPropagation();
        if (comparing && marked.length === 2) setComparing(false);
        else cancelMulti();
        return;
      }
      if (displayItems.length === 0 || e.isComposing || (e.target instanceof HTMLElement && e.target.closest("select,button:not([data-clip-row])"))) return;
      if (primaryPressed(e) && e.code === "Space" && selected && selected.kind !== "image") {
        e.preventDefault();
        if (!e.repeat) toggleMark(selected.id);
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((i) => Math.min(i + 1, displayItems.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter" && selected) {
        e.preventDefault();
        if (multi) {
          if (!e.repeat && selected.kind !== "image") toggleMark(selected.id);
        } else {
          handlePaste(selected, e.shiftKey, true);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [displayItems.length, selected, handlePaste, saveSnippetItem, tagEditItem, editingContent, ctxMenu, multi, comparing, marked.length]);

  const handleTogglePrivacyMask = async () => {
    const next = !privacyMask;
    setPrivacyMask(next);
    try {
      await invoke("set_privacy_mask", { enabled: next });
      onRefreshStatus?.();
      onNotify(next ? "已开启隐私遮罩（敏感预览自动打码）" : "已关闭隐私遮罩");
    } catch {
      // ignore outside Tauri
    }
  };

  const handleTogglePin = async (item: ClipboardItem) => {
    await invoke("toggle_pin_clipboard", { id: item.id });
    loadItems();
  };

  const handleDelete = async (item: ClipboardItem) => {
    await invoke("delete_clipboard", { id: item.id });
    loadItems();
    loadTags();
    onRefreshStatus?.();
    onNotify("已删除记录");
  };

  const handleSetTag = async (item: ClipboardItem, tag: string | null) => {
    try {
      await invoke("set_clipboard_tag", { id: item.id, tag });
      setTagEditItem(null);
      setTagInput("");
      loadItems();
      loadTags();
      onNotify(tag ? `已打标签「${tag}」` : "已清除标签");
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleToggleStackRecord = async () => {
    try {
      const snap = await invoke<PasteStackSnapshot>("toggle_paste_stack_recording");
      setPasteStack(snap);
      if (snap.recording) setShowStackDrawer(true);
      onRefreshStatus?.();
      onNotify(
        snap.recording
          ? `粘贴栈录制已开启，按 ${stackKey} 依次粘贴`
          : "已暂停粘贴栈录制"
      );
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handlePushToStack = async (item: ClipboardItem) => {
    try {
      const snap = await invoke<PasteStackSnapshot>("push_to_paste_stack", { id: item.id });
      setPasteStack(snap);
      setShowStackDrawer(true);
      onRefreshStatus?.();
      onNotify(`已加入粘贴栈（当前共 ${snap.items.length} 条）`);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handlePopStack = async () => {
    try {
      const msg = await invoke<string>("pop_paste_stack_and_paste");
      onRefreshStatus?.();
      onNotify(msg);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const openSaveAsSnippet = (item: ClipboardItem) => {
    setSaveSnippetItem(item);
    setSnipTitle(item.preview.slice(0, 24));
    setSnipKeyword("");
  };

  const handleConfirmSaveSnippet = async () => {
    if (!saveSnippetItem || !snipTitle.trim()) return;
    try {
      await invoke("upsert_snippet", {
        input: {
          id: null,
          title: snipTitle.trim(),
          keyword: snipKeyword.trim() || null,
          body: saveSnippetItem.content,
          category: saveSnippetItem.kind === "code" ? "code" : "general",
        },
      });
      setSaveSnippetItem(null);
      onRefreshStatus?.();
      onNotify("已存为快捷片段（同时支持全局文本自动展开）");
    } catch (e) {
      onNotify(`保存失败: ${String(e)}`);
    }
  };

  const handleTransform = async (action: TransformAction) => {
    if (!selected) return;
    const seq = ++transformSeq.current;
    try {
      const res = await invoke<string>("apply_transform", {
        input: selected.content,
        action,
      });
      if (seq === transformSeq.current) setTransformedOutput(res);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleCopyCustom = async (text: string, redact = false, autoPaste = false) => {
    try {
      await invoke("copy_text", { text, redact, autoPaste });
      onNotify(autoPaste ? "已粘贴" : redact ? "已脱敏并复制到剪贴板" : "已复制到剪贴板");
      return true;
    } catch (e) {
      onNotify(String(e));
      return false;
    }
  };

  const merge = async (autoPaste: boolean) => {
    const byId = new Map(items.map(item => [item.id, item]));
    const rows = marked.map(id => byId.get(id));
    if (rows.length < 2 || rows.some(item => !item || item.kind === "image")) return;
    const text = rows.map(item => item!.content).join(separator);
    if (await handleCopyCustom(text, false, autoPaste)) cancelMulti();
  };

  const openRowContextMenu = (item: ClipboardItem, clientX: number, clientY: number) => {
    const x = Math.max(12, Math.min(clientX, window.innerWidth - 220));
    const y = Math.max(12, Math.min(clientY, window.innerHeight - 332));
    setCtxMenu({ item, x, y });
  };

  // Virtualized slice bounds
  const totalHeight = displayItems.length * ROW_HEIGHT;
  const startIdx = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const endIdx = Math.min(
    displayItems.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN
  );
  const visibleItems = displayItems.slice(startIdx, endIdx);

  return (
    <div
      className="relative flex h-full flex-col"
      onClick={() => {
        if (ctxMenu) setCtxMenu(null);
      }}
    >
      {/* Sub-filter bar + Tag pills + Paste Stack & Privacy Mask */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/8 px-4 py-1.5">
        <div className="flex items-center gap-1 overflow-x-auto">
          {KIND_FILTERS.map((f) => (
            <button
              key={f.id}
              onClick={() => setKindFilter(f.id)}
              className={`rounded-md px-2 py-0.5 text-xs font-medium transition ${
                kindFilter === f.id
                  ? "bg-white/12 text-zinc-100"
                  : "text-zinc-500 hover:bg-white/5 hover:text-zinc-300"
              }`}
            >
              {f.label}
            </button>
          ))}
          {sourceApps.length > 0 && (
            <>
              <span className="mx-1 text-zinc-700">|</span>
              <select
                aria-label="按来源应用筛选"
                value={sourceAppFilter}
                onChange={(e) => {
                  setSourceAppFilter(e.target.value);
                  setSelectedIdx(0);
                }}
                className="max-w-[130px] rounded-md border border-white/10 bg-black/35 px-1.5 py-0.5 text-xs text-zinc-300 focus:border-amber-400/50 focus:outline-none"
              >
                <option value="all">全部来源</option>
                {sourceApps.map((app) => (
                  <option key={app} value={app}>
                    {app}
                  </option>
                ))}
              </select>
            </>
          )}
          {tags.length > 0 && (
            <>
              <span className="mx-1 text-zinc-700">|</span>
              <button
                onClick={() => setTagFilter("all")}
                className={`rounded-md px-1.5 py-0.5 text-xs transition ${
                  tagFilter === "all"
                    ? "bg-amber-500/20 text-amber-200"
                    : "text-zinc-500 hover:text-zinc-300"
                }`}
              >
                全部标签
              </button>
              {tags.map((t) => (
                <button
                  key={t}
                  onClick={() => setTagFilter(tagFilter === t ? "all" : t)}
                  className={`flex items-center gap-1 rounded-md px-1.5 py-0.5 text-xs transition ${
                    tagFilter === t
                      ? "bg-amber-500/25 text-amber-200 ring-1 ring-amber-400/35"
                      : "bg-white/5 text-zinc-400 hover:text-zinc-200"
                  }`}
                >
                  <Tag className="h-2.5 w-2.5" /> {t}
                </button>
              ))}
            </>
          )}
        </div>

        <div className="flex items-center gap-1.5 text-xs text-zinc-500">
          <button title="多选文本" aria-pressed={multi} onClick={() => multi ? cancelMulti() : setMulti(true)}
            className={`rounded-md px-2 ${multi ? "bg-amber-500/15 text-amber-300" : "text-zinc-400 hover:bg-white/6"}`}>
            <ListChecks className="h-4 w-4" />
          </button>
          <button
            onClick={handleToggleStackRecord}
            title={`顺序粘贴 (${stackKey})`}
            className={`flinx-pressable flex items-center gap-1 rounded-md px-2 py-0.5 text-xs transition ${
              pasteStack.recording
                ? "bg-sky-500/25 text-sky-200 ring-1 ring-sky-400/40"
                : pasteStack.items.length > 0
                ? "bg-sky-500/15 text-sky-300"
                : "text-zinc-400 hover:bg-white/6 hover:text-zinc-200"
            }`}
          >
            <Layers className="h-3 w-3" />
            <span>
              {pasteStack.recording ? "录制中" : "粘贴栈"}
              {pasteStack.items.length > 0 ? ` (${pasteStack.items.length})` : ""}
            </span>
          </button>
          {pasteStack.items.length > 0 && (
            <button
              onClick={() => setShowStackDrawer((v) => !v)}
              className="rounded-md bg-white/8 px-1.5 py-0.5 text-xs text-zinc-300 hover:bg-white/15"
            >
              {showStackDrawer ? "收起栈" : "查看栈"}
            </button>
          )}
          <button
            onClick={handleTogglePrivacyMask}
            title="开启后，列表中的 API Key / Token / 手机号将自动打码，防止投屏泄露"
            className={`flex items-center gap-1 rounded-md px-2 py-0.5 text-xs transition ${
              privacyMask
                ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/35"
                : "text-zinc-400 hover:bg-white/6 hover:text-zinc-200"
            }`}
          >
            {privacyMask ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
            <span>隐私遮罩</span>
          </button>
          <span className="tabular-nums">{displayItems.length} 条</span>
        </div>
      </div>

      {/* Sequential Paste Stack Collapsible Bar */}
      <AnimatePresence>
        {showStackDrawer && (pasteStack.items.length > 0 || pasteStack.recording) && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ type: "spring", bounce: 0, duration: 0.22 }}
            className="overflow-hidden border-b border-sky-500/25 bg-sky-500/[0.07]"
          >
            <div className="flex items-center justify-between gap-2 px-4 py-2 text-xs">
              <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto">
                <span className="shrink-0 font-medium text-sky-300">顺序粘贴队列：</span>
                {pasteStack.items.length === 0 ? (
                  <span className="text-zinc-400">正在等待 {primary}+C 复制新内容入栈...</span>
                ) : (
                  pasteStack.items.map((st, idx) => (
                    <span
                      key={`${st.id}-${idx}`}
                      className="flex shrink-0 items-center gap-1 rounded-md border border-sky-400/30 bg-black/35 px-1.5 py-0.5 text-zinc-200"
                    >
                      <span className="font-mono text-xs text-sky-300">#{idx + 1}</span>
                      <span className="max-w-[110px] truncate">{st.preview}</span>
                      <button
                        onClick={async () => {
                          const snap = await invoke<PasteStackSnapshot>(
                            "remove_from_paste_stack",
                            { index: idx }
                          );
                          setPasteStack(snap);
                          onRefreshStatus?.();
                        }}
                        className="text-zinc-500 hover:text-red-300"
                      >
                        <X className="h-2.5 w-2.5" />
                      </button>
                    </span>
                  ))
                )}
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {pasteStack.items.length > 0 && (
                  <button
                    onClick={handlePopStack}
                    className="flinx-pressable flex items-center gap-1 rounded-md bg-sky-500/25 px-2 py-0.5 font-medium text-sky-200 hover:bg-sky-500/35"
                  >
                    <Play className="h-3 w-3" /> 出栈粘贴 ({stackKey})
                  </button>
                )}
                <button
                  onClick={async () => {
                    const snap = await invoke<PasteStackSnapshot>("clear_paste_stack");
                    setPasteStack(snap);
                    setShowStackDrawer(false);
                    onRefreshStatus?.();
                  }}
                  className="rounded-md px-1.5 py-0.5 text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
                >
                  清空
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Tag Edit Inline Bar */}
      <AnimatePresence>
        {tagEditItem && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ type: "spring", bounce: 0, duration: 0.22 }}
            className="overflow-hidden border-b border-amber-500/25 bg-amber-500/10"
          >
            <div className="flex flex-wrap items-center gap-1.5 px-4 py-2 text-xs">
              <Tag className="h-3.5 w-3.5 shrink-0 text-amber-300" />
              {QUICK_TAGS.map((qt) => (
                <button
                  key={qt}
                  onClick={() => handleSetTag(tagEditItem, qt)}
                  className="rounded-md bg-black/35 px-2 py-0.5 text-xs text-amber-200 hover:bg-amber-500/25"
                >
                  {qt}
                </button>
              ))}
              <input
                value={tagInput}
                onChange={(e) => setTagInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && tagInput.trim()) {
                    handleSetTag(tagEditItem, tagInput.trim());
                  }
                }}
                placeholder="自定义标签名后 Enter..."
                className="w-36 rounded border border-white/15 bg-black/40 px-2 py-0.5 text-xs text-zinc-100 focus:border-amber-400 focus:outline-none"
              />
              {tagEditItem.tag && (
                <button
                  onClick={() => handleSetTag(tagEditItem, null)}
                  className="rounded px-2 py-0.5 text-xs text-red-300 hover:bg-red-500/15"
                >
                  清除标签
                </button>
              )}
              <button
                onClick={() => setTagEditItem(null)}
                className="ml-auto rounded px-2 py-0.5 text-xs text-zinc-400 hover:bg-white/10"
              >
                关闭
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Save-as-Snippet Inline Bar */}
      <AnimatePresence>
        {saveSnippetItem && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ type: "spring", bounce: 0, duration: 0.24 }}
            className="overflow-hidden border-b border-amber-500/25 bg-amber-500/10"
          >
            <div className="flex items-center gap-2 px-4 py-2 text-xs">
              <BookmarkPlus className="h-4 w-4 shrink-0 text-amber-300" />
              <input
                value={snipTitle}
                onChange={(e) => setSnipTitle(e.target.value)}
                placeholder="片段标题"
                className="flex-1 rounded border border-white/15 bg-black/40 px-2 py-1 text-xs text-zinc-100 focus:border-amber-400 focus:outline-none"
              />
              <input
                value={snipKeyword}
                onChange={(e) => setSnipKeyword(e.target.value)}
                placeholder="触发词（支持全局 ;展开）"
                className="w-36 rounded border border-white/15 bg-black/40 px-2 py-1 text-xs text-zinc-100 focus:border-amber-400 focus:outline-none"
              />
              <button
                onClick={handleConfirmSaveSnippet}
                className="flinx-pressable rounded bg-amber-500 px-2.5 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
              >
                保存
              </button>
              <button
                onClick={() => setSaveSnippetItem(null)}
                className="flinx-pressable rounded px-2 py-1 text-zinc-400 hover:bg-white/10"
              >
                取消
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {multi && (
        <div className="flex shrink-0 items-center gap-2 border-b border-white/10 px-4 py-1 text-xs text-zinc-300">
          <Layers className="h-4 w-4 text-amber-400" />已选 {marked.length} 条
          <select aria-label="合并分隔符" className="rounded-md bg-white/5 px-2" value={separator}
            onChange={e => setSeparator(e.target.value)}>
            <option value={"\n"}>换行</option>
            <option value=" ">空格</option>
            <option value=", ">逗号</option>
            <option value="">直接拼接</option>
          </select>
          <button disabled={!first || !second} aria-pressed={comparing && !!second}
            onClick={() => { setEditingContent(null); setComparing(v => !v); }}
            className="ml-auto flex items-center gap-1 rounded-md bg-white/5 px-2 disabled:opacity-40 aria-pressed:bg-amber-500/20 aria-pressed:text-amber-300">
            <FileDiff size={15} />文本对比
          </button>
          <button disabled={marked.length < 2} onClick={() => merge(false)}
            className="flex items-center gap-1 rounded-md bg-amber-500/15 px-2 text-amber-200 disabled:opacity-40">
            <Copy className="h-3.5 w-3.5" />合并复制
          </button>
          <button disabled={marked.length < 2} onClick={() => merge(true)}
            className="flex items-center gap-1 rounded-md bg-white/5 px-2 disabled:opacity-40">
            <Play className="h-3.5 w-3.5" />合并粘贴
          </button>
          <button title="取消多选" onClick={cancelMulti} className="px-2"><X className="h-4 w-4" /></button>
        </div>
      )}
      {/* Two-pane asymmetric 41/59 master-detail layout with Virtualized List */}
      <div className="flex min-h-0 flex-1">
        {/* Left Virtualized Master List */}
        <div
          ref={listRef}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
          className={`flinx-scroll-mask overflow-y-auto px-2.5 py-2 ${displayItems.length ? "w-[41%] border-r border-white/[0.075]" : "w-full"}`}
        >
          {displayItems.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center p-4 text-center text-sm text-zinc-200">
              <Sparkles className="mb-2 h-5 w-5 text-zinc-600" />
              <p>暂无剪贴板记录</p>
              <p className="mt-1 text-xs text-zinc-400">
                在任意应用中 {primary}+C 复制文本或截图，将自动实时入库
              </p>
            </div>
          ) : (
            <div style={{ height: `${totalHeight}px`, position: "relative" }}>
              {visibleItems.map((item, localIdx) => {
                const idx = startIdx + localIdx;
                const active = idx === selectedIdx;
                const order = marked.indexOf(item.id) + 1;
                const KindIcon =
                  item.kind === "image"
                    ? ImageIcon
                    : item.kind === "code"
                    ? Code2
                    : FileText;
                const { masked, hasSecret } =
                  item.kind !== "image"
                    ? maskPreviewText(item.preview)
                    : { masked: item.preview, hasSecret: false };
                const shownPreview = privacyMask ? masked : item.preview;
                const colorSwatch =
                  item.kind !== "image" ? extractCssColor(item.content) : null;

                return (
                  <button
                    key={item.id}
                    style={{
                      position: "absolute",
                      top: `${idx * ROW_HEIGHT}px`,
                      left: 0,
                      right: 0,
                      height: `${ROW_HEIGHT - 4}px`,
                    }}
                    data-clip-row
                    aria-pressed={multi ? !!order : undefined}
                    disabled={multi && item.kind === "image"}
                    title={item.kind !== "image" ? primary + "+单击多选" : undefined}
                    onClick={e => {
                      setSelectedIdx(idx);
                      if (item.kind !== "image" && (e.ctrlKey || e.metaKey || e.shiftKey || multi)) {
                        if (e.detail < 2) toggleMark(item.id);
                      }
                    }}
                    onDoubleClick={e => {
                      if (!multi && !e.ctrlKey && !e.metaKey && !e.shiftKey) handlePaste(item, false, true);
                    }}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setSelectedIdx(idx);
                      openRowContextMenu(item, e.clientX, e.clientY);
                    }}
                    className={`flinx-pressable group flex w-full items-start gap-2.5 rounded-[11px] px-2.5 py-1.5 text-left transition-colors ${
                      active
                        ? "bg-white/[0.085] ring-1 ring-amber-400/30 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                        : "hover:bg-white/[0.04]"
                    }`}
                  >
                    {active && (
                      <span className="pointer-events-none absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-gradient-to-b from-amber-300 to-orange-500" />
                    )}
                    {order ? <span className="min-w-4 rounded bg-amber-400/20 text-center text-xs text-amber-300">{order}</span> : <KindIcon
                      className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                        active ? "text-amber-300" : "text-zinc-500"
                      }`}
                    />}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5 truncate text-sm text-zinc-200">
                        {colorSwatch && (
                          <span
                            title={`颜色预览: ${colorSwatch}`}
                            style={{ backgroundColor: colorSwatch }}
                            className="inline-block h-3.5 w-3.5 shrink-0 rounded border border-white/30 shadow-sm"
                          />
                        )}
                        <span className="truncate">{shownPreview}</span>
                      </div>
                      <div className="mt-0.5 flex items-center gap-1.5 text-xs text-zinc-500">
                        {item.pinned && <Pin className="h-2.5 w-2.5 text-amber-400" />}
                        {item.tag && (
                          <span className="max-w-24 truncate rounded bg-amber-500/15 px-1 text-xs text-amber-300">
                            {item.tag}
                          </span>
                        )}
                        {hasSecret && (
                          <span className="rounded bg-emerald-500/15 px-1 text-xs text-emerald-300">
                            敏感
                          </span>
                        )}
                        {item.source_app && (
                          <span className="truncate max-w-[95px]">{item.source_app}</span>
                        )}
                        <span>{formatRelativeTime(item.updated_at)}</span>
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Right Detail Inspector */}
        <div className={`${items.length ? "flex" : "hidden"} min-w-0 flex-1 flex-col bg-white/[0.012] p-3.5 overflow-y-auto`}>
          {comparing && first && second ? (
            <ClipboardDiff pair={[first, second]} masked={privacyMask} close={() => setComparing(false)} />
          ) : !selected ? (
            <div className="flex h-full items-center justify-center text-xs text-zinc-600">
              选择左侧任意记录查看详情与快捷操作（支持右键菜单）
            </div>
          ) : (
            <div className="flex h-full flex-col gap-2.5">
              {/* Header actions */}
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-xs text-zinc-400 min-w-0">
                  <span className="rounded bg-white/8 px-1.5 py-0.5 font-mono uppercase text-xs">
                    {selected.kind}
                  </span>
                  {selected.tag && (
                    <span className="rounded bg-amber-500/18 px-1.5 py-0.5 text-xs text-amber-300">
                      #{selected.tag}
                    </span>
                  )}
                  {selected.source_app && (
                    <span className="truncate">来自 {selected.source_app}</span>
                  )}
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <button
                    onClick={() => handlePaste(selected, false, true)}
                    className="flex items-center gap-1 rounded-md bg-amber-500/20 px-2 py-1 text-xs font-medium text-amber-200 hover:bg-amber-500/30"
                  >
                    <Copy className="h-3 w-3" /> 粘贴
                  </button>
                  {!isMac && selected.kind === "image" && (
                    <button onClick={() => onRecognize(selected.id, "ocr")}
                      className="flex items-center gap-1 rounded-md bg-sky-500/15 px-2 py-1 text-xs text-sky-300 hover:bg-sky-500/25">
                      <ScanText size={14} />识别文字
                    </button>
                  )}
                  {!isMac && selected.kind === "image" && (
                    <button onClick={() => onRecognize(selected.id, "qr")} title="识别二维码"
                      className="rounded-md bg-sky-500/15 px-2 text-sky-300 hover:bg-sky-500/25">
                      <ScanQrCode size={16} />
                    </button>
                  )}
                  {selected.kind !== "image" && (
                    <>
                      <button
                        onClick={() => handlePaste(selected, true, true)}
                        className="flex items-center gap-1 rounded-md bg-emerald-500/15 px-2 py-1 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25"
                      >
                        <ShieldCheck className="h-3 w-3" /> 脱敏
                      </button>
                      <button
                        onClick={() =>
                          setEditingContent((cur) => (cur !== null ? null : selected.content))
                        }
                        title="内联编辑后再粘贴"
                        className={`rounded-md p-1 transition ${
                          editingContent !== null
                            ? "bg-amber-500/20 text-amber-300"
                            : "text-zinc-400 hover:bg-white/8 hover:text-amber-300"
                        }`}
                      >
                        <Edit3 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        onClick={() => openSaveAsSnippet(selected)}
                        title="存为快捷片段"
                        className="rounded-md p-1 text-zinc-400 hover:bg-white/8 hover:text-amber-300"
                      >
                        <BookmarkPlus className="h-3.5 w-3.5" />
                      </button>
                    </>
                  )}
                  <button
                    onClick={() => {
                      setTagEditItem(selected);
                      setTagInput(selected.tag ?? "");
                    }}
                    title="设置收藏标签"
                    className="rounded-md p-1 text-zinc-400 hover:bg-white/8 hover:text-amber-300"
                  >
                    <Tag className="h-3.5 w-3.5" />
                  </button>
                  <button
                    onClick={() => handlePushToStack(selected)}
                    title="加入顺序粘贴栈"
                    className="rounded-md p-1 text-zinc-400 hover:bg-white/8 hover:text-sky-300"
                  >
                    <Layers className="h-3.5 w-3.5" />
                  </button>
                  <button
                    onClick={() => handleTogglePin(selected)}
                    title={selected.pinned ? "取消置顶" : "置顶"}
                    className="rounded-md p-1 text-zinc-400 hover:bg-white/8 hover:text-amber-300"
                  >
                    {selected.pinned ? (
                      <PinOff className="h-3.5 w-3.5" />
                    ) : (
                      <Pin className="h-3.5 w-3.5" />
                    )}
                  </button>
                  <button
                    onClick={() => handleDelete(selected)}
                    title="删除"
                    className="rounded-md p-1 text-zinc-400 hover:bg-red-500/15 hover:text-red-300"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              {/* Sensitive Warning Banner */}
              {redactPreview && redactPreview.hit_count > 0 && (
                <div className="flex items-center justify-between rounded-lg border border-emerald-500/25 bg-emerald-500/10 px-2.5 py-1.5 text-xs text-emerald-200">
                  <div className="flex items-center gap-1.5 truncate">
                    <ShieldAlert className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                    <span className="truncate">
                      检测到 {redactPreview.hit_count} 处敏感信息（
                      {redactPreview.matched_rules.join("、")}）
                    </span>
                  </div>
                  <button
                    onClick={() => setShowRedacted((v) => !v)}
                    className="ml-2 shrink-0 rounded bg-emerald-500/20 px-1.5 py-0.5 text-xs hover:bg-emerald-500/30"
                  >
                    {showRedacted ? "看原文" : "预览脱敏"}
                  </button>
                </div>
              )}

              {/* Content Preview */}
              {selected.kind === "image" ? (
                <div className="flex flex-1 flex-col items-center justify-center gap-2.5 rounded-xl border border-white/8 bg-black/30 p-3">
                  {imageMeta ? (
                    <>
                      <img
                        src={imageMeta.preview_data_url}
                        alt={imageMeta.file_name}
                        draggable
                        className="max-h-64 rounded-lg border border-white/10 object-contain"
                      />
                      <div className="flex flex-wrap items-center justify-center gap-2 text-xs text-zinc-400">
                        <span>
                          {imageMeta.width}×{imageMeta.height} · {imageMeta.format} ·{" "}
                          {(imageMeta.size_bytes / 1024).toFixed(1)} KB
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            invoke("reveal_in_explorer", { path: imageMeta.path }).catch((e) =>
                              onNotify(String(e))
                            )
                          }
                          className="flex items-center gap-1 rounded-md bg-white/8 px-2 py-0.5 text-zinc-200 hover:bg-white/15"
                        >
                          <FolderOpen className="h-3 w-3" /> 打开目录
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            invoke("copy_text", {
                              text: imageMeta.path,
                              redact: false,
                              autoPaste: false,
                            })
                              .then(() => onNotify("已复制图片路径"))
                              .catch((e) => onNotify(String(e)))
                          }
                          className="flex items-center gap-1 rounded-md bg-white/8 px-2 py-0.5 text-zinc-200 hover:bg-white/15"
                        >
                          <Copy className="h-3 w-3" /> 复制路径
                        </button>
                      </div>
                    </>
                  ) : (
                    <span className="text-xs text-zinc-500">图片预览加载中或文件已移除</span>
                  )}
                </div>
              ) : editingContent !== null ? (
                <div className="flex min-h-[120px] flex-1 flex-col gap-1.5">
                  <textarea
                    value={editingContent}
                    onChange={(e) => setEditingContent(e.target.value)}
                    className="min-h-[100px] flex-1 resize-none rounded-xl border border-amber-500/40 bg-black/45 p-3 font-mono text-sm leading-relaxed text-zinc-100 focus:outline-none"
                  />
                  <div className="flex items-center justify-end gap-1.5">
                    <button
                      onClick={() => setEditingContent(null)}
                      className="rounded-md px-2 py-1 text-xs text-zinc-400 hover:bg-white/10"
                    >
                      取消
                    </button>
                    <button
                      onClick={async () => {
                        try {
                          await invoke("copy_text", { text: editingContent, redact: false, autoPaste: true });
                          setEditingContent(null);
                          onNotify("已发送粘贴指令");
                        } catch (error) {
                          onNotify(String(error));
                        }
                      }}
                      className="flex items-center gap-1 rounded-md bg-amber-500 px-2.5 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
                    >
                      <Check className="h-3 w-3" /> 粘贴修改稿
                    </button>
                  </div>
                </div>
              ) : (
                <pre className="min-h-[120px] flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl border border-white/8 bg-black/35 p-3 font-mono text-sm leading-relaxed text-zinc-200 select-text">
                  {transformedOutput ??
                    (showRedacted && redactPreview ? redactPreview.redacted : selected.content)}
                </pre>
              )}

              {/* Transformed output action */}
              {transformedOutput !== null && (
                <div className="flex items-center justify-between rounded-lg border border-amber-500/25 bg-amber-500/10 px-2.5 py-1.5 text-xs text-amber-200">
                  <span>已应用格式转换</span>
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => handleCopyCustom(transformedOutput, false)}
                      className="rounded bg-amber-500/25 px-2 py-0.5 hover:bg-amber-500/35"
                    >
                      复制结果
                    </button>
                    <button onClick={() => handleCopyCustom(transformedOutput, false, true)}
                      className="flex items-center gap-1 rounded bg-amber-500/25 px-2 hover:bg-amber-500/35">
                      <Play className="h-3 w-3" />粘贴结果
                    </button>
                    <button
                      onClick={() => setTransformedOutput(null)}
                      className="rounded bg-white/10 px-2 py-0.5 text-zinc-300 hover:bg-white/15"
                    >
                      还原
                    </button>
                  </div>
                </div>
              )}

              {/* Quick Format Transforms */}
              {selected.kind !== "image" && transforms.length > 0 && (
                <div className="flex flex-wrap items-center gap-1">
                  <button onClick={() => onTools(transformedOutput ?? selected.content)}
                    className="flex items-center gap-1 rounded-md bg-amber-500/15 px-2 text-xs text-amber-200">
                    <Sparkles size={13} />快捷动作
                  </button>
                  {transforms.map((t) => (
                    <button
                      key={t.action}
                      onClick={() => handleTransform(t.action)}
                      className={`rounded-md px-2 py-0.5 text-xs transition ${
                        t.recommended
                          ? "border border-amber-500/30 bg-amber-500/12 text-amber-200 hover:bg-amber-500/22"
                          : "border border-white/8 bg-white/[0.03] text-zinc-400 hover:bg-white/8 hover:text-zinc-200"
                      }`}
                    >
                      {t.label}
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Right-Click Glass Context Menu */}
      <AnimatePresence>
        {ctxMenu && (
          <motion.div
            initial={{ opacity: 0, scale: 0.93, filter: "blur(6px)" }}
            animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
            exit={{ opacity: 0, scale: 0.95, filter: "blur(4px)" }}
            transition={{ type: "spring", bounce: 0, duration: 0.22 }}
            style={{ left: ctxMenu.x, top: ctxMenu.y, transformOrigin: "top left" }}
            onClick={(e) => e.stopPropagation()}
            className="flinx-glass-popover fixed z-50 w-52 max-h-[min(320px,calc(100vh-24px))] overflow-y-auto rounded-xl p-1.5 text-sm"
          >
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handlePaste(it, false, true);
              }}
              className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-amber-500/20 hover:text-amber-100"
            >
              <Copy className="h-3.5 w-3.5" /> 原样粘贴
            </button>
            {ctxMenu.item.kind !== "image" && (
              <>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    handlePaste(it, true, true);
                  }}
                  className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-emerald-300 hover:bg-emerald-500/20"
                >
                  <ShieldCheck className="h-3.5 w-3.5" /> AI 脱敏粘贴
                </button>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    openSaveAsSnippet(it);
                  }}
                  className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
                >
                  <BookmarkPlus className="h-3.5 w-3.5" /> 存为快捷片段
                </button>
              </>
            )}
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handlePushToStack(it);
              }}
              className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-sky-300 hover:bg-sky-500/20"
            >
              <Layers className="h-3.5 w-3.5" /> 加入顺序粘贴栈
            </button>
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                setTagEditItem(it);
                setTagInput(it.tag ?? "");
              }}
              className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
            >
              <Tag className="h-3.5 w-3.5" /> 设置 / 修改标签
            </button>
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handleTogglePin(it);
              }}
              className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
            >
              <Pin className="h-3.5 w-3.5" /> {ctxMenu.item.pinned ? "取消置顶" : "置顶"}
            </button>
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handleDelete(it);
              }}
              className="flinx-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-red-300 hover:bg-red-500/20"
            >
              <Trash2 className="h-3.5 w-3.5" /> 删除
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
