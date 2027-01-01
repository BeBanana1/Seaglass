// Settings: page, language, appearance and accent color. The theme catalog and the other
// tabs' strings are in `settings/`, spread here so that `t.settings.*` stays flat.

import * as app from "./settings/app";
import * as playback from "./settings/playback";
import * as themes from "./settings/themes";

export const fr = {
  title: "Réglages",
  sections: {
    appearance: "Apparence",
    playback: "Lecture",
    connections: "Connexions",
    system: "Système",
    data: "Données",
    about: "À propos",
  },

  language: "Langue",
  languageHint: "Langue de l'interface et des contenus proposés par le service (accueil, mixes).",
  languages: { system: "Système", fr: "Français", en: "English" },

  zoom: "Taille de l'interface",
  zoomHint:
    "Agrandit ou réduit tout l'affichage. Raccourcis : Ctrl + « + », Ctrl + « - », Ctrl + 0.",
  motion: "Animations",
  motionHint:
    "Fonds animés, fondus et transitions. « Système » suit le réglage « réduire les " +
    "animations » de l'appareil.",
  motions: { system: "Système", reduced: "Réduites", full: "Complètes" },
  nextTrack: "Titre suivant dans la barre de lecture",
  nextTrackHint:
    "Sous le titre en cours, ou à côté avec sa pochette dans une grande fenêtre. Masqué si la " +
    "fenêtre est trop étroite. Un clic dessus ouvre la file d'attente.",
  sidebarCover: "Pochette dans la barre latérale",
  sidebarCoverHint:
    "La pochette du titre en cours, en grand en bas de la barre latérale plutôt que dans la barre " +
    "de lecture. Elle y revient si la fenêtre n'est pas assez haute.",
  lyricsCaption: "Paroles au-dessus de la barre de lecture",
  lyricsCaptionHint:
    "La ligne en cours, comme un sous-titre, sur toutes les pages. Seulement pour les titres dont " +
    "les paroles sont synchronisées. Un clic dessus ouvre les paroles en entier.",
  barSignalPath: "Chaîne audio dans la barre de lecture",
  barSignalPathHint:
    "« Détaillée » montre la source, le décodage et la sortie. « Compacte » ne montre que le " +
    "format. « Celle du thème » : détaillée dans Studio, compacte dans les autres. Toujours " +
    "compacte si la fenêtre est trop étroite.",
  barSignalPaths: { theme: "Celle du thème", detailed: "Détaillée", compact: "Compacte" },
  eggs: "Clins d'œil",
  eggsHint: "Petites surprises discrètes selon la date ou certaines recherches. Jamais de son.",
  theme: "Thème",
  themeHint: "Le thème s'applique tout de suite et reste enregistré.",
  themeVariant: "Variante",
  themeSchemes: { light: "Clair", dark: "Sombre" },
  themeFavoriteAdd: "Ajouter aux favoris",
  themeFavoriteRemove: "Retirer des favoris",
  themeGallery: "Tous les thèmes",
  themeFilter: "Afficher",
  themeFilters: { all: "Tous", favorites: "Favoris", light: "Clairs", dark: "Sombres" },
  themeNoFavorites: "Aucun favori pour l'instant : l'étoile du thème actuel l'ajoute ici.",

  themes: themes.fr,

  accent: "Couleur d'accent",
  accentHint:
    "Boutons, éléments actifs et titres mis en avant. Par défaut, chaque thème a la sienne " +
    "(accordée à l'album pour Verre de mer, Atelier et Surréalisme). Le choix vaut pour le thème actuel : " +
    "chaque thème garde sa couleur.",
  accentTheme: "Celle du thème",
  accentOther: "Autre couleur",
  accentOtherShort: "Autre…",
  /** Names of `ACCENT_PRESETS`, in the same order: read by a screen reader instead of the hex
   *  code (#113). */
  accentNames: [
    "Citron vert",
    "Menthe",
    "Bleu ciel",
    "Pervenche",
    "Lavande",
    "Rose",
    "Orange",
    "Ambre",
  ],

  ...playback.fr,
  ...app.fr,
};

export const en: typeof fr = {
  title: "Settings",
  sections: {
    appearance: "Appearance",
    playback: "Playback",
    connections: "Connections",
    system: "System",
    data: "Data",
    about: "About",
  },

  language: "Language",
  languageHint:
    "Language of the interface and of the content suggested by the service (home, mixes).",
  languages: { system: "System", fr: "Français", en: "English" },

  zoom: "Interface size",
  zoomHint: 'Enlarges or shrinks the whole display. Shortcuts: Ctrl + "+", Ctrl + "-", Ctrl + 0.',
  motion: "Animations",
  motionHint:
    'Animated backdrops, fades and transitions. "System" follows the device\'s ' +
    '"reduce motion" setting.',
  motions: { system: "System", reduced: "Reduced", full: "Full" },
  nextTrack: "Next track in the player bar",
  nextTrackHint:
    "Under the current track, or next to it with its cover in a large window. Hidden when the " +
    "window is too narrow. A click on it opens the queue.",
  sidebarCover: "Cover in the sidebar",
  sidebarCoverHint:
    "The cover of the current track, larger, at the bottom of the sidebar instead of in the " +
    "player bar. It goes back there when the window is not tall enough.",
  lyricsCaption: "Lyrics above the player bar",
  lyricsCaptionHint:
    "The current line, like a subtitle, on every page. Only for tracks with synced lyrics. A click " +
    "on it opens the full lyrics.",
  barSignalPath: "Signal path in the player bar",
  barSignalPathHint:
    '"Detailed" shows the source, the decoding and the output. "Compact" only shows the format. ' +
    '"The theme\'s own": detailed in Studio, compact in the others. Always compact when the ' +
    "window is too narrow.",
  barSignalPaths: { theme: "The theme's own", detailed: "Detailed", compact: "Compact" },
  eggs: "Easter eggs",
  eggsHint: "Small, discreet surprises on certain dates or searches. Never any sound.",
  theme: "Theme",
  themeHint: "The theme applies right away and is saved.",
  themeVariant: "Variant",
  themeSchemes: { light: "Light", dark: "Dark" },
  themeFavoriteAdd: "Add to favorites",
  themeFavoriteRemove: "Remove from favorites",
  themeGallery: "All themes",
  themeFilter: "Show",
  themeFilters: { all: "All", favorites: "Favorites", light: "Light", dark: "Dark" },
  themeNoFavorites: "No favorites yet: the star on the current theme adds it here.",

  themes: themes.en,

  accent: "Accent color",
  accentHint:
    "Buttons, active items and highlighted titles. By default, each theme has its own " +
    "(matched to the album for Seaglass, Atelier and Surrealism). The choice applies to the current theme: " +
    "each theme keeps its own color.",
  accentTheme: "Theme default",
  accentOther: "Other color",
  accentOtherShort: "Other…",
  accentNames: ["Lime", "Mint", "Sky blue", "Periwinkle", "Lavender", "Pink", "Orange", "Amber"],

  ...playback.en,
  ...app.en,
};
