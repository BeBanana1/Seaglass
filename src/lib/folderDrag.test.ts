import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ moveToFolder: vi.fn() }));

vi.mock("./ipc", () => ({ commands: mocks, events: {} }));

const { FolderDrag } = await import("./folderDrag.svelte");
const { folders } = await import("./stores/folders.svelte");

const event = (fields: object = {}) =>
  ({ preventDefault: vi.fn(), dataTransfer: null, ...fields }) as unknown as DragEvent;

/** Leaves an element for `relatedTarget`, inside it or not. */
const leaving = (inside: boolean) =>
  event({ currentTarget: { contains: () => inside }, relatedTarget: {} });

/** Playlist p1, in folder a, dragged over `folderId`. */
function over(folderId: string | null) {
  const drag = new FolderDrag();
  drag.dragstart(event(), "p1");
  const e = event();
  drag.dragover(e, folderId);
  return { drag, allowed: vi.mocked(e.preventDefault).mock.calls.length > 0 };
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.moveToFolder.mockResolvedValue(undefined);
  folders.items = [
    { id: "a", name: "a", playlists: ["p1"] },
    { id: "b", name: "b", playlists: [] },
  ];
});

describe("FolderDrag", () => {
  it("files the playlist in the folder it is dropped on", () => {
    const { drag, allowed } = over("b");
    expect(allowed).toBe(true);
    expect(drag.target).toBe("b");
    drag.drop(event());
    expect(mocks.moveToFolder).toHaveBeenCalledWith(["p1"], "b");
    expect(drag.uuid).toBeNull();
    expect(drag.target).toBeUndefined();
  });

  it("takes it out of its folder", () => {
    const { drag } = over(null);
    expect(drag.target).toBeNull();
    drag.drop(event());
    expect(mocks.moveToFolder).toHaveBeenCalledWith(["p1"], null);
  });

  it("does nothing where it already is", () => {
    const { drag, allowed } = over("a");
    expect(allowed).toBe(false);
    expect(drag.target).toBeUndefined();
    drag.drop(event());
    expect(mocks.moveToFolder).not.toHaveBeenCalled();
  });

  it("outside any folder, has nothing to leave", () => {
    const drag = new FolderDrag();
    drag.dragstart(event(), "p2");
    drag.dragover(event(), null);
    expect(drag.target).toBeUndefined();
  });

  it("forgets the target left, not the one whose rows it goes through", () => {
    const { drag } = over("b");
    drag.dragleave(leaving(true), "b");
    expect(drag.target).toBe("b");
    drag.dragleave(leaving(false), "b");
    expect(drag.target).toBeUndefined();
  });

  it("keeps the new target when the former one is left after it", () => {
    const { drag } = over("b");
    drag.dragover(event(), null);
    drag.dragleave(leaving(false), "b");
    expect(drag.target).toBeNull();
  });

  it("ignores what is dragged from elsewhere, a track of the queue", () => {
    const drag = new FolderDrag();
    const e = event();
    drag.dragover(e, "b");
    expect(e.preventDefault).not.toHaveBeenCalled();
    drag.drop(e);
    expect(mocks.moveToFolder).not.toHaveBeenCalled();
  });
});
