import type { Component } from "svelte";
import { describe, expect, it, vi } from "vitest";
import { LazyView } from "./lazyViews.svelte";

const View = (() => ({})) as unknown as Component;

describe("LazyView", () => {
  it("is fetched once, when first read", async () => {
    const fetch = vi.fn(async () => ({ default: View }));
    const view = new LazyView(fetch);
    expect(fetch).not.toHaveBeenCalled();
    expect(view.component).toBeNull();
    expect(view.component).toBeNull();
    expect(await view.load()).toBe(true);
    expect(view.component).toBe(View);
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it("says why it failed, and can be tried again", async () => {
    const fetch = vi
      .fn<() => Promise<{ default: Component }>>()
      .mockRejectedValueOnce(new Error("gone"))
      .mockResolvedValue({ default: View });
    const view = new LazyView(fetch);
    expect(await view.load()).toBe(false);
    expect(view.error).toBe("Error: gone");
    expect(await view.load()).toBe(true);
    expect(view.error).toBeNull();
    expect(view.component).toBe(View);
  });
});
