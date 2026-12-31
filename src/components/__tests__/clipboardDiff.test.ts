import { describe, expect, it } from "vitest";
import { compareTextLines } from "../ClipboardDiff";

describe("compareTextLines", () => {
  it("normalizes line endings and counts added/removed lines", () => {
    const res = compareTextLines("a\r\nb\r\nc", "a\nB\nc\nd");
    expect(res).not.toBeNull();
    expect(res!.added).toBe(2);
    expect(res!.removed).toBe(1);
    expect(res!.lines.some((l) => l.sign === "+" && l.text === "d")).toBe(true);
    expect(res!.lines.some((l) => l.sign === "−" && l.text === "b")).toBe(true);
  });

  it("reports zero diff for identical texts", () => {
    const res = compareTextLines("hello\nworld", "hello\r\nworld");
    expect(res).not.toBeNull();
    expect(res!.added).toBe(0);
    expect(res!.removed).toBe(0);
  });

  it("protects against huge inputs (>4000 lines)", () => {
    const big = Array.from({ length: 2100 }, (_, i) => `line-${i}`).join("\n");
    expect(compareTextLines(big, big)).toBeNull();
  });
});
