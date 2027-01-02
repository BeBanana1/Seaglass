// What macOS says differently (#371): its keys, its Dock and menu bar, no word of Windows. Laid over
// the shared strings by `i18n.svelte.ts`, so that components read `t` without asking for the
// system. `mac.test.ts` fails when a shared string names a key or a place macOS does not have.

import type { Dict } from "../i18n.svelte";

/** Part of a dictionary, at any depth. */
export type Overrides<T> = {
  [K in keyof T]?: T[K] extends (...args: never[]) => unknown
    ? T[K]
    : T[K] extends object
      ? Overrides<T[K]>
      : T[K];
};

export const fr: Overrides<Dict> = {
  common: {
    backHint: "Retour (⌘←)",
    settingsHint: "Réglages (⌘,)",
  },
  player: {
    volumeHint: (level: string) => `Volume : ${level} (molette, ⌘↑ / ⌘↓)`,
    miniPlayer: "Mini-lecteur (⇧⌘M)",
    reorderHint: "Glisser pour réorganiser, ou ⌥↑ / ⌥↓",
  },
  settings: {
    autostartHint:
      "Seaglass démarre alors sans fenêtre, avec son icône dans la barre des menus. Peut aussi être changé dans Réglages Système › Général.",
    closeActionHint:
      "Ce que fait le bouton de fermeture (⌘W). Un clic sur l'icône du Dock affiche de nouveau la fenêtre.",
    closeActions: { tray: "Continuer en arrière-plan" },
    closeActionNotes: { tray: "La musique continue ; ⌘Q quitte l'app." },
    shortcutNeedsModifier: "Ajoutez ⌃, ⌥ ou ⌘.",
    zoomHint: "Agrandit ou réduit tout l'affichage. Raccourcis : ⌘+, ⌘- et ⌘0.",
    deviceProfilesHint:
      "Volume, normalisation et mode exclusif sont retenus pour chaque périphérique (DAC, " +
      "casque, enceintes) et reviennent quand il redevient la sortie, y compris en sortie par " +
      "défaut quand macOS en change.",
    exclusiveHint:
      "Seaglass réserve ce périphérique et le règle sur la fréquence du titre, sans passer par " +
      "le mixeur de macOS : le flux arrive intact si le périphérique accepte son format. Pendant " +
      "ce temps, macOS envoie le son des autres applications vers une autre sortie, et la " +
      "normalisation est suspendue.",
    updatesManual:
      "Seaglass ne peut pas se mettre à jour depuis cet emplacement : placez l'app dans le dossier Applications, puis ouvrez-la de là.",
  },
  views: {
    playlistEdit: { reorderHint: "Glisser, ou ⌥↑ / ⌥↓, pour réordonner" },
    nowPlaying: {
      fullscreen: "Plein écran (⌃⌘F)",
      exitFullscreen: "Quitter le plein écran (⌃⌘F)",
    },
  },
  jam: {
    firewall:
      "Si le coupe-feu de macOS est activé, il demande d'accepter les connexions entrantes de Seaglass : autorisez-les.",
  },
  remote: {
    firewall:
      "Si le coupe-feu de macOS est activé, il demande d'accepter les connexions entrantes de Seaglass : autorisez-les.",
  },
};

export const en: Overrides<Dict> = {
  common: {
    backHint: "Back (⌘←)",
    settingsHint: "Settings (⌘,)",
  },
  player: {
    volumeHint: (level: string) => `Volume: ${level} (mouse wheel, ⌘↑ / ⌘↓)`,
    miniPlayer: "Mini player (⇧⌘M)",
    reorderHint: "Drag to reorder, or ⌥↑ / ⌥↓",
  },
  settings: {
    autostartHint:
      "Seaglass then starts without a window, with its icon in the menu bar. Can also be changed in System Settings › General.",
    closeActionHint:
      "What the close button does (⌘W). A click on the Dock icon shows the window again.",
    closeActions: { tray: "Keep running in the background" },
    closeActionNotes: { tray: "The music keeps playing; ⌘Q quits the app." },
    shortcutNeedsModifier: "Add ⌃, ⌥ or ⌘.",
    zoomHint: "Enlarges or shrinks the whole display. Shortcuts: ⌘+, ⌘- and ⌘0.",
    deviceProfilesHint:
      "Volume, normalization and exclusive mode are remembered for each device (DAC, " +
      "headphones, speakers) and come back when it is the output again, including on the " +
      "default output when macOS switches it.",
    exclusiveHint:
      "Seaglass reserves this device and sets it to the rate of the track, bypassing the macOS " +
      "mixer: the stream arrives untouched if the device accepts its format. Meanwhile, macOS " +
      "sends the sound of other apps to another output, and normalization is suspended.",
    updatesManual:
      "Seaglass cannot update itself from this place: put the app in the Applications folder, then open it from there.",
  },
  views: {
    playlistEdit: { reorderHint: "Drag, or ⌥↑ / ⌥↓, to reorder" },
    nowPlaying: {
      fullscreen: "Full screen (⌃⌘F)",
      exitFullscreen: "Exit full screen (⌃⌘F)",
    },
  },
  jam: {
    firewall:
      "If the macOS firewall is on, it asks to accept incoming connections to Seaglass: allow them.",
  },
  remote: {
    firewall:
      "If the macOS firewall is on, it asks to accept incoming connections to Seaglass: allow them.",
  },
};

/** `base` with `over` on top, at any depth. */
export function overlay<T extends object>(base: T, over: Overrides<T> | undefined): T {
  if (!over) return base;
  const out = { ...base } as Record<string, unknown>;
  for (const [key, value] of Object.entries(over)) {
    const under = out[key];
    out[key] =
      value && typeof value === "object" && under && typeof under === "object"
        ? overlay(under, value as Overrides<typeof under>)
        : value;
  }
  return out as T;
}
