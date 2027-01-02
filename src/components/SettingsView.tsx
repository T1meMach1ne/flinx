import { isMac, launcherKey, clipboardKey, stackKey } from "../platform";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { motion } from "motion/react";
import { formatFileSize } from "./launcher/helpers";
import {
  Activity,
  AlertTriangle,
  ArrowUpCircle,
  CheckCircle2,
  Download,
  ExternalLink,
  Globe,
  Keyboard,
  ChevronDown,
  Plus,
  RefreshCw,
  Save,
  Shield,
  Trash2,
} from "lucide-react";
import type {
  AppStatus,
  CustomRedactRule,
  FlinxSettings,
  ImageCacheCleanupResult,
  ImageCacheStats,
  SaveSettingsResponse,
  ShortcutConfig,
  UpdateCheckResult,
  UpdateInstallResult,
  UpdateProgressEvent,
  WebSearchEngine,
} from "../types/flinx";

interface SettingsViewProps {
  active: boolean;
  onPreviewOpacity: (value?: number) => void;
  status: AppStatus | null;
  onNotify: (msg: string) => void;
  onRefreshStatus: () => void;
  availableUpdate?: UpdateCheckResult | null;
  onUpdateResult?: (res: UpdateCheckResult | null) => void;
  updateCheckTrigger?: number;
}

function AppleSwitch({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-label={label}
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`flinx-pressable relative inline-flex h-[20px] w-[36px] shrink-0 items-center rounded-full p-[2px] transition-colors ${
        checked
          ? "bg-amber-500 shadow-[inset_0_1px_2px_rgba(0,0,0,0.2)]"
          : "bg-white/14 shadow-[inset_0_1px_2px_rgba(0,0,0,0.4)]"
      }`}
    >
      <motion.span
        layout
        transition={{ type: "spring", bounce: 0, duration: 0.22 }}
        className={`block h-4 w-4 rounded-full bg-white shadow-sm ${
          checked ? "ml-auto" : "mr-auto"
        }`}
      />
    </button>
  );
}

const DEFAULT_SHORTCUTS: ShortcutConfig = {
  launcher: launcherKey,
  clipboard: clipboardKey,
  quick_switch: "Ctrl+G",
  paste_stack: stackKey,
};

export default function SettingsView({
  active,
  onPreviewOpacity,
  status,
  onNotify,
  onRefreshStatus,
  availableUpdate,
  onUpdateResult,
  updateCheckTrigger = 0,
}: SettingsViewProps) {
  const [settings, setSettings] = useState<FlinxSettings | null>(null);
  const [saved, setSaved] = useState<FlinxSettings | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [saving, setSaving] = useState(false);
  const [conflicts, setConflicts] = useState<string[]>([]);
  const [ignoredInput, setIgnoredInput] = useState("");
  const [rootsInput, setRootsInput] = useState("");
  const [newRuleName, setNewRuleName] = useState("");
  const [newRulePattern, setNewRulePattern] = useState("");
  const [newRuleRepl, setNewRuleRepl] = useState("[REDACTED]");
  const [newEngKw, setNewEngKw] = useState("");
  const [newEngName, setNewEngName] = useState("");
  const [newEngUrl, setNewEngUrl] = useState("");
  const [recordingKey, setRecordingKey] = useState<keyof ShortcutConfig | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(
    availableUpdate ?? null
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState("");
  const [imageCacheStats, setImageCacheStats] = useState<ImageCacheStats | null>(null);
  const [cleaningCache, setCleaningCache] = useState(false);
  const handledTriggerRef = useRef(0);

  const formatRecordedShortcut = (e: React.KeyboardEvent): string | null => {
    const mods: string[] = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push(isMac ? "Command" : "Super");
    if (mods.length === 0) return null;

    const ignored = ["Control", "Alt", "Shift", "Meta"];
    if (ignored.includes(e.key)) return null;

    let keyPart = e.key;
    if (e.code === "Space" || e.key === " ") keyPart = "Space";
    else if (isMac && /^Key[A-Z]$/.test(e.code)) keyPart = e.code.slice(3);
    else if (e.key.length === 1) keyPart = e.key.toUpperCase();
    return [...mods, keyPart].join("+");
  };

  useEffect(() => {
    setConflicts(status?.shortcut_conflicts ?? []);
  }, [status?.shortcut_conflicts]);

  const loadSnapshot = (value: FlinxSettings) => {
    setSaved(value);
    setSettings(value);
    setIgnoredInput(value.ignored_apps.join(", "));
    setRootsInput(value.workspace_roots.join("\n"));
  };

  useEffect(() => {
    if (availableUpdate) setUpdateInfo(availableUpdate);
  }, [availableUpdate]);

  useEffect(() => {
    if (!isTauri()) return;
    const unlisten = listen<UpdateProgressEvent>("flinx://update-progress", ({ payload }) => {
      setUpdateProgress(payload);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  const handleCheckUpdates = useCallback(async () => {
    if (checkingUpdate || installingUpdate) return;
    if (!isTauri()) {
      onNotify("仅桌面端支持在线检查更新");
      return;
    }
    setCheckingUpdate(true);
    setUpdateError("");
    try {
      const mirrorOverride = settings?.update_mirror ?? undefined;
      const res = await invoke<UpdateCheckResult>("check_for_updates", {
        mirrorOverride,
      });
      setUpdateInfo(res);
      onUpdateResult?.(res);
      if (res.has_update) {
        onNotify(`发现新版本 Flinx v${res.latest_version}`);
      } else {
        onNotify(`当前已是最新版本 v${res.current_version}`);
      }
    } catch (e) {
      const msg = String(e);
      setUpdateError(msg);
      onNotify(`检查更新失败：${msg}`);
    } finally {
      setCheckingUpdate(false);
    }
  }, [checkingUpdate, installingUpdate, settings?.update_mirror, onNotify, onUpdateResult]);

  useEffect(() => {
    if (
      active &&
      settings &&
      updateCheckTrigger > 0 &&
      updateCheckTrigger !== handledTriggerRef.current
    ) {
      handledTriggerRef.current = updateCheckTrigger;
      void handleCheckUpdates();
    }
  }, [active, settings, updateCheckTrigger, handleCheckUpdates]);

  const handleInstallUpdate = async () => {
    if (!updateInfo?.asset || installingUpdate) return;
    setInstallingUpdate(true);
    setUpdateError("");
    setUpdateProgress({
      stage: "downloading",
      downloaded_bytes: 0,
      total_bytes: updateInfo.asset.size ?? null,
      percent: 0,
      message: `正在准备下载 ${updateInfo.asset.name}...`,
    });
    try {
      const res = await invoke<UpdateInstallResult>("download_and_install_update", {
        asset: updateInfo.asset,
        mirrorOverride: settings?.update_mirror ?? undefined,
      });
      onNotify(res.message);
    } catch (e) {
      const msg = String(e);
      setUpdateError(msg);
      setUpdateProgress(null);
      onNotify(`更新失败：${msg}`);
    } finally {
      setInstallingUpdate(false);
    }
  };

  const loadImageCacheStats = useCallback(async () => {
    if (!isTauri()) {
      setImageCacheStats({
        file_count: 0,
        total_bytes: 0,
        max_bytes: 200 * 1024 * 1024,
      });
      return;
    }
    try {
      const stats = await invoke<ImageCacheStats>("get_image_cache_stats");
      setImageCacheStats(stats);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  useEffect(() => {
    if (active) {
      void loadImageCacheStats();
    }
  }, [active, loadImageCacheStats]);

  useEffect(() => {
    if (!active || saved) return;
    if (!isTauri()) {
      const fallback: FlinxSettings = {
        max_history: 500,
        image_cache_max_mb: 200,
        ignored_apps: ["1password.exe", "bitwarden.exe", "keepass.exe", "flinx.exe"],
        workspace_roots: ["D:\\JavaProject"],
        custom_redact_rules: [],
        autostart: false,
        portable_mode: false,
        shortcuts: DEFAULT_SHORTCUTS,
        theme: "dark",
        privacy_mask: false,
        web_search_engines: [
          { keyword: "gh", name: "GitHub", url_template: "https://github.com/search?q={query}" },
          { keyword: "bd", name: "百度", url_template: "https://www.baidu.com/s?wd={query}" },
        ],
        panel_opacity: 95,
        auto_check_updates: true,
        update_mirror: "",
      };
      loadSnapshot(fallback);
      return;
    }
    let cancelled = false;
    invoke<FlinxSettings>("get_settings")
      .then((s) => { if (!cancelled) loadSnapshot(s); })
      .catch(() => { if (!cancelled) onNotify("读取设置失败"); });
    return () => { cancelled = true; };
  }, [active, saved, onNotify]);

  useEffect(() => {
    if (!active) {
      setRecordingKey(null);
      setConfirmClear(false);
    }
    onPreviewOpacity(active ? settings?.panel_opacity : undefined);
  }, [active, settings?.panel_opacity, onPreviewOpacity]);

  const savedJson = useMemo(() => (saved ? JSON.stringify(saved) : ""), [saved]);
  const settingsJson = useMemo(() => (settings ? JSON.stringify(settings) : ""), [settings]);
  const dirty = useMemo(
    () =>
      Boolean(
        settings &&
          saved &&
          (settingsJson !== savedJson ||
            ignoredInput !== saved.ignored_apps.join(", ") ||
            rootsInput !== saved.workspace_roots.join("\n"))
      ),
    [settings, saved, settingsJson, savedJson, ignoredInput, rootsInput]
  );

  if (!active) return null;
  if (!settings || !saved) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-zinc-500">
        正在加载设置...
      </div>
    );
  }

  const pendingEntry = Boolean(newEngKw || newEngName || newEngUrl || newRuleName ||
    newRulePattern || newRuleRepl !== "[REDACTED]");
  const cancelChanges = () => {
    setConfirmClear(false);
    loadSnapshot(saved);
    setNewEngKw("");
    setNewEngName("");
    setNewEngUrl("");
    setNewRuleName("");
    setNewRulePattern("");
    setNewRuleRepl("[REDACTED]");
  };

  const handleSave = async () => {
    setSaving(true);
    const updated: FlinxSettings = {
      ...settings,
      privacy_mask: status?.privacy_mask ?? settings.privacy_mask,
      ignored_apps: ignoredInput
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      workspace_roots: rootsInput
        .split(/\r?\n/)
        .map((s) => s.trim())
        .filter(Boolean),
    };
    try {
      const resp = await invoke<SaveSettingsResponse>("save_settings", { next: updated });
      loadSnapshot(resp.settings);
      setConflicts(resp.shortcut_conflicts);
      onRefreshStatus();
      void loadImageCacheStats();
      if (resp.shortcut_conflicts.length > 0) {
        onNotify(`设置已保存，但存在 ${resp.shortcut_conflicts.length} 个快捷键冲突`);
      } else {
        onNotify("设置已保存");
      }
    } catch (e) {
      onNotify(`保存失败: ${String(e)}`);
    } finally {
      setSaving(false);
    }
  };

  const handleAddRule = () => {
    if (!newRuleName.trim() || !newRulePattern.trim()) return;
    const nextRule: CustomRedactRule = {
      name: newRuleName.trim(),
      pattern: newRulePattern.trim(),
      replacement: newRuleRepl.trim() || "[REDACTED]",
    };
    setSettings({
      ...settings,
      custom_redact_rules: [...settings.custom_redact_rules, nextRule],
    });
    setNewRuleName("");
    setNewRulePattern("");
    setNewRuleRepl("[REDACTED]");
  };

  const handleRemoveRule = (idx: number) => {
    setSettings({
      ...settings,
      custom_redact_rules: settings.custom_redact_rules.filter((_, i) => i !== idx),
    });
  };

  const handleAddEngine = () => {
    if (!newEngKw.trim() || !newEngName.trim() || !newEngUrl.includes("{query}")) {
      onNotify("请填写关键词、名称以及包含 {query} 的 URL 模板");
      return;
    }
    const eng: WebSearchEngine = {
      keyword: newEngKw.trim().toLowerCase(),
      name: newEngName.trim(),
      url_template: newEngUrl.trim(),
    };
    setSettings({
      ...settings,
      web_search_engines: [...settings.web_search_engines, eng],
    });
    setNewEngKw("");
    setNewEngName("");
    setNewEngUrl("");
  };

  const handleRemoveEngine = (idx: number) => {
    setSettings({
      ...settings,
      web_search_engines: settings.web_search_engines.filter((_, i) => i !== idx),
    });
  };

  const handleClearUnpinned = async () => {
    setConfirmClear(false);
    try {
      const count = await invoke<number>("clear_unpinned_clipboard");
      onRefreshStatus();
      void loadImageCacheStats();
      onNotify(`已清空 ${count} 条未置顶剪贴板记录`);
    } catch (error) {
      onNotify(`清空失败：${String(error)}`);
    }
  };

  const handleCleanupImageCache = async () => {
    if (cleaningCache) return;
    setCleaningCache(true);
    try {
      const res = await invoke<ImageCacheCleanupResult>("cleanup_image_cache");
      setImageCacheStats((prev) => ({
        file_count: res.remaining_files,
        total_bytes: res.remaining_bytes,
        max_bytes: prev?.max_bytes ?? (settings.image_cache_max_mb || 200) * 1024 * 1024,
      }));
      onRefreshStatus();
      if (res.removed_files > 0) {
        onNotify(
          `已清理 ${res.removed_files} 个图片缓存，释放 ${(res.freed_bytes / (1024 * 1024)).toFixed(1)} MB`
        );
      } else {
        onNotify("当前图片缓存未超出上限，无需清理");
      }
    } catch (error) {
      onNotify(`清理图片缓存失败：${String(error)}`);
    } finally {
      setCleaningCache(false);
    }
  };

  const renderShortcut = (field: keyof ShortcutConfig, label: string) => {
    const isRec = recordingKey === field;
    return (
      <label className="flex min-h-12 items-center justify-between gap-3 text-zinc-200">
        <span>{label}</span>
        <input
          readOnly
          value={isRec ? "按下组合键" : settings.shortcuts[field] ?? ""}
          onFocus={() => setRecordingKey(field)}
          onBlur={() => setRecordingKey(null)}
          onKeyDown={(e) => {
            if (e.key === "Tab") return;
            e.preventDefault();
            e.stopPropagation();
            if (e.key === "Escape") {
              setRecordingKey(null);
              return;
            }
            const combo = formatRecordedShortcut(e);
            if (combo) {
              setSettings({
                ...settings,
                shortcuts: { ...settings.shortcuts, [field]: combo },
              });
              setRecordingKey(null);
            }
          }}
          className={`w-44 cursor-pointer rounded-lg text-center border px-2 py-1 font-mono text-xs focus:outline-none ${
            isRec
              ? "border-amber-400 bg-amber-500/15 text-amber-200"
              : "border-white/10 bg-black/40 text-zinc-200 hover:border-white/25"
          }`}
        />
      </label>
    );
  };

  return (
    <div className="flex h-full flex-col text-sm">
      <div inert={saving} className="flinx-scroll-mask min-h-0 flex-1 overflow-y-auto px-5 py-3">
        <div className="mx-auto max-w-4xl">
          {conflicts.length > 0 && (
            <div className="rounded-xl border border-amber-500/35 bg-amber-500/12 p-3 text-amber-200 space-y-1">
              <div className="flex items-center gap-1.5 font-medium">
                <AlertTriangle className="h-3.5 w-3.5 text-amber-400" />
                <span>全局快捷键冲突警告</span>
              </div>
              {conflicts.map((c, i) => (
                <div key={i} className="text-xs opacity-90">
                  • {c}
                </div>
              ))}
            </div>
          )}
          <div className="divide-y divide-white/10">
            <div className="flex min-h-12 items-center justify-between text-zinc-200">
              <span>开机启动</span>
              <AppleSwitch
                label="开机启动"
                checked={settings.autostart}
                onChange={(v) => setSettings({ ...settings, autostart: v })}
              />
            </div>
            <div className="flex min-h-12 items-center justify-between text-zinc-200">
              <span>主题</span>
              <div className="flinx-segmented inline-flex items-center gap-0.5 rounded-lg p-0.5">
                {(
                  [
                    { id: "dark", label: "深色" },
                    { id: "light", label: "浅色" },
                    { id: "system", label: "系统" },
                  ] as const
                ).map((t) => (
                  <button
                    key={t.id}
                    aria-pressed={settings.theme === t.id}
                    onClick={() => setSettings({ ...settings, theme: t.id })}
                    className={`flinx-pressable rounded-md px-3 py-0.5 text-xs font-medium ${
                      settings.theme === t.id
                        ? "bg-amber-500/20 text-amber-300 ring-1 ring-amber-400/35"
                        : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {t.label}
                  </button>
                ))}
              </div>
            </div>
            {renderShortcut("launcher", "启动器快捷键")}
            {renderShortcut("clipboard", "剪贴板快捷键")}
            {isMac && (
              <div className="flex min-h-12 items-center justify-between text-zinc-200">
                <span className="text-xs text-zinc-400">macOS 暂不支持窗口管理与文件对话框跳转。自动粘贴需要辅助功能权限。</span>
              </div>
            )}

            <div className="space-y-2.5 py-3">
              <div className="flex items-center justify-between gap-3">
                <div className="flex min-w-0 items-center gap-2 text-zinc-200">
                  <ArrowUpCircle size={16} className="shrink-0 text-amber-400" />
                  <span className="font-medium">软件更新</span>
                  <span className="rounded-full bg-white/8 px-2 py-0.5 font-mono text-xs text-zinc-300">
                    v{status?.version ?? "0.5.0"}
                  </span>
                  <span className="rounded-full bg-white/6 px-2 py-0.5 text-xs text-zinc-400">
                    {isMac ? "macOS" : settings.portable_mode ? "便携版" : "安装版"}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-3">
                  <div className="flex items-center gap-2 text-xs text-zinc-300">
                    <span>启动时自动检查</span>
                    <AppleSwitch
                      label="启动时自动检查更新"
                      checked={settings.auto_check_updates ?? true}
                      onChange={(v) => setSettings({ ...settings, auto_check_updates: v })}
                    />
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleCheckUpdates()}
                    disabled={checkingUpdate || installingUpdate}
                    className="flinx-pressable flex items-center gap-1.5 rounded-lg border border-white/12 bg-white/6 px-3 py-1.5 text-xs font-medium text-zinc-100 hover:bg-white/12 disabled:opacity-50"
                  >
                    <RefreshCw className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                    <span>{checkingUpdate ? "检查中…" : "检查更新"}</span>
                  </button>
                </div>
              </div>

              <p className="text-xs text-zinc-400">
                自动多路加速检测与 SHA-256 完整性校验，无需手动配置下载镜像。
              </p>

              {updateInfo?.has_update && (
                <div className="space-y-2 rounded-xl border border-amber-400/35 bg-amber-500/10 p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2 text-xs">
                      <span className="font-semibold text-amber-200">
                        发现新版本 Flinx v{updateInfo.latest_version}
                      </span>
                      {updateInfo.asset?.size ? (
                        <span className="font-mono text-zinc-400">
                          {formatFileSize(updateInfo.asset.size)}
                        </span>
                      ) : null}
                      {updateInfo.asset?.sha256 ? (
                        <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[11px] text-emerald-300">
                          SHA-256 校验
                        </span>
                      ) : null}
                    </div>
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          invoke("open_url", { url: updateInfo.release_url }).catch(() => {});
                        }}
                        className="flinx-pressable flex items-center gap-1 rounded-lg border border-white/12 bg-black/25 px-2.5 py-1 text-xs text-zinc-200 hover:bg-white/10"
                      >
                        <ExternalLink className="h-3 w-3" /> 发布说明
                      </button>
                      {updateInfo.asset && (
                        <button
                          type="button"
                          onClick={() => void handleInstallUpdate()}
                          disabled={installingUpdate}
                          className="flinx-pressable flex items-center gap-1.5 rounded-lg bg-amber-500 px-3 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400 disabled:opacity-60"
                        >
                          <Download className="h-3.5 w-3.5" />
                          <span>
                            {installingUpdate
                              ? "更新中…"
                              : isMac
                                ? "下载并打开 DMG"
                                : settings.portable_mode
                                  ? "下载并自动替换"
                                  : "下载并安装"}
                          </span>
                        </button>
                      )}
                    </div>
                  </div>

                  {updateInfo.notes.trim() && (
                    <pre className="max-h-24 overflow-y-auto whitespace-pre-wrap rounded-lg bg-black/30 p-2 font-sans text-xs leading-relaxed text-zinc-300">
                      {updateInfo.notes.trim()}
                    </pre>
                  )}

                  {updateProgress && (
                    <div className="space-y-1">
                      <div className="flex items-center justify-between text-xs text-amber-100 tabular-nums">
                        <span className="truncate">{updateProgress.message}</span>
                        <span className="shrink-0 font-mono">
                          {updateProgress.total_bytes
                            ? `${formatFileSize(updateProgress.downloaded_bytes)} / ${formatFileSize(updateProgress.total_bytes)} (${updateProgress.percent}%)`
                            : `${updateProgress.percent}%`}
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-black/40">
                        <div
                          className="h-full rounded-full bg-gradient-to-r from-amber-400 to-orange-500 transition-all duration-150"
                          style={{ width: `${Math.max(4, updateProgress.percent)}%` }}
                        />
                      </div>
                    </div>
                  )}
                </div>
              )}

              {updateInfo && !updateInfo.has_update && !updateError && (
                <div className="flex items-center gap-1.5 text-xs text-emerald-300/90">
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  <span>当前已是最新版本（v{updateInfo.current_version}）</span>
                </div>
              )}

              {updateError && (
                <p role="status" className="break-all text-xs text-amber-300">
                  {updateError}
                </p>
              )}
            </div>
          </div>
          <button
            type="button"
            aria-expanded={advanced}
            aria-controls="advanced-settings"
            onClick={() => {
              setAdvanced(!advanced);
              setConfirmClear(false);
            }}
            className="mt-3 flex min-h-10 w-full items-center gap-2 rounded-lg bg-white/5 px-3 text-zinc-200 hover:bg-white/10"
          >
            <span className="mr-auto font-medium">高级设置</span>
            <ChevronDown size={16} className={advanced ? "rotate-180" : ""} />
          </button>

          <div id="advanced-settings" hidden={!advanced} className="divide-y divide-white/10">
            <section className="space-y-2 py-4">
              <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-2 font-semibold text-zinc-100">
                  <Keyboard size={16} className="text-amber-400" /> 外观与按键
                </h3>
                <button
                  onClick={() => setSettings({ ...settings, shortcuts: DEFAULT_SHORTCUTS })}
                  className="text-xs text-zinc-400 hover:text-amber-300"
                >
                  恢复全部快捷键默认值
                </button>
              </div>
              <div className="grid grid-cols-2 gap-x-8">
                <div className="flex items-center justify-between py-2 text-zinc-300">
                  <span>面板透明度 ({settings.panel_opacity ?? 95}%)</span>
                  <input
                    aria-label="面板透明度"
                    type="range"
                    min={70}
                    max={100}
                    value={settings.panel_opacity ?? 95}
                    onChange={(e) => {
                      const val = Number(e.target.value);
                      setSettings({ ...settings, panel_opacity: val });
                    }}
                    className="w-28 accent-amber-500"
                  />
                </div>
                {!isMac && renderShortcut("quick_switch", "文件对话框路径跳转")}
                {renderShortcut("paste_stack", "顺序粘贴")}
              </div>
            </section>

            <section className="space-y-3 py-4">
              <h3 className="flex items-center gap-2 font-semibold text-zinc-100">
                <Shield size={16} className="text-amber-400" /> 剪贴板与隐私
              </h3>
              <div className="flex items-center justify-between pt-2 text-zinc-300">
                <span>剪贴板历史上限</span>
                <input
                  aria-label="剪贴板历史上限"
                  type="number"
                  min={20}
                  max={5000}
                  value={settings.max_history}
                  onChange={(e) =>
                    setSettings({ ...settings, max_history: Number(e.target.value) || 500 })
                  }
                  className="w-20 rounded-lg border border-white/10 bg-black/40 px-2 py-0.5 text-right font-mono text-zinc-200 tabular-nums focus:border-amber-400/50 focus:outline-none"
                />
              </div>
              <div className="space-y-2 rounded-xl border border-white/8 bg-black/25 p-3">
                <div className="flex items-center justify-between text-zinc-300">
                  <span>图片缓存上限 (MB)</span>
                  <input
                    aria-label="图片缓存上限 (MB)"
                    type="number"
                    min={20}
                    max={4096}
                    value={settings.image_cache_max_mb ?? 200}
                    onChange={(e) =>
                      setSettings({
                        ...settings,
                        image_cache_max_mb: Number(e.target.value) || 200,
                      })
                    }
                    className="w-24 rounded-lg border border-white/10 bg-black/40 px-2 py-0.5 text-right font-mono text-zinc-200 tabular-nums focus:border-amber-400/50 focus:outline-none"
                  />
                </div>
                <div className="flex items-center justify-between gap-2 text-xs text-zinc-400">
                  <span className="tabular-nums">
                    当前占用：
                    {imageCacheStats
                      ? `${imageCacheStats.file_count} 个文件 · ${(imageCacheStats.total_bytes / (1024 * 1024)).toFixed(1)} MB / ${Math.round(imageCacheStats.max_bytes / (1024 * 1024))} MB`
                      : "读取中…"}
                  </span>
                  <button
                    type="button"
                    onClick={() => void handleCleanupImageCache()}
                    disabled={cleaningCache}
                    className="flinx-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-xs text-zinc-200 hover:bg-white/10 disabled:opacity-50"
                  >
                    <Trash2 className="h-3 w-3" />
                    <span>{cleaningCache ? "清理中…" : "立即清理"}</span>
                  </button>
                </div>
              </div>
              <label className="block space-y-1">
                <div className="font-medium text-zinc-200">{isMac ? "剪贴板排除应用（Bundle ID，逗号分隔）" : "剪贴板排除进程（逗号分隔）"}</div>
                <textarea
                  rows={2}
                  value={ignoredInput}
                  onChange={(e) => setIgnoredInput(e.target.value)}
                  className="w-full rounded-xl border border-white/10 bg-black/40 p-2 font-mono text-xs text-zinc-200 focus:border-amber-500/50 focus:outline-none"
                />
              </label>
              <div className="text-zinc-200">自定义脱敏规则</div>
              {settings.custom_redact_rules.length > 0 && (
                <div className="space-y-1">
                  {settings.custom_redact_rules.map((r, idx) => (
                    <div
                      key={idx}
                      className="flex items-center justify-between rounded-lg bg-black/30 px-2.5 py-1.5 font-mono text-xs"
                    >
                      <div className="truncate">
                        <span className="text-emerald-300">{r.name}</span>
                        <span className="mx-2 text-zinc-500">/ {r.pattern} /</span>
                        <span className="text-amber-300">→ {r.replacement}</span>
                      </div>
                      <button
                        onClick={() => handleRemoveRule(idx)}
                        title="删除规则"
                        aria-label="删除规则"
                        className="text-zinc-500 hover:text-red-300"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
              <div className="grid grid-cols-12 gap-1.5">
                <input
                  value={newRuleName}
                  onChange={(e) => setNewRuleName(e.target.value)}
                  placeholder="规则名"
                  className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 text-xs text-zinc-200"
                />
                <input
                  value={newRulePattern}
                  onChange={(e) => setNewRulePattern(e.target.value)}
                  placeholder="正则表达式"
                  className="col-span-5 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-xs text-zinc-200"
                />
                <input
                  value={newRuleRepl}
                  onChange={(e) => setNewRuleRepl(e.target.value)}
                  placeholder="替换文本"
                  className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-xs text-zinc-200"
                />
                <button
                  onClick={handleAddRule}
                  className="col-span-1 flex items-center justify-center rounded bg-white/10 text-zinc-200 hover:bg-white/20"
                  title="添加规则"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>
              {confirmClear ? (
                <div role="alert" className="flex items-center gap-3 text-xs">
                  <span className="mr-auto text-zinc-300">将删除所有未置顶记录，无法撤销。</span>
                  <button onClick={() => setConfirmClear(false)} className="px-3 text-zinc-300">取消</button>
                  <button
                    onClick={handleClearUnpinned}
                    className="flinx-pressable flex w-fit items-center gap-1.5 rounded-lg bg-red-500/14 px-2.5 py-1.5 text-xs font-medium text-red-300 hover:bg-red-500/24"
                  >
                    <Trash2 className="h-3.5 w-3.5" /> 确认清空
                  </button>
                </div>
              ) : (
                <button
                  onClick={() => setConfirmClear(true)}
                  className="flex items-center gap-2 text-xs text-red-300 hover:underline"
                >
                  <Trash2 size={14} /> 清空未置顶历史
                </button>
              )}
            </section>

            <section className="space-y-3 py-4">
              <h3 className="flex items-center gap-2 font-semibold text-zinc-100">
                <Globe size={16} className="text-amber-400" /> 搜索与索引
              </h3>
              <div className="text-zinc-200">网页搜索关键词</div>
              <div className="flex flex-wrap gap-1.5">
                {settings.web_search_engines.map((eng, idx) => (
                  <div
                    key={`${eng.keyword}-${idx}`}
                    className="flex max-w-full items-center gap-1.5 rounded-lg border border-white/10 bg-black/30 px-2 py-1 font-mono text-xs"
                  >
                    <span className="truncate font-semibold text-amber-300">{eng.keyword}</span>
                    <span className="truncate text-zinc-300">{eng.name}</span>
                    <button
                      onClick={() => handleRemoveEngine(idx)}
                      title="删除搜索引擎"
                      aria-label="删除搜索引擎"
                      className="text-zinc-500 hover:text-red-300"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  </div>
                ))}
              </div>
              <div className="grid grid-cols-12 gap-1.5">
                <input
                  value={newEngKw}
                  onChange={(e) => setNewEngKw(e.target.value)}
                  placeholder="关键词"
                  className="col-span-2 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-xs text-zinc-200"
                />
                <input
                  value={newEngName}
                  onChange={(e) => setNewEngName(e.target.value)}
                  placeholder="名称"
                  className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 text-xs text-zinc-200"
                />
                <input
                  value={newEngUrl}
                  onChange={(e) => setNewEngUrl(e.target.value)}
                  placeholder="URL 模板，含 {query}"
                  className="col-span-6 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-xs text-zinc-200"
                />
                <button
                  onClick={handleAddEngine}
                  title="添加搜索引擎"
                  className="col-span-1 flex items-center justify-center rounded bg-white/10 text-zinc-200 hover:bg-white/20"
                >
                  <Plus className="h-3.5 w-3.5" />
                </button>
              </div>
              <label className="block space-y-1">
                <div className="font-medium text-zinc-200">Git 与实时监听工作区（每行一个，重启后更新监听）</div>
                <textarea
                  rows={2}
                  value={rootsInput}
                  onChange={(e) => setRootsInput(e.target.value)}
                  placeholder={isMac ? "/Users/me/Projects" : "D:\\JavaProject"}
                  className="w-full rounded-xl border border-white/10 bg-black/40 p-2 font-mono text-xs text-zinc-200 focus:border-amber-500/50 focus:outline-none"
                />
              </label>
              {!isMac && (
                <div className="space-y-2 rounded-xl border border-white/8 bg-black/25 p-3">
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <div className="text-xs font-medium text-zinc-200">
                        Everything (es.exe) 极速全盘文件搜索
                      </div>
                      <div className="text-[11px] text-zinc-500">
                        开启后 `f` 文件搜索优先调用 Everything CLI，未检测到时自动回退内置索引
                      </div>
                    </div>
                    <AppleSwitch
                      label="启用 Everything 加速"
                      checked={settings.everything_enabled ?? false}
                      onChange={(v) => setSettings({ ...settings, everything_enabled: v })}
                    />
                  </div>
                  {settings.everything_enabled && (
                    <input
                      value={settings.everything_cli_path ?? ""}
                      onChange={(e) =>
                        setSettings({ ...settings, everything_cli_path: e.target.value })
                      }
                      placeholder="可选：es.exe 完整路径（留空自动在 PATH 与默认安装目录查找）"
                      className="w-full rounded-lg border border-white/10 bg-black/40 px-2.5 py-1.5 font-mono text-xs text-zinc-200 focus:border-amber-400/50 focus:outline-none"
                    />
                  )}
                </div>
              )}
            </section>

            <section className="space-y-3 py-4">
              <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-2 font-semibold text-zinc-100">
                  <Activity size={16} className="text-amber-400" /> 诊断
                </h3>
                  <span
                    className={`rounded-full px-2 py-0.5 text-xs font-medium ${
                      settings.portable_mode
                        ? "bg-emerald-500/20 text-emerald-300"
                        : "bg-white/8 text-zinc-400"
                    }`}
                  >
                    {settings.portable_mode ? "便携模式" : "标准模式"}
                  </span>
              </div>
              <div className="grid grid-cols-3 gap-1.5 text-center tabular-nums">
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-zinc-100">
                    {status?.indexed_apps ?? 0}
                  </div>
                  <div className="text-xs text-zinc-500">应用</div>
                </div>
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-indigo-300">
                    {(status?.indexed_projects ?? 0) + (status?.indexed_ide_projects ?? 0)}
                  </div>
                  <div className="text-xs text-zinc-500">Git/IDE 项目</div>
                </div>
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-cyan-300">
                    {status?.indexed_bookmarks ?? 0}
                  </div>
                  <div className="text-xs text-zinc-500">浏览器书签</div>
                </div>
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-amber-300">
                    {(status?.indexed_files ?? 0).toLocaleString()}
                  </div>
                  <div className="text-xs text-zinc-500">本地文件</div>
                </div>
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-emerald-300">
                    {status?.memory_mb ? `${status.memory_mb} MB` : "—"}
                  </div>
                  <div className="text-xs text-zinc-500">进程内存</div>
                </div>
                <div className="rounded-xl bg-black/30 px-2 py-1.5">
                  <div className="text-sm font-semibold text-zinc-200">
                    {status?.index_duration_ms
                      ? `${(status.index_duration_ms / 1000).toFixed(1)}s`
                      : "—"}
                  </div>
                  <div className="text-xs text-zinc-500">全盘扫描耗时</div>
                </div>
              </div>
              <div className="truncate text-xs text-zinc-500" title={status?.db.db_path}>
                数据库 · {status?.db.db_path ?? "本地 SQLite"}
              </div>
            </section>
          </div>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-3 border-t border-white/10 bg-black/30 px-5 py-3">
        <span role="status" className="mr-auto text-xs text-zinc-400">
          {pendingEntry ? "有待添加的搜索引擎或规则" : dirty ? "有未保存的更改" : "设置已保存"}
        </span>
        <button
          onClick={cancelChanges}
          disabled={saving || (!dirty && !pendingEntry)}
          className="h-9 rounded-lg px-3 text-zinc-300 hover:bg-white/10 disabled:opacity-50"
        >
          取消更改
        </button>
        <button
          onClick={handleSave}
          disabled={saving || !dirty}
          className="flex h-9 items-center gap-1.5 rounded-lg bg-amber-500 px-4 font-semibold text-zinc-950 hover:bg-amber-400 disabled:opacity-60"
        >
          <Save className="size-4" /> {saving ? "保存中…" : "保存设置"}
        </button>
      </div>
    </div>
  );
}
