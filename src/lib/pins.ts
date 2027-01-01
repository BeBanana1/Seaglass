// Pins (gitea#10): label and page of each, for the sidebar and the driving mode (gitea#193), and
// what the pin button and the cards' menu do.

import { commands, type Pin, type PlaySource, type TrackEntry, type TrackId } from "./ipc";
import { platform } from "./platform.svelte";
import type { LibraryTab, Route } from "./stores/nav.svelte";
import { pushToast } from "./stores/toasts.svelte";
import { isPinned, listSort, MAX_DRIVE_TILES, togglePin } from "./stores/ui.svelte";
import {
  LIKED_DEFAULT_SORT,
  listTracks,
  PLAYLIST_DEFAULT_SORT,
  sortTracks,
  type TrackSort,
} from "./trackOrder";
import { t } from "./i18n.svelte";

/** Library tab of a pin without a page of its own (liked tracks, "Save for later"). */
export const pinTab = (pin: Pin): LibraryTab => (pin.kind === "later" ? "later" : "tracks");

export function pinRoute(pin: Pin): Route {
  switch (pin.kind) {
    case "playlist":
      return { name: "playlist", uuid: pin.uuid };
    case "album":
      return { name: "album", id: pin.id };
    case "mix":
      return { name: "mix", id: pin.id };
    case "smart":
      return { name: "smart", list: pin.list };
    case "customSmart":
      return { name: "customSmart", id: pin.id };
    default:
      return { name: "library", tab: pinTab(pin) };
  }
}

export function pinLabel(pin: Pin): string {
  switch (pin.kind) {
    case "playlist":
      return pin.title || t.format.playlist;
    case "album":
      return pin.title || t.format.album;
    case "mix":
      return pin.title || t.format.mix;
    case "later":
      return t.library.tabs.later;
    case "likedTracks":
      return t.library.likedTracks;
    case "smart":
      return t.views.smart.names[pin.list];
    case "customSmart":
      return pin.title || t.views.smart.eyebrow;
  }
}

/** "Played from" (gitea#124) of a pin. By its label: the backend drops a source without a title. */
export function pinSource(pin: Pin): PlaySource {
  const title = pinLabel(pin);
  switch (pin.kind) {
    case "playlist":
      return { kind: "playlist", uuid: pin.uuid, title };
    case "album":
      return { kind: "album", id: pin.id, title };
    case "mix":
      return { kind: "mix", id: pin.id, title };
    case "smart":
      return { kind: "smart", list: pin.list };
    case "customSmart":
      return { kind: "customSmart", id: pin.id, title };
    default:
      return { kind: pin.kind };
  }
}

/** In the order shown by the page: remembered sort of the list (gitea#93), otherwise its default. */
const sorted = (tracks: TrackEntry[], list: string, fallback: TrackSort): TrackId[] =>
  sortTracks(listTracks(tracks), listSort(list, fallback)).map((l) => l.track.id);

/** Tracks that the page's Play button of the pin would play, in the same order. */
async function pinTracks(pin: Pin): Promise<TrackId[]> {
  switch (pin.kind) {
    case "playlist": {
      const page = await commands.playlist(pin.uuid);
      return page ? sorted(page.tracks, pin.uuid, PLAYLIST_DEFAULT_SORT) : [];
    }
    case "likedTracks": {
      const list = await commands.libraryTracks();
      return list ? sorted(list.items, "likedTracks", LIKED_DEFAULT_SORT) : [];
    }
    case "album":
      return (await commands.album(pin.id)).tracks.map((track) => track.id);
    case "mix":
      return (await commands.mix(pin.id)).tracks.map((track) => track.id);
    case "later":
      return (await commands.saveForLater()).items.flatMap((item) =>
        item.kind === "track" ? [item.id] : [],
      );
    case "smart":
      return (await commands.smartList(pin.list)).map((track) => track.id);
    case "customSmart":
      return (await commands.customSmartListTracks(pin.id)).map((track) => track.id);
  }
}

/** What `switchPin` would do. Desktop: sidebar. Android: driving mode tiles (gitea#193). */
export function pinActionLabel(pin: Pin): string {
  const labels = platform.mobile ? t.drive : t.menu;
  return isPinned(pin) ? labels.unpin : labels.pin;
}

/** Pins or unpins. On Android the tiles are not on screen: a message says what happened, or that
 *  there is no room for a 9th. */
export async function switchPin(pin: Pin): Promise<void> {
  try {
    if (!platform.mobile) {
      await togglePin(pin);
      return;
    }
    const adding = !isPinned(pin);
    const change = await togglePin(pin, MAX_DRIVE_TILES);
    // Second tap of two quick ones: the first one says it.
    if (change === "unchanged") return;
    if (change === "full") {
      pushToast({ level: "error", message: t.drive.full(MAX_DRIVE_TILES) });
      return;
    }
    const label = pinLabel(pin);
    pushToast({
      level: "info",
      message: adding ? t.drive.pinned(label) : t.drive.unpinned(label),
    });
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}

/** Driving mode (gitea#193): plays the whole pinned source, like Play (or Shuffle) on its page. */
export async function playPin(pin: Pin, shuffle: boolean): Promise<void> {
  const ids = await pinTracks(pin);
  if (ids.length === 0) throw new Error(t.views.mix.empty);
  await commands.playTracks(ids, 0, shuffle, pinSource(pin));
}
