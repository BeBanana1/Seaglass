import { describe, expect, it } from "vitest";
import { guestToTrack } from "../remoteTrack";

describe("guestToTrack", () => {
  it("maps GuestTrack with id 0 placeholders for missing artist/album ids", () => {
    const track = guestToTrack({
      id: 42,
      title: "Midnight",
      artists: "Artist A, Artist B",
      album: "Album X",
      cover: "https://example.com/160.jpg",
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
      coverUrl: "https://example.com/160.jpg",
      coverSmallUrl: "https://example.com/160.jpg",
      coverLargeUrl: "https://example.com/160.jpg",
      color: null,
    });
    expect(track.duration).toBe(210);
  });

  it("uses coverLarge, albumId and artistRefs when provided by the computer", () => {
    const track = guestToTrack({
      id: 42,
      title: "Midnight",
      artists: "Artist A, Artist B",
      album: "Album X",
      cover: "https://example.com/160.jpg",
      coverLarge: "https://example.com/640.jpg",
      duration: 210,
      albumId: 77,
      artistRefs: [
        { id: 10, name: "Artist A" },
        { id: 11, name: "Artist B" },
      ],
    });
    expect(track.album.id).toBe(77);
    expect(track.album.coverUrl).toBe("https://example.com/160.jpg");
    expect(track.album.coverSmallUrl).toBe("https://example.com/160.jpg");
    expect(track.album.coverLargeUrl).toBe("https://example.com/640.jpg");
    expect(track.artists).toEqual([
      { id: 10, name: "Artist A" },
      { id: 11, name: "Artist B" },
    ]);
  });
});
