import type { Copy } from "lucide-react";
import { isMac } from "../../platform";
import type {
  AppEntry,
  BookmarkEntry,
  FileEntry,
  GitProject,
  GrepMatch,
  IdeProject,
  QuickUtilityResult,
  ScriptCommand,
  Snippet,
  SystemCommandEntry,
  WindowEntry,
} from "../../types/flinx";

export interface LauncherViewProps {
  query: string;
  onSetQuery: (next: string) => void;
  onNotify: (msg: string) => void;
}

export type BuiltinCmd = {
  id: string;
  title: string;
  subtitle: string;
  keywords: string;
  icon:
    | "uuid"
    | "ts"
    | "pwd"
    | "ip"
    | "new_snippet"
    | "new_script"
    | "refresh"
    | "open_link";
  url?: string;
};

export const BUILTIN_COMMANDS: BuiltinCmd[] = [
  {
    id: "uuid",
    title: "生成 UUID v4",
    subtitle: "随机 128-bit 唯一标识并复制",
    keywords: "uuid guid id 随机",
    icon: "uuid",
  },
  {
    id: "ts",
    title: "当前 Unix 时间戳",
    subtitle: "获取秒/毫秒时间戳并复制",
    keywords: "timestamp ts now time 时间戳",
    icon: "ts",
  },
  {
    id: "pwd",
    title: "生成 20 位强密码",
    subtitle: "CSPRNG 随机密码并复制",
    keywords: "password pwd pass 密码",
    icon: "pwd",
  },
  {
    id: "ip",
    title: "查看本机局域网 IP",
    subtitle: "获取当前活动网卡 IPv4 并复制",
    keywords: "ip myip network 本机",
    icon: "ip",
  },
  {
    id: "new_snippet",
    title: "新建快捷片段",
    subtitle: "支持 {{date}} {{time}} {{uuid}} {{clipboard}} 模板变量",
    keywords: "snippet template prompt 新建 片段",
    icon: "new_snippet",
  },
  {
    id: "new_script",
    title: "新建自定义脚本命令（支持 {{arg}} 传参）",
    subtitle: isMac ? "Shell / Python 3" : "注册 PowerShell / CMD / Python 命令并一键套用开发者预设",
    keywords: "script command shell powershell python 新建 脚本 参数",
    icon: "new_script",
  },
  {
    id: "refresh",
    title: "刷新应用、IDE、书签与全盘文件索引",
    subtitle: "重新扫描应用、VS Code/Cursor/JetBrains、浏览器书签与全盘文件",
    keywords: "refresh reload reindex 刷新 索引",
    icon: "refresh",
  },
];

export type UnifiedItem =
  | { kind: "utility"; id: string; section: string; score: number; data: QuickUtilityResult }
  | { kind: "window"; id: string; section: string; score: number; data: WindowEntry }
  | { kind: "syscmd"; id: string; section: string; score: number; data: SystemCommandEntry }
  | { kind: "app"; id: string; section: string; score: number; data: AppEntry }
  | { kind: "ide"; id: string; section: string; score: number; data: IdeProject }
  | { kind: "project"; id: string; section: string; score: number; data: GitProject }
  | { kind: "bookmark"; id: string; section: string; score: number; data: BookmarkEntry }
  | { kind: "file"; id: string; section: string; score: number; data: FileEntry }
  | { kind: "grep"; id: string; section: string; score: number; data: GrepMatch }
  | { kind: "snippet"; id: string; section: string; score: number; data: Snippet }
  | { kind: "script"; id: string; section: string; score: number; data: ScriptCommand }
  | { kind: "builtin"; id: string; section: string; score: number; data: BuiltinCmd }
  | {
      kind: "web";
      id: string;
      section: string;
      score: number;
      engineName: string;
      query: string;
      url: string;
    };

export interface ContextAction {
  id: string;
  label: string;
  shortcut?: string;
  danger?: boolean;
  icon: typeof Copy;
  run: () => void | Promise<void>;
}
