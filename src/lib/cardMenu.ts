// Entries of a card's context menu (album, artist, playlist, mix), gitea#81.

import type { LikeTarget, MediaItem, Pin } from "./ipc";
import { pinActionLabel, switchPin } from "./pins";
import { isFavorite, toggleFavorite } from "./stores/likes.svelte";
import { isSavedForLater, toggleLater } from "./stores/later.svelte";
import { library } from "./stores/library.svelte";
import { openFolderPicker } from "./stores/folders.svelte";
import { go, type Route } from "./stores/nav.svelte";
import type { MenuEntry } from "./stores/menu.svelte";
import { pushToast } from "./stores/toasts.svelte";
import { isPinned } from "./stores/ui.svelte";
import { t } from "./i18n.svelte";

export function cardRoute(item: MediaItem): Route {
  switch (item.kind) {
    case "album":
      return { name: "album", id: item.id };
    case "artist":
      return { name: "artist", id: item.id };
    case "mix":
      return { name: "mix", id: item.id };
    case "playlist":
      return { name: "playlist", uuid: item.uuid };
  }
}

/** Public link, to share. */
export function cardLink(item: MediaItem): string {
  const id = item.kind === "playlist" ? item.uuid : item.id;
  return `https://tidal.com/browse/${item.kind}/${id}`;
}

/** Can be favorited, except for your own playlists. */
export function cardTarget(item: MediaItem): LikeTarget | null {
  switch (item.kind) {
    case "album":
      return { kind: "album", id: item.id };
    case "artist":
      return { kind: "artist", id: item.id };
    case "playlist":
      return item.mine ? null : { kind: "playlist", uuid: item.uuid };
    case "mix":
      return { kind: "mix", id: item.id };
  }
}

function laterTarget(item: MediaItem): LikeTarget | null {
  switch (item.kind) {
    case "album":
      return { kind: "album", id: item.id };
    case "artist":
      return { kind: "artist", id: item.id };
    case "playlist":
      return { kind: "playlist", uuid: item.uuid };
    case "mix":
      return null;
  }
}

/** Everything but an artist, whose page is not a list to play. */
export function cardPin(item: MediaItem): Pin | null {
  switch (item.kind) {
    case "album":
      return { kind: "album", id: item.id, title: item.title };
    case "mix":
      return { kind: "mix", id: item.id, title: item.title };
    case "playlist":
      return { kind: "playlist", uuid: item.uuid, title: item.title };
    case "artist":
      return null;
  }
}

async function copyLink(item: MediaItem) {
  try {
    await navigator.clipboard.writeText(cardLink(item));
    pushToast({ level: "info", message: t.common.linkCopied });
  } catch (e) {
    pushToast({ level: "error", message: String(e) });
  }
}

/** `open`: how "Open" shows the page, in place of the current one for a row of the sidebar (#469). */
export function cardMenu(item: MediaItem, open: (route: Route) => void = go): MenuEntry[] {
  const m = t.menu;
  const entries: MenuEntry[] = [
    {
      label: m.open,
      icon: item.kind === "artist" ? "artist" : "album",
      action: () => open(cardRoute(item)),
    },
  ];

  const target = cardTarget(item);
  if (target) {
    const liked = isFavorite(target);
    const label =
      target.kind === "artist"
        ? liked
          ? m.unfollow
          : m.follow
        : liked
          ? m.removeFromLibrary
          : m.addToLibrary;
    entries.push({
      label,
      icon: "heart",
      filled: liked,
      action: () => toggleFavorite(target),
    });
  }

  // "Save for later" (gitea#196): albums, artists and playlists, yours included; not mixes.
  const later = laterTarget(item);
  if (later) {
    const saved = isSavedForLater(later);
    entries.push({
      label: saved ? m.removeFromLater : m.saveForLater,
      icon: "bookmark",
      filled: saved,
      action: () => toggleLater(later),
    });
  }

  // Sidebar, or driving mode tiles on Android (#505).
  const pin = cardPin(item);
  if (pin) {
    entries.push({
      label: pinActionLabel(pin),
      icon: "pin",
      filled: isPinned(pin),
      action: () => switchPin(pin),
    });
  }

  // Folders (gitea#331): only a playlist of the library (your own or a followed one).
  if (item.kind === "playlist" && library.playlists.items?.some((p) => p.uuid === item.uuid)) {
    entries.push({
      label: m.moveToFolder,
      icon: "folder",
      action: () => openFolderPicker({ uuids: [item.uuid], label: item.title }),
    });
  }

  if (item.kind === "album") {
    entries.push("separator");
    for (const artist of item.artists) {
      entries.push({
        label: item.artists.length > 1 ? m.goTo(artist.name) : m.goToArtist,
        icon: "artist",
        action: () => go({ name: "artist", id: artist.id }),
      });
    }
  } else if (item.kind === "artist") {
    entries.push("separator", {
      label: m.artistRadio,
      icon: "radio",
      action: () => go({ name: "radio", seed: "artist", id: item.id }),
    });
  }

  entries.push("separator", { label: m.copyLink, icon: "link", action: () => copyLink(item) });
  return entries;
}
