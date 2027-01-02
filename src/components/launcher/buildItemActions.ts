import { invoke } from "@tauri-apps/api/core";
import {
  AppWindow,
  Code2,
  Columns2,
  Copy,
  CornerDownLeft,
  Edit3,
  ExternalLink,
  Eye,
  FileCode2,
  Folder,
  FolderInput,
  FolderOpen,
  Hash,
  Maximize2,
  Pin,
  ScanQrCode,
  ScanText,
  Send,
  Shield,
  Skull,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { directoryQuery, isMac, primary } from "../../platform";
import type { ScriptCommand, Snippet } from "../../types/flinx";
import type { FileAction } from "../QuickActions";
import type { ContextAction, UnifiedItem } from "./types";

export interface BuildItemActionsDeps {
  query: string;
  previewOpen: boolean;
  executeItem: (item: UnifiedItem, secondary: boolean) => void | Promise<void>;
  copyValue: (value: string, label: string) => void | Promise<void>;
  jumpPathToDialog: (path: string) => void | Promise<void>;
  onNotify: (msg: string) => void;
  onSetQuery: (q: string) => void;
  onFileAction: (path: string, mode: FileAction) => void;
  fetchLauncher: () => void | Promise<void>;
  onTogglePreview: () => void;
  onEditSnippet: (snippet: Snippet) => void;
  onEditScript: (script: ScriptCommand) => void;
  onRequestKill: (target: { name: string; pid: number; port?: number }) => void;
}

function buildAllItemActions(
  item: UnifiedItem,
  deps: BuildItemActionsDeps
): ContextAction[] {
  const {
    query,
    previewOpen,
    executeItem,
    copyValue,
    jumpPathToDialog,
    onNotify,
    onSetQuery,
    onFileAction,
    fetchLauncher,
    onTogglePreview,
    onEditSnippet,
    onEditScript,
    onRequestKill,
  } = deps;

  switch (item.kind) {
    case "window":
      return [
        {
          id: "activate",
          label: "切换并激活窗口",
          shortcut: "Enter",
          icon: AppWindow,
          run: () => executeItem(item, false),
        },
        {
          id: "topmost",
          label: item.data.is_topmost ? "取消窗口置顶" : "置顶窗口 (Always on Top)",
          shortcut: "Shift+Enter",
          icon: Pin,
          run: () => executeItem(item, true),
        },
        {
          id: "left",
          label: "贴靠左半屏",
          icon: Columns2,
          run: async () => {
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: "left",
            });
            onNotify(msg);
          },
        },
        {
          id: "right",
          label: "贴靠右半屏",
          icon: Columns2,
          run: async () => {
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: "right",
            });
            onNotify(msg);
          },
        },
        {
          id: "center",
          label: "居中 80% 尺寸",
          icon: Maximize2,
          run: async () => {
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: "center",
            });
            onNotify(msg);
          },
        },
        {
          id: "maximize",
          label: "最大化窗口",
          icon: Maximize2,
          run: async () => {
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: "maximize",
            });
            onNotify(msg);
          },
        },
        {
          id: "close",
          label: "关闭窗口",
          danger: true,
          icon: X,
          run: async () => {
            const msg = await invoke<string>("run_window_action", {
              hwnd: item.data.hwnd,
              action: "close",
            });
            onNotify(msg);
            fetchLauncher();
          },
        },
        {
          id: "kill",
          label: `强制结束进程 (${item.data.process_name})`,
          danger: true,
          icon: Skull,
          run: () => onRequestKill({ name: item.data.process_name, pid: item.data.pid }),
        },
      ];

    case "file": {
      const actions: ContextAction[] = [
        {
          id: "open",
          label: item.data.is_dir ? "打开文件夹" : "打开文件",
          shortcut: "Enter",
          icon: ExternalLink,
          run: async () => {
            await invoke("open_file_entry", {
              path: item.data.path,
              reveal: false,
              query: query.trim() || null,
            });
          },
        },
        {
          id: "quick_switch",
          label: "发送路径至活动文件对话框",
          shortcut: "Ctrl+G",
          icon: Send,
          run: () => jumpPathToDialog(item.data.path),
        },
      ];
      const { name, path, parent, is_dir } = item.data;
      if (!is_dir && !isMac && /\.(png|jpe?g|webp|bmp)$/i.test(name)) {
        actions.splice(
          1,
          0,
          { id: "ocr", label: "识别图片文字", icon: ScanText, run: () => onFileAction(path, "ocr") },
          { id: "qr", label: "识别二维码", icon: ScanQrCode, run: () => onFileAction(path, "qr") }
        );
      } else if (
        !is_dir &&
        /\.(txt|md|log|json|jsonl|csv|tsv|xml|ya?ml|toml|ini|properties|sql|html?|css|[jt]sx?|vue|rs|java|py|go|sh|ps1|c|cpp|h|cs|env)$/i.test(
          name
        )
      ) {
        actions.splice(1, 0, {
          id: "text",
          label: "文本快捷动作",
          icon: FileCode2,
          run: () => onFileAction(path, "text"),
        });
      }
      if (item.data.is_dir) {
        actions.push({
          id: "drill",
          label: "在 Flinx 内浏览此目录",
          shortcut: "→",
          icon: FolderInput,
          run: () => onSetQuery(directoryQuery(item.data.path)),
        });
      }
      actions.push(
        {
          id: "preview",
          label: previewOpen ? "关闭原地预览" : "原地预览内容",
          shortcut: `${primary}+P`,
          icon: Eye,
          run: onTogglePreview,
        },
        {
          id: "reveal",
          label: "打开所在文件夹并选中",
          shortcut: "Shift+Enter",
          icon: FolderOpen,
          run: () => executeItem(item, true),
        },
        {
          id: "vscode",
          label: "用 VS Code 打开",
          icon: Code2,
          run: async () => {
            await invoke("open_in_vscode", { path: item.data.path });
            onNotify(`正在用 VS Code 打开 ${item.data.name}`);
          },
        },
        {
          id: "terminal",
          label: "在此处打开终端",
          icon: Terminal,
          run: async () => {
            await invoke("open_in_terminal", { path: item.data.path });
            onNotify("已在终端打开所在目录");
          },
        },
        {
          id: "copy_path",
          label: "复制完整路径",
          shortcut: `${primary}+Shift+C`,
          icon: Copy,
          run: () => copyValue(item.data.path, "路径"),
        },
        { id: "copy_name", label: "复制名称", icon: Copy, run: () => copyValue(name, "名称") },
        { id: "copy_parent", label: "复制父目录路径", icon: Folder, run: () => copyValue(parent, "父目录") }
      );
      if (!is_dir) {
        actions.push({
          id: "sha256",
          label: "计算 SHA-256",
          icon: Hash,
          run: () => onFileAction(path, "sha256"),
        });
      }
      return actions;
    }

    case "ide":
      return [
        {
          id: "open_ide",
          label: `用 ${item.data.ide_label} 打开`,
          shortcut: "Enter",
          icon: Code2,
          run: () => executeItem(item, false),
        },
        {
          id: "terminal",
          label: "在终端打开",
          shortcut: "Shift+Enter",
          icon: Terminal,
          run: () => executeItem(item, true),
        },
        {
          id: "quick_switch",
          label: "发送路径至文件对话框",
          shortcut: "Ctrl+G",
          icon: Send,
          run: () => jumpPathToDialog(item.data.path),
        },
        {
          id: "drill",
          label: "在 Flinx 内浏览文件",
          icon: FolderInput,
          run: () => onSetQuery(directoryQuery(item.data.path)),
        },
        {
          id: "copy_path",
          label: "复制项目路径",
          shortcut: `${primary}+Shift+C`,
          icon: Copy,
          run: () => copyValue(item.data.path, "项目路径"),
        },
      ];

    case "bookmark":
      return [
        {
          id: "open_bm",
          label: "在浏览器中打开书签",
          shortcut: "Enter",
          icon: ExternalLink,
          run: () => executeItem(item, false),
        },
        {
          id: "copy_bm",
          label: "复制书签 URL",
          shortcut: "Shift+Enter",
          icon: Copy,
          run: () => executeItem(item, true),
        },
      ];

    case "app": {
      const actions: ContextAction[] = [
        {
          id: "launch",
          label: "启动应用",
          shortcut: "Enter",
          icon: ExternalLink,
          run: () => executeItem(item, false),
        },
        {
          id: "admin",
          label: "以管理员身份运行",
          icon: Shield,
          run: async () => {
            await invoke("launch_app_as_admin", { path: item.data.path });
            onNotify(`正在以管理员身份启动 ${item.data.name}`);
          },
        },
      ];
      if (!item.data.path.startsWith("ms-")) {
        actions.push({
          id: "reveal",
          label: "打开文件所在位置",
          icon: FolderOpen,
          run: async () => {
            await invoke("reveal_in_explorer", { path: item.data.path });
          },
        });
      }
      actions.push({
        id: "copy_path",
        label: "复制路径",
        shortcut: `${primary}+Shift+C`,
        icon: Copy,
        run: () => copyValue(item.data.path, "路径"),
      });
      return actions;
    }

    case "project":
      return [
        {
          id: "vscode",
          label: "用 VS Code 打开",
          shortcut: "Enter",
          icon: Code2,
          run: () => executeItem(item, false),
        },
        {
          id: "cursor",
          label: "用 Cursor 打开",
          icon: Code2,
          run: async () => {
            await invoke("open_git_project", {
              path: item.data.path,
              tool: "cursor",
              query: query.trim() || null,
            });
            onNotify(`正在用 Cursor 打开 ${item.data.name}`);
          },
        },
        {
          id: "terminal",
          label: "在终端打开",
          shortcut: "Shift+Enter",
          icon: Terminal,
          run: () => executeItem(item, true),
        },
        {
          id: "quick_switch",
          label: "发送路径至文件对话框",
          shortcut: "Ctrl+G",
          icon: Send,
          run: () => jumpPathToDialog(item.data.path),
        },
        {
          id: "drill",
          label: "在 Flinx 内浏览文件",
          icon: FolderInput,
          run: () => onSetQuery(directoryQuery(item.data.path)),
        },
        {
          id: "copy_path",
          label: "复制项目路径",
          shortcut: `${primary}+Shift+C`,
          icon: Copy,
          run: () => copyValue(item.data.path, "项目路径"),
        },
      ];

    case "snippet":
      return [
        {
          id: "paste",
          label: "展开变量并粘贴",
          shortcut: "Enter",
          icon: CornerDownLeft,
          run: () => executeItem(item, false),
        },
        {
          id: "copy",
          label: "仅展开并复制",
          shortcut: "Shift+Enter",
          icon: Copy,
          run: () => executeItem(item, true),
        },
        {
          id: "edit",
          label: "编辑片段",
          icon: Edit3,
          run: () => onEditSnippet(item.data),
        },
        {
          id: "delete",
          label: "删除片段",
          danger: true,
          icon: Trash2,
          run: async () => {
            await invoke("delete_snippet", { id: item.data.id });
            onNotify(`已删除片段「${item.data.title}」`);
            fetchLauncher();
          },
        },
      ];

    case "script":
      if (item.data.source === "plugin") {
        return [
          {
            id: "run_script",
            label: "立即运行插件",
            shortcut: "Enter",
            icon: Terminal,
            run: () => executeItem(item, false),
          },
          {
            id: "open_plugins_dir",
            label: "打开插件目录",
            icon: FolderOpen,
            run: async () => {
              try {
                const dir = await invoke<string>("open_plugins_dir");
                onNotify(`已打开插件目录：${dir}`);
              } catch (e) {
                onNotify(`打开插件目录失败: ${String(e)}`);
              }
            },
          },
          {
            id: "copy_script",
            label: "复制脚本内容",
            icon: Copy,
            run: () => copyValue(item.data.script, "插件脚本"),
          },
        ];
      }
      return [
        {
          id: "run_script",
          label: "立即运行脚本",
          shortcut: "Enter",
          icon: Terminal,
          run: () => executeItem(item, false),
        },
        {
          id: "edit_script",
          label: "编辑脚本",
          icon: Edit3,
          run: () => onEditScript(item.data),
        },
        {
          id: "copy_script",
          label: "复制脚本内容",
          icon: Copy,
          run: () => copyValue(item.data.script, "脚本"),
        },
        {
          id: "delete_script",
          label: "删除脚本",
          danger: true,
          icon: Trash2,
          run: async () => {
            await invoke("delete_script", { id: item.data.id });
            onNotify(`已删除脚本「${item.data.title}」`);
            fetchLauncher();
          },
        },
      ];

    case "grep":
      return [
        {
          id: "open_grep",
          label: "打开文件",
          shortcut: "Enter",
          icon: ExternalLink,
          run: () => executeItem(item, false),
        },
        {
          id: "vscode_grep",
          label: "用 VS Code 打开",
          shortcut: "Shift+Enter",
          icon: Code2,
          run: () => executeItem(item, true),
        },
        {
          id: "preview_grep",
          label: previewOpen ? "关闭原地预览" : "原地预览并高亮命中行",
          shortcut: `${primary}+P`,
          icon: Eye,
          run: onTogglePreview,
        },
        {
          id: "copy_grep_line",
          label: "复制命中代码行",
          icon: Copy,
          run: () => copyValue(item.data.line_text, "代码行"),
        },
        {
          id: "copy_grep_path",
          label: "复制文件路径",
          icon: Copy,
          run: () => copyValue(`${item.data.path}:${item.data.line_number}`, "路径与行号"),
        },
      ];

    case "port":
      return [
        {
          id: "kill",
          label: `结束进程 ${item.data.process_name}`,
          shortcut: "Enter",
          danger: true,
          icon: Skull,
          run: () => executeItem(item, false),
        },
        {
          id: "copy_pid",
          label: `复制 PID (${item.data.pid})`,
          shortcut: "Shift+Enter",
          icon: Copy,
          run: () => copyValue(String(item.data.pid), "PID"),
        },
        {
          id: "copy_port",
          label: `复制端口号 (${item.data.port})`,
          icon: Copy,
          run: () => copyValue(String(item.data.port), "端口"),
        },
      ];

    case "process": {
      const actions: ContextAction[] = [
        {
          id: "kill",
          label: `结束进程 ${item.data.name}`,
          shortcut: "Enter",
          danger: true,
          icon: Skull,
          run: () => executeItem(item, false),
        },
      ];
      if (item.data.exe_path) {
        actions.push(
          {
            id: "reveal",
            label: "打开程序所在文件夹",
            shortcut: "Shift+Enter",
            icon: FolderOpen,
            run: () => executeItem(item, true),
          },
          {
            id: "copy_exe",
            label: "复制可执行路径",
            shortcut: `${primary}+Shift+C`,
            icon: Copy,
            run: () => copyValue(item.data.exe_path!, "路径"),
          }
        );
      }
      actions.push({
        id: "copy_pid",
        label: `复制 PID (${item.data.pid})`,
        icon: Copy,
        run: () => copyValue(String(item.data.pid), "PID"),
      });
      return actions;
    }

    case "utility":
      return [
        {
          id: "copy",
          label: "复制计算/转换结果",
          shortcut: "Enter",
          icon: Copy,
          run: () => executeItem(item, false),
        },
      ];

    default:
      return [
        {
          id: "run",
          label: "执行",
          shortcut: "Enter",
          icon: CornerDownLeft,
          run: () => executeItem(item, false),
        },
      ];
  }
}

export function buildItemActions(
  item: UnifiedItem,
  deps: BuildItemActionsDeps
): ContextAction[] {
  const actions = buildAllItemActions(item, deps);
  return isMac
    ? actions.filter(({ id }) => id !== "admin" && id !== "quick_switch")
    : actions;
}
