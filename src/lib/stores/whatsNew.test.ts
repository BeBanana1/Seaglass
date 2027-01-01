import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Highlight } from "../ipc";

const mocks = vi.hoisted(() => ({ whatsNew: vi.fn(), markWhatsNewSeen: vi.fn() }));
vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const {
  closeWhatsNew,
  hideWhatsNew,
  initWhatsNew,
  openWhatsNew,
  shownHighlights,
  translateWhatsNew,
  whatsNew,
} = await import("./whatsNew.svelte");

const highlight = (title: string): Highlight => ({
  title,
  text: "",
  icon: "pin",
  theme: null,
  action: null,
  button: null,
});
const answer = (unseen: string[], latest: string[]) => ({
  unseen: unseen.map(highlight),
  latest: latest.map(highlight),
});
/** Titles in the dialog, `null` when it is closed. */
const dialog = () => (whatsNew.open ? shownHighlights().map((h) => h.title) : null);

describe("what's new after an update (#515)", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.markWhatsNewSeen.mockResolvedValue(undefined);
    Object.assign(whatsNew, { open: false, unseen: [], latest: [] });
  });

  it("is seen once closed, not once shown", async () => {
    mocks.whatsNew.mockResolvedValue(answer(["new"], ["new"]));
    await initWhatsNew();
    expect(dialog()).toBeNull();
    openWhatsNew();
    expect(dialog()).toEqual(["new"]);
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
    closeWhatsNew();
    expect(dialog()).toBeNull();
    expect(whatsNew.unseen).toEqual([]);
    expect(mocks.markWhatsNewSeen).toHaveBeenCalledOnce();
  });

  it("is still to be seen when it was taken away", async () => {
    mocks.whatsNew.mockResolvedValue(answer(["new"], ["new"]));
    await initWhatsNew();
    openWhatsNew();
    hideWhatsNew();
    expect(dialog()).toBeNull();
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
    openWhatsNew();
    expect(dialog()).toEqual(["new"]);
  });

  it("opens the last ones again on demand", async () => {
    mocks.whatsNew.mockResolvedValue(answer([], ["last"]));
    await initWhatsNew();
    openWhatsNew();
    expect(dialog()).toEqual(["last"]);
    closeWhatsNew();
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
  });

  it("shows on demand all that closing it marks as seen", async () => {
    // Two versions skipped, asked from the settings before signing in.
    mocks.whatsNew.mockResolvedValue(answer(["0.11", "0.10"], ["0.11"]));
    await initWhatsNew();
    openWhatsNew();
    expect(dialog()).toEqual(["0.11", "0.10"]);
    closeWhatsNew();
    expect(mocks.markWhatsNewSeen).toHaveBeenCalledOnce();
  });

  it("follows the language, before it opens and while it waits", async () => {
    mocks.whatsNew.mockResolvedValueOnce(answer(["Épingles"], ["Épingles"]));
    await initWhatsNew();
    mocks.whatsNew.mockResolvedValueOnce(answer(["Pins"], ["Pins"]));
    await translateWhatsNew();
    openWhatsNew();
    expect(dialog()).toEqual(["Pins"]);
  });

  it("stays closed when the language changes afterwards", async () => {
    mocks.whatsNew.mockResolvedValueOnce(answer(["Épingles"], ["Épingles"]));
    await initWhatsNew();
    openWhatsNew();
    // Not saved: the backend still says that it was not seen.
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    mocks.markWhatsNewSeen.mockRejectedValue("locked");
    closeWhatsNew();
    mocks.whatsNew.mockResolvedValueOnce(answer(["Pins"], ["Pins"]));
    await translateWhatsNew();
    expect(whatsNew.unseen).toEqual([]);
    openWhatsNew();
    expect(dialog()).toEqual(["Pins"]);
    warn.mockRestore();
  });

  it("asks nothing again without any highlight", async () => {
    mocks.whatsNew.mockResolvedValue(answer([], []));
    await initWhatsNew();
    await translateWhatsNew();
    expect(mocks.whatsNew).toHaveBeenCalledOnce();
    openWhatsNew();
    expect(dialog()).toBeNull();
  });

  it("stays closed when the backend does not answer", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    mocks.whatsNew.mockRejectedValue("locked");
    await initWhatsNew();
    openWhatsNew();
    expect(dialog()).toBeNull();
    warn.mockRestore();
  });
});
