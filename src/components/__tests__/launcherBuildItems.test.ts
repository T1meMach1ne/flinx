import { describe, expect, it } from "vitest";
import { buildLauncherItems } from "../launcher/buildItems";
import type { LauncherSearchResult } from "../../types/flinx";

function emptySearchResult(): LauncherSearchResult {
  return {
    utilities: [],
    apps: [],
    files: [],
    projects: [],
    ide_projects: [],
    bookmarks: [],
    windows: [],
    system_commands: [],
    snippets: [],
    scripts: [],
    grep_matches: [],
    web_match: null,
  };
}

describe("buildLauncherItems", () => {
  it("groups idle custom scripts under 自定义脚本", () => {
    const data = emptySearchResult();
    data.scripts = [
      {
        id: 1,
        title: "Ping",
        keyword: "ping",
        shell: "powershell",
        script: "ping 1.1.1.1",
        working_dir: "",
        mode: "text",
        created_at: 0,
        updated_at: 0,
      },
    ];

    const items = buildLauncherItems({
      data,
      query: "",
      lastGenerated: null,
      isMac: false,
    });

    const userScript = items.find((i) => i.id === "script-1");
    expect(userScript?.section).toBe("自定义脚本");
  });

  it("suppresses web search fallback and builtins on specialized prefixes", () => {
    const data = emptySearchResult();

    const grepItems = buildLauncherItems({
      data,
      query: "grep buildLauncherItems",
      lastGenerated: null,
      isMac: false,
    });
    expect(grepItems.some((i) => i.kind === "web")).toBe(false);
    expect(grepItems.some((i) => i.kind === "builtin")).toBe(false);
  });

  it("places direct URL open action at the top when query is a web address", () => {
    const items = buildLauncherItems({
      data: emptySearchResult(),
      query: "https://example.com",
      lastGenerated: null,
      isMac: false,
    });

    expect(items[0]?.id).toBe("open-link");
  });
});
