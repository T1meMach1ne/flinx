import type { Copy } from "lucide-react";
import { isMac } from "../../platform";
import type {
  AppEntry,
  BookmarkEntry,
  FileEntry,
  GitProject,
  GrepMatch,
  IdeProject,
  ParsedTimerSpec,
  PortInfo,
  ProcessEntry,
  QuickUtilityResult,
  ScriptCommand,
  Snippet,
  SystemCommandEntry,
  TransformAction,
  WindowEntry,
} from "../../types/flinx";
import type { FileAction } from "../QuickActions";
import type { Tool } from "../textCommands";

export interface LauncherViewProps {
  onTool: (tool: Tool, value?: string) => void;
  onFileAction: (path: string, action: FileAction) => void;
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
    | "ports"
    | "processes"
    | "new_snippet"
    | "new_script"
    | "refresh"
    | "transform";
  transform?: TransformAction;
  tool?: Tool;
  url?: string;
};

export const TEXT_ACTIONS: [TransformAction, string, string][] = [
  ["json_pretty", "JSON 格式化", "json pretty format 美化"],
  ["json_minify", "JSON 压缩", "json min minify compact"],
  ["base64_encode", "Base64 编码", "base64 b64 encode"],
  ["base64_decode", "Base64 解码", "base64 b64 decode"],
  ["url_encode", "URL 编码", "url encode 网址"],
  ["url_decode", "URL 解码", "url decode 网址"],
  ["trim_lines", "逐行去空白", "trim 清理 空格"],
  ["unique_lines", "按行去重", "uniq unique dedup 去重 重复行"],
  ["remove_blank_lines", "删除空行", "blank 空行 清理"],
  ["uppercase", "转为大写", "upper uppercase"],
  ["lowercase", "转为小写", "lower lowercase"],
  ["sha256", "SHA-256 摘要", "sha256 hash"],
  ["timestamp_to_date", "时间戳转日期", "timestamp date"],
  ["date_to_timestamp", "日期转时间戳", "date timestamp"],
];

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
    id: "ports",
    title: "查看本地监听端口",
    subtitle: "输入 :3000 可快速过滤并结束进程",
    keywords: "port ports netstat 端口 进程 kill",
    icon: "ports",
  },
  {
    id: "processes",
    title: "进程管理与内存排行 (ps / kill)",
    subtitle: "输入 ps 或 kill <名称> 按内存排序，确认后终止进程",
    keywords: "ps proc kill task process memory 进程 内存 杀进程",
    icon: "processes",
  },
  {
    id: "new_snippet",
    title: "新建快捷片段 / 全局自动展开词",
    subtitle: "支持 {{date}} {{uuid}} {{clipboard}} {{cursor}} 与全局 ;展开",
    keywords: "snippet template prompt expander 新建 片段 自动展开",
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
  ...(!isMac
    ? ([
        {
          id: "screen_ocr",
          title: "一步框选截图 OCR 识别文字",
          subtitle: "直接框选屏幕任意区域并调用本机 Windows OCR 提取文字",
          keywords: "ocr screen capture 截图 识别 文字",
          icon: "transform",
        },
        {
          id: "screen_qr",
          title: "一步框选截图识别二维码",
          subtitle: "直接框选屏幕二维码并离线解码，不自动打开链接",
          keywords: "qr qrcode scan 扫码 截图 二维码",
          icon: "transform",
        },
      ] as BuiltinCmd[])
    : []),
];

export type UnifiedItem =
  | { kind: "timer"; id: string; section: string; score: number; data: ParsedTimerSpec }
  | { kind: "utility"; id: string; section: string; score: number; data: QuickUtilityResult }
  | { kind: "port"; id: string; section: string; score: number; data: PortInfo }
  | { kind: "process"; id: string; section: string; score: number; data: ProcessEntry }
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
