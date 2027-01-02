import { directoryQuery } from "../../platform";
import { parentDirectoryQuery } from "./helpers";
import type { UnifiedItem } from "./types";

export interface KeyEventSnapshot {
  key: string;
  code: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

export interface LauncherKeyboardContext {
  isMac: boolean;
  hasOpenDialog: boolean;
  scriptFilterOpen: boolean;
  formOpen: boolean;
  cheatsheetActive: boolean;
  menuOpen: boolean;
  menuActionCount: number;
  menuActiveIdx: number;
  itemCount: number;
  selectedIdx: number;
  activeItem: UnifiedItem | null;
  query: string;
  atInputEnd: boolean;
}

export type LauncherKeyIntent =
  | { type: "noop" }
  | { type: "close_forms" }
  | { type: "menu_close" }
  | { type: "menu_move"; nextIdx: number }
  | { type: "menu_execute"; actionIdx: number }
  | { type: "toggle_preview" }
  | { type: "navigate_parent_dir"; nextQuery: string }
  | { type: "drill_into_dir"; nextQuery: string }
  | { type: "open_context_menu" }
  | { type: "copy_path"; path: string }
  | { type: "execute_index"; index: number; secondary: boolean }
  | { type: "select_index"; nextIdx: number };

function isPrimaryPressed(e: KeyEventSnapshot, isMac: boolean): boolean {
  return isMac ? e.metaKey : e.ctrlKey;
}

function getDrillablePath(item: UnifiedItem | null): string | null {
  if (!item) return null;
  if (item.kind === "file" && item.data.is_dir) return item.data.path;
  if (item.kind === "project" || item.kind === "ide") return item.data.path;
  return null;
}

function getCopyablePath(item: UnifiedItem | null): string | null {
  if (!item) return null;
  if (
    item.kind === "file" ||
    item.kind === "app" ||
    item.kind === "project" ||
    item.kind === "ide"
  ) {
    return item.data.path;
  }
  if (item.kind === "process" && item.data.exe_path) {
    return item.data.exe_path;
  }
  return null;
}

/**
 * 按弹层优先级解析启动器键盘事件，确保模态弹窗、Script Filter、表单抽屉、
 * 命令速查与右键菜单不会向下穿透到底层列表。
 */
export function resolveLauncherKeyIntent(
  e: KeyEventSnapshot,
  ctx: LauncherKeyboardContext
): LauncherKeyIntent {
  if (ctx.hasOpenDialog) return { type: "noop" };
  if (ctx.scriptFilterOpen) return { type: "noop" };

  if (ctx.formOpen) {
    return e.key === "Escape" ? { type: "close_forms" } : { type: "noop" };
  }

  if (ctx.cheatsheetActive) return { type: "noop" };

  if (ctx.menuOpen && ctx.menuActionCount > 0) {
    if (e.key === "Escape") return { type: "menu_close" };
    if (e.key === "ArrowDown") {
      return {
        type: "menu_move",
        nextIdx: (ctx.menuActiveIdx + 1) % ctx.menuActionCount,
      };
    }
    if (e.key === "ArrowUp") {
      return {
        type: "menu_move",
        nextIdx:
          (ctx.menuActiveIdx - 1 + ctx.menuActionCount) % ctx.menuActionCount,
      };
    }
    if (e.key === "Enter") {
      return { type: "menu_execute", actionIdx: ctx.menuActiveIdx };
    }
    return { type: "noop" };
  }

  const primary = isPrimaryPressed(e, ctx.isMac);
  const lowerKey = e.key.toLowerCase();

  if (primary && lowerKey === "p") {
    return { type: "toggle_preview" };
  }

  if (
    (e.altKey && e.key === "ArrowLeft") ||
    (primary && e.key === "Backspace")
  ) {
    const up = parentDirectoryQuery(ctx.query, ctx.isMac);
    if (up) {
      return { type: "navigate_parent_dir", nextQuery: up };
    }
  }

  if (ctx.itemCount === 0) return { type: "noop" };

  if (e.key === "ArrowRight" && !e.altKey && !primary && !e.metaKey) {
    const drillPath = getDrillablePath(ctx.activeItem);
    if (drillPath && ctx.atInputEnd) {
      return {
        type: "drill_into_dir",
        nextQuery: directoryQuery(drillPath, ctx.isMac),
      };
    }
  }

  if (primary && lowerKey === "k") {
    return ctx.activeItem ? { type: "open_context_menu" } : { type: "noop" };
  }

  if (primary && e.shiftKey && lowerKey === "c") {
    const path = getCopyablePath(ctx.activeItem);
    return path ? { type: "copy_path", path } : { type: "noop" };
  }

  const digit = ctx.isMac ? e.code.replace(/^Digit/, "") : e.key;
  if (e.altKey && /^[1-9]$/.test(digit)) {
    const index = Number(digit) - 1;
    if (index < ctx.itemCount) {
      return { type: "execute_index", index, secondary: e.shiftKey };
    }
    return { type: "noop" };
  }

  if (e.key === "ArrowDown") {
    return {
      type: "select_index",
      nextIdx: (ctx.selectedIdx + 1) % ctx.itemCount,
    };
  }
  if (e.key === "ArrowUp") {
    return {
      type: "select_index",
      nextIdx: (ctx.selectedIdx - 1 + ctx.itemCount) % ctx.itemCount,
    };
  }
  if (e.key === "Home") {
    return { type: "select_index", nextIdx: 0 };
  }
  if (e.key === "End") {
    return { type: "select_index", nextIdx: ctx.itemCount - 1 };
  }
  if (e.key === "Enter") {
    return ctx.activeItem
      ? { type: "execute_index", index: ctx.selectedIdx, secondary: e.shiftKey }
      : { type: "noop" };
  }

  return { type: "noop" };
}
