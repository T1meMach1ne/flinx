import { invoke } from "@tauri-apps/api/core";
import { diffArrays } from "diff";
import { ArrowLeftRight, ListFilter, ShieldCheck, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { ClipboardItem, RedactResult } from "../types/flinx";

type Pair = [ClipboardItem, ClipboardItem];

export function compareTextLines(before: string, after: string) {
  const split = (text: string) => text.length ? text.split(/\r\n?|\n/) : [];
  const left = split(before);
  const right = split(after);
  if (left.length + right.length > 4000) return null;
  const changes = diffArrays(left, right, { timeout: 60, maxEditLength: 1500 });
  if (!changes) return null;
  let a = 0, b = 0, added = 0, removed = 0;
  const lines = changes.flatMap(part => part.value.map(text => {
    if (part.added) added++;
    if (part.removed) removed++;
    return {
      text, old: part.added ? null : ++a, next: part.removed ? null : ++b,
      sign: part.added ? "+" : part.removed ? "−" : "",
    };
  }));
  return { lines, added, removed };
}

export default function ClipboardDiff({ pair, masked, close }: {
  pair: Pair;
  masked: boolean;
  close: () => void;
}) {
  const [first, second] = pair;
  const [reverse, setReverse] = useState(false);
  const [onlyChanges, setOnlyChanges] = useState(false);
  const [safe, setSafe] = useState<{ first: ClipboardItem; second: ClipboardItem; values: string[] }>();
  const [error, setError] = useState(false);
  const tooLarge = first.content.length + second.content.length > 256 * 1024;
  useEffect(() => {
    if (!masked || tooLarge) return;
    let current = true;
    setError(false);
    Promise.all([first, second].map(async item => {
      const result = await invoke<RedactResult>("redact_preview", { input: item.content });
      return result.redacted;
    })).then(values => {
      if (current) setSafe({ first, second, values });
    }).catch(() => { if (current) setError(true); });
    return () => { current = false; };
  }, [first, second, masked, tooLarge]);

  const result = useMemo(() => {
    if (tooLarge) return null;
    if (masked && (safe?.first !== first || safe.second !== second)) return undefined;
    const [a, b] = masked ? safe!.values : [first.content, second.content];
    return reverse ? compareTextLines(b, a) : compareTextLines(a, b);
  }, [first, second, reverse, masked, safe, tooLarge]);

  return <section aria-label="文本对比" className="flex h-full min-h-0 flex-col gap-2">
    <header className="flex items-center gap-2 text-xs text-zinc-300">
      <strong>{reverse ? "② → ①" : "① → ②"}</strong>
      {masked && <ShieldCheck aria-label="已遮罩" className="h-4 w-4 text-emerald-400" />}
      {result && <>
        <span className="text-emerald-400">+{result.added}</span>
        <span className="text-rose-400">−{result.removed}</span>
      </>}
      <button className="ml-auto rounded-md px-2 hover:bg-white/10" title="交换顺序"
        onClick={() => setReverse(v => !v)}><ArrowLeftRight size={15} /></button>
      <button title="只看变化" aria-pressed={onlyChanges} onClick={() => setOnlyChanges(v => !v)}
        className="flex items-center gap-1 rounded-md px-2 hover:bg-white/10 aria-pressed:bg-amber-500/15 aria-pressed:text-amber-300">
        <ListFilter size={15} />只看变化
      </button>
      <button title="关闭对比" className="rounded-md px-2 hover:bg-white/10" onClick={close}><X size={15} /></button>
    </header>
    <div key={String(reverse) + onlyChanges} className="min-h-0 flex-1 select-text overflow-auto rounded-lg border border-white/10 bg-black/20 py-2 font-mono text-xs leading-5 text-zinc-200">
      {result == null || (!result.added && !result.removed) ?
        <p className="p-3 text-zinc-400">{result === null ? "文本过大或差异过多，无法对比" :
          result === undefined ? (error ? "脱敏失败，已隐藏内容" : "正在脱敏…") :
          masked ? "脱敏后内容相同" : "内容相同"}</p>
        : result.lines.map((row, i) => onlyChanges && !row.sign ? null :
          <div key={i} className={`grid grid-cols-[4ch_4ch_2ch_1fr] gap-1 px-2 ${row.sign === "+" ? "bg-emerald-500/15" : row.sign ? "bg-rose-500/15" : ""}`}>
            <span className="select-none text-right text-zinc-500">{row.old}</span>
            <span className="select-none text-right text-zinc-500">{row.next}</span>
            <span className="select-none text-center">{row.sign}</span>
            <span className="min-w-0 whitespace-pre-wrap break-all">{row.text}</span>
          </div>)}
    </div>
  </section>;
}
