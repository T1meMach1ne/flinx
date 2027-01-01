import { describe, expect, it } from "vitest";
import {
  COMMAND_CHEATSHEET,
  filterCheatsheet,
  isCheatsheetQuery,
} from "../launcher/cheatsheetData";

describe("commandCheatsheet", () => {
  it("detects cheatsheet queries with leading ?", () => {
    expect(isCheatsheetQuery("?")).toBe(true);
    expect(isCheatsheetQuery("? grep")).toBe(true);
    expect(isCheatsheetQuery("   ?cron")).toBe(true);
    expect(isCheatsheetQuery("")).toBe(false);
    expect(isCheatsheetQuery("ps")).toBe(false);
    expect(isCheatsheetQuery("foo?bar")).toBe(false);
  });

  it("filters platform-specific entries between Windows and macOS", () => {
    const winAll = filterCheatsheet("?", false);
    const macAll = filterCheatsheet("?", true);

    const winIds = new Set(winAll.map((e) => e.id));
    const macIds = new Set(macAll.map((e) => e.id));

    // Windows-only entries must exist on Windows and be hidden on macOS
    expect(winIds.has("cmd-window")).toBe(true);
    expect(winIds.has("cmd-ocr")).toBe(true);
    expect(winIds.has("sc-quick-switch")).toBe(true);

    expect(macIds.has("cmd-window")).toBe(false);
    expect(macIds.has("cmd-ocr")).toBe(false);
    expect(macIds.has("sc-quick-switch")).toBe(false);

    // Cross-platform entries must exist on both
    for (const id of ["cmd-file", "cmd-ide-project", "cmd-bookmark", "cmd-grep", "cmd-port", "cmd-cron", "cmd-timer"]) {
      expect(winIds.has(id)).toBe(true);
      expect(macIds.has(id)).toBe(true);
    }
  });

  it("filters entries case-insensitively across prefix, label, description and example", () => {
    expect(filterCheatsheet("? GREP", false).some((e) => e.id === "cmd-grep")).toBe(true);
    expect(filterCheatsheet("? 番茄钟", false).some((e) => e.id === "cmd-timer")).toBe(true);
    expect(filterCheatsheet("? ext:pdf", false).some((e) => e.id === "cmd-file")).toBe(true);
    expect(filterCheatsheet("? 预览", true).some((e) => e.id === "sc-preview")).toBe(true);
    expect(filterCheatsheet("?   ", false).length).toBe(filterCheatsheet("?", false).length);
    expect(filterCheatsheet("? __no_such_command__", false)).toEqual([]);
  });

  it("ensures unique IDs and valid insertText definitions", () => {
    const ids = COMMAND_CHEATSHEET.map((e) => e.id);
    expect(new Set(ids).size).toBe(ids.length);

    for (const entry of COMMAND_CHEATSHEET) {
      expect(entry.prefix.trim().length).toBeGreaterThan(0);
      expect(entry.label.trim().length).toBeGreaterThan(0);
      expect(entry.description.trim().length).toBeGreaterThan(0);
      expect(entry.example.trim().length).toBeGreaterThan(0);

      if (entry.category === "shortcut") {
        expect(entry.insertText).toBeUndefined();
      } else {
        expect(typeof entry.insertText).toBe("string");
        expect(entry.insertText!.trim().length).toBeGreaterThan(0);
      }
    }
  });
});
