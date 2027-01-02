/** Icon names shared across the UI (`Icon.svelte`). */
export type IconName =
  | "add"
  | "album"
  | "artist"
  | "back"
  | "block"
  | "bookmark"
  | "car"
  | "check"
  | "chevronRight"
  | "close"
  | "devices"
  | "down"
  | "edit"
  | "external"
  | "eye"
  | "eyeOff"
  | "feed"
  | "folder"
  | "fullscreen"
  | "fullscreenExit"
  | "game"
  | "grip"
  | "heart"
  | "history"
  | "home"
  | "image"
  | "info"
  | "jam"
  | "library"
  | "link"
  | "lyrics"
  | "miniPlayer"
  | "monitor"
  | "moon"
  | "more"
  | "next"
  | "pause"
  | "pin"
  | "play"
  | "playlistAdd"
  | "playNext"
  | "previous"
  | "queue"
  | "quiz"
  | "radio"
  | "remove"
  | "repeat"
  | "search"
  | "settings"
  | "shuffle"
  | "sort"
  | "sparkle"
  | "star"
  | "sun"
  | "up"
  | "volume"
  | "volumeLow"
  | "volumeMute";

/** Icons that always render solid (`fill` weight only). */
export type SolidOnlyIcon = "next" | "pause" | "play" | "previous";

/** Icons available in all three theme weights (`light`, `regular`, `bold`). */
export type FamilyIconName = Exclude<IconName, SolidOnlyIcon>;

/** Icon family chosen per theme (#181). */
export type IconFamily = "light" | "regular" | "bold";

/** Phosphor SVG weight, including `fill` for active / solid states. */
export type IconWeight = IconFamily | "fill";

export type RawIconMap = Record<FamilyIconName, string>;

export interface IconLayer {
  d: string;
}
