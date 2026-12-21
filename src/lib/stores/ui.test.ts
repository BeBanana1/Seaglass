import { beforeEach, describe, expect, it, vi } from "vitest";
import type { UiSettings } from "../ipc";

// Interface settings saves (#271): one at a time, in order, and a refused one only undoes
// its own fields.
const mocks = vi.hoisted(() => ({ setUiSettings: vi.fn() }));
vi.mock("../ipc", () => ({ commands: { setUiSettings: mocks.setUiSettings } }));

const { ui, updateUiSettings } = await import("./ui.svelte");

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
const sent = (call: number) => mocks.setUiSettings.mock.calls[call][0] as UiSettings;

beforeEach(() => {
  mocks.setUiSettings.mockReset();
  mocks.setUiSettings.mockResolvedValue(undefined);
  ui.settings = { ...ui.settings, zoom: 100, discord: false };
});

describe("updateUiSettings", () => {
  it("applies at once and saves one change at a time, in order", async () => {
    let release!: () => void;
    mocks.setUiSettings.mockReturnValueOnce(new Promise<void>((resolve) => (release = resolve)));
    const first = updateUiSettings({ zoom: 110 });
    const second = updateUiSettings({ discord: true });
    expect(ui.settings.zoom).toBe(110);
    expect(ui.settings.discord).toBe(true);
    await flush();
    // The second waits for the first, which already carries both changes.
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(1);
    expect(sent(0)).toMatchObject({ zoom: 110, discord: true });
    release();
    await first;
    await second;
    expect(mocks.setUiSettings).toHaveBeenCalledTimes(2);
    expect(sent(1)).toMatchObject({ zoom: 110, discord: true });
  });

  it("a refused save only undoes its own fields, before the next save", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const refused = updateUiSettings({ zoom: 125 });
    const kept = updateUiSettings({ discord: true });
    await expect(refused).rejects.toThrow("disk");
    await kept;
    expect(ui.settings).toMatchObject({ zoom: 100, discord: true });
    expect(sent(1)).toMatchObject({ zoom: 100, discord: true });
  });

  it("does not undo a field changed again since", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const refused = updateUiSettings({ zoom: 125 });
    const later = updateUiSettings({ zoom: 150 });
    await expect(refused).rejects.toThrow("disk");
    await later;
    expect(ui.settings.zoom).toBe(150);
  });

  it("compares objects by value", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk"));
    const content = { ...ui.settings.content };
    await expect(
      updateUiSettings({
        content: { hideExplicit: !content.hideExplicit, hideAi: content.hideAi },
      }),
    ).rejects.toThrow("disk");
    expect(ui.settings.content).toEqual(content);
  });
});
