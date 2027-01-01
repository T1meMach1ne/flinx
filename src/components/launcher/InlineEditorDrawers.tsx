import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { isMac } from "../../platform";
import type { ScriptCommand, ScriptPreset, Snippet } from "../../types/flinx";

export interface SnippetFormDrawerProps {
  open: boolean;
  editingItem: Snippet | null;
  onClose: () => void;
  onSaved: () => void;
  onNotify: (msg: string) => void;
}

export function SnippetFormDrawer({
  open,
  editingItem,
  onClose,
  onSaved,
  onNotify,
}: SnippetFormDrawerProps) {
  const [title, setTitle] = useState("");
  const [keyword, setKeyword] = useState("");
  const [category, setCategory] = useState("dev");
  const [body, setBody] = useState("");

  useEffect(() => {
    if (!open) return;
    if (editingItem) {
      setTitle(editingItem.title);
      setKeyword(editingItem.keyword ?? "");
      setCategory(editingItem.category);
      setBody(editingItem.body);
    } else {
      setTitle("");
      setKeyword("");
      setCategory("dev");
      setBody("");
    }
  }, [open, editingItem]);

  if (!open) return null;

  const handleSave = async () => {
    if (!title.trim() || !body.trim()) {
      onNotify("请填写片段标题和正文");
      return;
    }
    try {
      await invoke("upsert_snippet", {
        input: {
          id: editingItem?.id ?? null,
          title: title.trim(),
          keyword: keyword.trim() || null,
          body,
          category: category.trim() || "dev",
        },
      });
      onNotify(editingItem ? "快捷片段已更新（全局展开已同步）" : "快捷片段已保存");
      onClose();
      onSaved();
    } catch (e) {
      onNotify(String(e));
    }
  };

  return (
    <div className="border-b border-amber-500/25 bg-amber-500/[0.06] px-4 py-3 space-y-2">
      <div className="flex items-center justify-between text-xs font-medium text-amber-200">
        <span>
          {editingItem ? "编辑快捷片段" : "新建快捷片段"}（支持 &#123;&#123;date&#125;&#125; · &#123;&#123;time&#125;&#125; · &#123;&#123;clipboard&#125;&#125; · &#123;&#123;cursor&#125;&#125;）
        </span>
        <button
          onClick={onClose}
          className="rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
        >
          取消
        </button>
      </div>
      <div className="grid grid-cols-3 gap-2">
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="标题，如常用邮箱"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
        />
        <input
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          placeholder="触发词（如 mail → 全局敲 ;mail+空格）"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
        />
        <input
          value={category}
          onChange={(e) => setCategory(e.target.value)}
          placeholder="分类，如 ai / git"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
        />
      </div>
      <textarea
        value={body}
        onChange={(e) => setBody(e.target.value)}
        rows={2}
        placeholder="输入片段正文（可插入 {{cursor}} 自动定位光标）..."
        className="w-full rounded-lg border border-white/10 bg-black/50 p-2 font-mono text-xs text-zinc-100 focus:border-amber-500/50 focus:outline-none"
      />
      <div className="flex justify-end">
        <button
          onClick={handleSave}
          className="rounded-lg bg-amber-500 px-3 py-1 text-xs font-semibold text-zinc-950 hover:bg-amber-400"
        >
          {editingItem ? "更新片段" : "保存片段"}
        </button>
      </div>
    </div>
  );
}

export interface ScriptFormDrawerProps {
  open: boolean;
  editingItem: ScriptCommand | null;
  scriptPresets: ScriptPreset[];
  onClose: () => void;
  onSaved: () => void;
  onNotify: (msg: string) => void;
}

export function ScriptFormDrawer({
  open,
  editingItem,
  scriptPresets,
  onClose,
  onSaved,
  onNotify,
}: ScriptFormDrawerProps) {
  const [title, setTitle] = useState("");
  const [keyword, setKeyword] = useState("");
  const [shell, setShell] = useState(isMac ? "sh" : "powershell");
  const [mode, setMode] = useState<"text" | "script_filter">("text");
  const [workingDir, setWorkingDir] = useState("");
  const [body, setBody] = useState("");

  useEffect(() => {
    if (!open) return;
    if (editingItem) {
      setTitle(editingItem.title);
      setKeyword(editingItem.keyword ?? "");
      setShell(editingItem.shell);
      setMode(editingItem.mode === "script_filter" ? "script_filter" : "text");
      setWorkingDir(editingItem.working_dir ?? "");
      setBody(editingItem.script);
    } else {
      setTitle("");
      setKeyword("");
      setShell(isMac ? "sh" : "powershell");
      setMode("text");
      setWorkingDir("");
      setBody("");
    }
  }, [open, editingItem]);

  if (!open) return null;

  const handleSave = async () => {
    if (!title.trim() || !body.trim()) {
      onNotify("请填写脚本标题和命令内容");
      return;
    }
    try {
      await invoke("upsert_script", {
        input: {
          id: editingItem?.id ?? null,
          title: title.trim(),
          keyword: keyword.trim() || null,
          shell,
          script: body,
          working_dir: workingDir.trim() || null,
          mode,
        },
      });
      onNotify(editingItem ? "脚本已更新" : "脚本命令已保存");
      onClose();
      onSaved();
    } catch (e) {
      onNotify(String(e));
    }
  };

  return (
    <div className="border-b border-emerald-500/25 bg-emerald-500/[0.06] px-4 py-3 space-y-2">
      <div className="flex items-center justify-between text-xs font-medium text-emerald-200">
        <span>
          {editingItem ? "编辑自定义脚本" : "新建自定义脚本命令"}（支持 &#123;&#123;arg&#125;&#125; / &#123;&#123;1&#125;&#125; 动态传参）
        </span>
        <button
          onClick={onClose}
          className="rounded px-1.5 py-0.5 text-xs text-zinc-400 hover:bg-white/10 hover:text-zinc-200"
        >
          取消
        </button>
      </div>

      {!editingItem && scriptPresets.length > 0 && (
        <div className="flex flex-wrap items-center gap-1 text-xs">
          <span className="text-zinc-400">一键套用预设：</span>
          {scriptPresets.map((pr) => (
            <button
              key={pr.keyword}
              type="button"
              title={pr.description}
              onClick={() => {
                setTitle(pr.title);
                setKeyword(pr.keyword);
                setShell(pr.shell);
                setMode(pr.mode === "script_filter" ? "script_filter" : "text");
                setBody(pr.script);
              }}
              className="rounded-md border border-emerald-500/25 bg-black/35 px-2 py-0.5 text-emerald-200 hover:bg-emerald-500/20"
            >
              {pr.title}
            </button>
          ))}
        </div>
      )}

      <div className="grid grid-cols-4 gap-2">
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="标题，如 Ping 主机"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
        />
        <input
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          placeholder="触发词（如 ping）"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
        />
        <select
          value={shell}
          onChange={(e) => setShell(e.target.value)}
          className="rounded-lg border border-white/10 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
        >
          {isMac ? (
            <>
              <option value="sh">sh</option>
              {["powershell", "cmd"].includes(shell) && (
                <option value={shell}>{shell}（仅 Windows）</option>
              )}
            </>
          ) : (
            <>
              <option value="powershell">PowerShell</option>
              <option value="cmd">CMD</option>
            </>
          )}
          <option value="python">Python</option>
        </select>
        <input
          value={workingDir}
          onChange={(e) => setWorkingDir(e.target.value)}
          placeholder="工作目录（可选）"
          className="rounded-lg border border-white/10 bg-black/50 px-2.5 py-1.5 font-mono text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
        />
      </div>
      <div className="flex items-center justify-between gap-2 text-xs text-zinc-300">
        <div className="flex items-center gap-2">
          <span className="text-zinc-400">输出模式：</span>
          <button
            type="button"
            onClick={() => setMode("text")}
            className={`rounded-md px-2 py-0.5 ${
              mode === "text"
                ? "bg-emerald-500/25 text-emerald-200 ring-1 ring-emerald-400/40"
                : "bg-white/5 text-zinc-400 hover:bg-white/10"
            }`}
          >
            纯文本输出
          </button>
          <button
            type="button"
            onClick={() => setMode("script_filter")}
            className={`rounded-md px-2 py-0.5 ${
              mode === "script_filter"
                ? "bg-amber-500/25 text-amber-200 ring-1 ring-amber-400/40"
                : "bg-white/5 text-zinc-400 hover:bg-white/10"
            }`}
          >
            Script Filter 插件 (JSON 列表)
          </button>
        </div>
        {mode === "script_filter" && (
          <span className="truncate font-mono text-[11px] text-zinc-400">
            stdout 输出 {`{"items":[{"title","subtitle","arg","action"}]}`}
          </span>
        )}
      </div>
      <textarea
        value={body}
        onChange={(e) => setBody(e.target.value)}
        rows={2}
        placeholder={isMac ? "printf hello" : "输入脚本命令，如 ping -n 4 {{arg}} ..."}
        className="w-full rounded-lg border border-white/10 bg-black/50 p-2 font-mono text-xs text-zinc-100 focus:border-emerald-500/50 focus:outline-none"
      />
      <div className="flex justify-end">
        <button
          onClick={handleSave}
          className="rounded-lg bg-emerald-500 px-3 py-1 text-xs font-semibold text-zinc-950 hover:bg-emerald-400"
        >
          {editingItem ? "更新脚本" : "保存脚本"}
        </button>
      </div>
    </div>
  );
}
