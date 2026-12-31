import { describe, expect, it } from "vitest";
import { toolLabels, webAddress } from "../textCommands";

describe("webAddress", () => {
  it("normalizes explicit http/https urls", () => {
    expect(webAddress("https://github.com/flinx/app")).toBe("https://github.com/flinx/app");
    expect(webAddress("http://example.com:8080/api?x=1")).toBe("http://example.com:8080/api?x=1");
  });

  it("defaults bare domains to https and localhost to http", () => {
    expect(webAddress("github.com")).toBe("https://github.com/");
    expect(webAddress("localhost:3000/test")).toBe("http://localhost:3000/test");
    expect(webAddress("127.0.0.1:5173")).toBe("http://127.0.0.1:5173/");
  });

  it("rejects spaces, credentials, and plain words", () => {
    expect(webAddress("")).toBeNull();
    expect(webAddress("hello world")).toBeNull();
    expect(webAddress("https://user:pass@example.com")).toBeNull();
    expect(webAddress("just_a_file.rs")).toBeNull();
    expect(webAddress("C:\\Windows\\System32")).toBeNull();
  });

  it("exposes labels for all built-in text tools", () => {
    expect(toolLabels.sql).toBeTruthy();
    expect(toolLabels.regex).toBeTruthy();
    expect(toolLabels.validate).toBeTruthy();
    expect(toolLabels.generate).toBeTruthy();
  });
});
