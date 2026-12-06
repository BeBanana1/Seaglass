/* Icons sourced from Phosphor Icons (`@phosphor-icons/core`), Copyright (c) 2023 Phosphor Icons,
   licensed under the MIT License. */

import { boldIcons } from "./bold";
import { duotoneIcons } from "./duotone";
import { fillIcons } from "./fill";
import { lightIcons } from "./light";
import { regularIcons } from "./regular";
import type { IconFamily, IconLayer, IconName, IconWeight, RawIconMap } from "./types";

export type { IconFamily, IconLayer, IconName, IconWeight } from "./types";

const sets: Record<IconFamily, RawIconMap> = {
  light: lightIcons,
  regular: regularIcons,
  bold: boldIcons,
  duotone: duotoneIcons,
};

const cache = new Map<string, IconLayer[]>();

/** Extracts `<path>` layers (`d` and optional duotone `opacity="0.2"`) from a Phosphor SVG. */
export function parseIconSvg(raw: string): IconLayer[] {
  const layers: IconLayer[] = [];
  for (const match of raw.matchAll(/<path\b([^>]*)>/g)) {
    const attrs = match[1];
    const d = /\bd="([^"]+)"/.exec(attrs)?.[1];
    if (!d) continue;
    const tone = /\bopacity="0\.2"/.test(attrs);
    layers.push(tone ? { d, tone: true } : { d });
  }
  return layers;
}

/** Returns the parsed `<path>` layers for an icon in the requested Phosphor weight. */
export function resolveIcon(weight: IconWeight, name: IconName): IconLayer[] {
  const key = `${weight}:${name}`;
  let layers = cache.get(key);
  if (!layers) {
    const raw = weight === "fill" ? (fillIcons[name] ?? regularIcons[name]) : sets[weight][name];
    layers = parseIconSvg(raw);
    cache.set(key, layers);
  }
  return layers;
}

export const ICON_NAMES = Object.keys(regularIcons) as IconName[];
export const ICON_WEIGHTS: IconWeight[] = ["light", "regular", "bold", "duotone", "fill"];
