// What the former account asked for and gets after the sign-out stays out of the next one (#349).

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FeedItem, LikedIds, PlaylistFolder } from "../ipc";

const mocks = vi.hoisted(() => ({
  likes: vi.fn(),
  laterIds: vi.fn(),
  playlistFolders: vi.fn(),
  createFolder: vi.fn(),
  libraryAlbums: vi.fn(),
  cachedLibrary: vi.fn(),
  feed: vi.fn(),
  markFeedSeen: vi.fn(),
}));

vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { clearLikes, likes, loadLikes } = await import("./likes.svelte");
const { clearLater, later, loadLater } = await import("./later.svelte");
const { clearFolders, createFolder, folders, loadFolders } = await import("./folders.svelte");
const { clearLibrary, library, loadLibrary } = await import("./library.svelte");
const { clearFeed, feed, keptFeed, openFeed } = await import("./feed.svelte");
const { toasts } = await import("./toasts.svelte");

/** Answers by hand. */
function pending<T>() {
  let resolve: (value: T) => void = () => {};
  let reject: (error: unknown) => void = () => {};
  const promise = new Promise<T>((r, j) => ((resolve = r), (reject = j)));
  return { promise, resolve, reject };
}

const ids = (...albums: number[]): LikedIds => ({
  tracks: [],
  albums,
  artists: [],
  playlists: [],
  mixes: [],
});
const folder = (id: string): PlaylistFolder => ({ id, name: id, playlists: [] });
const release = (seen: boolean) => ({ seen, occurredAt: null, item: {} }) as unknown as FeedItem;

beforeEach(() => {
  vi.resetAllMocks();
  mocks.markFeedSeen.mockResolvedValue(undefined);
  clearLikes();
  clearLater();
  clearFolders();
  clearLibrary();
  clearFeed();
  toasts.items = [];
});

describe("likes and Save for later", () => {
  it("ignore the ids of the former account", async () => {
    const [oldLikes, oldLater] = [pending<LikedIds>(), pending<LikedIds>()];
    mocks.likes.mockReturnValueOnce(oldLikes.promise).mockResolvedValueOnce(ids(2));
    mocks.laterIds.mockReturnValueOnce(oldLater.promise).mockResolvedValueOnce(ids(2));
    const late = [loadLikes(), loadLater()];
    clearLikes();
    clearLater();
    await Promise.all([loadLikes(), loadLater()]);
    oldLikes.resolve(ids(1));
    oldLater.resolve(ids(1));
    await Promise.all(late);
    expect([...likes.albums]).toEqual([2]);
    expect([...later.albums]).toEqual([2]);
  });

  it("shows every kind again to the next account", () => {
    later.kind = "playlist";
    clearLater();
    expect(later.kind).toBe("all");
  });

  it("say nothing of a read that failed because of the sign-out", async () => {
    const old = pending<LikedIds>();
    mocks.likes.mockReturnValueOnce(old.promise);
    const late = loadLikes();
    clearLikes();
    old.reject("not signed in");
    await late;
    expect(toasts.items).toEqual([]);
    expect(likes.loaded).toBe(false);
  });
});

describe("folders", () => {
  it("are read for the next account while the former one's are still on their way", async () => {
    const [old, next] = [pending<PlaylistFolder[]>(), pending<PlaylistFolder[]>()];
    mocks.playlistFolders.mockReturnValueOnce(old.promise).mockReturnValueOnce(next.promise);
    const late = loadFolders();
    clearFolders();
    const reading = loadFolders();
    expect(mocks.playlistFolders).toHaveBeenCalledTimes(2);
    old.resolve([folder("old")]);
    await late;
    expect(folders.items).toBeNull();
    expect(folders.loading).toBe(true);
    next.resolve([folder("new")]);
    await reading;
    expect(folders.items).toEqual([folder("new")]);
    expect(folders.loading).toBe(false);
  });

  it("do not start from one created by the former account", async () => {
    const old = pending<PlaylistFolder>();
    mocks.createFolder.mockReturnValueOnce(old.promise);
    const late = createFolder("old", []);
    clearFolders();
    old.resolve(folder("old"));
    expect(await late).toBeNull();
    // `[]` would pass for a list already read.
    expect(folders.items).toBeNull();
  });

  it("say nothing of a write that failed because of the sign-out", async () => {
    const [old, failed] = [pending<PlaylistFolder>(), "not signed in"];
    mocks.createFolder.mockReturnValueOnce(old.promise).mockRejectedValueOnce(failed);
    const late = createFolder("old", []);
    clearFolders();
    old.reject(failed);
    expect(await late).toBeNull();
    expect(toasts.items).toEqual([]);
    // Still said to the account that asked.
    expect(await createFolder("new", [])).toBeNull();
    expect(toasts.items).toMatchObject([{ message: failed }]);
  });
});

describe("library", () => {
  it("shows no error for a list nobody waits for anymore", async () => {
    const old = pending<never>();
    mocks.cachedLibrary.mockResolvedValue({ items: [{ id: 1 }], truncated: false, total: 1 });
    mocks.libraryAlbums.mockReturnValueOnce(old.promise);
    const late = loadLibrary("albums");
    await vi.waitFor(() => expect(library.albums.items).toHaveLength(1));
    clearLibrary();
    old.reject("not signed in");
    await late;
    expect(toasts.items).toEqual([]);
    expect(library.albums.items).toBeNull();
  });
});

describe("feed", () => {
  it("is marked as seen and kept once shown", async () => {
    mocks.feed.mockResolvedValue([release(false)]);
    expect((await openFeed(() => false))?.[0].seen).toBe(false);
    expect(mocks.markFeedSeen).toHaveBeenCalledTimes(1);
    expect(keptFeed()?.[0].seen).toBe(true);
    // Something new: read again.
    feed.unseen = 1;
    expect(keptFeed()).toBeNull();
  });

  it("is not marked as seen when the page was left before it came", async () => {
    mocks.feed.mockResolvedValue([release(false)]);
    expect(await openFeed(() => true)).toBeNull();
    expect(mocks.markFeedSeen).not.toHaveBeenCalled();
    expect(keptFeed()).toBeNull();
  });

  it("of the former account is neither kept nor marked as seen", async () => {
    const old = pending<FeedItem[]>();
    mocks.feed.mockReturnValueOnce(old.promise);
    const late = openFeed(() => false);
    clearFeed();
    old.resolve([release(false)]);
    expect(await late).toBeNull();
    expect(mocks.markFeedSeen).not.toHaveBeenCalled();
    expect(keptFeed()).toBeNull();
  });
});
