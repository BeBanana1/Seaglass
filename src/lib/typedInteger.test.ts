import { describe, expect, it } from "vitest";
import { typedInteger } from "./typedInteger";

describe("typedInteger", () => {
  it("keeps a number within the bounds", () => {
    expect(typedInteger("7", 1, 50)).toBe(7);
    expect(typedInteger("1", 1, 50)).toBe(1);
    expect(typedInteger("50", 1, 50)).toBe(50);
  });

  it("brings the others back", () => {
    expect(typedInteger("0", 1, 50)).toBe(1);
    expect(typedInteger("-4", 1, 50)).toBe(1);
    expect(typedInteger("120", 1, 50)).toBe(50);
    expect(typedInteger("2.6", 1, 50)).toBe(3);
  });

  it("has nothing to say about an empty or unreadable field", () => {
    expect(typedInteger("", 1, 50)).toBeNull();
    expect(typedInteger("  ", 1, 50)).toBeNull();
    expect(typedInteger("abc", 1, 50)).toBeNull();
  });
});
