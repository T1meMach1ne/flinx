import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Camera,
  Clipboard,
  Copy,
  FileImage,
  FolderOpen,
  Image as ImageIcon,
  Layers,
  ScanText,
  ShieldCheck,
  Sparkles,
  Upload,
  X,
} from "lucide-react";
import type {
  ImageMetadata,
  MediaAction,
  MediaProcessResult,
  OcrResult,
  ScreenshotOcrResponse,
} from "../types/flint";

interface MediaViewProps {
  initialImagePath: string | null;
  onClearInitialPath: () => void;
  incomingOcr?: ScreenshotOcrResponse | null;
  onClearIncomingOcr?: () => void;
  onNotify: (msg: string) => void;
  nativeOcrSupported: boolean;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export default function MediaView({
  initialImagePath,
  onClearInitialPath,
  incomingOcr,
  onClearIncomingOcr,
  onNotify,
  nativeOcrSupported,
}: MediaViewProps) {
  const [queue, setQueue] = useState<ImageMetadata[]>([]);
  const [activeIdx, setActiveIdx] = useState(0);
  const [manualPath, setManualPath] = useState("");
  const [quality, setQuality] = useState(82);
  const [maxDimension, setMaxDimension] = useState<number | null>(null);
  const [copyBack, setCopyBack] = useState(true);
  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<MediaProcessResult[]>([]);
  const [ocrResult, setOcrResult] = useState<OcrResult | null>(null);
  const [isDragOver, setIsDragOver] = useState(false);

  const activeImage = queue[activeIdx] ?? null;

  const loadFiles = async (paths: string[], append = false) => {
    const cleanPaths = paths
      .map((p) => p.trim().replace(/^"|"$/g, ""))
      .filter(Boolean);
    if (cleanPaths.length === 0) return;
    setBusy(true);
    setResults([]);
    setOcrResult(null);
    try {
      const loaded: ImageMetadata[] = [];
      for (const p of cleanPaths) {
        try {
          const meta = await invoke<ImageMetadata>("inspect_media_file", { path: p });
          loaded.push(meta);
        } catch {
          // skip unsupported non-image files in multi-drop
        }
      }
      if (loaded.length === 0) {
        onNotify("未检测到支持的图片文件（PNG/JPEG/WebP/BMP/GIF）");
        return;
      }
      setQueue((prev) => {
        if (!append) {
          setActiveIdx(0);
          return loaded;
        }
        const existing = new Set(prev.map((x) => x.path));
        const merged = [...prev, ...loaded.filter((x) => !existing.has(x.path))];
        return merged;
      });
      setManualPath(loaded[0].path);
      if (loaded.length > 1) {
        onNotify(`已加入 ${loaded.length} 张图片到批处理队列`);
      }
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (initialImagePath) {
      loadFiles([initialImagePath], false);
      onClearInitialPath();
    }
  }, [initialImagePath]);

  useEffect(() => {
    if (incomingOcr) {
      setQueue([incomingOcr.image]);
      setActiveIdx(0);
      setManualPath(incomingOcr.image.path);
      setResults([]);
      setOcrResult(incomingOcr.ocr);
      onClearIncomingOcr?.();
    }
  }, [incomingOcr]);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      return;
    }
    let unlisten: (() => void) | null = null;
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          if (event.payload.type === "over") {
            setIsDragOver(true);
          } else if (event.payload.type === "drop") {
            setIsDragOver(false);
            const paths = event.payload.paths;
            if (paths && paths.length > 0) {
              loadFiles(paths, true);
            }
          } else {
            setIsDragOver(false);
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
    } catch {
      // ignore outside Tauri
    }
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handlePickFiles = async () => {
    try {
      const paths = await invoke<string[]>("pick_image_files");
      if (paths.length > 0) {
        loadFiles(paths, queue.length > 0);
      }
    } catch (e) {
      onNotify(String(e));
    }
  };

  const handleLoadClipboardImage = async () => {
    setBusy(true);
    setResults([]);
    setOcrResult(null);
    try {
      const meta = await invoke<ImageMetadata>("load_clipboard_image_for_media");
      setQueue([meta]);
      setActiveIdx(0);
      setManualPath(meta.path);
      onNotify("已加载剪贴板截图");
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleScreenshotAndOcr = async () => {
    setBusy(true);
    setResults([]);
    setOcrResult(null);
    onNotify("请在屏幕上框选区域截图，完成后自动识别文字...");
    try {
      const res = await invoke<ScreenshotOcrResponse>("screenshot_and_ocr");
      setQueue([res.image]);
      setActiveIdx(0);
      setManualPath(res.image.path);
      setOcrResult(res.ocr);
      onNotify(`截图 OCR 完成（识别出 ${res.ocr.line_count} 行文字）`);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleProcess = async (action: MediaAction) => {
    if (queue.length === 0) return;
    setBusy(true);
    try {
      const resList = await invoke<MediaProcessResult[]>("process_media_batch", {
        paths: queue.map((q) => q.path),
        action,
        quality,
        maxDimension,
        copyLastToClipboard: copyBack,
      });
      setResults(resList);
      const totalOrig = resList.reduce((acc, r) => acc + r.original_bytes, 0);
      const totalOut = resList.reduce((acc, r) => acc + r.output_bytes, 0);
      const pct = totalOrig > 0 ? (((totalOrig - totalOut) / totalOrig) * 100).toFixed(1) : "0";
      onNotify(
        resList.length > 1
          ? `批量处理 ${resList.length} 张完成（总节省 ${pct}%）`
          : copyBack
          ? `处理完成（节省 ${pct}%），已写回剪贴板`
          : `处理完成（节省 ${pct}%）`
      );
    } catch (e) {
      onNotify(`处理失败: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleOcr = async () => {
    if (!activeImage) return;
    setBusy(true);
    try {
      const res = await invoke<OcrResult>("ocr_media_file", { path: activeImage.path });
      setOcrResult(res);
      onNotify(
        res.text.trim() ? `离线 OCR 完成，识别出 ${res.line_count} 行文字` : "未识别到文字内容"
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleCopyText = async (text: string, redact: boolean) => {
    await invoke("copy_text", { text, redact, autoPaste: false });
    onNotify(redact ? "OCR 文本已脱敏并复制" : "OCR 文本已复制");
  };

  const removeFromQueue = (idx: number) => {
    setQueue((prev) => {
      const next = prev.filter((_, i) => i !== idx);
      setActiveIdx((cur) => Math.max(0, Math.min(cur, next.length - 1)));
      return next;
    });
  };

  return (
    <div className="flint-scroll-mask flex h-full flex-col gap-3 overflow-y-auto p-3.5">
      {/* Top Loader Bar */}
      <div className="flex items-center gap-1.5">
        <button
          onClick={handlePickFiles}
          disabled={busy}
          className="flint-pressable flex shrink-0 items-center gap-1.5 rounded-lg bg-amber-500/20 px-2.5 py-1.5 text-xs font-medium text-amber-200 hover:bg-amber-500/30 disabled:opacity-50"
        >
          <FolderOpen className="h-3.5 w-3.5" /> 选择图片
        </button>
        <button
          onClick={handleLoadClipboardImage}
          disabled={busy}
          className="flint-pressable flex shrink-0 items-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1.5 text-xs text-zinc-200 hover:bg-white/10 disabled:opacity-50"
        >
          <Clipboard className="h-3.5 w-3.5" /> 剪贴板
        </button>
        {nativeOcrSupported && (
          <button
            onClick={handleScreenshotAndOcr}
            disabled={busy}
            className="flint-pressable flex shrink-0 items-center gap-1.5 rounded-lg bg-emerald-500/20 px-2.5 py-1.5 text-xs font-medium text-emerald-200 hover:bg-emerald-500/30 disabled:opacity-50"
          >
            <Camera className="h-3.5 w-3.5" /> 截屏 OCR
          </button>
        )}
        <input
          value={manualPath}
          onChange={(e) => setManualPath(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") loadFiles([manualPath], false);
          }}
          placeholder="或粘贴本地路径后 Enter..."
          className="min-w-0 flex-1 rounded-lg border border-white/10 bg-black/35 px-2.5 py-1.5 text-xs text-zinc-200 placeholder:text-zinc-500 focus:border-amber-500/50 focus:outline-none"
        />
      </div>

      {/* Dropzone or Loaded Studio Workbench */}
      {!activeImage ? (
        <div
          className={`relative flex flex-1 flex-col items-center justify-center rounded-2xl border p-8 text-center transition ${
            isDragOver
              ? "border-amber-400/70 bg-amber-500/10 shadow-[inset_0_0_40px_rgba(245,158,11,0.12)]"
              : "border-white/10 bg-white/[0.02]"
          }`}
        >
          {/* Architectural viewfinder corner brackets */}
          <span className="pointer-events-none absolute left-4 top-4 h-4 w-4 rounded-tl-md border-l-2 border-t-2 border-amber-400/45" />
          <span className="pointer-events-none absolute right-4 top-4 h-4 w-4 rounded-tr-md border-r-2 border-t-2 border-amber-400/45" />
          <span className="pointer-events-none absolute bottom-4 left-4 h-4 w-4 rounded-bl-md border-b-2 border-l-2 border-amber-400/45" />
          <span className="pointer-events-none absolute bottom-4 right-4 h-4 w-4 rounded-br-md border-b-2 border-r-2 border-amber-400/45" />

          <div className="mb-3 flex h-12 w-12 items-center justify-center rounded-2xl border border-amber-400/25 bg-amber-500/12 text-amber-300 shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]">
            <Upload className="h-5 w-5" />
          </div>
          <div className="text-[14px] font-medium tracking-[-0.01em] text-zinc-100">
            拖入单张或多张图片，即刻批量处理
          </div>
          <p className="mt-1.5 max-w-md text-xs leading-relaxed text-zinc-500">
            纯 Rust 本地极速压缩（oxipng / WebP / JPEG）、清除 EXIF 隐私元数据，以及{" "}
            {nativeOcrSupported ? "Windows WinRT 零依赖离线 OCR" : "离线 OCR"}
          </p>
        </div>
      ) : (
        <div className="flex flex-1 flex-col gap-2.5">
          {/* Batch Queue Strip when multiple images loaded */}
          {queue.length > 1 && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-white/8 bg-white/[0.02] px-2.5 py-1.5">
              <div className="flex items-center gap-1.5 overflow-x-auto">
                <span className="flex shrink-0 items-center gap-1 text-[11px] font-medium text-amber-300">
                  <Layers className="h-3.5 w-3.5" /> {queue.length} 张
                </span>
                {queue.map((img, i) => (
                  <div
                    key={img.path}
                    onClick={() => setActiveIdx(i)}
                    className={`flex shrink-0 cursor-pointer items-center gap-1.5 rounded-lg border px-1.5 py-0.5 text-[11px] transition ${
                      i === activeIdx
                        ? "border-amber-400/50 bg-amber-500/15 text-amber-100"
                        : "border-white/8 bg-black/30 text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    <img
                      src={img.preview_data_url}
                      alt=""
                      className="h-4 w-4 rounded object-cover"
                    />
                    <span className="max-w-[90px] truncate">{img.file_name}</span>
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        removeFromQueue(i);
                      }}
                      className="text-zinc-500 hover:text-red-300"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>
                ))}
              </div>
              <button
                onClick={() => {
                  setQueue([]);
                  setResults([]);
                  setOcrResult(null);
                }}
                className="shrink-0 text-[11px] text-zinc-500 hover:text-zinc-200"
              >
                清空
              </button>
            </div>
          )}

          {/* Active Image Studio Card */}
          <div className="flint-card flex gap-4 rounded-2xl p-3.5">
            <div className="flint-checkerboard flex h-36 w-44 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-white/10 bg-black/45 p-2">
              <img
                src={activeImage.preview_data_url}
                alt={activeImage.file_name}
                className="max-h-full max-w-full rounded object-contain shadow-md"
              />
            </div>

            <div className="flex min-w-0 flex-1 flex-col justify-between gap-2">
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-100">
                    <FileImage className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                    <span className="truncate">{activeImage.file_name}</span>
                  </div>
                  <div className="mt-1 text-[11px] text-zinc-400">
                    {activeImage.width} × {activeImage.height} px · {activeImage.format} ·{" "}
                    {formatBytes(activeImage.size_bytes)}
                  </div>
                </div>
                {queue.length === 1 && (
                  <button
                    onClick={() => {
                      setQueue([]);
                      setResults([]);
                      setOcrResult(null);
                    }}
                    className="rounded p-1 text-zinc-500 hover:bg-white/10 hover:text-zinc-200"
                    title="移除图片"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>

              {/* Options */}
              <div className="flex flex-wrap items-center gap-3 text-[11px] text-zinc-400">
                <label className="flex items-center gap-1.5">
                  <span>质量 {quality}%</span>
                  <input
                    type="range"
                    min={30}
                    max={100}
                    value={quality}
                    onChange={(e) => setQuality(Number(e.target.value))}
                    className="w-20 accent-amber-500"
                  />
                </label>
                <label className="flex items-center gap-1.5">
                  <span>尺寸上限</span>
                  <select
                    value={maxDimension ?? ""}
                    onChange={(e) =>
                      setMaxDimension(e.target.value ? Number(e.target.value) : null)
                    }
                    className="rounded border border-white/10 bg-zinc-900 px-1.5 py-0.5 text-[11px] text-zinc-200"
                  >
                    <option value="">原尺寸</option>
                    <option value="1920">1920px</option>
                    <option value="1280">1280px</option>
                    <option value="800">800px</option>
                  </select>
                </label>
                <label className="flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={copyBack}
                    onChange={(e) => setCopyBack(e.target.checked)}
                    className="accent-amber-500"
                  />
                  <span>写回剪贴板</span>
                </label>
              </div>

              {/* Action buttons */}
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  onClick={() => handleProcess("compress")}
                  disabled={busy}
                  className="flex items-center gap-1 rounded-lg bg-amber-500/20 px-2.5 py-1 text-[11px] font-medium text-amber-200 hover:bg-amber-500/30 disabled:opacity-50"
                >
                  <Sparkles className="h-3 w-3" />{" "}
                  {queue.length > 1 ? `批量压缩 (${queue.length})` : "智能压缩"}
                </button>
                <button
                  onClick={() => handleProcess("convert_webp")}
                  disabled={busy}
                  className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-zinc-200 hover:bg-white/10 disabled:opacity-50"
                >
                  {queue.length > 1 ? "批量 WebP" : "转 WebP"}
                </button>
                <button
                  onClick={() => handleProcess("convert_jpeg")}
                  disabled={busy}
                  className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-zinc-200 hover:bg-white/10 disabled:opacity-50"
                >
                  {queue.length > 1 ? "批量 JPEG" : "转 JPEG"}
                </button>
                <button
                  onClick={() => handleProcess("strip_exif")}
                  disabled={busy}
                  className="rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-zinc-200 hover:bg-white/10 disabled:opacity-50"
                >
                  去 EXIF
                </button>
                <button
                  onClick={handleOcr}
                  disabled={busy || !nativeOcrSupported}
                  className="flex items-center gap-1 rounded-lg bg-emerald-500/20 px-2.5 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/30 disabled:opacity-40"
                >
                  <ScanText className="h-3 w-3" /> 离线 OCR
                </button>
              </div>
            </div>
          </div>

          {/* Process Results */}
          {results.length > 0 && (
            <div className="space-y-1.5 rounded-xl border border-emerald-500/25 bg-emerald-500/10 p-3 text-xs text-emerald-200">
              {results.map((r) => (
                <div key={r.output_path} className="flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 font-medium">
                      <ImageIcon className="h-3.5 w-3.5 shrink-0" />
                      <span>
                        {formatBytes(r.original_bytes)} → {formatBytes(r.output_bytes)}
                      </span>
                      <span className="rounded bg-emerald-500/25 px-1.5 py-0.5 text-[10px]">
                        {r.saved_percent >= 0
                          ? `减少 ${r.saved_percent}%`
                          : `增加 ${Math.abs(r.saved_percent)}%`}
                      </span>
                      <span className="text-[11px] text-emerald-300/70">
                        {r.width}×{r.height} {r.format}
                      </span>
                    </div>
                    <div className="truncate text-[10px] text-emerald-300/70">{r.output_path}</div>
                  </div>
                  <button
                    onClick={() => invoke("reveal_in_explorer", { path: r.output_path })}
                    className="flex shrink-0 items-center gap-1 rounded-lg bg-emerald-500/20 px-2 py-1 text-[11px] hover:bg-emerald-500/30"
                  >
                    <FolderOpen className="h-3 w-3" /> 定位
                  </button>
                </div>
              ))}
            </div>
          )}

          {/* OCR Result */}
          {ocrResult && (
            <div className="flex flex-1 flex-col gap-2 rounded-xl border border-white/10 bg-black/35 p-3">
              <div className="flex items-center justify-between text-[11px] text-zinc-400">
                <span>
                  离线 OCR 识别结果（{ocrResult.line_count} 行 · {ocrResult.language}）
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    onClick={() => handleCopyText(ocrResult.text, false)}
                    className="flex items-center gap-1 rounded bg-white/10 px-2 py-0.5 text-zinc-200 hover:bg-white/15"
                  >
                    <Copy className="h-3 w-3" /> 复制全文
                  </button>
                  <button
                    onClick={() => handleCopyText(ocrResult.text, true)}
                    className="flex items-center gap-1 rounded bg-emerald-500/20 px-2 py-0.5 text-emerald-200 hover:bg-emerald-500/30"
                  >
                    <ShieldCheck className="h-3 w-3" /> 脱敏复制
                  </button>
                </div>
              </div>
              <pre className="min-h-[80px] flex-1 overflow-auto whitespace-pre-wrap break-all font-mono text-xs text-zinc-200 select-text">
                {ocrResult.text || "（未检测到文字）"}
              </pre>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
