import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Lyrics } from "../ipc";

const mocks = vi.hoisted(() => ({ lyrics: vi.fn() }));
vi.mock("../ipc", () => ({ commands: mocks, events: {} }));

const { player } = await import("./player.svelte");
const { captionRoom, lineAt, loadLyrics, lyrics, lyricsGiveWay, syncedLines } =
  await import("./lyrics.svelte");

const some = (trackId: number) => ({ trackId }) as Lyrics;
const of = (trackId: number, kind: "synced" | "plain") =>
  ({ trackId, text: { kind, lines: [] } }) as unknown as Lyrics;

/** Answers `lyrics` when told to. */
function later() {
  let answer!: { resolve: (l: Lyrics | null) => void; reject: (e: unknown) => void };
  mocks.lyrics.mockImplementationOnce(
    () => new Promise((resolve, reject) => (answer = { resolve, reject })),
  );
  return () => answer;
}

beforeEach(async () => {
  await loadLyrics(null);
  mocks.lyrics.mockReset();
  player.currentTrackId = null;
});

describe("lyrics of the current track (#473)", () => {
  it("are asked for once per track, whatever shows them", async () => {
    mocks.lyrics.mockResolvedValue(some(1));
    await Promise.all([loadLyrics(1), loadLyrics(1)]);
    await loadLyrics(1);
    expect(mocks.lyrics).toHaveBeenCalledTimes(1);
    expect(lyrics.status).toBe("ready");
    expect(lyrics.found).toEqual(some(1));
  });

  it("are asked for again after an error", async () => {
    mocks.lyrics.mockRejectedValueOnce("offline");
    await loadLyrics(1);
    expect(lyrics.status).toBe("error");
    // The panel that comes back to show the error: not at once.
    await loadLyrics(1, false);
    expect(mocks.lyrics).toHaveBeenCalledTimes(1);
    expect(lyrics.status).toBe("error");
    mocks.lyrics.mockResolvedValueOnce(some(1));
    await loadLyrics(1);
    expect(lyrics.status).toBe("ready");
    // Another track is always asked for.
    mocks.lyrics.mockResolvedValueOnce(some(2));
    await loadLyrics(2, false);
    expect(lyrics.found).toEqual(some(2));
  });

  it("ignore an answer that comes after a track change", async () => {
    const first = later();
    const old = loadLyrics(1);
    mocks.lyrics.mockResolvedValueOnce(some(2));
    await loadLyrics(2);
    first().resolve(null);
    await old;
    expect(lyrics.found).toEqual(some(2));
    const failing = later();
    const late = loadLyrics(3);
    mocks.lyrics.mockResolvedValueOnce(some(4));
    await loadLyrics(4);
    failing().reject("offline");
    await late;
    expect(lyrics.status).toBe("ready");
  });
});

describe("lyrics panel of a track without lyrics (#473)", () => {
  /** The track plays and its answer arrived. */
  async function plays(id: number, answer: Lyrics | null) {
    player.currentTrackId = id;
    mocks.lyrics.mockResolvedValueOnce(answer);
    await loadLyrics(id);
  }

  it("gives way once the answer is known, and comes back with the next lyrics", async () => {
    await plays(1, null);
    expect(lyricsGiveWay(false, null)).toBe(true);
    await plays(2, some(2));
    expect(lyricsGiveWay(true, null)).toBe(false);
  });

  it("stays as it was while the next track loads", async () => {
    await plays(1, null);
    // The track changed, nothing was asked for yet.
    player.currentTrackId = 2;
    for (const was of [true, false]) expect(lyricsGiveWay(was, null)).toBe(was);
    const answer = later();
    const loading = loadLyrics(2);
    for (const was of [true, false]) expect(lyricsGiveWay(was, null)).toBe(was);
    answer().resolve(some(2));
    await loading;
    player.currentTrackId = null;
    for (const was of [true, false]) expect(lyricsGiveWay(was, null)).toBe(was);
  });

  it("stays on an error, which says nothing about the track", async () => {
    player.currentTrackId = 1;
    mocks.lyrics.mockRejectedValueOnce("offline");
    await loadLyrics(1);
    expect(lyricsGiveWay(true, null)).toBe(false);
  });

  it("stays open where it was opened by hand, until the next track without lyrics", async () => {
    await plays(1, null);
    expect(lyricsGiveWay(false, 1)).toBe(false);
    await plays(2, null);
    expect(lyricsGiveWay(false, 1)).toBe(true);
  });
});

describe("lineAt", () => {
  const lines = [{ timeMs: 1000 }, { timeMs: 2000 }, { timeMs: 2000 }, { timeMs: 5000 }];

  it("gives the last line started", () => {
    expect(lineAt(lines, 1000)).toBe(0);
    expect(lineAt(lines, 1999)).toBe(0);
    expect(lineAt(lines, 4999)).toBe(2);
    expect(lineAt(lines, 60_000)).toBe(3);
  });

  it("gives none before the first line, nor without lines", () => {
    expect(lineAt(lines, 999)).toBe(-1);
    expect(lineAt([], 1000)).toBe(-1);
  });
});

describe("room of the line above the player bar (#474)", () => {
  async function plays(id: number, answer: Lyrics | null) {
    player.currentTrackId = id;
    mocks.lyrics.mockResolvedValueOnce(answer);
    await loadLyrics(id);
  }

  it("is only kept for synced lyrics", async () => {
    await plays(1, of(1, "synced"));
    expect(captionRoom(false)).toBe(true);
    await plays(2, of(2, "plain"));
    expect(captionRoom(true)).toBe(false);
    await plays(3, null);
    expect(captionRoom(true)).toBe(false);
  });

  it("stays as it was while the next track loads", async () => {
    await plays(1, of(1, "synced"));
    // The track changed, nothing was asked for yet.
    player.currentTrackId = 2;
    for (const was of [true, false]) expect(captionRoom(was)).toBe(was);
    const answer = later();
    const loading = loadLyrics(2);
    for (const was of [true, false]) expect(captionRoom(was)).toBe(was);
    answer().resolve(null);
    await loading;
    expect(captionRoom(true)).toBe(false);
  });

  it("shows the lines of the current track only", async () => {
    const first = of(1, "synced");
    await plays(1, first);
    expect(syncedLines()).toBe(first.text.kind === "synced" ? first.text.lines : undefined);
    // Hidden window: the track changes and nobody asks for the next lyrics.
    player.currentTrackId = 2;
    expect(lyrics.found).toEqual(first);
    expect(syncedLines()).toBeNull();
    await plays(2, of(2, "plain"));
    expect(syncedLines()).toBeNull();
    await plays(3, null);
    expect(syncedLines()).toBeNull();
  });

  it("goes with the track (end of the queue, blind test) and on an error", async () => {
    await plays(1, of(1, "synced"));
    player.currentTrackId = null;
    expect(captionRoom(true)).toBe(false);
    player.currentTrackId = 2;
    mocks.lyrics.mockRejectedValueOnce("offline");
    await loadLyrics(2);
    expect(captionRoom(true)).toBe(false);
  });
});
