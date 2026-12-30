import { describe, expect, it } from "vitest";
import type { LibraryTree, PlaylistFolder } from "./ipc";
import { folderRow, playlistRow, shownRow, tabRow, toggledFolders } from "./libraryTree";
import type { Route } from "./stores/nav.svelte";

const folder = (id: string, ...playlists: string[]): PlaylistFolder => ({
  id,
  name: id,
  playlists,
});
const FOLDERS = [folder("rock", "a"), folder("jazz")];
const PLAYLISTS = [{ uuid: "a" }, { uuid: "b" }];
const all: LibraryTree = { open: true, playlists: true, folders: ["rock"] };
const row = (route: Route, tree: Partial<LibraryTree> = {}) =>
  shownRow(route, { ...all, ...tree }, PLAYLISTS, FOLDERS);

describe("shownRow", () => {
  it("is the tab, the folder or the playlist of the page", () => {
    expect(row({ name: "library", tab: "albums" })).toBe(tabRow("albums"));
    expect(row({ name: "folder", id: "jazz" })).toBe(folderRow("jazz"));
    expect(row({ name: "playlist", uuid: "a" })).toBe(playlistRow("a"));
    expect(row({ name: "playlist", uuid: "b" })).toBe(playlistRow("b"));
  });

  it("is only a row on screen: its branch is open", () => {
    expect(row({ name: "library", tab: "albums" }, { open: false })).toBeNull();
    expect(row({ name: "library", tab: "playlists" }, { playlists: false })).toBe(
      tabRow("playlists"),
    );
    expect(row({ name: "folder", id: "jazz" }, { playlists: false })).toBeNull();
    expect(row({ name: "playlist", uuid: "b" }, { playlists: false })).toBeNull();
    expect(row({ name: "playlist", uuid: "a" }, { folders: [] })).toBeNull();
    expect(row({ name: "playlist", uuid: "b" }, { folders: [] })).toBe(playlistRow("b"));
  });

  it("is none for the other pages, nor before the lists are read", () => {
    expect(row({ name: "home" })).toBeNull();
    expect(row({ name: "stats" })).toBeNull();
    // An editorial playlist, a folder deleted elsewhere.
    expect(row({ name: "playlist", uuid: "elsewhere" })).toBeNull();
    expect(row({ name: "folder", id: "gone" })).toBeNull();
    expect(shownRow({ name: "playlist", uuid: "b" }, all, null, null)).toBeNull();
    expect(shownRow({ name: "folder", id: "jazz" }, all, PLAYLISTS, null)).toBeNull();
    // The folders came first, or the playlists failed.
    expect(shownRow({ name: "folder", id: "jazz" }, all, null, FOLDERS)).toBeNull();
  });

  it("shows the playlists flat when the folders cannot be read", () => {
    expect(shownRow({ name: "playlist", uuid: "a" }, all, PLAYLISTS, null)).toBe(playlistRow("a"));
  });
});

describe("toggledFolders", () => {
  it("opens and closes one folder, the others stay as they are", () => {
    expect(toggledFolders(["rock"], "jazz", FOLDERS)).toEqual(["rock", "jazz"]);
    expect(toggledFolders(["rock", "jazz"], "rock", FOLDERS)).toEqual(["jazz"]);
  });

  it("forgets the folders deleted since, once the list is known", () => {
    expect(toggledFolders(["gone", "rock"], "jazz", FOLDERS)).toEqual(["rock", "jazz"]);
    expect(toggledFolders(["gone", "rock"], "jazz", null)).toEqual(["gone", "rock", "jazz"]);
  });
});
