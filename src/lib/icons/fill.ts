import type { RawIconMap } from "./types";

// Only the icons rendered in a solid `filled` state are bundled in `fill` weight (#181).
import bookmark from "@phosphor-icons/core/assets/fill/bookmark-simple-fill.svg?raw";
import feed from "@phosphor-icons/core/assets/fill/bell-fill.svg?raw";
import heart from "@phosphor-icons/core/assets/fill/heart-fill.svg?raw";
import home from "@phosphor-icons/core/assets/fill/house-fill.svg?raw";
import library from "@phosphor-icons/core/assets/fill/books-fill.svg?raw";
import moon from "@phosphor-icons/core/assets/fill/moon-fill.svg?raw";
import next from "@phosphor-icons/core/assets/fill/skip-forward-fill.svg?raw";
import pause from "@phosphor-icons/core/assets/fill/pause-fill.svg?raw";
import pin from "@phosphor-icons/core/assets/fill/push-pin-fill.svg?raw";
import play from "@phosphor-icons/core/assets/fill/play-fill.svg?raw";
import previous from "@phosphor-icons/core/assets/fill/skip-back-fill.svg?raw";
import search from "@phosphor-icons/core/assets/fill/magnifying-glass-fill.svg?raw";
import sparkle from "@phosphor-icons/core/assets/fill/sparkle-fill.svg?raw";
import star from "@phosphor-icons/core/assets/fill/star-fill.svg?raw";

export const fillIcons: Partial<Record<import("./types").IconName, string>> = {
  bookmark,
  feed,
  heart,
  home,
  library,
  moon,
  next,
  pause,
  pin,
  play,
  previous,
  search,
  sparkle,
  star,
};
