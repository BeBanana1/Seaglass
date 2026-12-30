import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlaylistFolder } from "../ipc";

const mocks = vi.hoisted(() => ({
  playlistFolders: vi.fn(),
  createFolder: vi.fn(),
  moveToFolder: vi.fn(),
}));

vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearFolders, createFolder, folderOf, folders, movePlaylists } =
  await import("./folders.svelte");
const { toasts } = await import("./toasts.svelte");

const folder = (id: string, ...playlists: string[]): PlaylistFolder => ({
  id,
  name: id,
  playlists,
});

/** Runs the "Undo" of the last message, and waits for what it does. */
const undo = () => toasts.items.at(-1)?.action?.() as unknown as Promise<void>;

beforeEach(() => {
  vi.resetAllMocks();
  mocks.moveToFolder.mockResolvedValue(undefined);
  clearFolders();
  folders.items = [folder("a", "p1", "p2"), folder("b")];
  toasts.items = [];
});

describe("a move is undone", () => {
  it("back into the former folder", async () => {
    expect(await movePlaylists(["p1"], "b")).toBe(true);
    expect(folderOf("p1")?.id).toBe("b");
    await undo();
    expect(mocks.moveToFolder).toHaveBeenLastCalledWith(["p1"], "a");
    expect(folderOf("p1")?.id).toBe("a");
  });

  it("back into the folder it was taken out of", async () => {
    await movePlaylists(["p1"], null);
    expect(folderOf("p1")).toBeUndefined();
    await undo();
    expect(folderOf("p1")?.id).toBe("a");
  });

  it("back out of any folder", async () => {
    await movePlaylists(["p3"], "a");
    await undo();
    expect(mocks.moveToFolder).toHaveBeenLastCalledWith(["p3"], null);
    expect(folderOf("p3")).toBeUndefined();
  });

  it("for playlists that came from different places", async () => {
    await movePlaylists(["p1", "p3", "p2"], "b");
    await undo();
    expect(folders.items).toEqual([folder("a", "p1", "p2"), folder("b")]);
  });

  it("only once: the message of the undo offers none", async () => {
    await movePlaylists(["p1"], "b");
    await undo();
    expect(toasts.items).toHaveLength(2);
    expect(toasts.items[1].action).toBeUndefined();
  });

  it("but not on the next account", async () => {
    await movePlaylists(["p1"], "b");
    clearFolders();
    await undo();
    expect(mocks.moveToFolder).toHaveBeenCalledTimes(1);
  });
});

it("a move that failed changes nothing and offers no undo", async () => {
  mocks.moveToFolder.mockRejectedValueOnce("offline");
  expect(await movePlaylists(["p1"], "b")).toBe(false);
  expect(folderOf("p1")?.id).toBe("a");
  expect(toasts.items).toMatchObject([{ level: "error", message: "offline" }]);
  expect(toasts.items[0].action).toBeUndefined();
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

  it("puts an empty one in its place by name", async () => {
    mocks.createFolder.mockResolvedValue(folder("Ab"));
    await createFolder("Ab", []);
    expect(folders.items?.map((f) => f.id)).toEqual(["a", "Ab", "b"]);
    expect(folderOf("p1")?.id).toBe("a");
  });

  it("does not pass for the whole list when the folders are not read yet", async () => {
    clearFolders();
    mocks.createFolder.mockResolvedValue(folder("c"));
    mocks.playlistFolders.mockResolvedValue([folder("a", "p1"), folder("c")]);
    await createFolder("c", []);
    await vi.waitFor(() => expect(folders.items).toHaveLength(2));
  });
});
