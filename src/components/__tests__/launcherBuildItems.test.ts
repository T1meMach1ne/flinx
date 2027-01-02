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
    ports: [],
    processes: [],
    grep_matches: [],
    web_match: null,
    timer_spec: null,
  };
}

describe("buildLauncherItems", () => {
  it("groups idle results by source and distinguishes local plugins from user scripts", () => {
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
        source: "db",
      },
      {
        id: -1,
        title: "Hello Flinx",
        keyword: "hello",
        shell: "powershell",
        script: "echo hi",
        working_dir: "",
        mode: "script_filter",
        created_at: 0,
        updated_at: 0,
        source: "plugin",
        plugin_id: "hello-flinx",
      },
    ];

    const items = buildLauncherItems({
      data,
      query: "",
      showAllPorts: false,
      manualPorts: [],
      lastGenerated: null,
      isMac: false,
    });

    const userScript = items.find((i) => i.id === "script-1");
    const pluginItem = items.find((i) => i.id === "plugin-hello-flinx");
    expect(userScript?.section).toBe("自定义脚本");
    expect(pluginItem?.section).toBe("本地插件");
  });

  it("prioritizes explicit text transforms and suppresses web search fallback on specialized prefixes", () => {
    const data = emptySearchResult();

    const transformItems = buildLauncherItems({
      data,
      query: "json 压缩",
      showAllPorts: false,
      manualPorts: [],
      lastGenerated: null,
      isMac: false,
    });
    expect(transformItems[0]?.kind).toBe("builtin");
    expect(transformItems[0]?.id).toContain("transform-");

    const grepItems = buildLauncherItems({
      data,
      query: "grep buildLauncherItems",
      showAllPorts: false,
      manualPorts: [],
      lastGenerated: null,
      isMac: false,
    });
    expect(grepItems.some((i) => i.kind === "web")).toBe(false);
    expect(grepItems.some((i) => i.kind === "builtin")).toBe(false);
  });

  it("places direct URL open and QR actions at the top when query is a web address", () => {
    const items = buildLauncherItems({
      data: emptySearchResult(),
      query: "https://example.com",
      showAllPorts: false,
      manualPorts: [],
      lastGenerated: null,
      isMac: false,
    });

    expect(items[0]?.id).toBe("open-link");
    expect(items[1]?.id).toBe("tool-generate");
  });
});
