import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Highlight } from "../ipc";

const mocks = vi.hoisted(() => ({ whatsNew: vi.fn(), markWhatsNewSeen: vi.fn() }));
vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { closeWhatsNew, hideWhatsNew, initWhatsNew, offerWhatsNew, openWhatsNew, whatsNew } =
  await import("./whatsNew.svelte");

const highlight = (title: string): Highlight => ({
  title,
  text: "",
  icon: "pin",
  theme: null,
  action: null,
  button: null,
});
const titles = () => whatsNew.shown.map((h) => h.title);

describe("what's new after an update (#515)", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    mocks.markWhatsNewSeen.mockResolvedValue(undefined);
    Object.assign(whatsNew, { shown: [], unseen: [], latest: [] });
  });

  it("is seen once closed, not once shown", async () => {
    mocks.whatsNew.mockResolvedValue({ unseen: [highlight("new")], latest: [highlight("new")] });
    await initWhatsNew();
    expect(titles()).toEqual([]);
    offerWhatsNew();
    expect(titles()).toEqual(["new"]);
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
    closeWhatsNew();
    offerWhatsNew();
    expect(titles()).toEqual([]);
    expect(mocks.markWhatsNewSeen).toHaveBeenCalledOnce();
  });

  it("comes back when it was taken away", async () => {
    mocks.whatsNew.mockResolvedValue({ unseen: [highlight("new")], latest: [highlight("new")] });
    await initWhatsNew();
    offerWhatsNew();
    hideWhatsNew();
    expect(titles()).toEqual([]);
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
    offerWhatsNew();
    expect(titles()).toEqual(["new"]);
  });

  it("opens again on demand, in the language of the moment", async () => {
    mocks.whatsNew.mockResolvedValueOnce({ unseen: [], latest: [highlight("Épingles")] });
    await initWhatsNew();
    offerWhatsNew();
    expect(titles()).toEqual([]);
    mocks.whatsNew.mockResolvedValueOnce({ unseen: [], latest: [highlight("Pins")] });
    await openWhatsNew();
    expect(titles()).toEqual(["Pins"]);
    closeWhatsNew();
    expect(mocks.markWhatsNewSeen).not.toHaveBeenCalled();
  });

  it("stays closed when the backend does not answer", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    mocks.whatsNew.mockRejectedValue("locked");
    await initWhatsNew();
    offerWhatsNew();
    expect(titles()).toEqual([]);
    warn.mockRestore();
  });
});
