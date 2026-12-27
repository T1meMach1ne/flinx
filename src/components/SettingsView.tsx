import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "motion/react";
import {
  AlertTriangle,
  Cloud,
  CloudDownload,
  CloudUpload,
  Download,
  Globe,
  Keyboard,
  Moon,
  Plus,
  Save,
  Shield,
  Sun,
  Trash2,
  Upload,
} from "lucide-react";
import type {
  AppStatus,
  CustomRedactRule,
  FlintSettings,
  SaveSettingsResponse,
  SyncImportSummary,
  WebSearchEngine,
} from "../types/flint";

interface SettingsViewProps {
  status: AppStatus | null;
  onNotify: (msg: string) => void;
  onRefreshStatus: () => void;
}

function AppleSwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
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

export default function SettingsView({
  status,
  onNotify,
  onRefreshStatus,
}: SettingsViewProps) {
  const [settings, setSettings] = useState<FlintSettings | null>(null);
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
  const [recordingKey, setRecordingKey] = useState<"launcher" | "clipboard" | "media" | null>(null);

  const formatRecordedShortcut = (e: React.KeyboardEvent): string | null => {
    const mods: string[] = [];
    if (e.ctrlKey) mods.push("Ctrl");
    if (e.altKey) mods.push("Alt");
    if (e.shiftKey) mods.push("Shift");
    if (e.metaKey) mods.push("Super");
    if (mods.length === 0) return null;

    const ignored = ["Control", "Alt", "Shift", "Meta"];
    if (ignored.includes(e.key)) return null;

    let keyPart = e.key;
    if (e.code === "Space" || e.key === " ") keyPart = "Space";
    else if (e.key.length === 1) keyPart = e.key.toUpperCase();
    return [...mods, keyPart].join("+");
  };

  useEffect(() => {
    setConflicts(status?.shortcut_conflicts ?? []);
  }, [status?.shortcut_conflicts]);

  useEffect(() => {
    if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
      const fallback: FlintSettings = {
        max_history: 300,
        ignored_apps: ["1password.exe", "bitwarden.exe", "keepass.exe", "flint.exe"],
        workspace_roots: ["D:\\JavaProject"],
        custom_redact_rules: [],
        autostart: false,
        portable_mode: false,
        shortcuts: { launcher: "Alt+Space", clipboard: "Alt+V", media: "Alt+D" },
        theme: "dark",
        privacy_mask: false,
        web_search_engines: [
          { keyword: "gh", name: "GitHub", url_template: "https://github.com/search?q={query}" },
          { keyword: "bd", name: "百度", url_template: "https://www.baidu.com/s?wd={query}" },
        ],
        webdav: { url: "", username: "", password: "" },
      };
      setSettings(fallback);
      setIgnoredInput(fallback.ignored_apps.join(", "));
      setRootsInput(fallback.workspace_roots.join("\n"));
      return;
    }
    invoke<FlintSettings>("get_settings")
      .then((s) => {
        setSettings(s);
        setIgnoredInput(s.ignored_apps.join(", "));
        setRootsInput(s.workspace_roots.join("\n"));
      })
      .catch(() => {});
  }, []);

  if (!settings) {
    return (
      <div className="flex h-full items-center justify-center text-xs text-zinc-500">
        正在加载设置...
      </div>
    );
  }

  const handleSave = async () => {
    const updated: FlintSettings = {
      ...settings,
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
      setSettings(resp.settings);
      setConflicts(resp.shortcut_conflicts);
      onRefreshStatus();
      if (resp.shortcut_conflicts.length > 0) {
        onNotify(`设置已保存，但存在 ${resp.shortcut_conflicts.length} 个快捷键冲突`);
      } else {
        onNotify("设置已保存并立即生效");
      }
    } catch (e) {
      onNotify(`保存失败: ${String(e)}`);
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
    const count = await invoke<number>("clear_unpinned_clipboard");
    onRefreshStatus();
    onNotify(`已清空 ${count} 条未置顶剪贴板记录`);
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
    try {
      const sum = await invoke<SyncImportSummary>("import_backup_file");
      const fresh = await invoke<FlintSettings>("get_settings");
      setSettings(fresh);
      setIgnoredInput(fresh.ignored_apps.join(", "));
      setRootsInput(fresh.workspace_roots.join("\n"));
      onRefreshStatus();
      onNotify(
        `导入成功：${sum.snippets_merged} 片段 · ${sum.scripts_merged} 脚本 · ${sum.pinned_merged} 置顶`
      );
    } catch (e) {
      if (!String(e).includes("取消")) onNotify(String(e));
    }
  };

  const handleWebDavPush = async () => {
    if (!settings) return;
    setSyncBusy(true);
    try {
      const msg = await invoke<string>("webdav_push_sync", { cfg: settings.webdav });
      onNotify(msg);
    } catch (e) {
      onNotify(String(e));
    } finally {
      setSyncBusy(false);
    }
  };

  const handleWebDavPull = async () => {
    if (!settings) return;
    setSyncBusy(true);
    try {
      const sum = await invoke<SyncImportSummary>("webdav_pull_sync", { cfg: settings.webdav });
      const fresh = await invoke<FlintSettings>("get_settings");
      setSettings(fresh);
      setIgnoredInput(fresh.ignored_apps.join(", "));
      setRootsInput(fresh.workspace_roots.join("\n"));
      onRefreshStatus();
      onNotify(
        `WebDAV 拉取合并完成：${sum.snippets_merged} 片段 · ${sum.scripts_merged} 脚本 · ${sum.pinned_merged} 置顶`
      );
    } catch (e) {
      onNotify(String(e));
    } finally {
      setSyncBusy(false);
    }
  };

  return (
    <div className="flint-scroll-mask h-full overflow-y-auto px-5 py-4 space-y-4 text-xs">
      {/* Shortcut Conflict Banner */}
      {conflicts.length > 0 && (
        <div className="rounded-xl border border-amber-500/35 bg-amber-500/12 p-3 text-amber-200 space-y-1">
          <div className="flex items-center gap-1.5 font-medium">
            <AlertTriangle className="h-3.5 w-3.5 text-amber-400" />
            <span>全局快捷键冲突警告</span>
          </div>
          {conflicts.map((c, i) => (
            <div key={i} className="text-[11px] opacity-90">
              • {c}
            </div>
          ))}
        </div>
      )}

      {/* Row 1: General + Theme & Storage */}
      <div className="grid grid-cols-2 gap-3.5">
        <div className="flint-card rounded-2xl p-3.5 space-y-2.5">
          <div className="flint-section-label text-zinc-400">基础与外观</div>
          <div className="divide-y divide-white/[0.06]">
            <div className="flex items-center justify-between py-2 first:pt-0.5 text-zinc-300">
              <span>开机静默自启（缩在托盘）</span>
              <AppleSwitch
                checked={settings.autostart}
                onChange={(v) => setSettings({ ...settings, autostart: v })}
              />
            </div>
            <div className="flex items-center justify-between py-2 text-zinc-300">
              <span>剪贴板默认隐私遮罩</span>
              <AppleSwitch
                checked={settings.privacy_mask}
                onChange={(v) => setSettings({ ...settings, privacy_mask: v })}
              />
            </div>
            <div className="flex items-center justify-between py-2 text-zinc-300">
              <span>界面主题</span>
              <div className="flint-segmented inline-flex items-center gap-0.5 rounded-lg p-0.5">
                {(
                  [
                    { id: "dark", label: "深色", icon: Moon },
                    { id: "light", label: "浅色", icon: Sun },
                    { id: "system", label: "系统", icon: null },
                  ] as const
                ).map((t) => (
                  <button
                    key={t.id}
                    onClick={() => setSettings({ ...settings, theme: t.id })}
                    className={`flint-pressable rounded-md px-2 py-0.5 text-[11px] font-medium ${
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
            <div className="flex items-center justify-between pt-2 text-zinc-300">
              <span>剪贴板历史上限</span>
              <input
                type="number"
                min={20}
                max={5000}
                value={settings.max_history}
                onChange={(e) =>
                  setSettings({ ...settings, max_history: Number(e.target.value) || 300 })
                }
                className="w-20 rounded-lg border border-white/10 bg-black/40 px-2 py-0.5 text-right font-mono text-zinc-200 tabular-nums focus:border-amber-400/50 focus:outline-none"
              />
            </div>
          </div>
        </div>

        <div className="flint-card flex flex-col justify-between rounded-2xl p-3.5 space-y-2">
          <div className="space-y-2.5">
            <div className="flex items-center justify-between">
              <span className="flint-section-label text-zinc-400">存储与实时索引</span>
              <span
                className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                  settings.portable_mode
                    ? "bg-emerald-500/20 text-emerald-300"
                    : "bg-white/8 text-zinc-400"
                }`}
              >
                {settings.portable_mode ? "便携模式" : "标准模式"}
              </span>
            </div>
            <div className="grid grid-cols-3 gap-1.5 text-center tabular-nums">
              <div className="rounded-xl bg-black/30 px-2 py-2">
                <div className="text-[14px] font-semibold text-zinc-100">
                  {status?.indexed_apps ?? 0}
                </div>
                <div className="text-[10px] text-zinc-500">应用</div>
              </div>
              <div className="rounded-xl bg-black/30 px-2 py-2">
                <div className="text-[14px] font-semibold text-zinc-100">
                  {status?.indexed_projects ?? 0}
                </div>
                <div className="text-[10px] text-zinc-500">Git 仓库</div>
              </div>
              <div className="rounded-xl bg-black/30 px-2 py-2">
                <div className="text-[14px] font-semibold text-amber-300">
                  {(status?.indexed_files ?? 0).toLocaleString()}
                </div>
                <div className="text-[10px] text-zinc-500">本地文件</div>
              </div>
            </div>
            <div className="truncate text-[10px] text-zinc-500" title={status?.db.db_path}>
              DB: {status?.db.db_path ?? "本地 SQLite"}
            </div>
          </div>
          <button
            onClick={handleClearUnpinned}
            className="flint-pressable flex w-fit items-center gap-1.5 rounded-lg bg-red-500/14 px-2.5 py-1.5 text-[11px] font-medium text-red-300 hover:bg-red-500/24"
          >
            <Trash2 className="h-3.5 w-3.5" /> 清空未置顶剪贴板历史
          </button>
        </div>
      </div>

      {/* Row 2: Custom Global Shortcuts with Interactive Recorder */}
      <div className="flint-card rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5 font-medium text-zinc-200">
            <Keyboard className="h-3.5 w-3.5 text-amber-400" /> 自定义全局快捷键（点击输入框直接按下组合键录制）
          </div>
          <button
            onClick={() =>
              setSettings({
                ...settings,
                shortcuts: { launcher: "Alt+Space", clipboard: "Alt+V", media: "Alt+D" },
              })
            }
            className="text-[11px] text-zinc-400 hover:text-amber-300"
          >
            恢复默认
          </button>
        </div>
        <div className="grid grid-cols-3 gap-2">
          {(
            [
              { field: "launcher", label: "启动器主面板" },
              { field: "clipboard", label: "智能剪贴板" },
              { field: "media", label: "媒体处理盒" },
            ] as const
          ).map(({ field, label }) => {
            const isRec = recordingKey === field;
            return (
              <label key={field} className="space-y-1">
                <span className="text-[11px] text-zinc-400">{label}</span>
                <input
                  readOnly
                  value={isRec ? "请按下组合键..." : settings.shortcuts[field]}
                  onFocus={() => setRecordingKey(field)}
                  onBlur={() => setRecordingKey(null)}
                  onKeyDown={(e) => {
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
                  className={`w-full cursor-pointer rounded border px-2 py-1 font-mono text-[11px] focus:outline-none ${
                    isRec
                      ? "border-amber-400 bg-amber-500/15 text-amber-200"
                      : "border-white/10 bg-black/40 text-zinc-200 hover:border-white/25"
                  }`}
                />
              </label>
            );
          })}
        </div>
      </div>

      {/* Row 3: Custom Web Search Keywords (Listary style) */}
      <div className="flint-card rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center gap-1.5 font-medium text-zinc-200">
          <Globe className="h-3.5 w-3.5 text-sky-400" /> 自定义网页搜索关键词（如输入 <code className="text-amber-300">gh tauri</code> / <code className="text-amber-300">bd rust</code>）
        </div>
        <div className="flex flex-wrap gap-1.5">
          {settings.web_search_engines.map((eng, idx) => (
            <div
              key={`${eng.keyword}-${idx}`}
              className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-black/30 px-2 py-1 font-mono text-[11px]"
            >
              <span className="font-semibold text-amber-300">{eng.keyword}</span>
              <span className="text-zinc-300">{eng.name}</span>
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
            placeholder="关键词 (如 zh)"
            className="col-span-2 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-[11px] text-zinc-200"
          />
          <input
            value={newEngName}
            onChange={(e) => setNewEngName(e.target.value)}
            placeholder="名称 (如知乎)"
            className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 text-[11px] text-zinc-200"
          />
          <input
            value={newEngUrl}
            onChange={(e) => setNewEngUrl(e.target.value)}
            placeholder="URL 模板，含 {query}"
            className="col-span-6 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-[11px] text-zinc-200"
          />
          <button
            onClick={handleAddEngine}
            title="添加搜索引擎"
            className="col-span-1 flex items-center justify-center rounded bg-white/10 text-zinc-200 hover:bg-white/20"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Row 4: Privacy Ignored Apps & Git Workspace Roots */}
      <div className="grid grid-cols-2 gap-3.5">
        <div className="flint-card rounded-2xl p-3.5 space-y-1.5">
          <div className="font-medium text-zinc-200">隐私排除进程（逗号分隔）</div>
          <textarea
            rows={2}
            value={ignoredInput}
            onChange={(e) => setIgnoredInput(e.target.value)}
            className="w-full rounded-xl border border-white/10 bg-black/40 p-2 font-mono text-[11px] text-zinc-200 focus:border-amber-500/50 focus:outline-none"
          />
        </div>

        <div className="flint-card rounded-2xl p-3.5 space-y-1.5">
          <div className="font-medium text-zinc-200">Git 与实时监听工作区（每行一个）</div>
          <textarea
            rows={2}
            value={rootsInput}
            onChange={(e) => setRootsInput(e.target.value)}
            placeholder="D:\JavaProject"
            className="w-full rounded-xl border border-white/10 bg-black/40 p-2 font-mono text-[11px] text-zinc-200 focus:border-amber-500/50 focus:outline-none"
          />
        </div>
      </div>

      {/* Row 5: Custom Redaction Rules */}
      <div className="flint-card rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center gap-1.5 font-medium text-zinc-200">
          <Shield className="h-3.5 w-3.5 text-emerald-400" /> 自定义 AI 脱敏正则规则
        </div>
        {settings.custom_redact_rules.length > 0 && (
          <div className="space-y-1">
            {settings.custom_redact_rules.map((r, idx) => (
              <div
                key={idx}
                className="flex items-center justify-between rounded-lg bg-black/30 px-2.5 py-1.5 font-mono text-[11px]"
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
            placeholder="规则名（如内部工单）"
            className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 text-[11px] text-zinc-200"
          />
          <input
            value={newRulePattern}
            onChange={(e) => setNewRulePattern(e.target.value)}
            placeholder="正则表达式，如 PROJ-\d+"
            className="col-span-5 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-[11px] text-zinc-200"
          />
          <input
            value={newRuleRepl}
            onChange={(e) => setNewRuleRepl(e.target.value)}
            placeholder="替换文本"
            className="col-span-3 rounded border border-white/10 bg-black/40 px-2 py-1 font-mono text-[11px] text-zinc-200"
          />
          <button
            onClick={handleAddRule}
            className="col-span-1 flex items-center justify-center rounded bg-white/10 text-zinc-200 hover:bg-white/20"
            title="添加规则"
          >
            <Plus className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Row 6: Backup & Cross-Device WebDAV Sync */}
      <div className="flint-card rounded-2xl p-3.5 space-y-2.5">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5 font-medium text-zinc-200">
            <Cloud className="h-3.5 w-3.5 text-sky-400" /> 备份与跨设备同步（JSON 导出导入 / WebDAV）
          </div>
          <div className="flex items-center gap-1.5">
            <button
              onClick={handleExportBackup}
              className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-zinc-200 hover:bg-white/10"
            >
              <Download className="h-3 w-3" /> 导出 JSON
            </button>
            <button
              onClick={handleImportBackup}
              className="flint-pressable flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] text-zinc-200 hover:bg-white/10"
            >
              <Upload className="h-3 w-3" /> 导入 JSON
            </button>
          </div>
        </div>
        <div className="grid grid-cols-12 gap-1.5">
          <input
            value={settings.webdav?.url ?? ""}
            onChange={(e) =>
              setSettings({
                ...settings,
                webdav: { ...(settings.webdav ?? { url: "", username: "", password: "" }), url: e.target.value },
              })
            }
            placeholder="WebDAV 目录或文件 URL（如坚果云 https://dav.jianguoyun.com/dav/flint/）"
            className="col-span-6 rounded-lg border border-white/10 bg-black/40 px-2.5 py-1.5 font-mono text-[11px] text-zinc-200 focus:border-amber-400/50 focus:outline-none"
          />
          <input
            value={settings.webdav?.username ?? ""}
            onChange={(e) =>
              setSettings({
                ...settings,
                webdav: { ...(settings.webdav ?? { url: "", username: "", password: "" }), username: e.target.value },
              })
            }
            placeholder="账号"
            className="col-span-3 rounded-lg border border-white/10 bg-black/40 px-2 py-1.5 text-[11px] text-zinc-200 focus:border-amber-400/50 focus:outline-none"
          />
          <input
            type="password"
            value={settings.webdav?.password ?? ""}
            onChange={(e) =>
              setSettings({
                ...settings,
                webdav: { ...(settings.webdav ?? { url: "", username: "", password: "" }), password: e.target.value },
              })
            }
            placeholder="应用密码"
            className="col-span-3 rounded-lg border border-white/10 bg-black/40 px-2 py-1.5 text-[11px] text-zinc-200 focus:border-amber-400/50 focus:outline-none"
          />
        </div>
        <div className="flex items-center justify-between text-[11px] text-zinc-500">
          <span>同步范围：设置、自定义脱敏规则、网页搜索引擎、快捷片段、自定义脚本与置顶剪贴板（不含密码）</span>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              onClick={handleWebDavPush}
              disabled={syncBusy}
              className="flint-pressable flex items-center gap-1 rounded-lg bg-sky-500/18 px-2.5 py-1 text-[11px] font-medium text-sky-200 hover:bg-sky-500/28 disabled:opacity-45"
            >
              <CloudUpload className="h-3.5 w-3.5" /> 上传同步
            </button>
            <button
              onClick={handleWebDavPull}
              disabled={syncBusy}
              className="flint-pressable flex items-center gap-1 rounded-lg bg-emerald-500/18 px-2.5 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/28 disabled:opacity-45"
            >
              <CloudDownload className="h-3.5 w-3.5" /> 拉取合并
            </button>
          </div>
        </div>
      </div>

      <div className="flex justify-end">
        <button
          onClick={handleSave}
          className="flex items-center gap-1.5 rounded-lg bg-amber-500 px-4 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
        >
          <Save className="h-3.5 w-3.5" /> 保存设置
        </button>
      </div>
    </div>
  );
}
