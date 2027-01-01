import { BookOpen, CornerDownLeft, Keyboard, Search } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { isMac } from "../../platform";
import {
  CHEATSHEET_CATEGORIES,
  filterCheatsheet,
  type CheatsheetCategory,
  type CheatsheetEntry,
} from "./cheatsheetData";

export interface CommandCheatsheetProps {
  query: string;
  onSelectInsert: (insertText: string) => void;
  onNotify: (msg: string) => void;
}

const PREFIX_STYLE: Record<CheatsheetCategory, string> = {
  search: "border-amber-400/30 bg-amber-500/12 text-amber-200",
  dev: "border-emerald-400/30 bg-emerald-500/12 text-emerald-200",
  system: "border-sky-400/30 bg-sky-500/12 text-sky-200",
  shortcut: "flinx-keycap border-white/15 bg-white/[0.07] text-zinc-200",
};

export function CommandCheatsheet({
  query,
  onSelectInsert,
  onNotify,
}: CommandCheatsheetProps) {
  const entries = useMemo(() => filterCheatsheet(query, isMac), [query]);
  const [activeIdx, setActiveIdx] = useState(0);
  const itemRefs = useRef<Array<HTMLDivElement | null>>([]);

  const grouped = useMemo(() => {
    const groups: { category: CheatsheetCategory; label: string; items: { entry: CheatsheetEntry; flatIndex: number }[] }[] = [];
    let flatIndex = 0;
    for (const cat of CHEATSHEET_CATEGORIES) {
      const matched = entries.filter((e) => e.category === cat.id);
      if (matched.length === 0) continue;
      groups.push({
        category: cat.id,
        label: cat.label,
        items: matched.map((entry) => ({ entry, flatIndex: flatIndex++ })),
      });
    }
    return groups;
  }, [entries]);

  const orderedEntries = useMemo(
    () => grouped.flatMap((g) => g.items.map((item) => item.entry)),
    [grouped]
  );

  useEffect(() => {
    setActiveIdx(0);
  }, [query]);

  useEffect(() => {
    const el = itemRefs.current[activeIdx];
    if (el) {
      el.scrollIntoView({ block: "nearest", behavior: "smooth" });
    }
  }, [activeIdx]);

  const activateEntry = useCallback(
    (entry: CheatsheetEntry) => {
      if (entry.insertText !== undefined) {
        onSelectInsert(entry.insertText);
      } else {
        onNotify(`${entry.prefix} 为快捷键，可直接按键触发`);
      }
    },
    [onNotify, onSelectInsert]
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (document.querySelector("dialog[open]")) return;
      if (orderedEntries.length === 0) return;

      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIdx((i) => (i + 1) % orderedEntries.length);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIdx((i) => (i - 1 + orderedEntries.length) % orderedEntries.length);
      } else if (e.key === "Home") {
        e.preventDefault();
        setActiveIdx(0);
      } else if (e.key === "End") {
        e.preventDefault();
        setActiveIdx(orderedEntries.length - 1);
      } else if (e.key === "Enter") {
        e.preventDefault();
        const active = orderedEntries[activeIdx];
        if (active) activateEntry(active);
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [orderedEntries, activeIdx, activateEntry]);

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div className="flex items-center justify-between border-b border-white/[0.07] bg-white/[0.025] px-4 py-1.5 text-xs">
        <div className="flex items-center gap-2 text-amber-200">
          <BookOpen className="h-3.5 w-3.5 text-amber-300" />
          <span className="font-medium">命令速查面板</span>
          <span className="rounded bg-amber-500/15 px-1.5 py-0.2 font-mono text-[11px] text-amber-300 tabular-nums">
            {orderedEntries.length} 项
          </span>
        </div>
        <span className="text-[11px] text-zinc-400">
          输入 <code className="rounded bg-white/8 px-1 font-mono text-zinc-200">? 关键词</code> 筛选 · Enter 填入命令 · Esc 清空
        </span>
      </div>

      <div className="flinx-scroll-mask min-w-0 flex-1 overflow-y-auto px-3.5 py-2.5 space-y-1">
        {orderedEntries.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center text-xs text-zinc-500">
            <Search className="mb-2 h-5 w-5 text-zinc-600" />
            <span>未找到匹配的命令或快捷键</span>
          </div>
        ) : (
          grouped.map((group) => (
            <div key={group.category} className="space-y-0.5">
              <div className="flinx-section-label px-2.5 pb-1 pt-2.5 first:pt-1 text-zinc-500">
                {group.label}
              </div>
              {group.items.map(({ entry, flatIndex }) => {
                const isSelected = flatIndex === activeIdx;
                return (
                  <div
                    key={entry.id}
                    ref={(el) => {
                      itemRefs.current[flatIndex] = el;
                    }}
                    onMouseMove={() => setActiveIdx(flatIndex)}
                    onClick={() => activateEntry(entry)}
                    className={`flinx-pressable relative flex cursor-pointer items-center justify-between gap-3 rounded-[13px] px-3 py-2 transition ${
                      isSelected
                        ? "bg-white/[0.085] ring-1 ring-amber-400/30 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                        : "hover:bg-white/[0.04]"
                    }`}
                  >
                    {isSelected && (
                      <span className="pointer-events-none absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-gradient-to-b from-amber-300 to-orange-500 shadow-[0_0_8px_rgba(245,158,11,0.7)]" />
                    )}

                    <div className="flex min-w-0 flex-1 items-center gap-3">
                      <span
                        className={`shrink-0 rounded-lg border px-2 py-1 font-mono text-xs font-medium ${PREFIX_STYLE[entry.category]}`}
                      >
                        {entry.prefix}
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-sm font-medium text-zinc-100">
                          {entry.label}
                        </div>
                        <div className="truncate text-xs text-zinc-400">
                          {entry.description}
                        </div>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                      <span className="hidden sm:inline-block max-w-[190px] truncate rounded-md border border-white/[0.07] bg-black/35 px-2 py-0.5 font-mono text-[11px] text-zinc-300">
                        {entry.example}
                      </span>
                      {entry.insertText !== undefined ? (
                        <span
                          className={`flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[11px] ${
                            isSelected
                              ? "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/25"
                              : "bg-white/5 text-zinc-500"
                          }`}
                        >
                          <CornerDownLeft className="h-3 w-3" /> 填入
                        </span>
                      ) : (
                        <span className="flex items-center gap-1 rounded-md bg-white/[0.04] px-1.5 py-0.5 text-[11px] text-zinc-500">
                          <Keyboard className="h-3 w-3" /> 快捷键
                        </span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
