import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlaybackSettings } from "../../lib/ipc";

const mocks = vi.hoisted(() => ({ playbackSettings: vi.fn(), setPlaybackSettings: vi.fn() }));
vi.mock("../../lib/ipc", () => ({ commands: mocks }));
const toasts = vi.hoisted(() => ({ pushToast: vi.fn() }));
vi.mock("../../lib/stores/toasts.svelte", () => toasts);

const { SettingsState } = await import("./state.svelte");

const loaded = {
  normalization: "off",
  autoRadio: false,
  cacheSize: 64,
} as PlaybackSettings;

const sent = (call: number) => mocks.setPlaybackSettings.mock.calls[call][0] as PlaybackSettings;

beforeEach(() => {
  mocks.playbackSettings.mockReset().mockResolvedValue({ ...loaded });
  mocks.setPlaybackSettings.mockReset().mockResolvedValue(undefined);
  toasts.pushToast.mockReset();
});

describe("exclusive mode on macOS (#371)", () => {
  const dac = { id: "coreaudio/dac", name: "DAC" };

  it("asks for a device only once the settings say there is none", async () => {
    const s = new SettingsState();
    s.exclusiveSupport = "chosenDevice";
    expect(s.exclusiveNeedsDevice).toBe(false);
    expect(s.exclusive).toBe(false);
    mocks.playbackSettings.mockResolvedValue({ ...loaded, exclusive: true, audioDevice: null });
    await s.loadPlayback();
    expect(s.exclusiveNeedsDevice).toBe(true);
    expect(s.exclusive).toBe(false);
    mocks.playbackSettings.mockResolvedValue({ ...loaded, exclusive: true, audioDevice: dac });
    await s.loadPlayback();
    expect(s.exclusiveNeedsDevice).toBe(false);
    expect(s.exclusive).toBe(true);
  });

  it("keeps normalization enabled in settings for Android usbDac mode (#549)", async () => {
    const s = new SettingsState();
    s.exclusiveSupport = "usbDac";
    mocks.playbackSettings.mockResolvedValue({ ...loaded, exclusive: true });
    await s.loadPlayback();
    expect(s.exclusiveNeedsDevice).toBe(false);
    expect(s.exclusive).toBe(false);
  });
});

describe("playback settings (#428)", () => {
  it("keeps both of two changes made close together", async () => {
    const s = new SettingsState();
    await s.loadPlayback();
    let finish = () => {};
    mocks.setPlaybackSettings.mockImplementationOnce(
      () => new Promise<void>((resolve) => (finish = resolve)),
    );
    const first = s.savePlayback({ normalization: "track" });
    const second = s.savePlayback({ autoRadio: true });
    expect(mocks.setPlaybackSettings).toHaveBeenCalledTimes(1);
    finish();
    await Promise.all([first, second]);
    expect(sent(1)).toEqual({ ...loaded, normalization: "track", autoRadio: true });
    expect(s.playback).toEqual(sent(1));
  });

  it("goes on from what is saved after a refusal", async () => {
    const s = new SettingsState();
    await s.loadPlayback();
    mocks.setPlaybackSettings.mockRejectedValueOnce("no");
    await s.savePlayback({ cacheSize: 256 });
    expect(toasts.pushToast).toHaveBeenCalledWith({ level: "error", message: "no" });
    expect(s.playback).toEqual(loaded);
    await s.savePlayback({ autoRadio: true });
    expect(sent(1)).toEqual({ ...loaded, autoRadio: true });
  });

  it("turns a switch pressed twice back to where it was", async () => {
    const s = new SettingsState();
    await s.loadPlayback();
    const toggle = () => s.savePlayback((p) => ({ autoRadio: !p.autoRadio }));
    await Promise.all([toggle(), toggle()]);
    expect([sent(0).autoRadio, sent(1).autoRadio]).toEqual([true, false]);
    expect(s.playback).toEqual(loaded);
  });

  it("drops only the refused change", async () => {
    const s = new SettingsState();
    await s.loadPlayback();
    mocks.setPlaybackSettings.mockRejectedValueOnce("no");
    await Promise.all([s.savePlayback({ cacheSize: 256 }), s.savePlayback({ autoRadio: true })]);
    expect(sent(1)).toEqual({ ...loaded, autoRadio: true });
    expect(s.playback).toEqual(sent(1));
    expect(toasts.pushToast).toHaveBeenCalledTimes(1);
  });

  it("starts from the settings read again since", async () => {
    const s = new SettingsState();
    await s.loadPlayback();
    mocks.playbackSettings.mockResolvedValue({ ...loaded, normalization: "album" });
    await s.loadPlayback();
    await s.savePlayback({ autoRadio: true });
    expect(sent(0)).toEqual({ ...loaded, normalization: "album", autoRadio: true });
  });

  it("saves nothing before they are loaded", async () => {
    await new SettingsState().savePlayback({ autoRadio: true });
    expect(mocks.setPlaybackSettings).not.toHaveBeenCalled();
  });
});
