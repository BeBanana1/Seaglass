import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AlbumSummary, HomeFeed, HomeSection } from "../ipc";

const mocks = vi.hoisted(() => ({
  cachedHome: vi.fn(),
  home: vi.fn(),
  homeRest: vi.fn(),
  playHistory: vi.fn(),
}));

vi.mock("../ipc", async (original) => ({
  ...(await original<typeof import("../ipc")>()),
  commands: mocks,
  events: {},
}));

const {
  clearHome,
  home,
  loadHome,
  readHomeCopy,
  refreshPlayHistory,
  reloadHome,
  showHomeCopy,
  visitPlayHistory,
} = await import("./home.svelte");
const { i18n } = await import("../i18n.svelte");

const album = (id: number) => ({ kind: "album" as const, id, title: `A${id}` });
const section = (key: string, ...ids: number[]): HomeSection => ({
  key,
  title: key,
  hidden: false,
  items: ids.map((id) => album(id) as HomeSection["items"][number]),
});
const history = (...ids: number[]) => ({
  recent: [],
  top: ids.map((id) => album(id) as unknown as AlbumSummary),
});

/** Resolves by hand, to look at the page while a read is in progress. */
function pending<T>() {
  let resolve: (value: T) => void = () => {};
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}
const settle = () => new Promise((r) => setTimeout(r));

const copy = [section("a", 1, 2), section("b", 3), section("c", 4)];
const fresh = [section("a", 5, 1), section("b", 3), section("d", 6)];

describe("home", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.spyOn(console, "warn").mockImplementation(() => {});
    mocks.playHistory.mockResolvedValue(history());
    clearHome();
    i18n.lang = "en";
  });

  async function openOnCopy() {
    mocks.cachedHome.mockResolvedValue(copy);
    const read = await readHomeCopy();
    expect(read).not.toBeNull();
    if (read) showHomeCopy(read);
  }

  it("shows the first page at once without a copy", async () => {
    mocks.home.mockResolvedValue({ sections: fresh.slice(0, 1), more: true });
    const rest = pending<HomeFeed>();
    mocks.homeRest.mockReturnValue(rest.promise);
    const loading = loadHome();
    await settle();
    expect(home.rows).toEqual(fresh.slice(0, 1));
    rest.resolve({ sections: fresh, more: false });
    expect(await loading).toBeNull();
    expect(home.rows).toEqual(fresh);
    // Up to date: the next visit asks nothing.
    await loadHome();
    expect(mocks.home).toHaveBeenCalledTimes(1);
  });

  it("replaces the copy once, by the whole page, and keeps the featured album", async () => {
    mocks.playHistory.mockResolvedValue(history(2));
    await openOnCopy();
    const featured = home.featured?.album.id;
    mocks.home.mockResolvedValue({ sections: fresh.slice(0, 1), more: true });
    const rest = pending<HomeFeed>();
    mocks.homeRest.mockReturnValue(rest.promise);
    const loading = loadHome();
    await settle();
    // The first page alone would make the page shrink.
    expect(home.rows).toBe(copy);
    rest.resolve({ sections: [...fresh, section("e", 1, 2, 3, 4)], more: false });
    await loading;
    expect(home.rows).toHaveLength(4);
    expect(home.featured?.album.id).toBe(featured);
  });

  it("leaves the page alone when nothing changed", async () => {
    await openOnCopy();
    mocks.home.mockResolvedValue({ sections: structuredClone(copy), more: false });
    await loadHome();
    expect(home.rows).toBe(copy);
  });

  it("keeps the copy after a failure, and tries again at the next visit", async () => {
    await openOnCopy();
    mocks.home.mockRejectedValue("offline");
    expect(await loadHome()).toBe("offline");
    expect(home.rows).toBe(copy);
    expect(home.error).toBeNull();
    mocks.home.mockResolvedValue({ sections: fresh, more: false });
    expect(await loadHome()).toBeNull();
    expect(home.rows).toBe(fresh);
  });

  it("keeps the whole copy when a later page fails, and tries again", async () => {
    await openOnCopy();
    mocks.home.mockResolvedValue({ sections: fresh.slice(0, 1), more: true });
    mocks.homeRest.mockResolvedValueOnce({ sections: fresh.slice(0, 2), more: true });
    await loadHome();
    expect(home.rows).toBe(copy);
    mocks.homeRest.mockResolvedValue({ sections: fresh, more: false });
    await loadHome();
    expect(home.rows).toBe(fresh);
  });

  it("shows what arrived when a later page fails without a copy, and tries again", async () => {
    mocks.home.mockResolvedValue({ sections: fresh.slice(0, 1), more: true });
    mocks.homeRest.mockResolvedValueOnce({ sections: fresh.slice(0, 2), more: true });
    await loadHome();
    expect(home.rows).toEqual(fresh.slice(0, 2));
    mocks.homeRest.mockResolvedValue({ sections: fresh, more: false });
    await loadHome();
    expect(home.rows).toBe(fresh);
  });

  it("shows the error without a page to keep", async () => {
    mocks.home.mockRejectedValue("offline");
    await loadHome();
    expect(home.rows).toBeNull();
    expect(home.error).toBe("offline");
  });

  it("asks once for two visits at the same time", async () => {
    mocks.home.mockResolvedValue({ sections: fresh, more: false });
    await Promise.all([loadHome(), loadHome()]);
    expect(mocks.home).toHaveBeenCalledTimes(1);
  });

  it("reads everything again after a reset, even during a read", async () => {
    const first = pending<HomeFeed>();
    mocks.home.mockReturnValueOnce(first.promise);
    void loadHome();
    mocks.home.mockResolvedValue({ sections: fresh, more: false });
    const reloaded = reloadHome();
    first.resolve({ sections: copy, more: false });
    await reloaded;
    expect(home.rows).toBe(fresh);
  });

  it("reads nothing again after a sign-out during a reset", async () => {
    const first = pending<HomeFeed>();
    mocks.home.mockReturnValue(first.promise);
    void loadHome();
    const reloaded = reloadHome();
    clearHome();
    first.resolve({ sections: fresh, more: false });
    await reloaded;
    expect(home.rows).toBeNull();
    expect(mocks.home).toHaveBeenCalledTimes(1);
  });

  it("drops a listening history read before a sign-out, not one read as home loads", async () => {
    const late = pending<ReturnType<typeof history>>();
    mocks.playHistory.mockReturnValueOnce(late.promise);
    const before = refreshPlayHistory();
    clearHome();
    late.resolve(history(1));
    await before;
    expect(home.topPlayed).toEqual([]);
    // First load: the language is only set now.
    mocks.playHistory.mockResolvedValue(history(2));
    mocks.home.mockResolvedValue({ sections: fresh, more: false });
    const during = refreshPlayHistory();
    await Promise.all([during, loadHome()]);
    expect(home.topPlayed).toHaveLength(1);
  });

  it("does not read the listening history twice when it opens on the copy", async () => {
    await openOnCopy();
    visitPlayHistory();
    expect(mocks.playHistory).toHaveBeenCalledTimes(1);
    visitPlayHistory();
    expect(mocks.playHistory).toHaveBeenCalledTimes(2);
  });

  it("forgets the page in another language, and what was read after a sign-out", async () => {
    await openOnCopy();
    i18n.lang = "fr";
    const late = pending<HomeFeed>();
    mocks.home.mockReturnValueOnce(late.promise);
    const loading = loadHome();
    expect(home.rows).toBeNull();
    clearHome();
    late.resolve({ sections: fresh, more: false });
    await loading;
    expect(home.rows).toBeNull();
  });
});
