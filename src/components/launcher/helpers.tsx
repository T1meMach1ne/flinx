import { isMac } from "../../platform";

export function HighlightedText({ text, indices }: { text: string; indices?: number[] }) {
  if (!indices || indices.length === 0) {
    return <>{text}</>;
  }
  const set = new Set(indices);
  const chars = Array.from(text);
  const runs: { hit: boolean; text: string }[] = [];
  for (let i = 0; i < chars.length; i++) {
    const hit = set.has(i);
    const prev = runs[runs.length - 1];
    if (prev && prev.hit === hit) {
      prev.text += chars[i];
    } else {
      runs.push({ hit, text: chars[i] });
    }
  }
  return (
    <>
      {runs.map((seg, i) =>
        seg.hit ? (
          <span key={i} className="font-semibold text-amber-300">
            {seg.text}
          </span>
        ) : (
          seg.text
        )
      )}
    </>
  );
}

export function appMonogram(name: string): string {
  const words = name.trim().split(/[\s\-_]+/).filter(Boolean);
  if (words.length >= 2) {
    return (words[0][0] + words[1][0]).toUpperCase();
  }
  return name.trim().slice(0, 2).toUpperCase();
}

export function monogramHue(name: string): string {
  const palette = [
    "from-amber-400/25 to-orange-500/20 text-amber-300 border-amber-500/30",
    "from-sky-400/25 to-blue-500/20 text-sky-300 border-sky-500/30",
    "from-emerald-400/25 to-teal-500/20 text-emerald-300 border-emerald-500/30",
    "from-rose-400/25 to-pink-500/20 text-rose-300 border-rose-500/30",
    "from-violet-400/25 to-indigo-500/20 text-violet-300 border-violet-500/30",
  ];
  let hash = 0;
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) | 0;
  return palette[Math.abs(hash) % palette.length];
}

export function fileExtBadge(name: string): { label: string; color: string } | null {
  const idx = name.lastIndexOf(".");
  if (idx <= 0 || idx === name.length - 1) return null;
  const ext = name.slice(idx + 1).toLowerCase();
  if (["rs", "toml"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-orange-300 bg-orange-500/15 border-orange-500/30" };
  if (["ts", "tsx", "js", "jsx"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-sky-300 bg-sky-500/15 border-sky-500/30" };
  if (["json", "yaml", "yml", "xml"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-amber-300 bg-amber-500/15 border-amber-500/30" };
  if (["md", "txt", "log"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-zinc-300 bg-white/8 border-white/15" };
  if (["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-rose-300 bg-rose-500/15 border-rose-500/30" };
  if (["png", "jpg", "jpeg", "webp", "svg", "gif"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-emerald-300 bg-emerald-500/15 border-emerald-500/30" };
  if (["zip", "7z", "rar", "tar", "gz"].includes(ext))
    return { label: ext.toUpperCase(), color: "text-violet-300 bg-violet-500/15 border-violet-500/30" };
  if (ext.length <= 4)
    return { label: ext.toUpperCase(), color: "text-zinc-400 bg-white/6 border-white/10" };
  return null;
}

export function formatMemoryMb(mb: number): string {
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB`;
  return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB`;
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function formatModifiedTime(ms?: number | null): string | null {
  if (!ms) return null;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function parsePathBreadcrumbs(
  raw: string,
  macOverride?: boolean
): { label: string; target: string }[] | null {
  const trimmed = raw.trim();
  const useMac = macOverride ?? isMac;
  if (useMac) {
    const root = trimmed.startsWith("~/") ? "~/" : trimmed.startsWith("/") ? "/" : null;
    if (!root) return null;
    const crumbs = [{ label: root, target: root }];
    let path = root;
    for (const label of trimmed.slice(root.length).split("/").slice(0, -1).filter(Boolean)) {
      path += label + "/";
      crumbs.push({ label, target: path });
    }
    return crumbs;
  }
  if (!/^[a-zA-Z]:[\\/]/.test(trimmed)) return null;
  const normalized = trimmed.replace(/\//g, "\\");
  const lastSep = normalized.lastIndexOf("\\");
  const dirPart = lastSep >= 2 ? normalized.slice(0, lastSep + 1) : `${normalized.slice(0, 2)}\\`;
  const parts = dirPart.split("\\").filter(Boolean);
  if (parts.length === 0) return null;
  const crumbs: { label: string; target: string }[] = [];
  let acc = "";
  for (let i = 0; i < parts.length; i++) {
    acc = i === 0 ? `${parts[0]}\\` : `${acc}${parts[i]}\\`;
    crumbs.push({ label: parts[i], target: acc });
  }
  return crumbs;
}

export function parentDirectoryQuery(raw: string, macOverride?: boolean): string | null {
  const useMac = macOverride ?? isMac;
  const crumbs = parsePathBreadcrumbs(raw, useMac);
  if (!crumbs) return null;
  if (useMac) return crumbs.at(raw.trim().endsWith("/") ? -2 : -1)?.target ?? null;
  if (crumbs.length <= 1) return null;
  const normalized = raw.trim().replace(/\//g, "\\");
  if (!normalized.endsWith("\\")) {
    return crumbs[crumbs.length - 1].target;
  }
  return crumbs[crumbs.length - 2].target;
}
