import { beforeEach, describe, expect, it } from "vitest";
import {
  back,
  canGoBack,
  canGoForward,
  current,
  forward,
  go,
  leaveDeleted,
  nav,
  replace,
  resetNav,
  type Route,
} from "./nav.svelte";

const album: Route = { name: "album", id: 1 };
const artist: Route = { name: "artist", id: 2 };

beforeEach(() => {
  nav.stack = [{ name: "home" }];
  nav.forward = [];
});

describe("sign-out (#349)", () => {
  it("leaves nothing of the former account to go back or forward to", () => {
    go(album);
    go(artist);
    back();
    resetNav();
    expect(current()).toEqual({ name: "home" });
    expect(canGoBack() || canGoForward()).toBe(false);
  });
});

describe("page of a deleted list (#469)", () => {
  it("goes back, or to the library when it was the first page", () => {
    go(album);
    leaveDeleted();
    expect(current()).toEqual({ name: "home" });
    expect(canGoForward()).toBe(false);
    replace({ name: "folder", id: "deleted" });
    leaveDeleted();
    expect(current()).toEqual({ name: "library", tab: "playlists" });
    expect(canGoBack()).toBe(false);
  });
});

describe("forward navigation (#222)", () => {
  it("goes forward again to the pages left by going back", () => {
    go(album);
    go(artist);
    back();
    back();
    expect(current()).toEqual({ name: "home" });
    expect(canGoForward()).toBe(true);
    forward();
    expect(current()).toEqual(album);
    forward();
    expect(current()).toEqual(artist);
    expect(canGoForward()).toBe(false);
    expect(canGoBack()).toBe(true);
  });

  it("forgets the pages ahead when a new page opens", () => {
    go(album);
    back();
    go(artist);
    expect(canGoForward()).toBe(false);
    forward();
    expect(current()).toEqual(artist);
  });

  it("keeps the pages ahead when the current page is replaced", () => {
    go(album);
    back();
    replace({ name: "library", tab: "albums" });
    expect(canGoForward()).toBe(true);
    forward();
    expect(current()).toEqual(album);
  });

  it("does nothing at either end", () => {
    back();
    expect(nav.stack).toEqual([{ name: "home" }]);
    expect(canGoForward()).toBe(false);
    forward();
    expect(nav.stack).toEqual([{ name: "home" }]);
  });
});
