import type { RawIconMap } from "./types";

// Only the icons rendered in a solid `filled` state are bundled in `fill` weight (#181).
import bookmark from "@phosphor-icons/core/assets/fill/bookmark-simple-fill.svg?raw";
import feed from "@phosphor-icons/core/assets/fill/bell-fill.svg?raw";
import heart from "@phosphor-icons/core/assets/fill/heart-fill.svg?raw";
import home from "@phosphor-icons/core/assets/fill/house-fill.svg?raw";
import library from "@phosphor-icons/core/assets/fill/books-fill.svg?raw";
import pause from "@phosphor-icons/core/assets/fill/pause-fill.svg?raw";
import play from "@phosphor-icons/core/assets/fill/play-fill.svg?raw";
import search from "@phosphor-icons/core/assets/fill/magnifying-glass-fill.svg?raw";
import star from "@phosphor-icons/core/assets/fill/star-fill.svg?raw";

export const fillIcons: Partial<RawIconMap> = {
  bookmark,
  feed,
  heart,
  home,
  library,
  pause,
  play,
  search,
  star,
};
