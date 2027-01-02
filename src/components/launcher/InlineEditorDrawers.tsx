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
      onNotify(editingItem ? "快捷片段已更新" : "快捷片段已保存");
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
          {editingItem ? "编辑快捷片段" : "新建快捷片段"}（支持 &#123;&#123;date&#125;&#125; · &#123;&#123;time&#125;&#125; · &#123;&#123;uuid&#125;&#125; · &#123;&#123;clipboard&#125;&#125;）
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
        placeholder="输入片段正文（支持 {{date}} / {{uuid}} / {{clipboard}} 变量）..."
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
  const [workingDir, setWorkingDir] = useState("");
  const [body, setBody] = useState("");

  useEffect(() => {
    if (!open) return;
    if (editingItem) {
      setTitle(editingItem.title);
      setKeyword(editingItem.keyword ?? "");
      setShell(editingItem.shell);
      setWorkingDir(editingItem.working_dir ?? "");
      setBody(editingItem.script);
    } else {
      setTitle("");
      setKeyword("");
      setShell(isMac ? "sh" : "powershell");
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
          mode: "text",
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
