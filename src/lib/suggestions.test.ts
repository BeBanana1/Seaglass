import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ setSuggestions: vi.fn(async () => {}) }));
vi.mock("./ipc", () => ({ commands: mocks, events: {} }));
const toasts = vi.hoisted(() => ({ pushToast: vi.fn() }));
vi.mock("./stores/toasts.svelte", () => toasts);

const { platform } = await import("./platform.svelte");
const { player } = await import("./stores/player.svelte");
const { suggestionsLabel, toggleSuggestions } = await import("./suggestions");

beforeEach(() => {
  mocks.setSuggestions.mockClear();
  toasts.pushToast.mockClear();
  platform.mobile = false;
});

describe("suggestions button (#438)", () => {
  it("turns them on and off, whatever the list", async () => {
    for (const suggestionsOnlyFor of [null, "album", "mix", "radio"] as const) {
      for (const suggestions of [false, true]) {
        player.state = { ...player.state, suggestions, suggestionsOnlyFor };
        await toggleSuggestions();
        expect(mocks.setSuggestions).toHaveBeenLastCalledWith(!suggestions);
      }
    }
    expect(toasts.pushToast).not.toHaveBeenCalled();
  });

  it("says when the choice is for this list only (#475)", () => {
    const labels = ([null, "album", "mix", "radio"] as const).flatMap((suggestionsOnlyFor) =>
      [false, true].map((suggestions) => suggestionsLabel({ suggestions, suggestionsOnlyFor })),
    );
    expect(new Set(labels).size).toBe(labels.length);
  });

  it("says it in a message on a phone, which shows no tooltip", async () => {
    platform.mobile = true;
    player.state = { ...player.state, suggestions: false, suggestionsOnlyFor: null };
    await toggleSuggestions();
    player.state = { ...player.state, suggestions: true, suggestionsOnlyFor: "album" };
    await toggleSuggestions();
    expect(toasts.pushToast).not.toHaveBeenCalled();

    player.state = { ...player.state, suggestions: false };
    await toggleSuggestions();
    expect(toasts.pushToast).toHaveBeenCalledWith({
      level: "info",
      message: suggestionsLabel({ suggestions: true, suggestionsOnlyFor: "album" }),
    });
  });
});
