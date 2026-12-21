import { beforeEach, describe, expect, it, vi } from "vitest";
import type { UiSettings } from "../ipc";

// Interface settings saves (#271): one at a time, in order, and a refused one only undoes
// its own fields.
const mocks = vi.hoisted(() => ({ setUiSettings: vi.fn(), setPins: vi.fn() }));
vi.mock("../ipc", () => ({
  commands: { setUiSettings: mocks.setUiSettings, setPins: mocks.setPins },
}));

const { ui, updateUiSettings, togglePin } = await import("./ui.svelte");

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
const sent = (call: number) => mocks.setUiSettings.mock.calls[call][0] as UiSettings;

beforeEach(() => {
  mocks.setUiSettings.mockReset();
  mocks.setUiSettings.mockResolvedValue(undefined);
  mocks.setPins.mockReset();
  mocks.setPins.mockResolvedValue([]);
  ui.settings = { ...ui.settings, zoom: 100, discord: false, pins: [] };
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

  it("reverts to the original persisted value on consecutive failures", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk 1"));
    mocks.setUiSettings.mockRejectedValueOnce(new Error("disk 2"));
    const first = updateUiSettings({ zoom: 110 });
    const second = updateUiSettings({ zoom: 125 });
    await expect(first).rejects.toThrow("disk 1");
    await expect(second).rejects.toThrow("disk 2");
    expect(ui.settings.zoom).toBe(100);
  });

  it("does not clobber a newer value on ABA toggle failure", async () => {
    mocks.setUiSettings.mockRejectedValueOnce(new Error("transient"));
    const first = updateUiSettings({ discord: true });
    const second = updateUiSettings({ discord: false });
    const third = updateUiSettings({ discord: true });
    await expect(first).rejects.toThrow("transient");
    await second;
    await third;
    expect(ui.settings.discord).toBe(true);
  });

  it("serializes partial writers with updateUiSettings", async () => {
    let release!: () => void;
    mocks.setUiSettings.mockReturnValueOnce(new Promise<void>((resolve) => (release = resolve)));
    const first = updateUiSettings({ zoom: 110 });
    const pin = togglePin({ kind: "playlist", uuid: "p1", title: "Mix" });
    await flush();
    expect(mocks.setPins).not.toHaveBeenCalled();
    release();
    await first;
    await pin;
    expect(mocks.setPins).toHaveBeenCalledTimes(1);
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
