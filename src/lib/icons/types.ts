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
  | "star"
  | "up"
  | "volume"
  | "volumeLow"
  | "volumeMute";

/** Icons that always render solid (`fill` weight only). */
export type SolidOnlyIcon = "play" | "pause";

/** Icons available in all four theme weights (`light`, `regular`, `bold`, `duotone`). */
export type FamilyIconName = Exclude<IconName, SolidOnlyIcon>;

/** Icon family chosen per theme (#181). */
export type IconFamily = "light" | "regular" | "bold" | "duotone";

/** Phosphor SVG weight, including `fill` for active / solid states. */
export type IconWeight = IconFamily | "fill";

export type RawIconMap = Record<FamilyIconName, string>;

export interface IconLayer {
  d: string;
  tone?: boolean;
}
