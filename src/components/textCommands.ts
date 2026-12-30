export type Tool = "sql" | "regex" | "validate" | "generate";
export const toolLabels = { sql: "SQL 格式化", regex: "正则测试", validate: "JSON 校验", generate: "生成二维码" };

export function webAddress(input: string) {
  const value = input.trim();
  if (!value || /[\s\\\u0000-\u001f]/.test(value)) return null;
  const explicit = /^https?:\/\//i.test(value);
  if (!explicit && !/^(?:localhost|(?:[\w-]+\.)+(?:com|cn|org|net|dev|io|ai|edu|gov|app|co|me|xyz|info|tech|cloud|site)|(?:\d{1,3}\.){3}\d{1,3})(?::\d+)?(?:[/?#]|$)/i.test(value)) return null;
  try {
    const prefix = /^(?:localhost|127\.0\.0\.1)(?:[:/?#]|$)/i.test(value) ? "http://" : "https://";
    const url = new URL(explicit ? value : prefix + value);
    if (!url.hostname || url.username || url.password) return null;
    return url.href;
  } catch { return null; }
}
