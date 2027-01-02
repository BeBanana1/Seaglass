import { describe, expect, it } from "vitest";
import { radioStop, radioTarget, type RadioState } from "./radioKeys";

describe("radioTarget", () => {
  it("moves with the arrows and wraps around", () => {
    expect(radioTarget("ArrowRight", 0, 3)).toBe(1);
    expect(radioTarget("ArrowDown", 2, 3)).toBe(0);
    expect(radioTarget("ArrowLeft", 0, 3)).toBe(2);
    expect(radioTarget("ArrowUp", 2, 3)).toBe(1);
  });

  it("goes to both ends", () => {
    expect(radioTarget("Home", 2, 3)).toBe(0);
    expect(radioTarget("End", 0, 3)).toBe(2);
  });

  it("leaves the other keys alone", () => {
    expect(radioTarget(" ", 0, 3)).toBeNull();
    expect(radioTarget("Tab", 0, 3)).toBeNull();
    expect(radioTarget("ArrowRight", -1, 0)).toBeNull();
  });
});

describe("radioStop", () => {
  const radio = (state: Partial<RadioState> = {}): RadioState => ({
    checked: false,
    disabled: false,
    focused: false,
    ...state,
  });

  it("is the chosen radio, or the first one without a choice", () => {
    expect(radioStop([radio(), radio({ checked: true })])).toBe(1);
    expect(radioStop([radio(), radio()])).toBe(0);
  });

  it("is the radio in focus while the arrows move it", () => {
    expect(radioStop([radio({ checked: true }), radio({ focused: true })])).toBe(1);
  });

  it("skips what is disabled", () => {
    expect(radioStop([radio({ checked: true, disabled: true }), radio()])).toBe(1);
    expect(radioStop([radio({ disabled: true })])).toBe(-1);
    expect(radioStop([])).toBe(-1);
  });
});
