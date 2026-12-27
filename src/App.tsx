import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import {
  ClipboardList,
  Flame,
  Image as ImageIcon,
  Layers,
  Search,
  Settings,
  Terminal,
  Timer,
  X,
} from "lucide-react";
import ClipboardView from "./components/ClipboardView";
import LauncherView from "./components/LauncherView";
import MediaView from "./components/MediaView";
import SettingsView from "./components/SettingsView";
import type {
  ActiveTimerState,
  AppStatus,
  FlintMode,
  ScreenshotOcrResponse,
} from "./types/flint";

const MODES: { id: FlintMode; label: string; shortcut: string; icon: typeof Terminal }[] = [
  { id: "launcher", label: "启动器", shortcut: "Alt+Space", icon: Terminal },
  { id: "clipboard", label: "剪贴板", shortcut: "Alt+V", icon: ClipboardList },
  { id: "media", label: "媒体盒", shortcut: "Alt+D", icon: ImageIcon },
  { id: "settings", label: "设置", shortcut: "Ctrl+,", icon: Settings },
];

const APPLE_SPRING = { type: "spring" as const, bounce: 0, duration: 0.28 };

function formatCountdown(endsAtMs: number, nowMs: number): string {
  const remSec = Math.max(0, Math.ceil((endsAtMs - nowMs) / 1000));
  const m = Math.floor(remSec / 60);
  const s = remSec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export default function App() {
  const [mode, setMode] = useState<FlintMode>("launcher");
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [pendingMediaPath, setPendingMediaPath] = useState<string | null>(null);
  const [incomingOcr, setIncomingOcr] = useState<ScreenshotOcrResponse | null>(null);
  const [activeTimer, setActiveTimer] = useState<ActiveTimerState | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const inputRef = useRef<HTMLInputElement>(null);
  const toastTimerRef = useRef<number | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const refreshStatus = useCallback(() => {
    invoke<AppStatus>("get_app_status")
      .then((st) => {
        setStatus(st);
        setActiveTimer(st.active_timer ?? null);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!activeTimer) return;
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [activeTimer]);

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

    const unlistenPrefill = inTauri
      ? listen<string>("flint://prefill-query", (event) => {
          setMode("launcher");
          setQuery(event.payload ?? "");
          setTimeout(() => inputRef.current?.focus(), 25);
        })
      : Promise.resolve(() => {});

    const unlistenClip = inTauri
      ? listen("flint://clipboard-updated", () => {
          refreshStatus();
        })
      : Promise.resolve(() => {});

    const unlistenStack = inTauri
      ? listen("flint://paste-stack-updated", () => {
          refreshStatus();
        })
      : Promise.resolve(() => {});

    const unlistenTimer = inTauri
      ? listen<ActiveTimerState | null>("flint://timer-updated", (event) => {
          setActiveTimer(event.payload ?? null);
          setNowMs(Date.now());
        })
      : Promise.resolve(() => {});

    const unlistenOcr = inTauri
      ? listen<ScreenshotOcrResponse>("flint://ocr-result", (event) => {
          setIncomingOcr(event.payload);
          setMode("media");
          notify(`截屏 OCR 完成（识别出 ${event.payload.ocr.line_count} 行文字）`);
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
      unlistenPrefill.then((fn) => fn());
      unlistenClip.then((fn) => fn());
      unlistenStack.then((fn) => fn());
      unlistenTimer.then((fn) => fn());
      unlistenOcr.then((fn) => fn());
    };
  }, [refreshStatus, query, mode, notify]);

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

  useEffect(() => {
    const pct = Math.max(70, Math.min(100, status?.panel_opacity ?? 95));
    const base = pct / 100;
    const deep = Math.min(0.99, base + 0.03);
    document.documentElement.style.setProperty("--flint-opacity", base.toFixed(2));
    document.documentElement.style.setProperty("--flint-opacity-deep", deep.toFixed(2));
  }, [status?.panel_opacity]);

  const modesWithShortcuts = MODES.map((m) => {
    if (m.id === "launcher") return { ...m, shortcut: status?.shortcuts?.launcher ?? m.shortcut };
    if (m.id === "clipboard") return { ...m, shortcut: status?.shortcuts?.clipboard ?? m.shortcut };
    if (m.id === "media") return { ...m, shortcut: status?.shortcuts?.media ?? m.shortcut };
    return m;
  });

  const isSearchMode = mode === "launcher" || mode === "clipboard";

  return (
    <MotionConfig reducedMotion="user">
      <div className="h-screen w-screen p-2.5 select-none">
        <div className="flint-shell relative flex h-full w-full flex-col overflow-hidden rounded-[20px]">
          {/* Anodized micro-grain & luminous top edge specular catch-light */}
          <div className="flint-grain pointer-events-none absolute inset-0 z-0" />
          <div className="pointer-events-none absolute inset-x-10 top-0 z-20 h-px bg-gradient-to-r from-transparent via-amber-400/55 to-transparent" />

          {/* Hero Command Bar (Drag Region) */}
          <div
            data-tauri-drag-region
            className="relative z-10 flex items-center gap-3.5 px-5 pb-3 pt-4"
          >
            <div className="flint-pressable flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px] bg-gradient-to-br from-amber-300 via-amber-500 to-orange-600 text-zinc-950 shadow-[0_4px_18px_-3px_rgba(245,158,11,0.65),inset_0_1px_0_rgba(255,255,255,0.5)]">
              <Flame className="h-[18px] w-[18px] stroke-[2.4]" />
            </div>

            {isSearchMode ? (
              <div className="flex min-w-0 flex-1 items-center gap-2.5">
                <Search className="h-4 w-4 shrink-0 text-zinc-500" />
                <input
                  ref={inputRef}
                  autoFocus
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={
                    mode === "launcher"
                      ? "搜应用 / 文件 / IDE项目(p) / 书签(bm) / 窗口(w) / cron / timer / JWT / :3000"
                      : "检索剪贴板历史（中英文、代码、标签、来源应用）..."
                  }
                  className="w-full bg-transparent text-[15px] font-normal tracking-[-0.015em] text-zinc-100 placeholder:text-zinc-500 focus:outline-none"
                />
              </div>
            ) : (
              <div className="flex min-w-0 flex-1 flex-col">
                <span className="text-[15px] font-semibold tracking-[-0.015em] text-zinc-100">
                  {mode === "media" ? "媒体与离线 OCR 工作台" : "Flint 偏好设置"}
                </span>
                <span className="text-[11px] text-zinc-500">
                  {mode === "media"
                    ? "纯 Rust 批量压缩 · WebP 转码 · 去 EXIF · 全局 Alt+O 一键截屏 OCR"
                    : "全局快捷键 · 全局文本展开 · 透明度 · E2EE 端到端加密 WebDAV 同步"}
                </span>
              </div>
            )}

            <AnimatePresence>
              {isSearchMode && query && (
                <motion.button
                  initial={{ opacity: 0, scale: 0.9 }}
                  animate={{ opacity: 1, scale: 1 }}
                  exit={{ opacity: 0, scale: 0.9 }}
                  transition={APPLE_SPRING}
                  onClick={() => {
                    setQuery("");
                    inputRef.current?.focus();
                  }}
                  className="flint-pressable shrink-0 whitespace-nowrap rounded-lg bg-white/8 px-2.5 py-1 text-[11px] font-medium text-zinc-300 hover:bg-white/14"
                >
                  清空
                </motion.button>
              )}
            </AnimatePresence>

            <kbd className="flint-keycap shrink-0 rounded-md border border-white/12 bg-white/[0.06] px-2 py-0.5 font-mono text-[10px] font-medium text-zinc-400">
              Tab
            </kbd>
          </div>

          {/* Sleek Apple Segmented Navigation Rail + Dynamic Status / Timer / Toast Pill */}
          <div className="relative z-10 flex items-center justify-between gap-3 border-b border-white/[0.075] px-5 pb-2.5">
            <div className="flint-segmented inline-flex items-center gap-0.5 rounded-[11px] p-[3px]">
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
                    className={`flint-pressable relative flex items-center gap-1.5 rounded-[8px] px-3 py-1 text-[12px] font-medium ${
                      active ? "text-amber-300" : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="flint-mode-pill"
                        transition={APPLE_SPRING}
                        className="absolute inset-0 rounded-[8px] bg-white/[0.11] ring-1 ring-amber-400/30 shadow-[0_1px_4px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.16)]"
                      />
                    )}
                    <Icon className="relative z-10 h-3.5 w-3.5" />
                    <span className="relative z-10">{m.label}</span>
                    <span className="relative z-10 hidden font-mono text-[10px] opacity-55 sm:inline">
                      {m.shortcut}
                    </span>
                  </button>
                );
              })}
            </div>

            <div className="flex min-w-0 items-center justify-end gap-2">
              {activeTimer && (
                <div className="flex items-center gap-1 rounded-full border border-emerald-400/35 bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-medium text-emerald-200 tabular-nums">
                  <Timer className="h-3 w-3 text-emerald-300" />
                  <span className="max-w-[90px] truncate">{activeTimer.label}</span>
                  <span className="font-mono">{formatCountdown(activeTimer.ends_at_ms, nowMs)}</span>
                  <button
                    onClick={() => {
                      invoke("cancel_countdown_timer").catch(() => {});
                      notify("已取消倒计时");
                    }}
                    title="取消倒计时"
                    className="ml-0.5 text-emerald-300/70 hover:text-white"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>
              )}

              {(status?.paste_stack_count ?? 0) > 0 && (
                <button
                  onClick={() => setMode("clipboard")}
                  title="顺序粘贴栈中有待粘贴记录"
                  className="flint-pressable flex items-center gap-1 rounded-full border border-sky-400/35 bg-sky-500/15 px-2 py-0.5 text-[10px] font-medium text-sky-200 tabular-nums"
                >
                  <Layers className="h-3 w-3" /> 栈 {status?.paste_stack_count}
                </button>
              )}

              <AnimatePresence mode="wait">
                {toast ? (
                  <motion.div
                    key={toast}
                    initial={{ opacity: 0, scale: 0.94, filter: "blur(4px)" }}
                    animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
                    exit={{ opacity: 0, scale: 0.95, filter: "blur(4px)" }}
                    transition={APPLE_SPRING}
                    className="max-w-[260px] truncate rounded-full border border-amber-400/35 bg-amber-500/16 px-3 py-0.5 text-[11px] font-medium text-amber-200 shadow-sm"
                  >
                    {toast}
                  </motion.div>
                ) : (
                  <motion.div
                    key="telemetry"
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.16 }}
                    className="flex items-center gap-2 text-[11px] text-zinc-500 tabular-nums"
                  >
                    {status?.portable_mode && (
                      <span className="rounded-full bg-emerald-500/15 px-2 py-0.2 text-[10px] font-medium text-emerald-300">
                        Portable
                      </span>
                    )}
                    <span>剪贴板 {status?.db.clipboard_count ?? 0}</span>
                    <span className="opacity-35">·</span>
                    <span>
                      文件{" "}
                      {status?.indexing_files
                        ? `${(status?.indexed_files ?? 0).toLocaleString()}…`
                        : (status?.indexed_files ?? 0).toLocaleString()}
                    </span>
                    {status?.memory_mb ? (
                      <>
                        <span className="opacity-35">·</span>
                        <span>{status.memory_mb} MB</span>
                      </>
                    ) : null}
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </div>

          {/* Main Stage */}
          <div className="relative z-10 min-h-0 flex-1 overflow-hidden">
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
                    incomingOcr={incomingOcr}
                    onClearIncomingOcr={() => setIncomingOcr(null)}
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

          {/* Single Unified Footer HUD */}
          {mode !== "launcher" && (
            <div className="relative z-10 flex items-center justify-between border-t border-white/[0.075] bg-black/35 px-5 py-2 text-[11px] text-zinc-500">
              <div className="flex items-center gap-2.5 tabular-nums">
                <span className="font-medium text-zinc-400">
                  Flint v{status?.version ?? "0.3.0"}
                </span>
                <span className="opacity-35">·</span>
                <span>
                  {mode === "clipboard"
                    ? "Enter 粘贴 · Shift+Enter 脱敏 · 粘贴栈支持顺序出栈 · 右键打标签/OCR"
                    : mode === "media"
                    ? "支持多图拖拽批量处理 · 全局 Alt+O 截屏离线 OCR"
                    : "支持按键录制 · 端到端加密 WebDAV 同步 · 修改后点击右下角保存"}
                </span>
              </div>
              <div className="flex items-center gap-3 text-zinc-400/80">
                <span>Ctrl+1..4 切换</span>
                <span>Esc 隐藏</span>
              </div>
            </div>
          )}
        </div>
      </div>
    </MotionConfig>
  );
}
