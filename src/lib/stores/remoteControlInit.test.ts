import { describe, expect, it, vi } from "vitest";

// A page rebuilt after a swipe from recents tells Rust it is visible (#276): no
// `visibilitychange` fires on a page that starts visible.
const mocks = vi.hoisted(() => ({
  setRemoteVisible: vi.fn(),
  remoteControlState: vi.fn(),
  onRemoteControlState: vi.fn(),
}));
vi.mock("../ipc", () => ({
  commands: {
    setRemoteVisible: mocks.setRemoteVisible,
    remoteControlState: mocks.remoteControlState,
  },
  events: { onRemoteControlState: mocks.onRemoteControlState },
}));
vi.mock("../platform.svelte", () => ({ platform: { mobile: true } }));

const { initRemoteControl } = await import("./remoteControl.svelte");

describe("initRemoteControl", () => {
  it("tells Rust the new page is visible before reading the state", async () => {
    mocks.setRemoteVisible.mockResolvedValue(undefined);
    mocks.onRemoteControlState.mockResolvedValue(() => {});
    mocks.remoteControlState.mockRejectedValue(new Error("stop here"));
    await expect(initRemoteControl()).rejects.toThrow("stop here");
    expect(mocks.setRemoteVisible).toHaveBeenCalledWith(true);
    expect(mocks.onRemoteControlState.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.setRemoteVisible.mock.invocationCallOrder[0],
    );
    expect(mocks.setRemoteVisible.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.remoteControlState.mock.invocationCallOrder[0],
    );
  });
});
