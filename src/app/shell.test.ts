import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { HomeSection, SessionInfo } from "../lib/ipc";

const mocks = vi.hoisted(() => ({ authStatus: vi.fn(), logout: vi.fn(), uiSettings: vi.fn() }));

vi.mock("../lib/ipc", async (original) => ({
  ...(await original<typeof import("../lib/ipc")>()),
  commands: mocks,
}));
// Pages: only their cache matters to the shell.
vi.mock("../views/Search.svelte", () => ({ clearSearchCache: () => {} }));

const { Shell } = await import("./shell.svelte");
const { home } = await import("../lib/stores/home.svelte");
const { toasts } = await import("../lib/stores/toasts.svelte");
const { back, canGoBack, current, go, openSettings, resetNav } =
  await import("../lib/stores/nav.svelte");
const { ui } = await import("../lib/stores/ui.svelte");
const { blindTest } = await import("../lib/stores/blindTest.svelte");

const session: SessionInfo = { userId: 1, countryCode: "CH" };
const copy = {
  rows: [{ key: "a", title: "A", hidden: false, items: [] }] as HomeSection[],
  history: null,
};

/** Answers by hand. */
function pending<T>() {
  let resolve: (value: T) => void = () => {};
  let reject: (error: unknown) => void = () => {};
  const promise = new Promise<T>((r, j) => ((resolve = r), (reject = j)));
  return { promise, resolve, reject };
}

describe("Shell.start", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.resetAllMocks();
    mocks.uiSettings.mockImplementation(async () => ui.settings);
    toasts.items = [];
  });
  afterEach(() => vi.useRealTimers());

  it("waits for the session without a copy", async () => {
    const shell = new Shell();
    const status = pending<SessionInfo | null>();
    mocks.authStatus.mockReturnValue(status.promise);
    const starting = shell.start(null);
    expect(shell.ready).toBe(false);
    status.resolve(session);
    await starting;
    expect(shell.ready && shell.signedIn).toBe(true);
    expect(shell.session).toEqual(session);
  });

  it("opens on the copy before the session, and stays open without a network", async () => {
    const shell = new Shell();
    mocks.authStatus.mockRejectedValueOnce("offline");
    await shell.start(copy);
    expect(shell.ready && shell.signedIn).toBe(true);
    expect(shell.session).toBeNull();
    expect(home.rows).toBe(copy.rows);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.restoreError).toBe("offline");
    expect(shell.signedIn).toBe(true);
    mocks.authStatus.mockResolvedValue(session);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(shell.session).toEqual(session);
    expect(shell.resuming).toBe(false);
    expect(shell.restoreError).toBeNull();
  });

  it("goes to the sign-in when the stored session is refused", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(null);
    await shell.start(copy);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.signedIn).toBe(false);
    expect(home.rows).toBeNull();
    expect(toasts.items).toHaveLength(1);
  });

  it("stays signed out when the session answers after the sign-out", async () => {
    const shell = new Shell();
    const status = pending<SessionInfo | null>();
    mocks.authStatus.mockReturnValue(status.promise);
    await shell.start(copy);
    await shell.logout();
    status.resolve(session);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.signedIn).toBe(false);
  });

  it("leaves the pages of the account at sign-out (#349)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    await shell.start(null);
    go({ name: "playlist", uuid: "private" });
    await shell.logout();
    expect(current()).toEqual({ name: "home" });
    expect(canGoBack()).toBe(false);
  });

  it("goes home from the name in the header, like the sidebar (#484)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    await shell.start(null);
    resetNav();
    go({ name: "album", id: 1 });
    go({ name: "artist", id: 2 });
    shell.goHome();
    expect(current()).toEqual({ name: "home" });
    back();
    expect(current()).toEqual({ name: "album", id: 1 });
  });

  it("goes back from the settings to the sign-in page, signed out (#484)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(null);
    await shell.start(null);
    resetNav();
    openSettings("about");
    shell.goHome();
    expect(current()).toEqual({ name: "home" });
    expect(canGoBack()).toBe(false);
  });

  it("opens on the settings of the account that signs in (#408)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(null);
    await shell.start(null);
    ui.settings.pins = [{ kind: "likedTracks" }];
    ui.settings.theme = "studio";
    // Cleared by the backend; the theme, changed here meanwhile, is not read again.
    const cleared = { ...ui.settings, pins: [], sorts: [], theme: "seaglass" };
    const read = pending<typeof cleared>();
    mocks.uiSettings.mockReturnValueOnce(read.promise);
    const signing = shell.signIn(session);
    expect(shell.signedIn).toBe(false);
    read.resolve(cleared);
    await signing;
    expect(shell.signedIn).toBe(true);
    expect(ui.settings.pins).toEqual([]);
    expect(ui.settings.theme).toBe("studio");
  });

  it("restores a session on settings read after it (#408)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    ui.settings.pins = [{ kind: "likedTracks" }];
    const read = pending<typeof ui.settings>();
    mocks.uiSettings.mockReturnValueOnce(read.promise);
    const starting = shell.start(null);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.signedIn || shell.ready).toBe(false);
    read.resolve({ ...ui.settings, pins: [], sorts: [] });
    await starting;
    expect(shell.session).toEqual(session);
    expect(ui.settings.pins).toEqual([]);
  });

  it("drops a restore if signed out while its settings are read", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    const read = pending<typeof ui.settings>();
    mocks.uiSettings.mockReturnValueOnce(read.promise);
    await shell.start(copy);
    await vi.advanceTimersByTimeAsync(0);
    await shell.logout();
    read.resolve(ui.settings);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.session).toBeNull();
    expect(shell.signedIn).toBe(false);
  });

  it("signs in even if the settings cannot be read", async () => {
    const shell = new Shell();
    mocks.uiSettings.mockRejectedValueOnce("database locked");
    await shell.signIn(session);
    expect(shell.session).toEqual(session);
  });

  it("does not call a voluntary sign-out a lost session", async () => {
    const shell = new Shell();
    const status = pending<SessionInfo | null>();
    const logout = pending<void>();
    mocks.authStatus.mockReturnValue(status.promise);
    mocks.logout.mockReturnValue(logout.promise);
    await shell.start(copy);
    const leaving = shell.logout();
    status.resolve(null);
    await vi.advanceTimersByTimeAsync(0);
    logout.resolve();
    await leaving;
    expect(shell.signedIn).toBe(false);
    expect(toasts.items).toEqual([]);
  });

  it("goes on restoring the session when the sign-out fails", async () => {
    const shell = new Shell();
    mocks.authStatus.mockRejectedValueOnce("offline");
    await shell.start(copy);
    await vi.advanceTimersByTimeAsync(0);
    mocks.logout.mockRejectedValue("keyring");
    mocks.authStatus.mockResolvedValue(session);
    await shell.logout();
    // The button only waits for the answer: the reason is said here (#460).
    expect(toasts.items.map((toast) => toast.message)).toEqual(["keyring"]);
    await vi.advanceTimersByTimeAsync(0);
    expect(shell.session).toEqual(session);
  });

  it("signs out once for two clicks, and again after a failure (#460)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    await shell.start(null);
    const logout = pending<void>();
    mocks.logout.mockReturnValueOnce(logout.promise);
    const leaving = shell.logout();
    await shell.logout();
    expect(mocks.logout).toHaveBeenCalledTimes(1);
    logout.reject("keyring");
    await leaving;
    expect(shell.signedIn).toBe(true);
    await shell.logout();
    expect(mocks.logout).toHaveBeenCalledTimes(2);
    expect(shell.signedIn).toBe(false);
  });

  it("offers the tracks of the next account, not of this one, in the blind test (#460)", async () => {
    const shell = new Shell();
    mocks.authStatus.mockResolvedValue(session);
    await shell.start(null);
    blindTest.pool = { title: "Mix", trackIds: [1, 2, 3, 4] };
    await shell.logout();
    expect(blindTest.pool).toBeNull();
  });

  it("stops trying to restore the session once signed out", async () => {
    const shell = new Shell();
    mocks.authStatus.mockRejectedValue("offline");
    await shell.start(copy);
    await vi.advanceTimersByTimeAsync(0);
    await shell.logout();
    mocks.authStatus.mockClear();
    await vi.advanceTimersByTimeAsync(120_000);
    expect(mocks.authStatus).not.toHaveBeenCalled();
    expect(shell.restoreError).toBeNull();
  });
});
