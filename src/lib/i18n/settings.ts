// Settings: page, language, display, theme page and accent color. The theme catalog and the other
// tabs' strings are in `settings/`, spread here so that `t.settings.*` stays flat.

import * as app from "./settings/app";
import * as playback from "./settings/playback";
import * as themes from "./settings/themes";

export const fr = {
  title: "Réglages",
  sections: {
    themes: "Thèmes",
    display: "Affichage",
    playback: "Lecture",
    connections: "Connexions",
    system: "Système",
    data: "Données",
    about: "À propos",
  },

  language: "Langue",
  languageHint: "Langue de l'interface et des contenus proposés par le service (accueil, mixes).",
  languages: { system: "Système", fr: "Français", en: "English" },

  displayHint: "Ces réglages valent pour toute l'app, quel que soit le thème.",

  zoom: "Taille de l'interface",
  zoomHint:
    "Agrandit ou réduit tout l'affichage. Raccourcis : Ctrl + « + », Ctrl + « - », Ctrl + 0.",
  comfort: "Confort",
  comfortHint: "Selon votre vue et votre écran. Le thème ne change pas.",
  comfortHintMobile: "Selon votre vue. Le thème ne change pas.",
  trackRows: "Lignes des listes de titres",
  trackRowsChoices: { normal: "Normales", compact: "Compactes" },
  lyricsSize: "Taille des paroles dans « En lecture »",
  lyricsSizes: { small: "Petite", normal: "Normale", large: "Grande" },
  barButtons: "Boutons de la barre de lecture",
  barButtonsHint:
    "Un bouton masqué reste accessible par la palette de commandes. Un minuteur en cours " +
    "s'affiche toujours.",
  barButtonNames: {
    suggestions: "Suggestions",
    sleepTimer: "Minuteur de mise en veille",
    miniPlayer: "Mini-lecteur",
  },
  motion: "Animations",
  motionHint:
    "Fonds animés, fondus et transitions. « Système » suit le réglage « réduire les " +
    "animations » de l'appareil.",
  motions: { system: "Système", reduced: "Réduites", full: "Complètes" },
  nextTrack: "Titre suivant dans la barre",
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
  barSignalPath: "Chaîne audio dans la barre",
  barSignalPaths: { theme: "Du thème", detailed: "Détaillée", compact: "Compacte" },
  barSignalPathHints: {
    theme: "Détaillée dans Studio, compacte dans les autres thèmes.",
    detailed:
      "La source, le décodage et la sortie. Reste compacte tant que la fenêtre est trop étroite.",
    compact: "Le format seulement.",
  },
  eggs: "Clins d'œil",
  eggsHint: "Petites surprises discrètes selon la date ou certaines recherches. Jamais de son.",
  themeMode: "Mode",
  themeModes: { light: "Clair", dark: "Sombre", system: "Système" },
  themeModeSystemHint: "Passe du clair au sombre avec l'appareil, si le thème a les deux.",
  themeFavorites: "Favoris",
  themeGroups: { light: "En clair", dark: "En sombre" },
  themeOnly: { light: "Clairs seulement", dark: "Sombres seulement" },
  themeCurrent: "Thème actuel",
  themeFavoriteAdd: "Ajouter aux favoris",
  themeFavoriteRemove: "Retirer des favoris",
  themeGallery: "Tous les thèmes",
  themeNoFavorites: "Aucun favori pour l'instant : l'étoile du thème actuel l'ajoute ici.",
  themeApplyAll: "Appliquer à tous les thèmes",
  themeApplyAllHint:
    "Le style des commandes, les icônes, le fond d'« En lecture », la forme de la pochette, la chaîne " +
    "audio, le titre suivant et la pochette. La couleur d'accent reste celle de chaque thème.",
  themeApplyAllHintMobile:
    "Le style des commandes, les icônes, le fond d'« En lecture » et la forme de la pochette. La couleur " +
    "d'accent reste celle de chaque thème.",
  themeAppliedToAll: "Choix de ce thème appliqués à tous les autres",
  themeReset: "Réinitialiser ce thème",
  themeResetHint:
    "Le style des commandes, les icônes, le fond d'« En lecture », la forme de la pochette, la chaîne " +
    "audio, le titre suivant et la pochette. La couleur d'accent et les autres thèmes ne changent pas.",
  themeResetHintMobile:
    "Le style des commandes, les icônes, le fond d'« En lecture » et la forme de la pochette. La couleur " +
    "d'accent et les autres thèmes ne changent pas.",
  themeResetDone: "Thème réinitialisé",

  customize: "Personnaliser",
  controls: "Lecture et barres",
  controlsHint:
    "Le bouton lecture, la progression et le volume, dans la barre et dans « En lecture ».",
  controlStyles: {
    theme: "Thème",
    thin: "Fin",
    thick: "Épais",
    segments: "Tirets",
    handle: "Curseur",
    wave: "Onde",
    console: "Console",
    dots: "Points",
  },
  icons: "Icônes",
  iconStyles: { theme: "Thème", light: "Fines", regular: "Normales", bold: "Grasses" },
  npBackground: "Fond d'« En lecture »",
  npBackgrounds: { theme: "Thème", cover: "Pochette floutée", plain: "Uni" },
  coverShape: "Forme de la pochette",
  coverShapes: { theme: "Thème", square: "Carré", round: "Rond", vinyl: "Vinyle" },

  themes: themes.fr,

  accent: "Couleur d'accent",
  accentHint:
    "Boutons, éléments actifs et titres mis en avant. Chaque thème garde la sienne, en clair comme en sombre.",
  accentTheme: "Celle du thème",
  accentCover: "Pochette",
  accentCoverHint:
    "Suit la pochette du titre en cours. Sans titre, ou si elle est noire, blanche ou grise : celle du thème.",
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
    themes: "Themes",
    display: "Display",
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

  displayHint: "These settings apply to the whole app, whatever the theme.",

  zoom: "Interface size",
  zoomHint: 'Enlarges or shrinks the whole display. Shortcuts: Ctrl + "+", Ctrl + "-", Ctrl + 0.',
  comfort: "Comfort",
  comfortHint: "To suit your eyes and your screen. The theme does not change.",
  comfortHintMobile: "To suit your eyes. The theme does not change.",
  trackRows: "Rows of the track lists",
  trackRowsChoices: { normal: "Normal", compact: "Compact" },
  lyricsSize: 'Size of the lyrics in "Now playing"',
  lyricsSizes: { small: "Small", normal: "Normal", large: "Large" },
  barButtons: "Buttons of the player bar",
  barButtonsHint:
    "A hidden button can still be reached from the command palette. A running sleep " +
    "timer always shows.",
  barButtonNames: {
    suggestions: "Suggestions",
    sleepTimer: "Sleep timer",
    miniPlayer: "Mini player",
  },
  motion: "Animations",
  motionHint:
    'Animated backdrops, fades and transitions. "System" follows the device\'s ' +
    '"reduce motion" setting.',
  motions: { system: "System", reduced: "Reduced", full: "Full" },
  nextTrack: "Next track in the bar",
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
  barSignalPath: "Signal path in the bar",
  barSignalPaths: { theme: "Default", detailed: "Detailed", compact: "Compact" },
  barSignalPathHints: {
    theme: "Detailed in Studio, compact in the other themes.",
    detailed:
      "The source, the decoding and the output. Stays compact while the window is too narrow.",
    compact: "Only the format.",
  },
  eggs: "Easter eggs",
  eggsHint: "Small, discreet surprises on certain dates or searches. Never any sound.",
  themeMode: "Mode",
  themeModes: { light: "Light", dark: "Dark", system: "System" },
  themeModeSystemHint: "Switches between light and dark with the device, if the theme has both.",
  themeFavorites: "Favorites",
  themeGroups: { light: "In light", dark: "In dark" },
  themeOnly: { light: "Light only", dark: "Dark only" },
  themeCurrent: "Current theme",
  themeFavoriteAdd: "Add to favorites",
  themeFavoriteRemove: "Remove from favorites",
  themeGallery: "All themes",
  themeNoFavorites: "No favorites yet: the star on the current theme adds it here.",
  themeApplyAll: "Apply to all themes",
  themeApplyAllHint:
    'The style of the controls, the icons, the background of "Now playing", the shape of the cover, the ' +
    "signal path, the next track and the cover. Each theme keeps its own accent color.",
  themeApplyAllHintMobile:
    'The style of the controls, the icons, the background of "Now playing" and the shape of the cover. ' +
    "Each theme keeps its own accent color.",
  themeAppliedToAll: "This theme's choices applied to all the others",
  themeReset: "Reset this theme",
  themeResetHint:
    'The style of the controls, the icons, the background of "Now playing", the shape of the cover, the ' +
    "signal path, the next track and the cover. The accent color and the other themes do not change.",
  themeResetHintMobile:
    'The style of the controls, the icons, the background of "Now playing" and the shape of the cover. ' +
    "The accent color and the other themes do not change.",
  themeResetDone: "Theme reset",

  customize: "Customize",
  controls: "Play button and sliders",
  controlsHint:
    'The play button, the progress bar and the volume, in the player bar and in "Now playing".',
  controlStyles: {
    theme: "Theme",
    thin: "Thin",
    thick: "Thick",
    segments: "Dashes",
    handle: "Handle",
    wave: "Wave",
    console: "Console",
    dots: "Dots",
  },
  icons: "Icons",
  iconStyles: { theme: "Theme", light: "Light", regular: "Regular", bold: "Bold" },
  npBackground: 'Background of "Now playing"',
  npBackgrounds: { theme: "Theme", cover: "Blurred cover", plain: "Plain" },
  coverShape: "Shape of the cover",
  coverShapes: { theme: "Theme", square: "Square", round: "Round", vinyl: "Vinyl" },

  themes: themes.en,

  accent: "Accent color",
  accentHint:
    "Buttons, active items and highlighted titles. Each theme keeps its own, in light and in dark.",
  accentTheme: "Theme default",
  accentCover: "Cover",
  accentCoverHint:
    "Follows the cover of the current track. Without a track, or if it is black, white or gray: the theme default.",
  accentOther: "Other color",
  accentOtherShort: "Other…",
  accentNames: ["Lime", "Mint", "Sky blue", "Periwinkle", "Lavender", "Pink", "Orange", "Amber"],

  ...playback.en,
  ...app.en,
};
