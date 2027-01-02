import { isMac, primary, primaryPressed, launcherKey, clipboardKey } from "./platform";
import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import {
  ArrowUpCircle,
  ClipboardList,
  Layers,
  Copy,
  Square,
  Search,
  Settings,
  Terminal,
  Timer,
  X,
} from "lucide-react";
import flinxIcon from "./assets/flinx-icon.png";
import LauncherView from "./components/LauncherView";
import type { QuickSource } from "./components/QuickActions";
import type {
  ActiveTimerState,
  AppStatus,
  FlinxMode,
  UpdateCheckResult,
} from "./types/flinx";

const MODES: { id: FlinxMode; label: string; shortcut: string; icon: typeof Terminal }[] = [
  { id: "launcher", label: "启动器", shortcut: launcherKey, icon: Terminal },
  { id: "clipboard", label: "剪贴板", shortcut: clipboardKey, icon: ClipboardList },
  { id: "settings", label: "设置", shortcut: `${primary}+,`, icon: Settings },
];

const APPLE_SPRING = { type: "spring" as const, bounce: 0, duration: 0.28 };

const panel = isTauri() ? getCurrentWindow() : null;
const QuickActions = lazy(() => import("./components/QuickActions"));
const ClipboardView = lazy(() => import("./components/ClipboardView"));
const SettingsView = lazy(() => import("./components/SettingsView"));
const RESIZE_AREAS = {
  North: "inset-x-3 top-0 h-1.5 cursor-ns-resize",
  South: "inset-x-3 bottom-0 h-1.5 cursor-ns-resize",
  East: "inset-y-3 right-0 w-1.5 cursor-ew-resize",
  West: "inset-y-3 left-0 w-1.5 cursor-ew-resize",
  NorthEast: "right-0 top-0 size-3 cursor-nesw-resize",
  NorthWest: "left-0 top-0 size-3 cursor-nwse-resize",
  SouthEast: "right-0 bottom-0 size-3 cursor-nwse-resize",
  SouthWest: "left-0 bottom-0 size-3 cursor-nesw-resize",
};

function formatCountdown(endsAtMs: number, nowMs: number): string {
  const remSec = Math.max(0, Math.ceil((endsAtMs - nowMs) / 1000));
  const m = Math.floor(remSec / 60);
  const s = remSec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export default function App() {
  const [quick, setQuick] = useState<QuickSource | null>(null);
  const quickId = useRef(0);
  useEffect(() => {
    if (!isTauri()) return;
    const sub = listen<[QuickSource["kind"], string]>("flinx://quick-action", ({ payload: [kind, text] }) => {
      quickId.current++;
      setQuick({ kind, text, global: true });
    });
    const clear = () => setQuick(null);
    window.addEventListener("blur", clear);
    return () => {
      sub.then(unlisten => unlisten());
      window.removeEventListener("blur", clear);
    };
  }, []);
  const [mode, setMode] = useState<FlinxMode>("launcher");
  const [settingsMounted, setSettingsMounted] = useState(false);
  const [maximized, setMaximized] = useState(false);
  const [previewOpacity, setPreviewOpacity] = useState<number>();
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [activeTimer, setActiveTimer] = useState<ActiveTimerState | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const [availableUpdate, setAvailableUpdate] = useState<UpdateCheckResult | null>(null);
  const [updateCheckSeq, setUpdateCheckSeq] = useState(0);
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
    if (mode === "settings" || updateCheckSeq > 0) {
      setSettingsMounted(true);
    }
  }, [mode, updateCheckSeq]);

  useEffect(() => {
    if (!panel) return;
    const update = () => panel.isMaximized().then(setMaximized).catch(() => {});
    void update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  useEffect(() => {
    if (!activeTimer) return;
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [activeTimer]);

  useEffect(() => {
    refreshStatus();

    const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (inTauri) {
      invoke<UpdateCheckResult | null>("get_cached_update")
        .then((cached) => {
          if (cached?.has_update) setAvailableUpdate(cached);
        })
        .catch(() => {});
    }
    const unlistenNotice = inTauri
      ? listen<string>("flinx://notice", ({ payload }) => notify(payload))
      : Promise.resolve(() => {});
    const unlistenUpdateAvailable = inTauri
      ? listen<UpdateCheckResult>("flinx://update-available", ({ payload }) => {
          if (payload?.has_update) {
            setAvailableUpdate(payload);
            notify(`发现新版本 Flinx v${payload.latest_version}，前往设置更新`);
          }
        })
      : Promise.resolve(() => {});
    const unlistenTriggerUpdate = inTauri
      ? listen("flinx://trigger-update-check", () => {
          setMode("settings");
          setUpdateCheckSeq((n) => n + 1);
        })
      : Promise.resolve(() => {});
    const unlistenMode = inTauri
      ? listen<string>("flinx://switch-mode", (event) => {
          setQuick(null);
          const next = event.payload as FlinxMode;
          if (
            next === "launcher" ||
            next === "clipboard" ||
            next === "settings"
          ) {
            setMode(next);
          }
          setTimeout(() => inputRef.current?.focus(), 20);
        })
      : Promise.resolve(() => {});

    const unlistenPrefill = inTauri
      ? listen<string>("flinx://prefill-query", (event) => {
          setMode("launcher");
          setQuery(event.payload ?? "");
          setTimeout(() => inputRef.current?.focus(), 25);
        })
      : Promise.resolve(() => {});

    const unlistenClip = inTauri
      ? listen("flinx://clipboard-updated", () => {
          refreshStatus();
        })
      : Promise.resolve(() => {});

    const unlistenStack = inTauri
      ? listen("flinx://paste-stack-updated", () => {
          refreshStatus();
        })
      : Promise.resolve(() => {});

    const unlistenTimer = inTauri
      ? listen<ActiveTimerState | null>("flinx://timer-updated", (event) => {
          setActiveTimer(event.payload ?? null);
          setNowMs(Date.now());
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
      if (document.querySelector("dialog[open]")) return;
      if (e.key === "F5" || (primaryPressed(e) && ["r", "p", "s"].includes(e.key.toLowerCase()))) {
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
      } else if (e.key === "Tab") {
        if (mode === "settings" || (e.target !== inputRef.current &&
          e.target instanceof HTMLElement && e.target.closest("input, textarea, select, [contenteditable]"))) return;
        e.preventDefault();
        setMode((prev) => {
          const idx = MODES.findIndex((m) => m.id === prev);
          return MODES[(idx + (e.shiftKey ? -1 : 1) + MODES.length) % MODES.length].id;
        });
      } else if (primaryPressed(e) && e.key === ",") {
        e.preventDefault();
        setMode("settings");
      } else if (primaryPressed(e) && ["1", "2", "3"].includes(e.key)) {
        e.preventDefault();
        setMode(MODES[Number(e.key) - 1].id);
      }
    };

    window.addEventListener("contextmenu", handleContextMenu);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("contextmenu", handleContextMenu);
      window.removeEventListener("keydown", handleKeyDown);
      unlistenNotice.then((fn) => fn());
      unlistenUpdateAvailable.then((fn) => fn());
      unlistenTriggerUpdate.then((fn) => fn());
      unlistenMode.then((fn) => fn());
      unlistenPrefill.then((fn) => fn());
      unlistenClip.then((fn) => fn());
      unlistenStack.then((fn) => fn());
      unlistenTimer.then((fn) => fn());
    };
  }, [refreshStatus, query, mode]);

  const resolvedLight =
    status?.theme === "light" ||
    (status?.theme === "system" &&
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-color-scheme: light)").matches);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedLight ? "light" : "dark";
  }, [resolvedLight]);

  useEffect(() => {
    const pct = Math.max(70, Math.min(100, previewOpacity ?? status?.panel_opacity ?? 95));
    const base = pct / 100;
    const deep = Math.min(0.99, base + 0.03);
    document.documentElement.style.setProperty("--flinx-opacity", base.toFixed(2));
    document.documentElement.style.setProperty("--flinx-opacity-deep", deep.toFixed(2));
  }, [previewOpacity, status?.panel_opacity]);

  const modesWithShortcuts = MODES.map((m) => {
    if (m.id === "launcher") return { ...m, shortcut: status?.shortcuts?.launcher ?? m.shortcut };
    if (m.id === "clipboard") return { ...m, shortcut: status?.shortcuts?.clipboard ?? m.shortcut };
    return m;
  });

  const isSearchMode = mode === "launcher" || mode === "clipboard";

  return (
    <MotionConfig reducedMotion="user">
      <div className="h-screen w-screen select-none overflow-hidden">
        {panel && !isMac && !maximized && (Object.keys(RESIZE_AREAS) as (keyof typeof RESIZE_AREAS)[]).map((direction) => (
          <div
            key={direction}
            aria-hidden="true"
            className={`fixed z-50 bg-transparent ${RESIZE_AREAS[direction]}`}
            onMouseDown={(e) => {
              if (e.button !== 0) return;
              e.preventDefault();
              panel.startResizeDragging(direction).catch(() => notify("无法调整窗口大小"));
            }}
          />
        ))}
        <div
          className={`flinx-shell relative flex h-full w-full flex-col overflow-hidden ${
            maximized || isMac ? "rounded-none !border-0" : "rounded-[8px]"
          }`}
        >
          {/* Anodized micro-grain & luminous top edge specular catch-light */}
          <div className="flinx-grain pointer-events-none absolute inset-0 z-0" />
          <div className="pointer-events-none absolute inset-x-10 top-0 z-20 h-px bg-gradient-to-r from-transparent via-amber-400/55 to-transparent" />

          {/* Hero Command Bar (Drag Region) */}
          <div
            data-tauri-drag-region
            className="relative z-10 flex shrink-0 items-center gap-3 px-5 pb-3 pt-4 [&_[data-tauri-drag-region]>*]:pointer-events-none"
          >
            <div
              data-tauri-drag-region
              className="flex h-9 w-9 shrink-0 items-center justify-center"
            >
              <img
                src={flinxIcon}
                alt="Flinx"
                draggable={false}
                className="h-10 w-10 max-w-none shrink-0 object-contain drop-shadow-[0_3px_10px_rgba(245,158,11,0.32)]"
              />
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
                      ? "搜索应用、文件、项目、书签或窗口"
                      : "检索剪贴板历史（中英文、代码、标签、来源应用）..."
                  }
                  className="min-w-0 flex-1 bg-transparent text-[18px] font-normal text-zinc-100 placeholder:text-zinc-400 focus:outline-none"
                />
              </div>
            ) : (
              <div data-tauri-drag-region className="flex min-w-0 flex-1 flex-col">
                <span className="text-[18px] font-semibold text-zinc-100">
                  Flinx 偏好设置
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
                  className="flinx-pressable shrink-0 whitespace-nowrap rounded-lg bg-white/8 px-2.5 py-1 text-xs font-medium text-zinc-300 hover:bg-white/14"
                >
                  清空
                </motion.button>
              )}
            </AnimatePresence>

            {isSearchMode && <kbd data-tauri-drag-region className="flinx-keycap shrink-0 rounded-md border border-white/12 bg-white/[0.06] px-2 py-0.5 font-mono text-xs font-medium text-zinc-400">
              Tab
            </kbd>}
            {panel && !isMac && (
              <button
                type="button"
                title={maximized ? "还原" : "最大化"}
                aria-label={maximized ? "还原" : "最大化"}
                onClick={() => panel.toggleMaximize().catch(() => notify("无法切换窗口大小"))}
                className="flinx-pressable grid size-9 shrink-0 place-items-center rounded-lg text-zinc-300 hover:bg-white/10"
              >
                {maximized ? <Copy size={16} /> : <Square size={16} />}
              </button>
            )}
          </div>

          {/* Sleek Apple Segmented Navigation Rail + Dynamic Status / Timer / Toast Pill */}
          <div className="relative z-10 flex items-center justify-between gap-3 border-b border-white/[0.075] px-5 pb-2.5">
            <div className="flinx-segmented inline-flex shrink-0 items-center gap-0.5 rounded-[11px] p-[3px]">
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
                    title={m.shortcut}
                    aria-pressed={active}
                    className={`flinx-pressable relative flex h-8 items-center gap-1.5 rounded-[8px] px-3 text-sm font-medium ${
                      active ? "text-amber-300" : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {active && (
                      <motion.span
                        layoutId="flinx-mode-pill"
                        transition={APPLE_SPRING}
                        className="absolute inset-0 rounded-[8px] bg-white/[0.11] ring-1 ring-amber-400/30 shadow-[0_1px_4px_rgba(0,0,0,0.35),inset_0_1px_0_rgba(255,255,255,0.16)]"
                      />
                    )}
                    <Icon className="relative z-10 h-3.5 w-3.5" />
                    <span className="relative z-10">{m.label}</span>
                    {m.id === "settings" && availableUpdate?.has_update && (
                      <span
                        title={`发现新版本 v${availableUpdate.latest_version}`}
                        className="relative z-10 h-1.5 w-1.5 rounded-full bg-amber-400 shadow-[0_0_6px_rgba(251,191,36,0.9)]"
                      />
                    )}
                    <span className="relative z-10 hidden max-w-24 truncate font-mono text-xs opacity-75 min-[940px]:inline">
                      {m.shortcut}
                    </span>
                  </button>
                );
              })}
            </div>

            <div className="flex min-w-0 items-center justify-end gap-2 whitespace-nowrap">
              {activeTimer && (
                <div className="flex items-center gap-1 rounded-full border border-emerald-400/35 bg-emerald-500/15 px-2.5 py-0.5 text-xs font-medium text-emerald-200 tabular-nums">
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

              {availableUpdate?.has_update && mode !== "settings" && (
                <button
                  onClick={() => setMode("settings")}
                  title={`发现新版本 v${availableUpdate.latest_version}，点击查看更新`}
                  className="flinx-pressable flex items-center gap-1 rounded-full border border-amber-400/40 bg-amber-500/18 px-2.5 py-0.5 text-xs font-medium text-amber-200 hover:bg-amber-500/28"
                >
                  <ArrowUpCircle className="h-3 w-3 text-amber-300" />
                  <span>v{availableUpdate.latest_version}</span>
                </button>
              )}

              {(status?.paste_stack_count ?? 0) > 0 && (
                <button
                  onClick={() => setMode("clipboard")}
                  title="顺序粘贴栈中有待粘贴记录"
                  className="flinx-pressable flex items-center gap-1 rounded-full border border-sky-400/35 bg-sky-500/15 px-2 py-0.5 text-xs font-medium text-sky-200 tabular-nums"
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
                    className="max-w-[260px] truncate rounded-full border border-amber-400/35 bg-amber-500/16 px-3 py-0.5 text-xs font-medium text-amber-200 shadow-sm"
                  >
                    {toast}
                  </motion.div>
                ) : mode === "settings" ? null : (
                  <motion.div
                    key="telemetry"
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.16 }}
                    className="flex min-w-0 items-center gap-2 overflow-hidden text-xs text-zinc-400 tabular-nums"
                  >
                    {status?.portable_mode && !activeTimer && (
                      <span className="rounded-full bg-emerald-500/15 px-2 py-0.2 text-xs font-medium text-emerald-300">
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
                    {status?.memory_mb && !activeTimer && !status.paste_stack_count ? (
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
            {settingsMounted && (
              <Suspense fallback={null}>
                <SettingsView
                  active={mode === "settings"}
                  onPreviewOpacity={setPreviewOpacity}
                  status={status}
                  onNotify={notify}
                  onRefreshStatus={refreshStatus}
                  availableUpdate={availableUpdate}
                  onUpdateResult={(res) => setAvailableUpdate(res?.has_update ? res : null)}
                  updateCheckTrigger={updateCheckSeq}
                />
              </Suspense>
            )}
            <AnimatePresence mode="wait" initial={false}>
              {mode !== "settings" && (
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
                    onTool={(tool, text = "") => setQuick({ kind: "text", tool, text, global: false })}
                    onFileAction={(filePath, kind) => setQuick({ kind, filePath, text: "", global: false })}
                    query={query}
                    onSetQuery={(next) => {
                      setQuery(next);
                      setTimeout(() => inputRef.current?.focus(), 10);
                    }}
                    onNotify={notify}
                  />
                )}
                {mode === "clipboard" && (
                  <Suspense fallback={null}>
                    <ClipboardView
                      onTools={text => setQuick({ kind: "text", text, global: false })}
                      onRecognize={(imageId, kind) => setQuick({ kind, imageId, text: "", global: false })}
                      query={query}
                      initialPrivacyMask={status?.privacy_mask ?? false}
                      onNotify={notify}
                      onRefreshStatus={refreshStatus}
                    />
                  </Suspense>
                )}
              </motion.div>
              )}
            </AnimatePresence>
          </div>

          {quick && <Suspense fallback={null}><QuickActions key={quickId.current} source={quick} notify={notify} close={() => {
            setQuick(null);
            if (quick.global) invoke("hide_window").catch(() => {});
          }} /></Suspense>}
          {/* Single Unified Footer HUD */}
          {mode === "clipboard" && (
            <div className="relative z-10 flex items-center justify-between border-t border-white/[0.075] bg-black/35 px-5 py-2 text-xs text-zinc-500">
              <div className="flex items-center gap-2.5 tabular-nums">
                <span className="font-medium text-zinc-400">
                  Flinx v{status?.version ?? "0.4.2"}
                </span>
                <span className="opacity-35">·</span>
                <span>
                  Enter 粘贴 · Shift+Enter 脱敏 · 粘贴栈支持顺序出栈 · 右键打标签
                </span>
              </div>
              <div className="flex items-center gap-3 text-zinc-400/80">
                <span>{primary}+1..3 切换</span>
                <span>Esc 隐藏</span>
              </div>
            </div>
          )}
        </div>
      </div>
    </MotionConfig>
  );
}
