import type {
  LauncherSearchResult,
  PortInfo,
  QuickUtilityResult,
} from "../../types/flinx";
import { type Tool, toolLabels, webAddress } from "../textCommands";
import { BUILTIN_COMMANDS, TEXT_ACTIONS, type UnifiedItem } from "./types";

export interface BuildLauncherItemsInput {
  data: LauncherSearchResult | null;
  query: string;
  showAllPorts: boolean;
  manualPorts: PortInfo[];
  lastGenerated: QuickUtilityResult | null;
  isMac: boolean;
}

export function buildLauncherItems({
  data,
  query,
  showAllPorts,
  manualPorts,
  lastGenerated,
  isMac,
}: BuildLauncherItemsInput): UnifiedItem[] {
  const list: UnifiedItem[] = [];
  const q = query.trim().toLowerCase();

  if (lastGenerated && !q) {
    list.push({
      kind: "utility",
      id: `gen-${lastGenerated.value}`,
      section: "即时结果",
      score: 9999,
      data: lastGenerated,
    });
  }

  if (data) {
    for (const hit of data.grep_matches ?? []) {
      list.push({
        kind: "grep",
        id: `grep-${hit.path}-${hit.line_number}-${hit.match_start}`,
        section: "代码全文检索",
        score: 1200,
        data: hit,
      });
    }
    if (data.timer_spec) {
      list.push({
        kind: "timer",
        id: `timer-${data.timer_spec.seconds}-${data.timer_spec.label}`,
        section: "番茄钟与倒计时",
        score: 9700,
        data: data.timer_spec,
      });
    }

    if (data.web_match) {
      list.push({
        kind: "web",
        id: `web-kw-${data.web_match.keyword}-${data.web_match.query}`,
        section: "快捷网页搜索",
        score: 9500,
        engineName: data.web_match.engine_name,
        query: data.web_match.query,
        url: data.web_match.url,
      });
    }

    for (let i = 0; i < data.utilities.length; i++) {
      list.push({
        kind: "utility",
        id: `util-${i}-${data.utilities[i].value.slice(0, 24)}`,
        section: "即时计算与智能换算",
        score: 9000 - i,
        data: data.utilities[i],
      });
    }

    const activePorts =
      data.ports.length > 0 ? data.ports : showAllPorts ? manualPorts : [];
    for (const p of activePorts.slice(0, 15)) {
      list.push({
        kind: "port",
        id: `port-${p.protocol}-${p.port}-${p.pid}`,
        section: "本地监听端口",
        score: 8000,
        data: p,
      });
    }

    for (const proc of data.processes ?? []) {
      list.push({
        kind: "process",
        id: `proc-${proc.pid}`,
        section:
          q === "ps" || q === "proc" || q === "kill"
            ? "进程内存排行 (按占用降序)"
            : "匹配进程",
        score: 7900 + (proc.score ?? 0),
        data: proc,
      });
    }

    if (q) {
      const isDirBrowse = isMac
        ? q.startsWith("/") || q.startsWith("~/")
        : /^[a-z]:[\\/]/i.test(q);
      const ranked: UnifiedItem[] = [];
      for (const w of data.windows ?? []) {
        ranked.push({
          kind: "window",
          id: `win-${w.hwnd}`,
          section:
            q === "w" || q.startsWith("w ") || q.startsWith("win")
              ? "当前打开窗口"
              : "最佳匹配",
          score: w.score ?? 500,
          data: w,
        });
      }
      for (const sc of data.system_commands ?? []) {
        ranked.push({
          kind: "syscmd",
          id: `sys-${sc.id}`,
          section: "最佳匹配",
          score: sc.score ?? 400,
          data: sc,
        });
      }
      for (const app of data.apps) {
        ranked.push({
          kind: "app",
          id: `app-${app.path}`,
          section: "最佳匹配",
          score: app.score ?? 0,
          data: app,
        });
      }
      for (const ide of data.ide_projects ?? []) {
        ranked.push({
          kind: "ide",
          id: `ide-${ide.ide}-${ide.path}`,
          section:
            q === "p" || q.startsWith("p ") || q.startsWith("ide")
              ? "IDE 最近项目"
              : "最佳匹配",
          score: ide.score ?? 0,
          data: ide,
        });
      }
      for (const proj of data.projects) {
        ranked.push({
          kind: "project",
          id: `proj-${proj.path}`,
          section: "最佳匹配",
          score: proj.score ?? 0,
          data: proj,
        });
      }
      for (const bm of data.bookmarks ?? []) {
        ranked.push({
          kind: "bookmark",
          id: `bm-${bm.url}`,
          section:
            q === "bm" || q.startsWith("bm ") ? "浏览器书签" : "最佳匹配",
          score: bm.score ?? 0,
          data: bm,
        });
      }
      for (const f of data.files ?? []) {
        ranked.push({
          kind: "file",
          id: `file-${f.path}`,
          section: isDirBrowse ? "目录浏览" : "最佳匹配",
          score: f.score ?? 0,
          data: f,
        });
      }
      for (const s of data.snippets) {
        ranked.push({
          kind: "snippet",
          id: `snip-${s.id}`,
          section: "最佳匹配",
          score: s.score ?? 0,
          data: s,
        });
      }
      for (const sc of data.scripts ?? []) {
        ranked.push({
          kind: "script",
          id:
            sc.source === "plugin"
              ? `plugin-${sc.plugin_id ?? sc.title}`
              : `script-${sc.id}`,
          section: "最佳匹配",
          score: sc.score ?? 0,
          data: sc,
        });
      }
      ranked.sort((a, b) => b.score - a.score);
      list.push(...ranked.slice(0, isDirBrowse ? 80 : 22));
    } else {
      for (const app of data.apps) {
        list.push({
          kind: "app",
          id: `app-${app.path}`,
          section: "常用应用",
          score: app.score ?? 0,
          data: app,
        });
      }
      for (const ide of (data.ide_projects ?? []).slice(0, 4)) {
        list.push({
          kind: "ide",
          id: `ide-${ide.ide}-${ide.path}`,
          section: "IDE 最近项目",
          score: ide.score ?? 0,
          data: ide,
        });
      }
      for (const proj of data.projects) {
        list.push({
          kind: "project",
          id: `proj-${proj.path}`,
          section: "Git 工作区",
          score: proj.score ?? 0,
          data: proj,
        });
      }
      for (const sc of data.scripts ?? []) {
        list.push({
          kind: "script",
          id:
            sc.source === "plugin"
              ? `plugin-${sc.plugin_id ?? sc.title}`
              : `script-${sc.id}`,
          section: sc.source === "plugin" ? "本地插件" : "自定义脚本",
          score: sc.score ?? 0,
          data: sc,
        });
      }
      for (const s of data.snippets) {
        list.push({
          kind: "snippet",
          id: `snip-${s.id}`,
          section: "快捷片段",
          score: s.score ?? 0,
          data: s,
        });
      }
    }
  }

  const isSpecializedPrefix =
    (isMac
      ? q.startsWith("/") || q.startsWith("~/")
      : q === "w" || q.startsWith("w ")) ||
    q === "ps" ||
    q.startsWith("ps ") ||
    q === "proc" ||
    q.startsWith("proc ") ||
    q === "kill" ||
    q.startsWith("kill ") ||
    q === "bm" ||
    q.startsWith("bm ") ||
    q === "p" ||
    q.startsWith("p ") ||
    q.startsWith("grep ") ||
    q.startsWith("f ") ||
    q.startsWith("file ") ||
    /^[a-z]:/i.test(q);

  if (!isSpecializedPrefix) {
    const words = q.split(/\s+/);
    const matches = (title: string, keywords: string) => {
      const haystack = (title + " " + keywords).toLowerCase();
      return words.every((word) => haystack.includes(word));
    };
    if (q.length >= 2) {
      const actions: UnifiedItem[] = [];
      for (const [transform, title, keywords] of TEXT_ACTIONS) {
        if (!matches(title, keywords + " 剪贴板 转换 clip")) continue;
        actions.push({
          kind: "builtin",
          id: "transform-" + transform,
          section: "剪贴板动作",
          score: 100,
          data: {
            id: transform,
            transform,
            title,
            keywords,
            subtitle: "当前剪贴板文本",
            icon: "transform",
          },
        });
      }
      const explicit = [
        "json",
        "base64",
        "b64",
        "url",
        "sha256",
        "trim",
        "clip",
        "剪贴板",
        "转换",
        "去重",
        "空行",
        "uniq",
        "dedup",
      ];
      if (
        words.some((word) => explicit.includes(word)) ||
        actions.some(
          (item) =>
            item.kind === "builtin" && item.data.title.toLowerCase() === q
        )
      ) {
        list.unshift(...actions);
      } else {
        list.push(...actions);
      }
    }
    const address = data?.files.some((file) => file.name.toLowerCase() === q)
      ? null
      : webAddress(query);
    const commands: [Tool, string[]][] = [
      ["sql", ["sql", "格式化sql", "sql格式化"]],
      ["regex", ["regex", "regexp", "正则", "正则测试"]],
      ["validate", ["json校验", "json验证", "jsoncheck", "校验json"]],
      ["generate", ["qr", "qrcode", "二维码", "生成二维码"]],
    ];
    for (const [tool, aliases] of commands) {
      if (!aliases.includes(q.replace(/\s+/g, "")) && !(address && tool === "generate")) {
        continue;
      }
      list.unshift({
        kind: "builtin",
        id: "tool-" + tool,
        section: "快捷动作",
        score: 110,
        data: {
          id: tool,
          title: toolLabels[tool],
          tool,
          url: address ?? undefined,
          subtitle: address ?? "文本工具",
          keywords: "",
          icon: "transform",
        },
      });
    }
    if (address) {
      list.unshift({
        kind: "builtin",
        id: "open-link",
        section: "快捷动作",
        score: 120,
        data: {
          id: "open-link",
          title: "打开链接",
          url: address,
          subtitle: address,
          keywords: "",
          icon: "transform",
        },
      });
    }
    const matchedBuiltins = BUILTIN_COMMANDS.filter((cmd) =>
      matches(cmd.title, cmd.keywords)
    );
    for (const cmd of matchedBuiltins.slice(0, q ? 3 : 5)) {
      list.push({
        kind: "builtin",
        id: `builtin-${cmd.id}`,
        section: "内置命令",
        score: 100,
        data: cmd,
      });
    }
  }

  if (
    q.length >= 2 &&
    !isSpecializedPrefix &&
    !data?.web_match &&
    (data?.utilities.length ?? 0) === 0
  ) {
    const encoded = encodeURIComponent(query.trim());
    list.push({
      kind: "web",
      id: `web-google-${q}`,
      section: "网页搜索",
      score: 10,
      engineName: "Google",
      query: query.trim(),
      url: `https://www.google.com/search?q=${encoded}`,
    });
    list.push({
      kind: "web",
      id: `web-github-${q}`,
      section: "网页搜索",
      score: 9,
      engineName: "GitHub",
      query: query.trim(),
      url: `https://github.com/search?q=${encoded}`,
    });
  }

  return list;
}
