import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
const QRCodeCanvas = lazy(() => import("qrcode.react").then(m => ({ default: m.QRCodeCanvas })));
import { Braces, Check, Copy, Database, ExternalLink, Languages, QrCode, Regex, Search, Square, Volume2 } from "lucide-react";

import { type Tool, toolLabels, webAddress } from "./textCommands";
const toolIcons = { sql: Database, regex: Regex, validate: Braces, generate: QrCode };
const button = "flex shrink-0 items-center justify-center gap-1 rounded-md px-2 text-xs hover:bg-white/10 disabled:opacity-40 aria-pressed:bg-amber-500/15 aria-pressed:text-amber-300";


function PatternTest({ text }: { text: string }) {
  const [pattern, setPattern] = useState("");
  const [flags, setFlags] = useState("g");
  const [result, setResult] = useState("");
  useEffect(() => {
    setResult("");
    if (!pattern) return;
    let worker: Worker | undefined;
    let timeout: number;
    const timer = window.setTimeout(() => {
      worker = new Worker(new URL("./regex.worker.ts", import.meta.url), { type: "module" });
      const finish = (value: string) => {
        clearTimeout(timeout);
        worker?.terminate();
        setResult(value);
      };
      worker.onmessage = ({ data }) => finish(data.error || (data.rows.length ? data.rows.join("\n") : "无匹配"));
      worker.onerror = () => finish("正则测试启动失败");
      timeout = window.setTimeout(() => finish("匹配超时，已停止"), 1000);
      worker.postMessage({ text, pattern, flags });
    }, 180);
    return () => { clearTimeout(timer); clearTimeout(timeout); worker?.terminate(); };
  }, [pattern, flags, text]);
  return <>
    <div className="flex items-center gap-1">
      <input aria-label="正则表达式" value={pattern} onChange={e => setPattern(e.target.value)}
        className="min-w-0 flex-1 rounded-md border border-white/15 bg-black/20 px-2 font-mono" placeholder="正则表达式" />
      {["i", "m", "s", "u"].map(flag => <button key={flag} className={button} aria-pressed={flags.includes(flag)}
        title={({ i: "忽略大小写", m: "多行", s: "点号匹配换行", u: "Unicode" } as Record<string,string>)[flag]}
        onClick={() => setFlags(flags.includes(flag) ? flags.replace(flag, "") : flags + flag)}>{flag}</button>)}
    </div>
    {result && <pre role="status" className="max-h-20 select-text overflow-auto whitespace-pre-wrap break-all text-xs">{result}</pre>}
  </>;
}

function JsonCheck({ text }: { text: string }) {
  if (!text) return null;
  try {
    JSON.parse(text);
    return <span role="status" className="flex items-center gap-1 text-emerald-400"><Check size={14} />JSON 有效</span>;
  } catch (error) {
    return <span role="alert" className="select-text break-all text-rose-400">{String(error)}</span>;
  }
}

export function CodeImage({ text }: { text: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [message, setMessage] = useState("");
  useEffect(() => setMessage(""), [text]);
  if (!text) return null;
  if (new TextEncoder().encode(text).length > 2048) return <p role="alert" className="text-xs text-rose-400">二维码内容超过 2048 字节</p>;
  return <div className="flex min-h-0 shrink-0 flex-col items-center gap-1">
    <Suspense fallback={<span>生成中…</span>}>
    <QRCodeCanvas ref={canvas} value={text} marginSize={4} level="M" size={640}
      style={{ width: "min(26vh, 200px)", height: "min(26vh, 200px)" }} />
    <button className={button} onClick={async () => {
      try {
        const png = canvas.current!.toDataURL("image/png").split(",")[1];
        await invoke("copy_qr_image", { png });
        setMessage("已复制");
      } catch (e) { setMessage(String(e)); }
    }}><Copy size={14} />{message || "复制二维码"}</button>
    </Suspense>
  </div>;
}

export default function TextTools({ text, tool, select, update, disabled, fail }: {
  text: string; tool?: Tool; select: (value?: Tool) => void; update: (s: string) => void;
  disabled: boolean; fail: (message: string) => void;
}) {
  const dialects = ["sql", "mysql", "postgresql", "sqlite", "transactsql", "plsql"] as const;
  const [dialect, setDialect] = useState<typeof dialects[number]>("sql");
  const [reading, setReading] = useState(false);
  const [formatting, setFormatting] = useState(false);
  const current = useRef(0);
  const address = webAddress(text);
  const chinese = /[\u3400-\u9fff]/.test(text);
  useEffect(() => { window.speechSynthesis?.getVoices(); }, []);
  const blank = disabled || !text.trim();
  useEffect(() => {
    current.current++;
    setReading(false);
    setFormatting(false);
    return () => { current.current++; window.speechSynthesis?.cancel(); };
  }, [text, tool]);
  async function open(url: string) {
    try {
      if (url.length > 8000) throw Error("网址过长，请缩短文本");
      await invoke("open_url", { url });
    } catch (e) { fail(String(e)); }
  }
  function speak() {
    const synth = window.speechSynthesis;
    if (!synth) return fail("当前环境不支持朗读");
    if (reading) { synth.cancel(); setReading(false); return; }
    const lang = chinese ? "zh" : "en";
    const voice = synth.getVoices().find(v => v.localService && v.lang.startsWith(lang));
    if (!voice) return fail("未找到对应的本地语音，请检查系统语音包");
    const speech = new SpeechSynthesisUtterance(text);
    speech.voice = voice;
    speech.lang = voice.lang;
    speech.onend = () => setReading(false);
    speech.onerror = e => {
      setReading(false);
      if (!["canceled", "interrupted"].includes(e.error)) fail("朗读失败");
    };
    setReading(true);
    synth.speak(speech);
  }
  async function formatSql() {
    const seq = ++current.current;
    if (text.length > 100000) return fail("SQL 超过 10 万字符");
    setFormatting(true);
    try {
      const { format } = await import("sql-formatter");
      if (seq === current.current) update(format(text, { language: dialect, keywordCase: "upper" }));
    } catch (e) { if (seq === current.current) fail(String(e)); }
    finally { if (seq === current.current) setFormatting(false); }
  }
  return <div className="flex shrink-0 flex-col gap-1 text-xs">
    <div className="flex flex-wrap items-center gap-1">
      {address && <button className={button + " text-sky-300"} onClick={() => open(address)} title={address}><ExternalLink size={14} />打开链接</button>}
      <button className={button} disabled={blank} title="用 Google 翻译在浏览器中打开选中文本"
        onClick={() => open("https://translate.google.com/?" + new URLSearchParams({ sl: "auto", tl: chinese ? "en" : "zh-CN", text, op: "translate" }))}>
        <Languages size={15} />{chinese ? "译为英文" : "译为中文"}</button>
      <button className={button} disabled={blank} title="用 Bing 搜索当前文本"
        onClick={() => open("https://www.bing.com/search?" + new URLSearchParams({ q: text }))}><Search size={14} />网页搜索</button>
      <button className={button} disabled={blank} onClick={speak}>{reading ? <Square size={14} /> : <Volume2 size={14} />}{reading ? "停止" : "朗读"}</button>
      {(Object.keys(toolLabels) as Tool[]).map(id => {
        const Icon = toolIcons[id];
        return <button key={id} className={button} aria-pressed={id === tool} title={toolLabels[id]}
          onClick={() => select(id === tool ? undefined : id)}><Icon size={14} />{toolLabels[id]}</button>;
      })}
    </div>
    {tool === "regex" && <PatternTest text={text} />}
    {tool === "validate" && <JsonCheck text={text} />}
    {tool === "sql" && <div className="flex gap-2">
      <select aria-label="SQL 方言" value={dialect} className="rounded bg-zinc-800 px-2 text-zinc-100" onChange={e => setDialect(dialects[e.target.selectedIndex])}>
        {dialects.map(d => <option key={d} value={d}>{d.toUpperCase()}</option>)}
      </select>
      <button className={button + " bg-amber-500/15 text-amber-300"} disabled={blank || formatting} onClick={formatSql}><Database size={14} />格式化</button>
    </div>}
  </div>;
}
