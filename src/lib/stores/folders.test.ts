import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlaylistFolder } from "../ipc";

const mocks = vi.hoisted(() => ({ createFolder: vi.fn(), playlistFolders: vi.fn() }));
vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearFolders, createFolder, folders } = await import("./folders.svelte");
const { toasts } = await import("./toasts.svelte");

beforeEach(() => {
  clearFolders();
  vi.resetAllMocks();
});

describe("creating a folder", () => {
  // The folder is created with the first 50 playlists, the others are moved there afterwards.
  it("shows the one that only got some of its playlists (#456)", async () => {
    const partly: PlaylistFolder = { id: "f", name: "Rock", playlists: ["a"] };
    mocks.createFolder.mockRejectedValue("folder created, but not all the playlists are in it");
    mocks.playlistFolders.mockResolvedValue([partly]);
    expect(await createFolder("Rock", ["a", "b"])).toBeNull();
    expect(toasts.items).toHaveLength(1);
    await vi.waitFor(() => expect(folders.items).toEqual([partly]));
  });
});
