/* Icons sourced from Phosphor Icons (`@phosphor-icons/core`), Copyright (c) 2023 Phosphor Icons,
   licensed under the MIT License. */

import { boldIcons } from "./bold";
import { fillIcons } from "./fill";
import { lightIcons } from "./light";
import { regularIcons } from "./regular";
import type {
  FamilyIconName,
  IconFamily,
  IconLayer,
  IconName,
  IconWeight,
  RawIconMap,
  SolidOnlyIcon,
} from "./types";

export type { IconFamily, IconLayer, IconName, IconWeight } from "./types";

const sets: Record<IconFamily, RawIconMap> = {
  light: lightIcons,
  regular: regularIcons,
  bold: boldIcons,
};

const SOLID_ONLY: readonly string[] = [
  "next",
  "pause",
  "play",
  "previous",
  "sparkle",
] satisfies SolidOnlyIcon[];

/** Drawn solid (`fill`) whatever the theme. */
export function isSolidOnly(name: IconName): name is SolidOnlyIcon {
  return SOLID_ONLY.includes(name);
}

const cache = new Map<string, IconLayer[]>();

/** Extracts the `<path>` layers (`d`) from a Phosphor SVG. */
export function parseIconSvg(raw: string): IconLayer[] {
  const layers: IconLayer[] = [];
  for (const match of raw.matchAll(/<path\b([^>]*)>/g)) {
    const d = /\bd="([^"]+)"/.exec(match[1])?.[1];
    if (d) layers.push({ d });
  }
  return layers;
}

/** Returns the parsed `<path>` layers for an icon in the requested Phosphor weight,
 *  falling back to `fallback` when a solid `fill` variant is not bundled. */
export function resolveIcon(
  weight: IconWeight,
  name: IconName,
  fallback: IconFamily = "regular",
): IconLayer[] {
  let effectiveWeight: IconWeight;
  let raw: string;
  if (isSolidOnly(name)) {
    effectiveWeight = "fill";
    raw = fillIcons[name]!;
  } else if (weight === "fill") {
    const filled = fillIcons[name];
    if (filled) {
      effectiveWeight = "fill";
      raw = filled;
    } else {
      effectiveWeight = fallback;
      raw = sets[fallback][name as FamilyIconName];
    }
  } else {
    effectiveWeight = weight;
    raw = sets[weight][name as FamilyIconName];
  }
  const key = `${effectiveWeight}:${name}`;
  let layers = cache.get(key);
  if (!layers) {
    layers = parseIconSvg(raw);
    cache.set(key, layers);
  }
  return layers;
}

export const ICON_NAMES = [...Object.keys(regularIcons), ...SOLID_ONLY] as IconName[];
export const ICON_WEIGHTS: IconWeight[] = ["light", "regular", "bold", "fill"];
