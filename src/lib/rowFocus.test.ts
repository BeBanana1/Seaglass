import { describe, expect, it } from "vitest";
import { sameButton, type RowButtons } from "./rowFocus";

const row = (name: string, artists: number, actions = ["remove", "more", "like"]) =>
  ({
    play: `${name} play`,
    artists: Array.from({ length: artists }, (_, i) => `${name} artist ${i + 1}`),
    actions: actions.map((action) => `${name} ${action}`),
  }) satisfies RowButtons<string>;

describe("sameButton", () => {
  it("keeps the action, whatever the artists before it", () => {
    for (const action of ["remove", "more", "like"]) {
      expect(sameButton(`a ${action}`, row("a", 3), row("b", 1))).toBe(`b ${action}`);
    }
  });

  it("never goes from an artist to an action", () => {
    expect(sameButton("a artist 2", row("a", 2), row("b", 2))).toBe("b artist 2");
    expect(sameButton("a artist 2", row("a", 2), row("b", 1))).toBe("b artist 1");
    expect(sameButton("a artist 1", row("a", 2), row("b", 0))).toBe("b play");
  });

  it("keeps Play", () => {
    expect(sameButton("a play", row("a", 1), row("b", 2))).toBe("b play");
  });

  it("has nothing to give without a row", () => {
    const none = { play: undefined, artists: [], actions: [] };
    for (const focused of ["a play", "a artist 1", "a remove"]) {
      expect(sameButton(focused, row("a", 1), none)).toBeUndefined();
    }
  });
});
