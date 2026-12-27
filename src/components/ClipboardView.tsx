import { useCallback, useEffect, useState } from "react";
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
  Image as ImageIcon,
  Pin,
  PinOff,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  Wand2,
} from "lucide-react";
import type {
  ClipboardItem,
  ImageMetadata,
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
  const [selectedIdx, setSelectedIdx] = useState(0);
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
  const [ctxMenu, setCtxMenu] = useState<{ item: ClipboardItem; x: number; y: number } | null>(null);

  useEffect(() => {
    setPrivacyMask(initialPrivacyMask);
  }, [initialPrivacyMask]);

  const loadItems = useCallback(async () => {
    try {
      const list = await invoke<ClipboardItem[]>("list_clipboard", {
        query: query.trim() || null,
        kindFilter: kindFilter === "all" ? null : kindFilter,
        limit: 100,
      });
      setItems(list);
      setSelectedIdx((prev) => (list.length === 0 ? 0 : Math.min(prev, list.length - 1)));
    } catch {
      // ignore in browser preview
    }
  }, [query, kindFilter]);

  useEffect(() => {
    loadItems();
  }, [loadItems]);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return;
    }
    const unlisten = listen("flint://clipboard-updated", () => {
      loadItems();
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [loadItems]);

  const selected = items[selectedIdx] ?? null;

  useEffect(() => {
    setTransformedOutput(null);
    setEditingContent(null);
    setShowRedacted(privacyMask);
    setImageMeta(null);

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
      if (saveSnippetItem || editingContent !== null) return;
      if (ctxMenu && e.key === "Escape") {
        e.preventDefault();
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
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [items.length, selected, handlePaste, saveSnippetItem, editingContent, ctxMenu]);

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
    onRefreshStatus?.();
    onNotify("已删除记录");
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
      onNotify("已存为快捷片段（可在启动器中快速调用）");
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
    const x = Math.max(12, Math.min(clientX, window.innerWidth - 200));
    const y = Math.max(12, Math.min(clientY, window.innerHeight - 210));
    setCtxMenu({ item, x, y });
  };

  return (
    <div
      className="relative flex h-full flex-col"
      onClick={() => {
        if (ctxMenu) setCtxMenu(null);
      }}
    >
      {/* Sub-filter bar */}
      <div className="flex items-center justify-between border-b border-white/8 px-4 py-1.5">
        <div className="flex items-center gap-1">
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
        </div>
        <div className="flex items-center gap-2.5 text-[11px] text-zinc-500">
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
          <span>{items.length} 条 · Enter 粘贴 · Shift+Enter 脱敏</span>
        </div>
      </div>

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
                placeholder="触发词（可选）"
                className="w-28 rounded border border-white/15 bg-black/40 px-2 py-1 text-xs text-zinc-100 focus:border-amber-400 focus:outline-none"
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

      {/* Two-pane asymmetric 40/60 master-detail layout */}
      <div className="flex min-h-0 flex-1">
        {/* Left Master List */}
        <div className="flint-scroll-mask w-[41%] overflow-y-auto border-r border-white/[0.075] p-2.5 space-y-1">
          {items.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center p-4 text-center text-xs text-zinc-500">
              <Sparkles className="mb-2 h-5 w-5 text-zinc-600" />
              <p>暂无剪贴板记录</p>
              <p className="mt-1 text-[11px] text-zinc-600">
                在任意应用中 Ctrl+C 复制文本或截图，将自动实时入库
              </p>
            </div>
          ) : (
            items.map((item, idx) => {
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
                  onClick={() => setSelectedIdx(idx)}
                  onDoubleClick={() => handlePaste(item, false, true)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setSelectedIdx(idx);
                    openRowContextMenu(item, e.clientX, e.clientY);
                  }}
                  className="flint-pressable group relative flex w-full items-start gap-2.5 rounded-[11px] px-2.5 py-2 text-left"
                >
                  {active && (
                    <motion.span
                      layoutId="clipboard-active-row"
                      transition={{ type: "spring", bounce: 0, duration: 0.2 }}
                      className="pointer-events-none absolute inset-0 rounded-[11px] bg-white/[0.085] ring-1 ring-amber-400/30 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                    >
                      <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-gradient-to-b from-amber-300 to-orange-500" />
                    </motion.span>
                  )}
                  <KindIcon
                    className={`relative z-10 mt-0.5 h-3.5 w-3.5 shrink-0 ${
                      active ? "text-amber-300" : "text-zinc-500"
                    }`}
                  />
                  <div className="relative z-10 min-w-0 flex-1">
                    <div className="truncate text-xs text-zinc-200">{shownPreview}</div>
                    <div className="mt-0.5 flex items-center gap-2 text-[10px] text-zinc-500">
                      {item.pinned && <Pin className="h-2.5 w-2.5 text-amber-400" />}
                      {hasSecret && (
                        <span className="rounded bg-emerald-500/15 px-1 text-[9px] text-emerald-300">
                          敏感
                        </span>
                      )}
                      {item.source_app && (
                        <span className="truncate max-w-[110px]">{item.source_app}</span>
                      )}
                      <span>{formatRelativeTime(item.updated_at)}</span>
                    </div>
                  </div>
                </button>
              );
            })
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
                <div className="flex items-center gap-1.5 text-[11px] text-zinc-400">
                  <span className="rounded bg-white/8 px-1.5 py-0.5 font-mono uppercase text-[10px]">
                    {selected.kind}
                  </span>
                  {selected.source_app && <span>来自 {selected.source_app}</span>}
                </div>
                <div className="flex items-center gap-1">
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
                          setEditingContent((cur) =>
                            cur !== null ? null : selected.content
                          )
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
                <div className="flex flex-1 flex-col items-center justify-center gap-3 rounded-xl border border-white/8 bg-black/30 p-3">
                  {imageMeta ? (
                    <>
                      <img
                        src={imageMeta.preview_data_url}
                        alt={imageMeta.file_name}
                        className="max-h-48 rounded-lg border border-white/10 object-contain"
                      />
                      <div className="text-[11px] text-zinc-400">
                        {imageMeta.width}×{imageMeta.height} · {imageMeta.format} ·{" "}
                        {(imageMeta.size_bytes / 1024).toFixed(1)} KB
                      </div>
                      <button
                        onClick={() => onSendImageToMedia(selected.content)}
                        className="flex items-center gap-1.5 rounded-lg bg-amber-500/20 px-3 py-1.5 text-xs font-medium text-amber-200 hover:bg-amber-500/30"
                      >
                        <Wand2 className="h-3.5 w-3.5" /> 发送到媒体盒（压缩 / 转 WebP / 离线 OCR）
                      </button>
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

      {/* Right-Click Glass Context Menu (Apple Materialize Spring) */}
      <AnimatePresence>
        {ctxMenu && (
          <motion.div
            initial={{ opacity: 0, scale: 0.93, filter: "blur(6px)" }}
            animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
            exit={{ opacity: 0, scale: 0.95, filter: "blur(4px)" }}
            transition={{ type: "spring", bounce: 0, duration: 0.22 }}
            style={{ left: ctxMenu.x, top: ctxMenu.y, transformOrigin: "top left" }}
            onClick={(e) => e.stopPropagation()}
            className="flint-glass-popover fixed z-50 w-48 rounded-xl p-1.5 text-xs"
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
              <button
                onClick={() => {
                  const it = ctxMenu.item;
                  setCtxMenu(null);
                  onSendImageToMedia(it.content);
                }}
                className="flint-pressable flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-amber-200 hover:bg-amber-500/20"
              >
                <Wand2 className="h-3.5 w-3.5" /> 发送到媒体盒 / OCR
              </button>
            )}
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
