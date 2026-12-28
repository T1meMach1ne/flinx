import { isMac, launcherKey, clipboardKey, stackKey } from "../platform";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "motion/react";
import {
  Activity,
  AlertTriangle,
  Cloud,
  CloudDownload,
  CloudUpload,
  Download,
  Globe,
  Keyboard,
  Lock,
  ChevronDown,
  Plus,
  Save,
  Shield,
  Trash2,
  Upload,
} from "lucide-react";
import type {
  AppStatus,
  CustomRedactRule,
  FlintSettings,
  SaveSettingsResponse,
  ShortcutConfig,
  SyncImportSummary,
  WebDavPullResponse,
  WebSearchEngine,
} from "../types/flint";

interface SettingsViewProps {
  active: boolean;
  onPreviewOpacity: (value?: number) => void;
  status: AppStatus | null;
  onNotify: (msg: string) => void;
  onRefreshStatus: () => void;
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
      className={`flint-pressable relative inline-flex h-[20px] w-[36px] shrink-0 items-center rounded-full p-[2px] transition-colors ${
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
}: SettingsViewProps) {
  const [settings, setSettings] = useState<FlintSettings | null>(null);
  const [saved, setSaved] = useState<FlintSettings | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [syncError, setSyncError] = useState("");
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
  const [syncBusy, setSyncBusy] = useState(false);
  const [recordingKey, setRecordingKey] = useState<keyof ShortcutConfig | null>(null);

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

  useEffect(() => {
    if (status?.webdav_last_sync_status) setSyncError("");
  }, [status?.webdav_last_sync_status]);

  const loadSnapshot = (value: FlintSettings) => {
    setSaved(value);
    setSettings(value);
    setIgnoredInput(value.ignored_apps.join(", "));
    setRootsInput(value.workspace_roots.join("\n"));
  };

  useEffect(() => {
    if (!active || saved) return;
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      const fallback: FlintSettings = {
        max_history: 500,
        ignored_apps: ["1password.exe", "bitwarden.exe", "keepass.exe", "flint.exe"],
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
        webdav: { url: "", username: "", password: "", passphrase: "", auto_sync: false },
        text_expander_enabled: true,
        text_expander_prefix: ";",
        panel_opacity: 95,
      };
      loadSnapshot(fallback);
      return;
    }
    let cancelled = false;
    invoke<FlintSettings>("get_settings")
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
  const dirty = JSON.stringify(settings) !== JSON.stringify(saved) ||
    ignoredInput !== saved.ignored_apps.join(", ") || rootsInput !== saved.workspace_roots.join("\n");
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
    const updated: FlintSettings = {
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
      onNotify(`已清空 ${count} 条未置顶剪贴板记录`);
    } catch (error) {
      onNotify(`清空失败：${String(error)}`);
    }
  };

  const handleExportBackup = async () => {
    try {
      const saved = await invoke<string>("export_backup_file");
      onNotify(`备份已导出至 ${saved}`);
    } catch (e) {
      if (!String(e).includes("取消")) onNotify(String(e));
    }
  };

  const handleImportBackup = async () => {
    if (dirty) return onNotify("导入前请先保存或取消更改");
    setSyncBusy(true);
    setSyncError("");
    try {
      const sum = await invoke<SyncImportSummary>("import_backup_file");
      const fresh = await invoke<FlintSettings>("get_settings");
      loadSnapshot(fresh);
      onRefreshStatus();
      onNotify(
        `导入成功：${sum.snippets_merged} 片段 · ${sum.scripts_merged} 脚本 · ${sum.pinned_merged} 置顶`
      );
    } catch (e) {
      if (!String(e).includes("取消")) onNotify(String(e));
    } finally {
      setSyncBusy(false);
    }
  };

  const handleWebDavPush = async () => {
    if (dirty) return onNotify("同步前请先保存或取消更改");
    setSyncBusy(true);
    setSyncError("");
    try {
      const msg = await invoke<string>("webdav_push_sync", { cfg: settings.webdav });
      const fresh = await invoke<FlintSettings>("get_settings");
      loadSnapshot(fresh);
      onRefreshStatus();
      onNotify(msg);
    } catch (e) {
      setSyncError(String(e));
      onRefreshStatus();
      onNotify(String(e));
    } finally {
      setSyncBusy(false);
    }
  };

  const handleWebDavPull = async () => {
    if (dirty) return onNotify("同步前请先保存或取消更改");
    setSyncBusy(true);
    setSyncError("");
    try {
      const resp = await invoke<WebDavPullResponse>("webdav_pull_sync", {
        cfg: settings.webdav,
      });
      const fresh = await invoke<FlintSettings>("get_settings");
      loadSnapshot(fresh);
      onRefreshStatus();
      onNotify(
        `WebDAV 拉取合并完成（${resp.encrypted ? "AES-256-GCM 已解密" : "明文"} · ${resp.summary.snippets_merged} 片段 · ${resp.summary.scripts_merged} 脚本）`
      );
    } catch (e) {
      setSyncError(String(e));
      onRefreshStatus();
      onNotify(String(e));
    } finally {
      setSyncBusy(false);
    }
  };

  const updateWebDav = (patch: Partial<FlintSettings["webdav"]>) => {
    const base = settings.webdav ?? {
      url: "",
      username: "",
      password: "",
      passphrase: "",
      auto_sync: false,
    };
    setSettings({
      ...settings,
      webdav: {
        ...base,
        ...patch,
      },
    });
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

  const syncStatus = syncError || status?.webdav_last_sync_status || saved.webdav?.last_sync_status;
  const syncFailed = Boolean(syncError || syncStatus?.includes("失败"));
  const autoUpload = saved.webdav?.auto_sync;

  return (
    <div className="flex h-full flex-col text-sm">
      <div inert={saving || syncBusy} className="flint-scroll-mask min-h-0 flex-1 overflow-y-auto px-5 py-3">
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
              <div className="flint-segmented inline-flex items-center gap-0.5 rounded-lg p-0.5">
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
                    className={`flint-pressable rounded-md px-3 py-0.5 text-xs font-medium ${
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
            <div className="flex min-h-12 items-center justify-between text-zinc-200">
              {isMac ? (
                <span className="text-xs text-zinc-400">macOS 暂不支持全局文本展开、窗口管理与文件对话框跳转。自动粘贴需要辅助功能权限。</span>
              ) : <>
              <span>全局文本展开</span>
              <AppleSwitch
                label="全局文本展开"
                checked={settings.text_expander_enabled ?? true}
                onChange={(v) => setSettings({ ...settings, text_expander_enabled: v })}
              />
              </>}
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
            {autoUpload && (
              <span className="text-xs text-zinc-400">
                {saved.webdav.url.trim() ? "已开启自动上传" : "自动上传缺少地址"}
              </span>
            )}
            {syncFailed && <span className="text-xs text-amber-300">最近同步失败</span>}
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
                {!isMac && <>
                <label className="flex items-center justify-between text-zinc-300">
                  <span>文本展开前缀</span>
                  <input
                    value={settings.text_expander_prefix ?? ";"}
                    maxLength={3}
                    onChange={(e) =>
                      setSettings({ ...settings, text_expander_prefix: e.target.value })
                    }
                    className="w-12 rounded-lg border border-white/10 bg-black/40 px-2 py-0.5 text-center font-mono text-amber-300 focus:border-amber-400/50 focus:outline-none"
                  />
                </label>
                {renderShortcut("quick_switch", "文件对话框路径跳转")}
                </>}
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
              <label className="block space-y-1">
                <div className="font-medium text-zinc-200">{isMac ? "剪贴板排除应用（Bundle ID，逗号分隔）" : "剪贴板与文本展开排除进程（逗号分隔）"}</div>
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
                    className="flint-pressable flex w-fit items-center gap-1.5 rounded-lg bg-red-500/14 px-2.5 py-1.5 text-xs font-medium text-red-300 hover:bg-red-500/24"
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
            </section>

            <section className="space-y-3 py-4">
              <div className="flex items-center justify-between">
                <h3 className="flex items-center gap-2 font-semibold text-zinc-100">
                  <Cloud size={16} className="text-amber-400" /> 备份与同步
                </h3>
                  <div className="flex items-center gap-1.5">
                    <button
                      onClick={handleExportBackup}
                      className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-xs text-zinc-200 hover:bg-white/10"
                    >
                      <Download className="h-3 w-3" /> 导出 JSON
                    </button>
                    <button
                      onClick={handleImportBackup}
                      className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-xs text-zinc-200 hover:bg-white/10"
                    >
                      <Upload className="h-3 w-3" /> 导入 JSON
                    </button>
                  </div>
                </div>
              <p className="text-xs text-zinc-400">
                JSON 备份为明文，包含设置、片段、脚本及最近 100 条置顶文本或代码。
              </p>
              <div className="grid grid-cols-12 gap-1.5">
                <input
                  value={settings.webdav?.url ?? ""}
                  onChange={(e) => updateWebDav({ url: e.target.value })}
                  placeholder="WebDAV 目录或文件 URL"
                  className="col-span-6 rounded-lg border border-white/10 bg-black/40 px-2.5 py-1.5 font-mono text-xs text-zinc-200 focus:border-amber-400/50 focus:outline-none"
                />
                <input
                  value={settings.webdav?.username ?? ""}
                  onChange={(e) => updateWebDav({ username: e.target.value })}
                  placeholder="账号"
                  className="col-span-3 rounded-lg border border-white/10 bg-black/40 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-amber-400/50 focus:outline-none"
                />
                <input
                  type="password"
                  value={settings.webdav?.password ?? ""}
                  onChange={(e) => updateWebDav({ password: e.target.value })}
                  placeholder="应用密码"
                  className="col-span-3 rounded-lg border border-white/10 bg-black/40 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-amber-400/50 focus:outline-none"
                />
              </div>
              <div className="grid grid-cols-12 items-center gap-2">
                <div className="col-span-7 flex items-center gap-1.5">
                  <Lock className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                  <input
                    type="password"
                    value={settings.webdav?.passphrase ?? ""}
                    onChange={(e) => updateWebDav({ passphrase: e.target.value })}
                    placeholder="端到端加密口令（选填）"
                    className="w-full rounded-lg border border-emerald-500/25 bg-black/40 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-emerald-400/50 focus:outline-none"
                  />
                </div>
                <div className="col-span-5 flex items-center justify-end gap-2 text-xs text-zinc-300">
                  <span>修改后自动上传</span>
                  <AppleSwitch
                    label="修改后自动上传"
                    checked={settings.webdav?.auto_sync ?? false}
                    onChange={(v) => updateWebDav({ auto_sync: v })}
                  />
                </div>
              </div>
              <div className="flex items-center justify-between gap-2 text-xs text-zinc-500">
                <span>WebDAV 未设口令时明文上传，拉取需手动执行。</span>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    onClick={handleWebDavPush}
                    disabled={syncBusy}
                    className="flint-pressable flex items-center gap-1 rounded-lg bg-sky-500/18 px-2.5 py-1 text-xs font-medium text-sky-200 hover:bg-sky-500/28 disabled:opacity-45"
                  >
                    <CloudUpload className="h-3.5 w-3.5" /> 上传同步
                  </button>
                  <button
                    onClick={handleWebDavPull}
                    disabled={syncBusy}
                    className="flint-pressable flex items-center gap-1 rounded-lg bg-emerald-500/18 px-2.5 py-1 text-xs font-medium text-emerald-200 hover:bg-emerald-500/28 disabled:opacity-45"
                  >
                    <CloudDownload className="h-3.5 w-3.5" /> 拉取合并
                  </button>
                </div>
              </div>
              {syncStatus && (
                <p role="status" className={`break-all text-xs ${syncFailed ? "text-amber-300" : "text-zinc-400"}`}>
                  最近同步 · {syncStatus}
                </p>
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
          disabled={saving || syncBusy || (!dirty && !pendingEntry)}
          className="h-9 rounded-lg px-3 text-zinc-300 hover:bg-white/10 disabled:opacity-50"
        >
          取消更改
        </button>
        <button
          onClick={handleSave}
          disabled={saving || syncBusy || !dirty}
          className="flex h-9 items-center gap-1.5 rounded-lg bg-amber-500 px-4 font-semibold text-zinc-950 hover:bg-amber-400 disabled:opacity-60"
        >
          <Save className="size-4" /> {saving ? "保存中…" : "保存设置"}
        </button>
      </div>
    </div>
  );
}
