import { invoke } from "@tauri-apps/api/core";
import { Copy, ExternalLink, FolderOpen, Search, Send, Terminal, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { ScriptFilterItem, ScriptFilterResult } from "../../types/flinx";

interface ScriptFilterPanelProps {
  title: string;
  result: ScriptFilterResult;
  onClose: () => void;
  onNotify: (msg: string) => void;
}

export function ScriptFilterPanel({
  title,
  result,
  onClose,
  onNotify,
}: ScriptFilterPanelProps) {
  const [filter, setFilter] = useState("");
  const [activeIdx, setActiveIdx] = useState(0);

  const filtered = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return result.items;
    return result.items.filter(
      (item) =>
        item.title.toLowerCase().includes(q) ||
        item.subtitle.toLowerCase().includes(q) ||
        item.arg.toLowerCase().includes(q) ||
        (item.badge ?? "").toLowerCase().includes(q)
    );
  }, [result.items, filter]);

  useEffect(() => {
    setActiveIdx(0);
  }, [filter, result]);

  const runItem = async (item: ScriptFilterItem, forceCopy: boolean) => {
    const target = item.arg || item.title;
    try {
      if (forceCopy || item.action === "copy") {
        await invoke("copy_text", { text: target, redact: false, autoPaste: false });
        onNotify(`已复制：${item.title}`);
      } else if (item.action === "paste") {
        await invoke("copy_text", { text: target, redact: false, autoPaste: true });
        onNotify(`已粘贴：${item.title}`);
        onClose();
      } else if (item.action === "open_url") {
        await invoke("open_url", { url: target });
        onNotify(`已打开链接：${item.title}`);
        onClose();
      } else if (item.action === "open_path") {
        await invoke("open_file_entry", { path: target, reveal: false, query: null });
        onNotify(`已打开路径：${item.title}`);
        onClose();
      } else {
        await invoke("copy_text", { text: target, redact: false, autoPaste: false });
        onNotify(`已复制：${item.title}`);
      }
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

  return (
    <div className="border-b border-emerald-500/25 bg-black/55 px-4 py-3 space-y-2">
      <div className="flex items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-2 text-emerald-200 font-medium">
          <Terminal className="h-3.5 w-3.5 text-emerald-400" />
          <span>插件结果 · {title}</span>
          <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[11px] text-emerald-300 tabular-nums">
            {filtered.length}/{result.items.length} 项 · {result.duration_ms}ms
          </span>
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
          placeholder="二次筛选插件条目（Enter 执行动作，Shift+Enter 复制值，Esc 关闭）"
          className="w-full rounded-lg border border-white/10 bg-black/45 py-1.5 pl-8 pr-3 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-emerald-400/50 focus:outline-none"
        />
      </div>

      <div className="max-h-[220px] space-y-1 overflow-y-auto pr-1">
        {filtered.length === 0 ? (
          <div className="py-6 text-center text-xs text-zinc-500">无匹配条目</div>
        ) : (
          filtered.map((item, idx) => (
            <button
              key={item.id}
              type="button"
              onMouseEnter={() => setActiveIdx(idx)}
              onClick={() => void runItem(item, false)}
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
              <div className="shrink-0">{actionIcon(item.action)}</div>
            </button>
          ))
        )}
      </div>
    </div>
  );
}
