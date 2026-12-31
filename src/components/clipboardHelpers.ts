import type { ClipboardItem } from "../types/flinx";

const HEX_COLOR_RE = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;
const RGB_COLOR_RE =
  /^rgba?\(\s*(?:25[0-5]|2[0-4]\d|1?\d?\d)\s*,\s*(?:25[0-5]|2[0-4]\d|1?\d?\d)\s*,\s*(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\s*,\s*(?:0|1|0?\.\d+))?\s*\)$/i;
const HSL_COLOR_RE =
  /^hsla?\(\s*\d{1,3}(?:deg)?\s*,\s*(?:100|[1-9]?\d)%\s*,\s*(?:100|[1-9]?\d)%(?:\s*,\s*(?:0|1|0?\.\d+))?\s*\)$/i;

/**
 * Detect if a clipboard string is a standalone CSS color value (#HEX, rgb/rgba, hsl/hsla).
 */
export function extractCssColor(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.length > 48 || trimmed.includes("\n")) return null;
  if (HEX_COLOR_RE.test(trimmed) || RGB_COLOR_RE.test(trimmed) || HSL_COLOR_RE.test(trimmed)) {
    return trimmed;
  }
  return null;
}

/**
 * Extract sorted unique source application names from clipboard history items.
 */
export function extractSourceApps(items: ClipboardItem[]): string[] {
  const counts = new Map<string, number>();
  for (const item of items) {
    const app = item.source_app?.trim();
    if (!app) continue;
    counts.set(app, (counts.get(app) ?? 0) + 1);
  }
  return Array.from(counts.entries())
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .map(([app]) => app);
}

/**
 * Filter clipboard items by selected source application ("all" means no filter).
 */
export function filterBySourceApp(items: ClipboardItem[], appFilter: string): ClipboardItem[] {
  if (!appFilter || appFilter === "all") return items;
  return items.filter((item) => (item.source_app ?? "").trim() === appFilter);
}
