import type {
  LauncherSearchResult,
  QuickUtilityResult,
} from "../../types/flinx";
import { webAddress } from "../clipboardHelpers";
import { BUILTIN_COMMANDS, type UnifiedItem } from "./types";

export interface BuildLauncherItemsInput {
  data: LauncherSearchResult | null;
  query: string;
  lastGenerated: QuickUtilityResult | null;
  isMac: boolean;
}

export function buildLauncherItems({
  data,
  query,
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
          id: `script-${sc.id}`,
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
          id: `script-${sc.id}`,
          section: "自定义脚本",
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
    const address = data?.files.some((file) => file.name.toLowerCase() === q)
      ? null
      : webAddress(query);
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
          icon: "open_link",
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
