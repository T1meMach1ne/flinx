import { describe, expect, it } from "vitest";
import {
  appMonogram,
  fileExtBadge,
  formatFileSize,
  formatMemoryMb,
  parentDirectoryQuery,
  parsePathBreadcrumbs,
} from "../launcher/helpers";

describe("launcher helpers", () => {
  it("computes app monograms", () => {
    expect(appMonogram("Visual Studio Code")).toBe("VS");
    expect(appMonogram("Flinx")).toBe("FL");
    expect(appMonogram("my-tool")).toBe("MT");
  });

  it("detects file extension badges", () => {
    expect(fileExtBadge("main.rs")?.label).toBe("RS");
    expect(fileExtBadge("App.tsx")?.label).toBe("TSX");
    expect(fileExtBadge("README")).toBeNull();
    expect(fileExtBadge(".gitignore")).toBeNull();
  });

  it("formats memory and file sizes", () => {
    expect(formatMemoryMb(512)).toBe("512 MB");
    expect(formatMemoryMb(42.5)).toBe("42.5 MB");
    expect(formatMemoryMb(2048)).toBe("2.00 GB");
    expect(formatFileSize(500)).toBe("500 B");
    expect(formatFileSize(2048)).toBe("2.0 KB");
    expect(formatFileSize(5 * 1024 * 1024)).toBe("5.00 MB");
  });

  it("parses Windows and macOS path breadcrumbs and parent queries", () => {
    const winCrumbs = parsePathBreadcrumbs("D:\\JavaProject\\flinx\\src\\", false);
    expect(winCrumbs).toEqual([
      { label: "D:", target: "D:\\" },
      { label: "JavaProject", target: "D:\\JavaProject\\" },
      { label: "flinx", target: "D:\\JavaProject\\flinx\\" },
      { label: "src", target: "D:\\JavaProject\\flinx\\src\\" },
    ]);
    expect(parentDirectoryQuery("D:\\JavaProject\\flinx\\src\\", false)).toBe(
      "D:\\JavaProject\\flinx\\"
    );
    expect(parentDirectoryQuery("D:\\JavaProject\\flinx\\src\\App", false)).toBe(
      "D:\\JavaProject\\flinx\\src\\"
    );

    const macCrumbs = parsePathBreadcrumbs("~/Projects/flinx/", true);
    expect(macCrumbs).toEqual([
      { label: "~/", target: "~/" },
      { label: "Projects", target: "~/Projects/" },
      { label: "flinx", target: "~/Projects/flinx/" },
    ]);
    expect(parentDirectoryQuery("~/Projects/flinx/", true)).toBe("~/Projects/");
  });
});
