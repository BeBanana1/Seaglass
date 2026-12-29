import { afterEach, describe, expect, it, vi } from "vitest";
import { canDismissDialog, dismissDialog, modal, stackDialog, wrapFocus } from "./modal";

describe("use:modal and Android's Back (#416)", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("follows the callback given last, at the same place", async () => {
    vi.stubGlobal("document", { activeElement: null, body: null });
    vi.stubGlobal("HTMLElement", class {});
    const node = { addEventListener() {}, removeEventListener() {} } as unknown as HTMLElement;
    const left: string[] = [];
    const action = modal(node, () => left.push("first"));
    const unstack = stackDialog(() => left.push("above"));
    action.update(() => left.push("second"));
    dismissDialog();
    unstack();
    dismissDialog();
    expect(left).toEqual(["above", "second"]);

    action.destroy();
    expect(canDismissDialog()).toBe(false);
    // Focus is given back in a microtask, which reads `document`.
    await Promise.resolve();
  });
});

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
