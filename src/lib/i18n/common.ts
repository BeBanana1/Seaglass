// Shared strings: navigation, header, generic actions, counters.

import { num } from "./state.svelte";

export const fr = {
  /** Badge of AI-generated tracks and albums (gitea#369). */
  ai: "IA",
  nav: {
    home: "Accueil",
    feed: "Fil d'actualité",
    library: "Bibliothèque",
    settings: "Réglages",
  },
  /** Short labels of the bottom navigation (Android). */
  tabs: {
    home: "Accueil",
    likes: "Titres likés",
    search: "Recherche",
    library: "Bibliothèque",
    feed: "Actualité",
  },
  back: "Retour",
  backHint: "Retour (Alt+←)",
  searchHint: "Rechercher",
  settingsHint: "Réglages (Ctrl+,)",
  /** Name and version in the header (#484): the labels contain the text on screen (voice control). */
  brandLabel: (target: string) => `Seaglass, ${target}`,
  signInPage: "Page de connexion",
  versionLabel: (version: string) => `À propos de Seaglass, ${version}`,
  versionHint: "À propos de Seaglass",
  logout: "Se déconnecter",
  loading: "Chargement…",
  retry: "Réessayer",
  /** Opened without its session (#310). */
  offline: "TIDAL est injoignable : pages enregistrées. Nouvel essai automatique.",
  close: "Fermer",
  /** Banner of the website demo (#28). */
  demo: {
    label: "Démo",
    text: "Catalogue inventé, aucun son",
    download: "Télécharger Seaglass",
  },
  cancel: "Annuler",
  decrease: "Diminuer",
  increase: "Augmenter",
  undo: "Annuler",
  goOn: "Continuer",
  unliked: "Retiré des favoris",
  play: "Lecture",
  shuffle: "Aléatoire",
  linkCopied: "Lien copié",
  tracks: (n: number) => `${num(n)} ${n > 1 ? "titres" : "titre"}`,
  /** "12 of 340 tracks" (filtered list). */
  tracksOf: (shown: number, total: number) =>
    `${num(shown)} sur ${num(total)} ${total > 1 ? "titres" : "titre"}`,
  likesError: (e: string) => `Titres likés illisibles : ${e}`,
};

export const en: typeof fr = {
  ai: "AI",
  nav: {
    home: "Home",
    feed: "Feed",
    library: "Library",
    settings: "Settings",
  },
  tabs: {
    home: "Home",
    likes: "Likes",
    search: "Search",
    library: "Library",
    feed: "Feed",
  },
  back: "Back",
  backHint: "Back (Alt+←)",
  searchHint: "Search",
  settingsHint: "Settings (Ctrl+,)",
  brandLabel: (target: string) => `Seaglass, ${target}`,
  signInPage: "Sign-in page",
  versionLabel: (version: string) => `About Seaglass, ${version}`,
  versionHint: "About Seaglass",
  logout: "Sign out",
  loading: "Loading…",
  retry: "Retry",
  offline: "TIDAL cannot be reached: showing saved pages. Retrying automatically.",
  close: "Close",
  demo: {
    label: "Demo",
    text: "Invented catalog, no sound",
    download: "Download Seaglass",
  },
  cancel: "Cancel",
  decrease: "Decrease",
  increase: "Increase",
  undo: "Undo",
  goOn: "Continue",
  unliked: "Removed from favorites",
  play: "Play",
  shuffle: "Shuffle",
  linkCopied: "Link copied",
  tracks: (n: number) => `${num(n)} ${n === 1 ? "track" : "tracks"}`,
  tracksOf: (shown: number, total: number) =>
    `${num(shown)} of ${num(total)} ${total === 1 ? "track" : "tracks"}`,
  likesError: (e: string) => `Could not read liked tracks: ${e}`,
};
