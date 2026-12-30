import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ClipboardPaste, Copy, FileText, Hash, ScanQrCode, ScanText, ShieldCheck, TextCursorInput, Undo2, X } from "lucide-react";
import type { RedactResult, TransformOption } from "../types/flinx";
import TextTools, { CodeImage } from "./TextTools";
import type { Tool } from "./textCommands";

export type FileAction = "text" | "sha256" | "qr" | "ocr";
export type QuickSource = { kind: FileAction | "selection"; text: string; tool?: Tool; imageId?: number; filePath?: string; global: boolean };
const titles = { qr: "二维码识别", ocr: "截图识别", selection: "划词动作", text: "文本快捷动作", sha256: "SHA-256" };
const icons = { qr: ScanQrCode, ocr: ScanText, selection: TextCursorInput, text: FileText, sha256: Hash };

export default function QuickActions({ source, close, notify }: {
  source: QuickSource;
  close: () => void;
  notify: (message: string) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [original, setOriginal] = useState(source.text);
  const [text, setText] = useState(source.text);
  const [tool, setTool] = useState(source.tool);
  function update(value: string) { setText(value); setError(""); }
  async function loadText() {
    setBusy(true);
    try {
      const value = await invoke<string>("tool_clipboard_text");
      setOriginal(value);
      update(value);
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  const [actions, setActions] = useState<TransformOption[]>([]);
  const [busy, setBusy] = useState(source.imageId !== undefined || !!source.filePath);
  const Icon = icons[source.kind];
  const [error, setError] = useState("");

  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    let current = true;
    if (source.imageId !== undefined || source.filePath) {
      const resultPromise = source.filePath
        ? invoke<string>("file_action", { path: source.filePath, action: source.kind })
        : invoke<string>("recognize_image", { id: source.imageId, qr: source.kind === "qr" });
      resultPromise.then(result => {
        if (current) { setOriginal(result); setText(result); }
      }).catch(e => { if (current) setError(String(e)); })
        .finally(() => { if (current) setBusy(false); });
    }
    return () => { current = false; el.close(); };
  }, [source]);

  useEffect(() => {
    let current = true;
    setActions([]);
    if (!text || source.kind === "sha256") return;
    const timer = setTimeout(() => {
      invoke<TransformOption[]>("detect_transforms", { input: text })
        .then(list => { if (current) setActions(list); })
        .catch(e => { if (current) setError(String(e)); });
    }, 120);
    return () => { current = false; clearTimeout(timer); };
  }, [text, source.kind]);

  async function run(action: string) {
    if (busy || !text) return;
    setBusy(true);
    setError("");
    try {
      if (action === "copy" || action === "paste") {
        await invoke("copy_text", { text, redact: false, autoPaste: action === "paste" });
        if (action === "copy") notify("已复制文本");
        close();
      } else if (action === "redact") {
        const result = await invoke<RedactResult>("redact_preview", { input: text });
        setText(result.redacted);
      } else {
        setText(await invoke<string>("apply_transform", { input: text, action }));
      }
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }

  return (
    <dialog ref={dialog} aria-label={titles[source.kind]}
      className="flinx-glass-popover fixed inset-0 m-auto h-[82%] max-h-[540px] w-[86%] max-w-[820px] rounded-xl text-zinc-200 backdrop:bg-black/50"
      onCancel={e => { e.preventDefault(); close(); }}
      onKeyDown={e => {
        e.stopPropagation();
        if (e.ctrlKey && e.key === "Enter" && !e.nativeEvent.isComposing) {
          e.preventDefault();
          void run("paste");
        }
      }}>
      <div className="flex h-full flex-col gap-2 overflow-auto p-4">
        <header className="flex items-center gap-2 text-sm font-medium">
          <Icon size={17} />
          {titles[source.kind]}
          {source.filePath && <span className="max-w-[45%] truncate text-xs text-zinc-400" title={source.filePath}>{source.filePath.split(/[\\/]/).pop()}</span>}
          <span className="text-xs font-normal text-zinc-400">{text.length} 字符</span>
          {source.tool && <button className="ml-auto flex items-center gap-1 rounded-md px-2 text-xs hover:bg-white/10" disabled={busy}
            onClick={loadText}><ClipboardPaste size={14} />读取剪贴板</button>}
          <button className={`${source.tool ? "" : "ml-auto"} rounded p-2 hover:bg-white/10 disabled:opacity-40`} title="还原原文"
            disabled={busy || text === original} onClick={() => { setText(original); setError(""); }}><Undo2 size={16} /></button>
          <button className="rounded p-2 hover:bg-white/10" title="关闭" onClick={close}><X size={16} /></button>
        </header>
        {source.kind !== "sha256" && <TextTools text={text} tool={tool} disabled={busy} update={update}
          select={value => { setError(""); setTool(value); }} fail={setError} />}
        <div className="flex min-h-24 flex-1 gap-2">
          <textarea autoFocus aria-label="操作文本" spellCheck={false} readOnly={busy || source.kind === "sha256"}
            className="min-w-0 flex-1 resize-none rounded-lg border border-white/10 bg-black/25 p-3 font-mono text-sm leading-relaxed"
            value={text} onChange={e => update(e.target.value)} />
          {tool === "generate" && <CodeImage text={text} />}
        </div>
        {error && <p role="alert" className="max-h-12 overflow-auto break-all text-xs text-rose-400">{error}</p>}
        <div className={tool ? "hidden" : "flex max-h-24 flex-wrap gap-1 overflow-auto"}>
          {actions.map(a => <button key={a.action} disabled={busy} onClick={() => run(a.action)}
            className={`rounded-md px-2 py-1 text-xs hover:bg-white/10 ${a.recommended ? "bg-amber-500/15 text-amber-300" : "bg-white/5 text-zinc-300"}`}>{a.label}</button>)}
        </div>
        <footer className="flex items-center gap-2 text-xs">
          {source.kind !== "sha256" && <button disabled={busy || !text} onClick={() => run("redact")}
            className="flex items-center gap-1 rounded-md bg-emerald-500/10 px-3 py-2 text-emerald-300 disabled:opacity-40"><ShieldCheck size={15} />脱敏</button>}
          {busy && <span role="status" className="text-zinc-400">处理中…</span>}
          <button disabled={busy || !text} onClick={() => run("copy")}
            className="ml-auto flex items-center gap-1 rounded-md bg-white/10 px-3 py-2 disabled:opacity-40"><Copy size={15} />复制</button>
          <button disabled={busy || !text} onClick={() => run("paste")}
            className="flex items-center gap-1 rounded-md bg-amber-400 px-3 py-2 font-medium text-zinc-950 disabled:opacity-40"><ClipboardPaste size={15} />粘贴</button>
        </footer>
      </div>
    </dialog>
  );
}
