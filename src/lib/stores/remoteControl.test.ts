import { describe, expect, it } from "vitest";
import { guestToTrack, largeCoverUrl } from "../remoteTrack";

describe("largeCoverUrl", () => {
  it("upgrades TIDAL 160x160 covers to 640x640", () => {
    expect(largeCoverUrl("https://resources.tidal.com/images/a/b/c/160x160.jpg")).toBe(
      "https://resources.tidal.com/images/a/b/c/640x640.jpg",
    );
  });

  it("leaves null and non-160 URLs unchanged", () => {
    expect(largeCoverUrl(null)).toBeNull();
    expect(largeCoverUrl("https://example.com/cover.png")).toBe("https://example.com/cover.png");
  });
});

describe("guestToTrack", () => {
  it("maps GuestTrack with id 0 placeholders for missing artist/album ids", () => {
    const track = guestToTrack({
      id: 42,
      title: "Midnight",
      artists: "Artist A, Artist B",
      album: "Album X",
      cover: "https://resources.tidal.com/images/1/2/160x160.jpg",
      duration: 210,
      by: null,
      batch: null,
    });
    expect(track.id).toBe(42);
    expect(track.title).toBe("Midnight");
    expect(track.artists).toEqual([{ id: 0, name: "Artist A, Artist B" }]);
    expect(track.album).toEqual({
      id: 0,
      title: "Album X",
      coverUrl: "https://resources.tidal.com/images/1/2/160x160.jpg",
      coverSmallUrl: "https://resources.tidal.com/images/1/2/160x160.jpg",
      coverLargeUrl: "https://resources.tidal.com/images/1/2/640x640.jpg",
      color: null,
    });
    expect(track.duration).toBe(210);
  });

  it("uses albumId and artistRefs when provided by the computer", () => {
    const track = guestToTrack({
      id: 42,
      title: "Midnight",
      artists: "Artist A, Artist B",
      album: "Album X",
      cover: "https://resources.tidal.com/images/1/2/160x160.jpg",
      duration: 210,
      albumId: 77,
      artistRefs: [
        { id: 10, name: "Artist A" },
        { id: 11, name: "Artist B" },
      ],
    });
    expect(track.album.id).toBe(77);
    expect(track.artists).toEqual([
      { id: 10, name: "Artist A" },
      { id: 11, name: "Artist B" },
    ]);
  });
});
