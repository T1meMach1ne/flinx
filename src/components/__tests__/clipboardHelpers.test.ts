import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "../../types/flinx";
import {
  extractCssColor,
  extractSourceApps,
  filterBySourceApp,
  filterClipboardItems,
  isClipboardUrl,
} from "../clipboardHelpers";

const sampleItem = (
  id: number,
  source_app: string | null,
  kind: ClipboardItem["kind"] = "text",
  content = `item-${id}`
): ClipboardItem => ({
  id,
  kind,
  content,
  preview: content,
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

  it("detects single-line clipboard URLs, bare domains, and localhost", () => {
    expect(isClipboardUrl("https://github.com/flinx/app")).toBe(true);
    expect(isClipboardUrl("  http://example.org/path?q=1  ")).toBe(true);
    expect(isClipboardUrl("github.com/openai")).toBe(true);
    expect(isClipboardUrl("localhost:3000/api")).toBe(true);
    expect(isClipboardUrl("127.0.0.1:8080")).toBe(true);
    expect(isClipboardUrl("not a url")).toBe(false);
    expect(isClipboardUrl("https://example.com\nhttps://other.com")).toBe(false);
    expect(isClipboardUrl("https://user:pass@example.com")).toBe(false);
    expect(isClipboardUrl("")).toBe(false);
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

  it("filters clipboard items across all kind filters and source app combinations", () => {
    const items: ClipboardItem[] = [
      sampleItem(1, "Code.exe", "text", "plain note"),
      sampleItem(2, "Code.exe", "code", "const x = 1;"),
      sampleItem(3, "chrome.exe", "text", "https://example.com/docs"),
      sampleItem(4, "Code.exe", "text", "localhost:5173"),
      sampleItem(5, "chrome.exe", "text", "#f59e0b"),
      sampleItem(6, "Code.exe", "code", "rgb(16, 185, 129)"),
      sampleItem(7, "chrome.exe", "image", "https://should-not-match-image.com"),
      sampleItem(8, "Code.exe", "image", "#ffffff"),
    ];

    expect(filterClipboardItems(items, "all", "all").map((i) => i.id)).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8,
    ]);
    expect(filterClipboardItems(items, "text", "all").map((i) => i.id)).toEqual([1, 3, 4, 5]);
    expect(filterClipboardItems(items, "code", "all").map((i) => i.id)).toEqual([2, 6]);
    expect(filterClipboardItems(items, "image", "all").map((i) => i.id)).toEqual([7, 8]);
    expect(filterClipboardItems(items, "link", "all").map((i) => i.id)).toEqual([3, 4]);
    expect(filterClipboardItems(items, "color", "all").map((i) => i.id)).toEqual([5, 6]);
    expect(filterClipboardItems(items, "link", "Code.exe").map((i) => i.id)).toEqual([4]);
    expect(filterClipboardItems(items, "color", "chrome.exe").map((i) => i.id)).toEqual([5]);
    expect(filterClipboardItems(items, "image", "Code.exe").map((i) => i.id)).toEqual([8]);
  });
});
