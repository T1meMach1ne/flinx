import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Globe,
  Keyboard,
  Moon,
  Plus,
  Save,
  Shield,
  Sun,
  Trash2,
} from "lucide-react";
import type {
  AppStatus,
  CustomRedactRule,
  FlintSettings,
  SaveSettingsResponse,
  WebSearchEngine,
} from "../types/flint";

interface SettingsViewProps {
  status: AppStatus | null;
  onNotify: (msg: string) => void;
  onRefreshStatus: () => void;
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

  return (
    <div className="h-full overflow-y-auto p-4 space-y-3.5 text-xs">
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
      <div className="grid grid-cols-2 gap-3">
        <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-2.5">
          <div className="font-medium text-zinc-200">基础与外观</div>
          <label className="flex items-center justify-between cursor-pointer text-zinc-400">
            <span>开机静默自启（缩在托盘）</span>
            <input
              type="checkbox"
              checked={settings.autostart}
              onChange={(e) => setSettings({ ...settings, autostart: e.target.checked })}
              className="accent-amber-500"
            />
          </label>
          <label className="flex items-center justify-between cursor-pointer text-zinc-400">
            <span>剪贴板默认隐私遮罩</span>
            <input
              type="checkbox"
              checked={settings.privacy_mask}
              onChange={(e) => setSettings({ ...settings, privacy_mask: e.target.checked })}
              className="accent-amber-500"
            />
          </label>
          <div className="flex items-center justify-between text-zinc-400">
            <span>界面主题</span>
            <div className="flex items-center gap-1">
              {(
                [
                  { id: "dark", label: "深色", icon: Moon },
                  { id: "light", label: "浅色", icon: Sun },
                  { id: "system", label: "跟随系统", icon: null },
                ] as const
              ).map((t) => (
                <button
                  key={t.id}
                  onClick={() => setSettings({ ...settings, theme: t.id })}
                  className={`rounded-md px-2 py-0.5 text-[11px] transition ${
                    settings.theme === t.id
                      ? "bg-amber-500/20 text-amber-300 ring-1 ring-amber-500/40"
                      : "bg-white/5 text-zinc-400 hover:bg-white/10"
                  }`}
                >
                  {t.label}
                </button>
              ))}
            </div>
          </div>
          <label className="flex items-center justify-between text-zinc-400">
            <span>剪贴板历史上限</span>
            <input
              type="number"
              min={20}
              max={5000}
              value={settings.max_history}
              onChange={(e) =>
                setSettings({ ...settings, max_history: Number(e.target.value) || 300 })
              }
              className="w-20 rounded border border-white/10 bg-black/40 px-2 py-0.5 text-right text-zinc-200"
            />
          </label>
        </div>

        <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-2">
          <div className="flex items-center justify-between">
            <span className="font-medium text-zinc-200">存储与实时索引</span>
            <span
              className={`rounded px-1.5 py-0.5 text-[10px] ${
                settings.portable_mode
                  ? "bg-emerald-500/20 text-emerald-300"
                  : "bg-white/8 text-zinc-400"
              }`}
            >
              {settings.portable_mode ? "便携模式" : "标准模式"}
            </span>
          </div>
          <div className="text-[11px] text-zinc-400 space-y-1">
            <div>
              剪贴板 {status?.db.clipboard_count ?? 0} 条 · 片段 {status?.db.snippet_count ?? 0} 条
            </div>
            <div>
              应用 {status?.indexed_apps ?? 0} · Git {status?.indexed_projects ?? 0} · 本地文件{" "}
              {(status?.indexed_files ?? 0).toLocaleString()}
            </div>
            <div className="truncate text-[10px] text-zinc-500" title={status?.db.db_path}>
              DB: {status?.db.db_path ?? "本地 SQLite"}
            </div>
          </div>
          <button
            onClick={handleClearUnpinned}
            className="mt-1 flex items-center gap-1 rounded-lg bg-red-500/15 px-2.5 py-1 text-[11px] text-red-300 hover:bg-red-500/25"
          >
            <Trash2 className="h-3 w-3" /> 清空未置顶剪贴板历史
          </button>
        </div>
      </div>

      {/* Row 2: Custom Global Shortcuts with Interactive Recorder */}
      <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-2">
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
      <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-2">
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
      <div className="grid grid-cols-2 gap-3">
        <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-1.5">
          <div className="font-medium text-zinc-200">隐私排除进程（逗号分隔）</div>
          <textarea
            rows={2}
            value={ignoredInput}
            onChange={(e) => setIgnoredInput(e.target.value)}
            className="w-full rounded-lg border border-white/10 bg-black/40 p-2 font-mono text-[11px] text-zinc-200 focus:border-amber-500/50 focus:outline-none"
          />
        </div>

        <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-1.5">
          <div className="font-medium text-zinc-200">Git 与实时监听工作区（每行一个）</div>
          <textarea
            rows={2}
            value={rootsInput}
            onChange={(e) => setRootsInput(e.target.value)}
            placeholder="D:\JavaProject"
            className="w-full rounded-lg border border-white/10 bg-black/40 p-2 font-mono text-[11px] text-zinc-200 focus:border-amber-500/50 focus:outline-none"
          />
        </div>
      </div>

      {/* Row 5: Custom Redaction Rules */}
      <div className="rounded-xl border border-white/8 bg-white/[0.02] p-3 space-y-2">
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
