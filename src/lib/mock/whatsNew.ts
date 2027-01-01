// What's new after an update (#515) in the mock backend: the highlights waiting in
// `changes/highlights/`, as the next version will show them; without any, those of the last one.
// `?whatsnew`: not seen yet, the dialog opens by itself.

import { params, previewPlatform, type Handlers } from "./core";
import { effectiveLanguage, ui } from "./settings";
import type { Highlight, Theme } from "../ipc";

interface Text {
  title: string;
  text: string;
  button?: string;
}

/** A file of `changes/highlights/` (`Entry` in `whats_new.rs`). */
interface Entry {
  platforms?: string[];
  icon?: string;
  theme?: Theme;
  action?: string;
  fr: Text;
  en: Text;
}

const pending = Object.values(
  import.meta.glob<Entry>("../../../changes/highlights/*.json", { eager: true, import: "default" }),
);
const released = Object.values(
  import.meta.glob<{ version: string; highlights: Entry[] }[]>(
    "../../../src-tauri/highlights.json",
    { eager: true, import: "default" },
  ),
).flat();

function shown(entries: Entry[]): Highlight[] {
  const platform = previewPlatform();
  const lang = effectiveLanguage(ui.language);
  return entries
    .filter(
      ({ platforms }) =>
        !platforms ||
        platforms.includes(platform === "desktop" ? "windows" : platform) ||
        (platform !== "android" && platforms.includes("desktop")),
    )
    .map((entry) => ({
      title: entry[lang].title,
      text: entry[lang].text,
      icon: entry.icon ?? null,
      theme: entry.theme ?? null,
      action: entry.action ?? null,
      button: entry[lang].button ?? null,
    }));
}

let seen = !params.has("whatsnew");

export const whatsNewHandlers: Handlers = {
  whats_new: () => {
    const versions = [pending, ...released.map((r) => r.highlights)];
    const latest = versions.map(shown).find((list) => list.length > 0) ?? [];
    return { unseen: seen ? [] : latest, latest };
  },
  mark_whats_new_seen: () => {
    seen = true;
  },
};
