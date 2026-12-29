import { describe, expect, it } from "vitest";
import { coverInSidebar } from "./sidebarCover";

const playing = {
  wanted: true,
  roomy: true,
  signedIn: true,
  blindTest: false,
  coverUrl: "https://example.org/cover.jpg",
};

describe("coverInSidebar", () => {
  it("moves the cover to the sidebar when the setting is on", () => {
    expect(coverInSidebar(playing)).toBe(true);
    expect(coverInSidebar({ ...playing, wanted: false })).toBe(false);
  });

  it("leaves it in the player bar in a low window", () => {
    expect(coverInSidebar({ ...playing, roomy: false })).toBe(false);
  });

  it("leaves it in the player bar signed out: there is no sidebar", () => {
    expect(coverInSidebar({ ...playing, signedIn: false })).toBe(false);
  });

  it("shows nothing in the sidebar during a blind test", () => {
    expect(coverInSidebar({ ...playing, blindTest: true })).toBe(false);
  });

  it("shows no empty frame when nothing plays or the album has no cover", () => {
    expect(coverInSidebar({ ...playing, coverUrl: undefined })).toBe(false);
    expect(coverInSidebar({ ...playing, coverUrl: null })).toBe(false);
  });
});
