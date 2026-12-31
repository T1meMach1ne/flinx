import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "../../types/flinx";
import { extractCssColor, extractSourceApps, filterBySourceApp } from "../clipboardHelpers";

const sampleItem = (id: number, source_app: string | null): ClipboardItem => ({
  id,
  kind: "text",
  content: `item-${id}`,
  preview: `item-${id}`,
  content_hash: `h-${id}`,
  source_app,
  pinned: false,
  tag: null,
  created_at: id,
  updated_at: id,
});

describe("clipboardHelpers", () => {
  it("extracts standalone CSS colors", () => {
    expect(extractCssColor("#f59e0b")).toBe("#f59e0b");
    expect(extractCssColor("  #fff  ")).toBe("#fff");
    expect(extractCssColor("rgb(255, 128, 0)")).toBe("rgb(255, 128, 0)");
    expect(extractCssColor("rgba(16, 185, 129, 0.5)")).toBe("rgba(16, 185, 129, 0.5)");
    expect(extractCssColor("hsl(210, 90%, 50%)")).toBe("hsl(210, 90%, 50%)");
    expect(extractCssColor("not a color")).toBeNull();
    expect(extractCssColor("#123456\nsecond line")).toBeNull();
  });

  it("extracts source apps ordered by frequency and filters correctly", () => {
    const items = [
      sampleItem(1, "Code.exe"),
      sampleItem(2, "chrome.exe"),
      sampleItem(3, "Code.exe"),
      sampleItem(4, null),
    ];
    expect(extractSourceApps(items)).toEqual(["Code.exe", "chrome.exe"]);
    expect(filterBySourceApp(items, "all")).toHaveLength(4);
    expect(filterBySourceApp(items, "Code.exe").map((i) => i.id)).toEqual([1, 3]);
  });
});
