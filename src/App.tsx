import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import {
  ClipboardList,
  Flame,
  Image as ImageIcon,
  Search,
  Settings,
  Terminal,
} from "lucide-react";
import ClipboardView from "./components/ClipboardView";
import LauncherView from "./components/LauncherView";
import MediaView from "./components/MediaView";
import SettingsView from "./components/SettingsView";
import type { AppStatus, FlintMode } from "./types/flint";

const MODES: { id: FlintMode; label: string; shortcut: string; icon: typeof Terminal }[] = [
  { id: "launcher", label: "启动器", shortcut: "Alt+Space", icon: Terminal },
  { id: "clipboard", label: "剪贴板", shortcut: "Alt+V", icon: ClipboardList },
  { id: "media", label: "媒体盒", shortcut: "Alt+D", icon: ImageIcon },
  { id: "settings", label: "设置", shortcut: "Ctrl+,", icon: Settings },
];

// Apple critically damped spring (damping ratio 1.0 -> bounce 0, snappy response)
const APPLE_SPRING = { type: "spring" as const, bounce: 0, duration: 0.28 };

export default function App() {
  const [mode, setMode] = useState<FlintMode>("launcher");
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [pendingMediaPath, setPendingMediaPath] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const refreshStatus = useCallback(() => {
    invoke<AppStatus>("get_app_status")
      .then(setStatus)
      .catch(() => {});
  }, []);

  useEffect(() => {
    refreshStatus();

    const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    const unlistenMode = inTauri
      ? listen<string>("flint://switch-mode", (event) => {
          const next = event.payload as FlintMode;
          if (
            next === "launcher" ||
            next === "clipboard" ||
            next === "media" ||
            next === "settings"
          ) {
            setMode(next);
          }
          setTimeout(() => inputRef.current?.focus(), 20);
        })
      : Promise.resolve(() => {});

    const unlistenClip = inTauri
      ? listen("flint://clipboard-updated", () => {
          refreshStatus();
        })
      : Promise.resolve(() => {});

    const handleContextMenu = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
        return;
      }
      e.preventDefault();
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "F5" || (e.ctrlKey && ["r", "p", "s"].includes(e.key.toLowerCase()))) {
        e.preventDefault();
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        if (query.trim() && (mode === "launcher" || mode === "clipboard")) {
          setQuery("");
        } else {
          invoke("hide_window").catch(() => {});
        }
      } else if (e.key === "Tab" && !(document.activeElement?.tagName === "TEXTAREA")) {
        e.preventDefault();
        setMode((prev) => {
          const idx = MODES.findIndex((m) => m.id === prev);
          return MODES[(idx + 1) % MODES.length].id;
        });
      } else if (e.ctrlKey && e.key === ",") {
        e.preventDefault();
        setMode("settings");
      } else if (e.ctrlKey && ["1", "2", "3", "4"].includes(e.key)) {
        e.preventDefault();
        setMode(MODES[Number(e.key) - 1].id);
      }
    };

    window.addEventListener("contextmenu", handleContextMenu);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("contextmenu", handleContextMenu);
      window.removeEventListener("keydown", handleKeyDown);
      unlistenMode.then((fn) => fn());
      unlistenClip.then((fn) => fn());
    };
  }, [refreshStatus, query, mode]);

  const handleSendImageToMedia = (path: string) => {
    setPendingMediaPath(path);
    setMode("media");
  };

  const resolvedLight =
    status?.theme === "light" ||
    (status?.theme === "system" &&
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-color-scheme: light)").matches);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedLight ? "light" : "dark";
  }, [resolvedLight]);

  const modesWithShortcuts = MODES.map((m) => {
    if (m.id === "launcher") return { ...m, shortcut: status?.shortcuts?.launcher ?? m.shortcut };
    if (m.id === "clipboard") return { ...m, shortcut: status?.shortcuts?.clipboard ?? m.shortcut };
    if (m.id === "media") return { ...m, shortcut: status?.shortcuts?.media ?? m.shortcut };
    return m;
  });

  return (
    <MotionConfig reducedMotion="user">
      <div className="h-screen w-screen p-2 select-none">
        <div className="flint-shell relative flex h-full w-full flex-col overflow-hidden rounded-[18px]">
          {/* Specular top edge catch-light (Apple Material §12) */}
          <div className="pointer-events-none absolute inset-x-6 top-0 h-px bg-gradient-to-r from-transparent via-amber-400/50 to-transparent" />

          {/* Top Search & Drag Region */}
          <div
            data-tauri-drag-region
            className="flex items-center gap-3 border-b border-white/10 px-4 py-3.5"
          >
            <div className="flint-pressable flex h-7 w-7 shrink-0 items-center justify-center rounded-[9px] bg-gradient-to-br from-amber-300 via-amber-500 to-orange-600 text-zinc-950 shadow-[0_2px_14px_-2px_rgba(245,158,11,0.6),inset_0_1px_0_rgba(255,255,255,0.45)]">
              <Flame className="h-4 w-4 stroke-[2.5]" />
            </div>
            <Search className="h-4 w-4 shrink-0 text-zinc-500" />
            <input
              ref={inputRef}
              autoFocus
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={
                mode === "launcher"
                  ? "搜索本地文件/应用/Git，支持拼音（wx）、f 仅搜文件、D:\\ 浏览目录、算术、:3000..."
                  : mode === "clipboard"
                  ? "FTS5 毫秒检索剪贴板历史（支持中英文、应用名、代码）..."
                  : mode === "media"
                  ? "拖入多张图片或读取剪贴板截图，支持批量压缩、转 WebP 与离线 OCR"
                  : "Flint 偏好设置 · 快捷键录制 · 自定义脱敏规则"
              }
              disabled={mode === "media" || mode === "settings"}
              className="w-full bg-transparent text-[15px] tracking-[-0.01em] text-zinc-100 placeholder:text-zinc-500 focus:outline-none disabled:opacity-55"
            />
            <AnimatePresence>
              {query && (
                <motion.button
                  initial={{ opacity: 0, scale: 0.9 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.9 }}
                  transition={APPLE_SPRING}
                  onClick={() => {
                    setQuery("");
                    inputRef.current?.focus();
                  }}
                  className="flint-pressable shrink-0 whitespace-nowrap rounded-md bg-white/8 px-2 py-0.5 text-[11px] font-medium text-zinc-300 hover:bg-white/14"
                >
                  清空
                </motion.button>
              )}
            </AnimatePresence>
            <kbd className="flint-keycap shrink-0 rounded-md border border-white/12 bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] font-medium text-zinc-400">
              Tab
            </kbd>
          </div>

          {/* Apple Segmented Mode Control + Dynamic Toast Pill */}
          <div className="flex items-center justify-between gap-2 border-b border-white/8 bg-white/[0.015] px-4 py-1.5">
            <div className="flint-segmented inline-flex items-center gap-0.5 rounded-[10px] p-0.5">
              {modesWithShortcuts.map((m) => {
                const Icon = m.icon;
                const active = mode === m.id;
                return (
                  <button
                    key={m.id}
                    onClick={() => {
                      setMode(m.id);
                      if (m.id === "launcher" || m.id === "clipboard") {
                        setTimeout(() => inputRef.current?.focus(), 10);
                      }
                    }}
                    className={`flint-pressable relative flex items-center gap-1.5 rounded-[8px] px-2.5 py-1 text-xs font-medium ${
                      active ? "text-amber-300" : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="flint-mode-pill"
                        transition={APPLE_SPRING}
                        className="absolute inset-0 rounded-[8px] bg-amber-500/16 ring-1 ring-amber-400/35 shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                      />
                    )}
                    <Icon className="relative z-10 h-3.5 w-3.5" />
                    <span className="relative z-10">{m.label}</span>
                    <span className="relative z-10 font-mono text-[10px] opacity-60">
                      {m.shortcut}
                    </span>
                  </button>
                );
              })}
            </div>

            <AnimatePresence mode="wait">
              {toast && (
                <motion.div
                  key={toast}
                  initial={{ opacity: 0, scale: 0.94, filter: "blur(4px)" }}
                  animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
                  exit={{ opacity: 0, scale: 0.95, filter: "blur(4px)" }}
                  transition={APPLE_SPRING}
                  className="max-w-[260px] truncate rounded-full border border-amber-400/30 bg-amber-500/15 px-3 py-0.5 text-[11px] font-medium text-amber-200 shadow-sm"
                >
                  {toast}
                </motion.div>
              )}
            </AnimatePresence>
          </div>

          {/* Main Content with Interruptible Spring Cross-Materialize */}
          <div className="min-h-0 flex-1 overflow-hidden">
            <AnimatePresence mode="wait" initial={false}>
              <motion.div
                key={mode}
                initial={{ opacity: 0, y: 4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -3 }}
                transition={{ type: "spring", bounce: 0, duration: 0.2 }}
                className="h-full"
              >
                {mode === "launcher" && (
                  <LauncherView
                    query={query}
                    onSetQuery={(next) => {
                      setQuery(next);
                      setTimeout(() => inputRef.current?.focus(), 10);
                    }}
                    onNotify={notify}
                  />
                )}
                {mode === "clipboard" && (
                  <ClipboardView
                    query={query}
                    initialPrivacyMask={status?.privacy_mask ?? false}
                    onNotify={notify}
                    onSendImageToMedia={handleSendImageToMedia}
                    onRefreshStatus={refreshStatus}
                  />
                )}
                {mode === "media" && (
                  <MediaView
                    initialImagePath={pendingMediaPath}
                    onClearInitialPath={() => setPendingMediaPath(null)}
                    onNotify={notify}
                    nativeOcrSupported={status?.media.native_ocr_supported ?? true}
                  />
                )}
                {mode === "settings" && (
                  <SettingsView
                    status={status}
                    onNotify={notify}
                    onRefreshStatus={refreshStatus}
                  />
                )}
              </motion.div>
            </AnimatePresence>
          </div>

          {/* Footer Status Bar */}
          <div className="flex items-center justify-between border-t border-white/8 bg-black/40 px-4 py-1.5 text-[11px] text-zinc-500">
            <div className="flex items-center gap-3 tabular-nums">
              <span className="font-medium text-zinc-400">
                Flint v{status?.version ?? "0.1.0"}
              </span>
              <span>剪贴板 {status?.db.clipboard_count ?? 0}</span>
              <span>片段 {status?.db.snippet_count ?? 0}</span>
              <span>
                文件{" "}
                {status?.indexing_files
                  ? `${(status?.indexed_files ?? 0).toLocaleString()} (索引中...)`
                  : (status?.indexed_files ?? 0).toLocaleString()}
              </span>
              {status?.portable_mode && (
                <span className="rounded-full bg-emerald-500/15 px-2 py-0.2 text-[10px] text-emerald-300">
                  Portable
                </span>
              )}
            </div>
            <div className="flex items-center gap-3 text-zinc-400/80">
              <span>Ctrl+1..4 切换</span>
              <span>Esc 清空/隐藏</span>
            </div>
          </div>
        </div>
      </div>
    </MotionConfig>
  );
}
