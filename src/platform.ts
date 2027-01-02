export const isMac = typeof navigator !== "undefined" && navigator.platform.startsWith("Mac");
export const primary = isMac ? "⌘" : "Ctrl";
export const primaryPressed = (event: KeyboardEvent) => isMac ? event.metaKey : event.ctrlKey;
export const launcherKey = isMac ? "Command+Shift+Space" : "Alt+Space";
export const clipboardKey = isMac ? "Command+Shift+V" : "Alt+V";
export const stackKey = isMac ? "Command+Shift+B" : "Alt+Shift+V";
export const directoryQuery = (path: string, macOverride?: boolean) => {
  const separator = (macOverride ?? isMac) ? "/" : "\\";
  return path.endsWith(separator) ? path : path + separator;
};
