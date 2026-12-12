import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Track } from "./ipc";
import { i18n } from "./i18n.svelte";

const mocks = vi.hoisted(() => ({
  playNext: vi.fn<(id: number) => Promise<void>>(),
  addToQueue: vi.fn<(id: number) => Promise<void>>(),
  pushToast: vi.fn(),
}));

vi.mock("./ipc", () => ({
  commands: { playNext: mocks.playNext, addToQueue: mocks.addToQueue },
}));
vi.mock("./stores/toasts.svelte", () => ({ pushToast: mocks.pushToast }));

const { enqueueTrack } = await import("./enqueueTrack");

const track = { id: 42, title: "Jóga", version: "Live" } as Track;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.playNext.mockResolvedValue(undefined);
  mocks.addToQueue.mockResolvedValue(undefined);
});

afterEach(() => {
  i18n.lang = "fr";
});

describe("enqueueTrack", () => {
  it("plays next and says so", async () => {
    await enqueueTrack(track, true);
    expect(mocks.playNext).toHaveBeenCalledWith(42);
    expect(mocks.addToQueue).not.toHaveBeenCalled();
    expect(mocks.pushToast).toHaveBeenCalledWith({
      level: "info",
      message: "« Jóga (Live) » sera lu ensuite",
    });
  });

  it("adds to the end of the queue and says so", async () => {
    i18n.lang = "en";
    await enqueueTrack(track, false);
    expect(mocks.addToQueue).toHaveBeenCalledWith(42);
    expect(mocks.playNext).not.toHaveBeenCalled();
    expect(mocks.pushToast).toHaveBeenCalledWith({
      level: "info",
      message: "Added “Jóga (Live)” to the queue",
    });
  });

  it("shows the error instead when the backend refuses", async () => {
    mocks.addToQueue.mockRejectedValue("queue full");
    await enqueueTrack(track, false);
    expect(mocks.pushToast).toHaveBeenCalledTimes(1);
    expect(mocks.pushToast).toHaveBeenCalledWith({ level: "error", message: "queue full" });
  });
});
