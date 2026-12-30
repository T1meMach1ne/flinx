self.onmessage = (event: MessageEvent<{ pattern: string; flags: string; text: string }>) => {
  const { pattern, flags, text } = event.data;
  try {
    const regex = new RegExp(pattern, flags);
    const rows: string[] = [];
    for (const m of text.matchAll(regex)) {
      if (rows.length === 100) {
        rows.push("仅显示前 100 项");
        break;
      }
      const value = m[0].length > 240 ? m[0].slice(0, 240) + "…" : m[0];
      rows.push("[" + m.index + "]  " + JSON.stringify(value));
    }
    self.postMessage({ rows });
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
