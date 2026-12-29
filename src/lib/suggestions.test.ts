import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ setSuggestions: vi.fn(async () => {}) }));
vi.mock("./ipc", () => ({ commands: mocks, events: {} }));
const toasts = vi.hoisted(() => ({ pushToast: vi.fn() }));
vi.mock("./stores/toasts.svelte", () => toasts);

const { player } = await import("./stores/player.svelte");
const { suggestionsLabel, toggleSuggestions } = await import("./suggestions");

beforeEach(() => {
  mocks.setSuggestions.mockClear();
  toasts.pushToast.mockClear();
});

describe("suggestions button (#438)", () => {
  it("turns them on and off, whatever the shuffle", async () => {
    for (const suggestions of [false, true]) {
      player.state = { ...player.state, shuffle: false, suggestions };
      await toggleSuggestions();
      expect(mocks.setSuggestions).toHaveBeenLastCalledWith(!suggestions);
    }
    expect(toasts.pushToast).not.toHaveBeenCalled();
  });

  it("says why there are none on a list that takes none", async () => {
    player.state = { ...player.state, suggestions: null };
    await toggleSuggestions();
    expect(mocks.setSuggestions).not.toHaveBeenCalled();
    expect(toasts.pushToast).toHaveBeenCalledWith({
      level: "info",
      message: suggestionsLabel(null),
    });
  });
});
