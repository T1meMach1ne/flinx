import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "motion/react";
import { Copy, File, Folder, X } from "lucide-react";
import { directoryQuery, primary } from "../../platform";
import type { FilePreview } from "../../types/flinx";
import { formatFileSize, formatModifiedTime } from "./helpers";
import type { UnifiedItem } from "./types";

interface PreviewPaneProps {
  open: boolean;
  canPreview: boolean;
  activeItem: UnifiedItem | undefined;
  previewTargetPath: string | null;
  previewData: FilePreview | null;
  previewLoading: boolean;
  previewError: string | null;
  highlightLine?: number | null;
  onClose: () => void;
  onCopyValue: (val: string, label: string) => void;
  onSetQuery: (next: string) => void;
  onNotify: (msg: string) => void;
}

export function PreviewPane({
  open,
  canPreview,
  activeItem,
  previewTargetPath,
  previewData,
  previewLoading,
  previewError,
  highlightLine,
  onClose,
  onCopyValue,
  onSetQuery,
  onNotify,
}: PreviewPaneProps) {
  return (
    <AnimatePresence initial={false}>
      {open && canPreview && activeItem && (
        <motion.aside
          initial={{ opacity: 0, width: 0 }}
          animate={{ opacity: 1, width: "44%" }}
          exit={{ opacity: 0, width: 0 }}
          transition={{ type: "spring", bounce: 0, duration: 0.24 }}
          className="flex h-full shrink-0 flex-col overflow-hidden border-l border-white/[0.08] bg-black/25"
        >
          {previewTargetPath ? (
            <div className="flex h-full min-w-0 flex-col p-3 gap-2">
              <div className="flex items-start justify-between gap-2 border-b border-white/[0.07] pb-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <span className="truncate text-sm font-medium text-zinc-100">
                      {previewData?.name ?? previewTargetPath.split(/[\\/]/).pop()}
                    </span>
                    {previewData?.language && (
                      <span className="shrink-0 rounded bg-amber-500/15 px-1.5 py-0.5 font-mono text-[11px] text-amber-300">
                        {previewData.language}
                      </span>
                    )}
                  </div>
                  <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-zinc-400 tabular-nums">
                    {previewData && !previewData.is_dir && (
                      <span>{formatFileSize(previewData.size_bytes)}</span>
                    )}
                    {previewData?.is_dir && previewData.dir_total_count != null && (
                      <span>共 {previewData.dir_total_count} 项</span>
                    )}
                    {previewData?.line_count != null && (
                      <>
                        <span className="opacity-40">·</span>
                        <span>
                          {previewData.line_count}
                          {previewData.truncated ? "+" : ""} 行
                        </span>
                      </>
                    )}
                    {previewData?.image_width && previewData?.image_height && (
                      <>
                        <span className="opacity-40">·</span>
                        <span>
                          {previewData.image_width}×{previewData.image_height}
                        </span>
                      </>
                    )}
                    {formatModifiedTime(previewData?.modified_at) && (
                      <>
                        <span className="opacity-40">·</span>
                        <span>{formatModifiedTime(previewData?.modified_at)}</span>
                      </>
                    )}
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  {previewData?.kind === "text" && previewData.text_content && (
                    <button
                      type="button"
                      onClick={() => onCopyValue(previewData.text_content!, "预览内容")}
                      title="复制预览文本"
                      className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={onClose}
                    title={`关闭预览 (${primary}+P)`}
                    className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              {previewLoading ? (
                <div className="flex flex-1 items-center justify-center text-xs text-zinc-500">
                  正在读取预览...
                </div>
              ) : previewError ? (
                <div className="flex flex-1 items-center justify-center px-3 text-center text-xs text-zinc-500">
                  无法预览：{previewError}
                </div>
              ) : previewData?.kind === "text" ? (
                <div className="flex min-h-0 flex-1 flex-col gap-1.5">
                  <pre className="min-h-0 flex-1 overflow-auto whitespace-pre rounded-xl border border-white/[0.07] bg-black/40 p-2.5 font-mono text-xs leading-relaxed text-zinc-200 select-text">
                    {(previewData.text_content ?? "").split("\n").map((line, i) => {
                      const lineNo = i + 1;
                      const isHit = highlightLine != null && lineNo === highlightLine;
                      return (
                        <div
                          key={i}
                          className={`flex gap-2.5 rounded px-1 ${
                            isHit ? "bg-amber-500/20 text-amber-100 ring-1 ring-amber-400/35" : ""
                          }`}
                        >
                          <span
                            className={`w-6 shrink-0 select-none text-right tabular-nums ${
                              isHit ? "font-semibold text-amber-300" : "text-zinc-600"
                            }`}
                          >
                            {lineNo}
                          </span>
                          <span className="min-w-0 flex-1 whitespace-pre-wrap break-all">
                            {line || " "}
                          </span>
                        </div>
                      );
                    })}
                  </pre>
                  {previewData.truncated && (
                    <div className="text-[11px] text-zinc-500">
                      已截取前 120 行 / 32 KB · 按 Enter 用默认程序打开完整文件
                    </div>
                  )}
                </div>
              ) : previewData?.kind === "image" && previewData.image_data_url ? (
                <div className="flex flex-1 items-center justify-center rounded-xl border border-white/[0.07] bg-black/35 p-3">
                  <img
                    src={previewData.image_data_url}
                    alt={previewData.name}
                    className="max-h-full max-w-full rounded-lg object-contain shadow-md"
                  />
                </div>
              ) : previewData?.kind === "dir" ? (
                <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto rounded-xl border border-white/[0.07] bg-black/30 p-2">
                  {previewData.dir_entries.length === 0 ? (
                    <div className="flex flex-1 items-center justify-center text-xs text-zinc-500">
                      空目录
                    </div>
                  ) : (
                    previewData.dir_entries.map((entry) => {
                      const isSubDir = entry.endsWith("/");
                      const cleanName = isSubDir ? entry.slice(0, -1) : entry;
                      const fullPath = directoryQuery(previewData.path) + cleanName;
                      return (
                        <button
                          key={entry}
                          type="button"
                          onClick={() => {
                            if (isSubDir) {
                              onSetQuery(directoryQuery(fullPath));
                            } else {
                              invoke("open_file_entry", {
                                path: fullPath,
                                reveal: false,
                                query: null,
                              }).catch((e) => onNotify(String(e)));
                            }
                          }}
                          className="flinx-pressable flex items-center gap-2 rounded-lg px-2 py-1 text-left text-xs text-zinc-300 hover:bg-white/8 hover:text-zinc-100"
                        >
                          {isSubDir ? (
                            <Folder className="h-3.5 w-3.5 shrink-0 text-amber-300" />
                          ) : (
                            <File className="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                          )}
                          <span className="truncate font-mono">{cleanName}</span>
                        </button>
                      );
                    })
                  )}
                  {previewData.truncated && (
                    <div className="px-2 pt-1 text-[11px] text-zinc-500">
                      仅展示前 24 项 · 按 → 钻取全部内容
                    </div>
                  )}
                </div>
              ) : previewData?.kind === "binary" ? (
                <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-white/[0.07] bg-black/30 p-4 text-center">
                  <File className="h-8 w-8 text-zinc-500" />
                  <div className="text-xs font-medium text-zinc-300">
                    二进制文件，不支持文本预览
                  </div>
                  <div className="break-all font-mono text-[11px] text-zinc-500">
                    {previewData.path}
                  </div>
                </div>
              ) : null}
            </div>
          ) : activeItem.kind === "snippet" || activeItem.kind === "script" ? (
            <div className="flex h-full min-w-0 flex-col gap-2 p-3">
              <div className="flex items-center justify-between gap-2 border-b border-white/[0.07] pb-2">
                <span className="truncate text-sm font-medium text-zinc-100">
                  {activeItem.data.title}
                </span>
                <button
                  type="button"
                  onClick={onClose}
                  title={`关闭预览 (${primary}+P)`}
                  className="flinx-pressable rounded-md p-1 text-zinc-400 hover:bg-white/10 hover:text-zinc-100"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
              <pre className="min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl border border-white/[0.07] bg-black/40 p-2.5 font-mono text-xs leading-relaxed text-zinc-200 select-text">
                {activeItem.kind === "snippet"
                  ? activeItem.data.body
                  : activeItem.data.rendered_preview ?? activeItem.data.script}
              </pre>
            </div>
          ) : null}
        </motion.aside>
      )}
    </AnimatePresence>
  );
}
