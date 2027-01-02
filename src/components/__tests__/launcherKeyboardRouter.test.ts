import { describe, expect, it } from "vitest";
import {
  resolveLauncherKeyIntent,
  type KeyEventSnapshot,
  type LauncherKeyboardContext,
} from "../launcher/keyboardRouter";
import type { UnifiedItem } from "../launcher/types";

const sampleDirItem: UnifiedItem = {
  kind: "file",
  id: "file-dir",
  section: "目录浏览",
  score: 100,
  data: {
    name: "src",
    path: "D:\\JavaProject\\flinx\\src",
    parent: "D:\\JavaProject\\flinx",
    is_dir: true,
  },
};

const sampleProcessItem: UnifiedItem = {
  kind: "process",
  id: "proc-42",
  section: "匹配进程",
  score: 100,
  data: {
    pid: 42,
    name: "node.exe",
    memory_mb: 128,
    exe_path: "C:\\Program Files\\nodejs\\node.exe",
    cmd_preview: "node index.js",
  },
};

function makeEvent(overrides: Partial<KeyEventSnapshot>): KeyEventSnapshot {
  return {
    key: "",
    code: "",
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    ...overrides,
  };
}

function makeCtx(
  overrides: Partial<LauncherKeyboardContext> = {}
): LauncherKeyboardContext {
  return {
    isMac: false,
    hasOpenDialog: false,
    scriptFilterOpen: false,
    formOpen: false,
    cheatsheetActive: false,
    menuOpen: false,
    menuActionCount: 0,
    menuActiveIdx: 0,
    itemCount: 5,
    selectedIdx: 1,
    activeItem: sampleDirItem,
    query: "",
    atInputEnd: true,
    ...overrides,
  };
}

describe("resolveLauncherKeyIntent", () => {
  it("blocks underlying list keys when modal dialog, script filter, or cheatsheet is active", () => {
    const enter = makeEvent({ key: "Enter" });
    const down = makeEvent({ key: "ArrowDown" });

    expect(
      resolveLauncherKeyIntent(enter, makeCtx({ hasOpenDialog: true }))
    ).toEqual({ type: "noop" });
    expect(
      resolveLauncherKeyIntent(down, makeCtx({ scriptFilterOpen: true }))
    ).toEqual({ type: "noop" });
    expect(
      resolveLauncherKeyIntent(enter, makeCtx({ cheatsheetActive: true }))
    ).toEqual({ type: "noop" });
  });

  it("only allows Escape to close snippet/script forms and swallows other keys", () => {
    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "Escape" }),
        makeCtx({ formOpen: true })
      )
    ).toEqual({ type: "close_forms" });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "Enter" }),
        makeCtx({ formOpen: true })
      )
    ).toEqual({ type: "noop" });
  });

  it("routes Arrow/Enter/Escape exclusively to the open context menu", () => {
    const menuCtx = makeCtx({
      menuOpen: true,
      menuActionCount: 3,
      menuActiveIdx: 0,
    });

    expect(
      resolveLauncherKeyIntent(makeEvent({ key: "ArrowUp" }), menuCtx)
    ).toEqual({ type: "menu_move", nextIdx: 2 });
    expect(
      resolveLauncherKeyIntent(makeEvent({ key: "ArrowDown" }), menuCtx)
    ).toEqual({ type: "menu_move", nextIdx: 1 });
    expect(
      resolveLauncherKeyIntent(makeEvent({ key: "Enter" }), menuCtx)
    ).toEqual({ type: "menu_execute", actionIdx: 0 });
    expect(
      resolveLauncherKeyIntent(makeEvent({ key: "Escape" }), menuCtx)
    ).toEqual({ type: "menu_close" });
    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "p", ctrlKey: true }),
        menuCtx
      )
    ).toEqual({ type: "noop" });
  });

  it("handles preview toggle, parent directory navigation, and directory drill-down", () => {
    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "p", ctrlKey: true }),
        makeCtx()
      )
    ).toEqual({ type: "toggle_preview" });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowLeft", altKey: true }),
        makeCtx({ query: "D:\\JavaProject\\flinx\\src\\" })
      )
    ).toEqual({
      type: "navigate_parent_dir",
      nextQuery: "D:\\JavaProject\\flinx\\",
    });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowRight" }),
        makeCtx({ atInputEnd: true })
      )
    ).toEqual({
      type: "drill_into_dir",
      nextQuery: "D:\\JavaProject\\flinx\\src\\",
    });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowRight" }),
        makeCtx({ atInputEnd: false })
      )
    ).toEqual({ type: "noop" });
  });

  it("handles path copy, Alt+1..9 quick launch, and circular list navigation", () => {
    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "C", ctrlKey: true, shiftKey: true }),
        makeCtx({ activeItem: sampleProcessItem })
      )
    ).toEqual({
      type: "copy_path",
      path: "C:\\Program Files\\nodejs\\node.exe",
    });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "2", altKey: true, shiftKey: true }),
        makeCtx({ itemCount: 5 })
      )
    ).toEqual({ type: "execute_index", index: 1, secondary: true });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "9", altKey: true }),
        makeCtx({ itemCount: 3 })
      )
    ).toEqual({ type: "noop" });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowUp" }),
        makeCtx({ selectedIdx: 0, itemCount: 4 })
      )
    ).toEqual({ type: "select_index", nextIdx: 3 });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "Enter", shiftKey: true }),
        makeCtx({ selectedIdx: 2 })
      )
    ).toEqual({ type: "execute_index", index: 2, secondary: true });
  });

  it("uses Command, Digit codes, and POSIX paths on macOS", () => {
    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "k", metaKey: true }),
        makeCtx({ isMac: true })
      )
    ).toEqual({ type: "open_context_menu" });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "¡", code: "Digit1", altKey: true }),
        makeCtx({ isMac: true, itemCount: 3 })
      )
    ).toEqual({ type: "execute_index", index: 0, secondary: false });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowLeft", altKey: true }),
        makeCtx({ isMac: true, query: "/Users/demo/projects/flinx/" })
      )
    ).toEqual({
      type: "navigate_parent_dir",
      nextQuery: "/Users/demo/projects/",
    });

    expect(
      resolveLauncherKeyIntent(
        makeEvent({ key: "ArrowRight" }),
        makeCtx({
          isMac: true,
          activeItem: {
            ...sampleDirItem,
            data: {
              ...sampleDirItem.data,
              path: "/Users/demo/projects/flinx",
              parent: "/Users/demo/projects",
            },
          },
        })
      )
    ).toEqual({
      type: "drill_into_dir",
      nextQuery: "/Users/demo/projects/flinx/",
    });
  });
});
