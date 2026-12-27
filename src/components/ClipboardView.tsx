import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "motion/react";
import {
  BookmarkPlus,
  Check,
  Code2,
  Copy,
  Download,
  Edit3,
  Eye,
  EyeOff,
  FileText,
  Image as ImageIcon,
  Layers,
  Pin,
  PinOff,
  Play,
  ScanText,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Tag,
  Trash2,
  Wand2,
  X,
} from "lucide-react";
import type {
  ClipboardItem,
  ImageMetadata,
  OcrResult,
  PasteStackSnapshot,
  RedactResult,
  TransformAction,
  TransformOption,
} from "../types/flint";

interface ClipboardViewProps {
  query: string;
  initialPrivacyMask?: boolean;
  onNotify: (msg: string) => void;
  onSendImageToMedia: (path: string) => void;
  onRefreshStatus?: () => void;
}

const KIND_FILTERS: { id: string; label: string }[] = [
  { id: "all", label: "全部" },
  { id: "text", label: "文本" },
  { id: "code", label: "代码" },
  { id: "image", label: "图片" },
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
  query,
  initialPrivacyMask = false,
  onNotify,
  onSendImageToMedia,
  onRefreshStatus,
}: ClipboardViewProps) {
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [kindFilter, setKindFilter] = useState<string>("all");
  const [tagFilter, setTagFilter] = useState<string>("all");
  const [tags, setTags] = useState<string[]>([]);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [privacyMask, setPrivacyMask] = useState(initialPrivacyMask);
  const [redactPreview, setRedactPreview] = useState<RedactResult | null>(null);
  const [showRedacted, setShowRedacted] = useState(false);
  const [transforms, setTransforms] = useState<TransformOption[]>([]);
  const [transformedOutput, setTransformedOutput] = useState<string | null>(null);
  const [editingContent, setEditingContent] = useState<string | null>(null);
  const [imageMeta, setImageMeta] = useState<ImageMetadata | null>(null);
  const [imageOcr, setImageOcr] = useState<OcrResult | null>(null);
  const [ocrBusy, setOcrBusy] = useState(false);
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
    try {
      const list = await invoke<ClipboardItem[]>("list_clipboard", {
        query: query.trim() || null,
        kindFilter: kindFilter === "all" ? null : kindFilter,
        tagFilter: tagFilter === "all" ? null : tagFilter,
        limit: 2000,
      });
      setItems(list);
      setSelectedIdx((prev) => (list.length === 0 ? 0 : Math.min(prev, list.length - 1)));
    } catch {
      // ignore in browser preview
    }
  }, [query, kindFilter, tagFilter]);

  useEffect(() => {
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
    const unlistenClip = listen("flint://clipboard-updated", () => {
      loadItems();
      loadPasteStack();
    });
    const unlistenStack = listen<PasteStackSnapshot>("flint://paste-stack-updated", (e) => {
      if (e.payload) setPasteStack(e.payload);
    });
    return () => {
      unlistenClip.then((fn) => fn());
      unlistenStack.then((fn) => fn());
    };
  }, [loadItems, loadPasteStack]);

  const selected = items[selectedIdx] ?? null;

  useEffect(() => {
    setTransformedOutput(null);
    setEditingContent(null);
    setShowRedacted(privacyMask);
    setImageMeta(null);
    setImageOcr(null);

    if (!selected) {
      setRedactPreview(null);
      setTransforms([]);
      return;
    }

    if (selected.kind === "image") {
      setRedactPreview(null);
      setTransforms([]);
      invoke<ImageMetadata>("inspect_media_file", { path: selected.content })
        .then(setImageMeta)
        .catch(() => setImageMeta(null));
      return;
    }

    invoke<RedactResult>("redact_preview", { input: selected.content })
      .then(setRedactPreview)
      .catch(() => setRedactPreview(null));

    invoke<TransformOption[]>("detect_transforms", { input: selected.content })
      .then(setTransforms)
      .catch(() => setTransforms([]));
  }, [selected?.id, selected?.content, selected?.kind, privacyMask]);

  // Keep keyboard-selected row visible in virtualized list
  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const itemTop = selectedIdx * ROW_HEIGHT;
    const itemBottom = itemTop + ROW_HEIGHT;
    if (itemTop < el.scrollTop) {
      el.scrollTop = itemTop;
    } else if (itemBottom > el.scrollTop + el.clientHeight) {
      el.scrollTop = itemBottom - el.clientHeight;
    }
  }, [selectedIdx]);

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
      if (items.length === 0) return;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((i) => Math.min(i + 1, items.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((i) => Math.max(i - 1, 0));
      } else if (e.key === "Enter" && selected) {
        e.preventDefault();
        handlePaste(selected, e.shiftKey, true);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [items.length, selected, handlePaste, saveSnippetItem, tagEditItem, editingContent, ctxMenu]);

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

  const handleDirectImageOcr = async (item: ClipboardItem) => {
    setOcrBusy(true);
    try {
      const res = await invoke<OcrResult>("ocr_media_file", { path: item.content });
      setImageOcr(res);
      onNotify(
        res.text.trim() ? `原地 OCR 完成，识别出 ${res.line_count} 行文字` : "未识别到文字"
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setOcrBusy(false);
    }
  };

  const handleSaveImageAs = async (item: ClipboardItem, format: "png" | "webp") => {
    try {
      const saved = await invoke<string>("save_clipboard_image_as", {
        path: item.content,
        format,
      });
      onNotify(`已另存为 ${saved}`);
    } catch (e) {
      if (!String(e).includes("取消")) onNotify(String(e));
    }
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
          ? "粘贴栈录制已开启：后续复制将按顺序入栈，按 Alt+Shift+V 依次粘贴"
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
    try {
      const res = await invoke<string>("apply_transform", {
        input: selected.content,
        action,
      });
      setTransformedOutput(res);
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleCopyCustom = async (text: string, redact = false) => {
    try {
      await invoke("copy_text", { text, redact, autoPaste: false });
      onNotify(redact ? "已脱敏并复制到剪贴板" : "已复制到剪贴板");
    } catch (e) {
      onNotify(String(e));
    }
  };

  const openRowContextMenu = (item: ClipboardItem, clientX: number, clientY: number) => {
    const x = Math.max(12, Math.min(clientX, window.innerWidth - 210));
    const y = Math.max(12, Math.min(clientY, window.innerHeight - 280));
    setCtxMenu({ item, x, y });
  };

  // Virtualized slice bounds
  const totalHeight = items.length * ROW_HEIGHT;
  const startIdx = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const endIdx = Math.min(
    items.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN
  );
  const visibleItems = items.slice(startIdx, endIdx);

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
              className={`rounded-md px-2 py-0.5 text-[11px] font-medium transition ${
                kindFilter === f.id
                  ? "bg-white/12 text-zinc-100"
                  : "text-zinc-500 hover:bg-white/5 hover:text-zinc-300"
              }`}
            >
              {f.label}
            </button>
          ))}
          {tags.length > 0 && (
            <>
              <span className="mx-1 text-zinc-700">|</span>
              <button
                onClick={() => setTagFilter("all")}
                className={`rounded-md px-1.5 py-0.5 text-[10px] transition ${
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
                  className={`flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] transition ${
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

        <div className="flex items-center gap-1.5 text-[11px] text-zinc-500">
          <button
            onClick={handleToggleStackRecord}
            title="开启后，每次复制自动按顺序加入粘贴栈；按 Alt+Shift+V 依次吐出粘贴"
            className={`flint-pressable flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] transition ${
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
              className="rounded-md bg-white/8 px-1.5 py-0.5 text-[10px] text-zinc-300 hover:bg-white/15"
            >
              {showStackDrawer ? "收起栈" : "查看栈"}
            </button>
          )}
          <button
            onClick={handleTogglePrivacyMask}
            title="开启后，列表中的 API Key / Token / 手机号将自动打码，防止投屏泄露"
            className={`flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] transition ${
              privacyMask
                ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-500/35"
                : "text-zinc-400 hover:bg-white/6 hover:text-zinc-200"
            }`}
          >
            {privacyMask ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
            <span>隐私遮罩</span>
          </button>
          <span className="tabular-nums">{items.length} 条</span>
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
            <div className="flex items-center justify-between gap-2 px-4 py-2 text-[11px]">
              <div className="flex min-w-0 flex-1 items-center gap-1.5 overflow-x-auto">
                <span className="shrink-0 font-medium text-sky-300">顺序粘贴队列：</span>
                {pasteStack.items.length === 0 ? (
                  <span className="text-zinc-400">正在等待 Ctrl+C 复制新内容入栈...</span>
                ) : (
                  pasteStack.items.map((st, idx) => (
                    <span
                      key={`${st.id}-${idx}`}
                      className="flex shrink-0 items-center gap-1 rounded-md border border-sky-400/30 bg-black/35 px-1.5 py-0.5 text-zinc-200"
                    >
                      <span className="font-mono text-[10px] text-sky-300">#{idx + 1}</span>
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
                    className="flint-pressable flex items-center gap-1 rounded-md bg-sky-500/25 px-2 py-0.5 font-medium text-sky-200 hover:bg-sky-500/35"
                  >
                    <Play className="h-3 w-3" /> 出栈粘贴 (Alt+Shift+V)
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
                  className="rounded-md bg-black/35 px-2 py-0.5 text-[11px] text-amber-200 hover:bg-amber-500/25"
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
                className="w-36 rounded border border-white/15 bg-black/40 px-2 py-0.5 text-[11px] text-zinc-100 focus:border-amber-400 focus:outline-none"
              />
              {tagEditItem.tag && (
                <button
                  onClick={() => handleSetTag(tagEditItem, null)}
                  className="rounded px-2 py-0.5 text-[11px] text-red-300 hover:bg-red-500/15"
                >
                  清除标签
                </button>
              )}
              <button
                onClick={() => setTagEditItem(null)}
                className="ml-auto rounded px-2 py-0.5 text-[11px] text-zinc-400 hover:bg-white/10"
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
                className="flint-pressable rounded bg-amber-500 px-2.5 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
              >
                保存
              </button>
              <button
                onClick={() => setSaveSnippetItem(null)}
                className="flint-pressable rounded px-2 py-1 text-zinc-400 hover:bg-white/10"
              >
                取消
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Two-pane asymmetric 41/59 master-detail layout with Virtualized List */}
      <div className="flex min-h-0 flex-1">
        {/* Left Virtualized Master List */}
        <div
          ref={listRef}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
          className="flint-scroll-mask w-[41%] overflow-y-auto border-r border-white/[0.075] px-2.5 py-2"
        >
          {items.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center p-4 text-center text-xs text-zinc-500">
              <Sparkles className="mb-2 h-5 w-5 text-zinc-600" />
              <p>暂无剪贴板记录</p>
              <p className="mt-1 text-[11px] text-zinc-600">
                在任意应用中 Ctrl+C 复制文本或截图，将自动实时入库
              </p>
            </div>
          ) : (
            <div style={{ height: `${totalHeight}px`, position: "relative" }}>
              {visibleItems.map((item, localIdx) => {
                const idx = startIdx + localIdx;
                const active = idx === selectedIdx;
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
                    onClick={() => setSelectedIdx(idx)}
                    onDoubleClick={() => handlePaste(item, false, true)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setSelectedIdx(idx);
                      openRowContextMenu(item, e.clientX, e.clientY);
                    }}
                    className={`flint-pressable group flex w-full items-start gap-2.5 rounded-[11px] px-2.5 py-2 text-left transition-colors ${
                      active
                        ? "bg-white/[0.085] ring-1 ring-amber-400/30 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                        : "hover:bg-white/[0.04]"
                    }`}
                  >
                    {active && (
                      <span className="pointer-events-none absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-gradient-to-b from-amber-300 to-orange-500" />
                    )}
                    <KindIcon
                      className={`mt-0.5 h-3.5 w-3.5 shrink-0 ${
                        active ? "text-amber-300" : "text-zinc-500"
                      }`}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-xs text-zinc-200">{shownPreview}</div>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-zinc-500">
                        {item.pinned && <Pin className="h-2.5 w-2.5 text-amber-400" />}
                        {item.tag && (
                          <span className="rounded bg-amber-500/15 px-1 text-[9px] text-amber-300">
                            {item.tag}
                          </span>
                        )}
                        {hasSecret && (
                          <span className="rounded bg-emerald-500/15 px-1 text-[9px] text-emerald-300">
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
        <div className="flex min-w-0 flex-1 flex-col bg-white/[0.012] p-3.5 overflow-y-auto">
          {!selected ? (
            <div className="flex h-full items-center justify-center text-xs text-zinc-600">
              选择左侧任意记录查看详情与快捷操作（支持右键菜单）
            </div>
          ) : (
            <div className="flex h-full flex-col gap-2.5">
              {/* Header actions */}
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-[11px] text-zinc-400 min-w-0">
                  <span className="rounded bg-white/8 px-1.5 py-0.5 font-mono uppercase text-[10px]">
                    {selected.kind}
                  </span>
                  {selected.tag && (
                    <span className="rounded bg-amber-500/18 px-1.5 py-0.5 text-[10px] text-amber-300">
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
                    className="flex items-center gap-1 rounded-md bg-amber-500/20 px-2 py-1 text-[11px] font-medium text-amber-200 hover:bg-amber-500/30"
                  >
                    <Copy className="h-3 w-3" /> 粘贴
                  </button>
                  {selected.kind !== "image" && (
                    <>
                      <button
                        onClick={() => handlePaste(selected, true, true)}
                        className="flex items-center gap-1 rounded-md bg-emerald-500/15 px-2 py-1 text-[11px] font-medium text-emerald-300 hover:bg-emerald-500/25"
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
                <div className="flex items-center justify-between rounded-lg border border-emerald-500/25 bg-emerald-500/10 px-2.5 py-1.5 text-[11px] text-emerald-200">
                  <div className="flex items-center gap-1.5 truncate">
                    <ShieldAlert className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                    <span className="truncate">
                      检测到 {redactPreview.hit_count} 处敏感信息（
                      {redactPreview.matched_rules.join("、")}）
                    </span>
                  </div>
                  <button
                    onClick={() => setShowRedacted((v) => !v)}
                    className="ml-2 shrink-0 rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] hover:bg-emerald-500/30"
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
                        className="max-h-40 rounded-lg border border-white/10 object-contain"
                      />
                      <div className="text-[11px] text-zinc-400">
                        {imageMeta.width}×{imageMeta.height} · {imageMeta.format} ·{" "}
                        {(imageMeta.size_bytes / 1024).toFixed(1)} KB
                      </div>
                      <div className="flex flex-wrap items-center justify-center gap-1.5">
                        <button
                          onClick={() => handleDirectImageOcr(selected)}
                          disabled={ocrBusy}
                          className="flint-pressable flex items-center gap-1 rounded-lg bg-emerald-500/20 px-2.5 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/30 disabled:opacity-50"
                        >
                          <ScanText className="h-3.5 w-3.5" />{" "}
                          {ocrBusy ? "识别中..." : "原地 OCR 识字"}
                        </button>
                        <button
                          onClick={() => onSendImageToMedia(selected.content)}
                          className="flint-pressable flex items-center gap-1 rounded-lg bg-amber-500/20 px-2.5 py-1 text-[11px] font-medium text-amber-200 hover:bg-amber-500/30"
                        >
                          <Wand2 className="h-3.5 w-3.5" /> 送入媒体盒
                        </button>
                        <button
                          onClick={() => handleSaveImageAs(selected, "png")}
                          className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2 py-1 text-[11px] text-zinc-200 hover:bg-white/10"
                        >
                          <Download className="h-3 w-3" /> 另存 PNG
                        </button>
                        <button
                          onClick={() => handleSaveImageAs(selected, "webp")}
                          className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2 py-1 text-[11px] text-zinc-200 hover:bg-white/10"
                        >
                          <Download className="h-3 w-3" /> 另存 WebP
                        </button>
                      </div>
                      {imageOcr && (
                        <div className="mt-1 w-full rounded-lg border border-emerald-500/25 bg-black/45 p-2 space-y-1.5">
                          <div className="flex items-center justify-between text-[10px] text-emerald-300">
                            <span>
                              OCR 识别结果（{imageOcr.line_count} 行 · {imageOcr.language}）
                            </span>
                            <div className="flex items-center gap-1">
                              <button
                                onClick={() => handleCopyCustom(imageOcr.text, false)}
                                className="rounded bg-white/10 px-1.5 py-0.5 text-zinc-200 hover:bg-white/20"
                              >
                                复制
                              </button>
                              <button
                                onClick={() => handleCopyCustom(imageOcr.text, true)}
                                className="rounded bg-emerald-500/25 px-1.5 py-0.5 text-emerald-200 hover:bg-emerald-500/35"
                              >
                                脱敏复制
                              </button>
                            </div>
                          </div>
                          <pre className="max-h-24 overflow-auto whitespace-pre-wrap break-all font-mono text-[11px] text-zinc-200 select-text">
                            {imageOcr.text || "（未检测到文字）"}
                          </pre>
                        </div>
                      )}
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
                    className="min-h-[100px] flex-1 resize-none rounded-xl border border-amber-500/40 bg-black/45 p-3 font-mono text-xs leading-relaxed text-zinc-100 focus:outline-none"
                  />
                  <div className="flex items-center justify-end gap-1.5">
                    <button
                      onClick={() => setEditingContent(null)}
                      className="rounded-md px-2 py-1 text-[11px] text-zinc-400 hover:bg-white/10"
                    >
                      取消
                    </button>
                    <button
                      onClick={async () => {
                        await invoke("copy_text", {
                          text: editingContent,
                          redact: false,
                          autoPaste: true,
                        });
                        setEditingContent(null);
                        onNotify("已粘贴编辑后的内容");
                      }}
                      className="flex items-center gap-1 rounded-md bg-amber-500 px-2.5 py-1 text-[11px] font-semibold text-zinc-950 hover:bg-amber-400"
                    >
                      <Check className="h-3 w-3" /> 粘贴修改稿
                    </button>
                  </div>
                </div>
              ) : (
                <pre className="min-h-[120px] flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl border border-white/8 bg-black/35 p-3 font-mono text-xs leading-relaxed text-zinc-200 select-text">
                  {transformedOutput ??
                    (showRedacted && redactPreview ? redactPreview.redacted : selected.content)}
                </pre>
              )}

              {/* Transformed output action */}
              {transformedOutput !== null && (
                <div className="flex items-center justify-between rounded-lg border border-amber-500/25 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-200">
                  <span>已应用格式转换</span>
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={() => handleCopyCustom(transformedOutput, false)}
                      className="rounded bg-amber-500/25 px-2 py-0.5 hover:bg-amber-500/35"
                    >
                      复制结果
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
                  {transforms.map((t) => (
                    <button
                      key={t.action}
                      onClick={() => handleTransform(t.action)}
                      className={`rounded-md px-2 py-0.5 text-[11px] transition ${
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
            className="flint-glass-popover fixed z-50 w-52 rounded-xl p-1.5 text-xs"
          >
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handlePaste(it, false, true);
              }}
              className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-amber-500/20 hover:text-amber-100"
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
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-emerald-300 hover:bg-emerald-500/20"
                >
                  <ShieldCheck className="h-3.5 w-3.5" /> AI 脱敏粘贴
                </button>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    openSaveAsSnippet(it);
                  }}
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
                >
                  <BookmarkPlus className="h-3.5 w-3.5" /> 存为快捷片段
                </button>
              </>
            )}
            {ctxMenu.item.kind === "image" && (
              <>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    handleDirectImageOcr(it);
                  }}
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-emerald-200 hover:bg-emerald-500/20"
                >
                  <ScanText className="h-3.5 w-3.5" /> 原地 OCR 识字
                </button>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    onSendImageToMedia(it.content);
                  }}
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-amber-200 hover:bg-amber-500/20"
                >
                  <Wand2 className="h-3.5 w-3.5" /> 发送到媒体盒压缩
                </button>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    handleSaveImageAs(it, "png");
                  }}
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
                >
                  <Download className="h-3.5 w-3.5" /> 另存为 PNG
                </button>
                <button
                  onClick={() => {
                    const it = ctxMenu.item;
                    setCtxMenu(null);
                    handleSaveImageAs(it, "webp");
                  }}
                  className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
                >
                  <Download className="h-3.5 w-3.5" /> 另存为 WebP
                </button>
              </>
            )}
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handlePushToStack(it);
              }}
              className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-sky-300 hover:bg-sky-500/20"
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
              className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
            >
              <Tag className="h-3.5 w-3.5" /> 设置 / 修改标签
            </button>
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handleTogglePin(it);
              }}
              className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-zinc-200 hover:bg-white/10"
            >
              <Pin className="h-3.5 w-3.5" /> {ctxMenu.item.pinned ? "取消置顶" : "置顶"}
            </button>
            <button
              onClick={() => {
                const it = ctxMenu.item;
                setCtxMenu(null);
                handleDelete(it);
              }}
              className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-red-300 hover:bg-red-500/20"
            >
              <Trash2 className="h-3.5 w-3.5" /> 删除
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
