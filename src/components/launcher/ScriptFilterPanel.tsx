import { invoke } from "@tauri-apps/api/core";
import { Copy, ExternalLink, FolderOpen, Loader2, Search, Send, Terminal, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ScriptFilterItem, ScriptFilterResult } from "../../types/flinx";

interface ScriptFilterPanelProps {
  title: string;
  result: ScriptFilterResult;
  liveQuery?: boolean;
  initialFilter?: string;
  onRequery?: (query: string) => Promise<ScriptFilterResult>;
  onClose: () => void;
  onNotify: (msg: string) => void;
}

function defaultActionLabel(action?: string | null): string {
  if (action === "open_url") return "打开链接";
  if (action === "open_path") return "打开路径";
  if (action === "paste") return "粘贴";
  return "复制";
}

export function ScriptFilterPanel({
  title,
  result,
  liveQuery = false,
  initialFilter = "",
  onRequery,
  onClose,
  onNotify,
}: ScriptFilterPanelProps) {
  const [filter, setFilter] = useState(initialFilter);
  const [currentResult, setCurrentResult] = useState<ScriptFilterResult>(result);
  const [loading, setLoading] = useState(false);
  const [requeryError, setRequeryError] = useState<string | null>(null);
  const [activeIdx, setActiveIdx] = useState(0);
  const reqSeqRef = useRef(0);
  const lastQueriedRef = useRef(initialFilter);

  useEffect(() => {
    setCurrentResult(result);
    setFilter(initialFilter);
    setRequeryError(null);
    setLoading(false);
    lastQueriedRef.current = initialFilter;
    reqSeqRef.current += 1;
  }, [result, initialFilter]);

  useEffect(() => {
    if (!liveQuery || !onRequery) return;
    if (filter === lastQueriedRef.current) return;

    const seq = ++reqSeqRef.current;
    const timer = window.setTimeout(async () => {
      setLoading(true);
      setRequeryError(null);
      try {
        const next = await onRequery(filter);
        if (reqSeqRef.current === seq) {
          lastQueriedRef.current = filter;
          setCurrentResult(next);
        }
      } catch (e) {
        if (reqSeqRef.current === seq) {
          setRequeryError(String(e));
        }
      } finally {
        if (reqSeqRef.current === seq) {
          setLoading(false);
        }
      }
    }, 220);

    return () => window.clearTimeout(timer);
  }, [filter, liveQuery, onRequery]);

  const filtered = useMemo(() => {
    if (liveQuery && onRequery) {
      return currentResult.items;
    }
    const q = filter.trim().toLowerCase();
    if (!q) return currentResult.items;
    return currentResult.items.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        item.subtitle.toLowerCase().includes(q) ||
        item.arg.toLowerCase().includes(q) ||
        (item.badge ?? "").toLowerCase().includes(q)
    );
  }, [currentResult.items, filter, liveQuery, onRequery]);

  useEffect(() => {
    setActiveIdx(0);
  }, [filter, currentResult]);

  const executeAction = async (
    action: string,
    target: string,
    titleLabel: string,
    customVerb?: string | null
  ) => {
    if (action === "paste") {
      await invoke("copy_text", { text: target, redact: false, autoPaste: true });
      onNotify(customVerb ? `${customVerb}：${titleLabel}` : `已粘贴：${titleLabel}`);
      onClose();
    } else if (action === "open_url") {
      await invoke("open_url", { url: target });
      onNotify(customVerb ? `${customVerb}：${titleLabel}` : `已打开链接：${titleLabel}`);
      onClose();
    } else if (action === "open_path") {
      await invoke("open_file_entry", { path: target, reveal: false, query: null });
      onNotify(customVerb ? `${customVerb}：${titleLabel}` : `已打开路径：${titleLabel}`);
      onClose();
    } else {
      await invoke("copy_text", { text: target, redact: false, autoPaste: false });
      onNotify(customVerb ? `${customVerb}：${titleLabel}` : `已复制：${titleLabel}`);
    }
  };

  const runItem = async (item: ScriptFilterItem, useSecondary: boolean) => {
    try {
      if (useSecondary) {
        if (item.secondary_action) {
          const target = item.secondary_arg ?? (item.arg || item.title);
          await executeAction(
            item.secondary_action,
            target,
            item.title,
            item.secondary_label
          );
        } else {
          const target = item.arg || item.title;
          await executeAction("copy", target, item.title);
        }
        return;
      }

      const target = item.arg || item.title;
      await executeAction(item.action, target, item.title);
    } catch (e) {
      onNotify(`执行失败: ${String(e)}`);
    }
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIdx((i) => (filtered.length ? (i + 1) % filtered.length : 0));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIdx((i) => (filtered.length ? (i - 1 + filtered.length) % filtered.length : 0));
      } else if (e.key === "Enter" && filtered[activeIdx]) {
        e.preventDefault();
        void runItem(filtered[activeIdx], e.shiftKey);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  });

  const actionIcon = (action: string) => {
    if (action === "open_url") return <ExternalLink className="h-3.5 w-3.5 text-sky-300" />;
    if (action === "open_path") return <FolderOpen className="h-3.5 w-3.5 text-amber-300" />;
    if (action === "paste") return <Send className="h-3.5 w-3.5 text-emerald-300" />;
    return <Copy className="h-3.5 w-3.5 text-zinc-400" />;
  };

  const activeItem = filtered[activeIdx] ?? null;
  const secondaryHint = activeItem?.secondary_action
    ? activeItem.secondary_label || defaultActionLabel(activeItem.secondary_action)
    : "复制值";

  return (
    <div className="border-b border-emerald-500/25 bg-black/55 px-4 py-3 space-y-2">
      <div className="flex items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-2 text-emerald-200 font-medium">
          <Terminal className="h-3.5 w-3.5 text-emerald-400" />
          <span>插件结果 · {title}</span>
          {liveQuery && onRequery && (
            <span className="rounded bg-sky-500/15 px-1.5 py-0.5 text-[10px] text-sky-300">
              实时查询
            </span>
          )}
          <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[11px] text-emerald-300 tabular-nums">
            {filtered.length}/{currentResult.items.length} 项 · {currentResult.duration_ms}ms
          </span>
          {loading && (
            <span className="flex items-center gap-1 text-[11px] text-amber-300">
              <Loader2 className="h-3 w-3 animate-spin" /> 查询中…
            </span>
          )}
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="relative">
        <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-zinc-500" />
        <input
          autoFocus
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={
            liveQuery && onRequery
              ? "输入关键词实时带参查询（Enter 执行，Shift+Enter 次动作，Esc 关闭）"
              : "二次筛选插件条目（Enter 执行动作，Shift+Enter 次动作/复制值，Esc 关闭）"
          }
          className="w-full rounded-lg border border-white/10 bg-black/45 py-1.5 pl-8 pr-3 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-emerald-400/50 focus:outline-none"
        />
      </div>

      {requeryError && (
        <div className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-200 break-all">
          查询失败：{requeryError}
        </div>
      )}

      <div className="max-h-[220px] space-y-1 overflow-y-auto pr-1">
        {filtered.length === 0 ? (
          <div className="py-6 text-center text-xs text-zinc-500">
            {loading ? "正在查询…" : "无匹配条目"}
          </div>
        ) : (
          filtered.map((item, idx) => (
            <button
              key={item.id}
              type="button"
              onMouseEnter={() => setActiveIdx(idx)}
              onClick={(e) => void runItem(item, e.shiftKey)}
              className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                idx === activeIdx
                  ? "bg-emerald-500/20 text-emerald-100 ring-1 ring-emerald-400/35"
                  : "text-zinc-200 hover:bg-white/8"
              }`}
            >
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <span className="truncate font-medium">{item.title}</span>
                  {item.badge && (
                    <span className="shrink-0 rounded bg-white/10 px-1.5 py-0.2 font-mono text-[10px] text-amber-300">
                      {item.badge}
                    </span>
                  )}
                </div>
                {item.subtitle && (
                  <div className="truncate font-mono text-[11px] text-zinc-400">
                    {item.subtitle}
                  </div>
                )}
              </div>
              <div className="flex shrink-0 items-center gap-2">
                {idx === activeIdx && item.secondary_action && (
                  <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-amber-200">
                    ⇧↵ {item.secondary_label || defaultActionLabel(item.secondary_action)}
                  </span>
                )}
                {actionIcon(item.action)}
              </div>
            </button>
          ))
        )}
      </div>

      <div className="flex items-center justify-between pt-0.5 text-[11px] text-zinc-400">
        <div className="flex items-center gap-2">
          <span className="text-emerald-300">
            ↵ {defaultActionLabel(activeItem?.action)}
          </span>
          <span className="opacity-40">·</span>
          <span>⇧↵ {secondaryHint}</span>
        </div>
        <span className="text-zinc-500">Esc 关闭</span>
      </div>
    </div>
  );
}
