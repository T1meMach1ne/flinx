import type { ClipboardItem } from "../types/flinx";

export function webAddress(input: string): string | null {
  const value = input.trim();
  if (!value || /[\s\\\u0000-\u001f]/.test(value)) return null;
  const explicit = /^https?:\/\//i.test(value);
  if (!explicit && !/^(?:localhost|(?:[\w-]+\.)+(?:com|cn|org|net|dev|io|ai|edu|gov|app|co|me|xyz|info|tech|cloud|site)|(?:\d{1,3}\.){3}\d{1,3})(?::\d+)?(?:[/?#]|$)/i.test(value)) return null;
  try {
    const prefix = /^(?:localhost|127\.0\.0\.1)(?:[:/?#]|$)/i.test(value) ? "http://" : "https://";
    const url = new URL(explicit ? value : prefix + value);
    if (!url.hostname || url.username || url.password) return null;
    return url.href;
  } catch {
    return null;
  }
}

export type ClipboardKindFilter = "all" | "text" | "code" | "image" | "link" | "color";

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
 * Detect if a clipboard string is a single-line web URL or bare domain/localhost.
 */
export function isClipboardUrl(raw: string): boolean {
  return webAddress(raw) !== null;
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

/**
 * Filter clipboard items by source application and kind filter (including link/color).
 */
export function filterClipboardItems(
  items: ClipboardItem[],
  kindFilter: ClipboardKindFilter,
  sourceAppFilter: string
): ClipboardItem[] {
  const byApp = filterBySourceApp(items, sourceAppFilter);
  if (kindFilter === "all") return byApp;
  if (kindFilter === "link") {
    return byApp.filter((item) => item.kind !== "image" && isClipboardUrl(item.content));
  }
  if (kindFilter === "color") {
    return byApp.filter((item) => item.kind !== "image" && extractCssColor(item.content) !== null);
  }
  return byApp.filter((item) => item.kind === kindFilter);
}
