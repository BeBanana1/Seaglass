import { describe, expect, it } from "vitest";
import {
  codeCursorForIndex,
  formatRemoteCode,
  joinLinkInput,
  splitPastedLink,
} from "./handoffForm";

describe("formatRemoteCode", () => {
  it("uppercases, strips separators, groups by 4, and avoids trailing dashes", () => {
    expect(formatRemoteCode("")).toBe("");
    expect(formatRemoteCode("h4kx")).toBe("H4KX");
    expect(formatRemoteCode("h4kx9")).toBe("H4KX-9");
    expect(formatRemoteCode("h4kx-9qmt")).toBe("H4KX-9QMT");
    expect(formatRemoteCode("h4kx 9qmt 2wzp")).toBe("H4KX-9QMT-2WZP");
    expect(formatRemoteCode("h4kx-9qmt-2wzp-extra")).toBe("H4KX-9QMT-2WZP");
    expect(formatRemoteCode("---")).toBe("");
  });
});

describe("codeCursorForIndex", () => {
  it("maps alphanumeric character counts across auto-inserted dashes", () => {
    expect(codeCursorForIndex("")).toBe(0);
    expect(codeCursorForIndex("h")).toBe(1);
    expect(codeCursorForIndex("h4kx")).toBe(4);
    expect(codeCursorForIndex("h4kx-")).toBe(4);
    expect(codeCursorForIndex("h4kx9")).toBe(6);
    expect(codeCursorForIndex("h4kx-9qmt")).toBe(9);
    expect(codeCursorForIndex("h4kx-9qmt2")).toBe(11);
    expect(codeCursorForIndex("h4kx-9qmt-2wzp")).toBe(14);
    expect(codeCursorForIndex("h4kx-9qmt-2wzp-extra")).toBe(14);
  });
});

describe("splitPastedLink", () => {
  it("splits full URLs and hash-separated links", () => {
    expect(splitPastedLink("http://192.168.1.20:47801/#H4KX9QMT2WZP")).toEqual({
      host: "192.168.1.20:47801",
      code: "H4KX-9QMT-2WZP",
    });
    expect(splitPastedLink("  HTTP://pc.local:47801/#h4kx-9qmt-2wzp  ")).toEqual({
      host: "pc.local:47801",
      code: "H4KX-9QMT-2WZP",
    });
    expect(splitPastedLink("192.168.1.20:47801#h4kx9qmt2wzp")).toEqual({
      host: "192.168.1.20:47801",
      code: "H4KX-9QMT-2WZP",
    });
  });

  it("splits space-separated address and full 12-char code", () => {
    expect(splitPastedLink("192.168.1.20:47801 H4KX-9QMT-2WZP")).toEqual({
      host: "192.168.1.20:47801",
      code: "H4KX-9QMT-2WZP",
    });
    expect(splitPastedLink("http://192.168.1.20:47801/ h4kx 9qmt 2wzp")).toEqual({
      host: "192.168.1.20:47801",
      code: "H4KX-9QMT-2WZP",
    });
  });

  it("returns null for single-field inputs or incomplete values", () => {
    expect(splitPastedLink("")).toBeNull();
    expect(splitPastedLink("192.168.1.20:47801")).toBeNull();
    expect(splitPastedLink("H4KX-9QMT-2WZP")).toBeNull();
    expect(splitPastedLink("192.168.1.20:47801 SHORT")).toBeNull();
    expect(splitPastedLink("http://192.168.1.20:47801/#")).toBeNull();
  });
});

describe("joinLinkInput", () => {
  it("joins trimmed host and code with #", () => {
    expect(joinLinkInput(" 192.168.1.20:47801 ", " H4KX-9QMT-2WZP ")).toBe(
      "192.168.1.20:47801#H4KX-9QMT-2WZP",
    );
  });
});
