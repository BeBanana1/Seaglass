import { describe, expect, it } from "vitest";
import { wrapFocus } from "./modal";

describe("wrapFocus (#113)", () => {
  it("enters at the first or last item from the dialog itself or outside", () => {
    expect(wrapFocus(3, -1, false)).toBe(0);
    expect(wrapFocus(3, -1, true)).toBe(2);
  });

  it("wraps at both ends", () => {
    expect(wrapFocus(3, 2, false)).toBe(0);
    expect(wrapFocus(3, 0, true)).toBe(2);
  });

  it("lets the browser move focus in the middle", () => {
    expect(wrapFocus(3, 1, false)).toBeNull();
    expect(wrapFocus(3, 1, true)).toBeNull();
    expect(wrapFocus(3, 0, false)).toBeNull();
  });

  it("does nothing without a focusable item", () => {
    expect(wrapFocus(0, -1, false)).toBeNull();
  });
});
