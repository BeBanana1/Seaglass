// Settings › Connections, System, Data and About.

import type { HistoryImport } from "../../bindings/HistoryImport";
import { num } from "../state.svelte";

export const fr = {
  startup: "Démarrage",
  autostart: "Lancer Seaglass à l'ouverture de session",
  autostartHint:
    "Seaglass démarre alors réduit dans la zone de notification. Réglage de Windows : il peut aussi être changé dans le Gestionnaire des tâches.",

  window: "Fenêtre",
  closeAction: "Fermer la fenêtre",
  closeActionHint:
    "Ce que fait le bouton de fermeture. L'icône de la zone de notification affiche la fenêtre et pilote la lecture.",
  closeActions: { quit: "Quitter Seaglass", tray: "Réduire dans la zone de notification" },
  closeActionNotes: {
    quit: "La lecture s'arrête avec l'app.",
    tray: "La musique continue ; « Quitter » dans le menu de l'icône ferme l'app.",
  },

  discord: "Discord",
  discordPresence: "Afficher l'écoute sur Discord",
  notifications: "Notifications",
  releaseNotifications: "Nouvelles sorties",
  releaseNotificationsHint:
    "Une notification quand un artiste suivi sort un album, un EP ou un single. Vérifié au lancement puis toutes les 6 heures, tant que l'app tourne.",
  releaseNotificationsHintMobile:
    "Une notification quand un artiste suivi sort un album, un EP ou un single. Vérifié toutes les 6 heures tant que l'app tourne ; le canal « Nouvelles sorties » se règle dans les paramètres d'Android.",
  discordHint:
    "Vos contacts voient « Écoute Seaglass » avec le titre, l'artiste et la pochette. Rien en pause. L'app Discord doit être ouverte sur ce PC.",
  discordAccounts: "Comptes Discord",
  discordAccountsHint:
    "Les comptes sur lesquels afficher l'écoute. Un nouveau compte reste désactivé tant que vous ne l'activez pas.",
  discordAccount: (name: string) => `Afficher l'écoute sur le compte ${name}`,
  discordUnnamed: "Compte sans nom",

  listenbrainz: {
    title: "ListenBrainz",
    hint: "Envoie vos écoutes à ListenBrainz, service ouvert d'historique d'écoute. Un titre compte après la moitié de sa durée ou 4 minutes. Désactivé tant qu'aucun jeton n'est collé.",
    token: "Jeton utilisateur",
    tokenHint:
      "À copier depuis listenbrainz.org, Paramètres › Jeton utilisateur. Il reste sur cet appareil.",
    connect: "Vérifier et connecter",
    connecting: "Vérification…",
    connected: (user: string) => `Connecté : ${user}`,
    pending: (n: number) => `${num(n)} écoute${n > 1 ? "s" : ""} en attente d'envoi`,
    refused: "ListenBrainz refuse ce jeton : collez-en un nouveau pour reprendre l'envoi.",
    disconnect: "Retirer",
    disconnectHint: "Les écoutes pas encore envoyées sont abandonnées.",
    done: "ListenBrainz connecté",
  },

  lastfm: {
    title: "Last.fm",
    hint: "Envoie vos écoutes à Last.fm. Un titre compte après la moitié de sa durée ou 4 minutes.",
    connect: "Connecter Last.fm",
    reconnect: "Reconnecter Last.fm",
    starting: "Ouverture…",
    pendingAuth: "Autorisez Seaglass dans votre navigateur, puis cliquez sur « Terminer ».",
    finish: "Terminer",
    finishing: "Vérification…",
    copyLink: "Copier le lien",
    linkCopied: "Lien copié",
    cancel: "Annuler",
    connected: (user: string) => `Connecté : ${user}`,
    pending: (n: number) => `${num(n)} écoute${n > 1 ? "s" : ""} en attente d'envoi`,
    refused: "Last.fm refuse cette session : reconnectez-vous pour reprendre l'envoi.",
    stopped: "Last.fm refuse les identifiants API de cette version : l'envoi est suspendu.",
    disconnect: "Retirer",
    disconnectHint: "Les écoutes pas encore envoyées sont abandonnées.",
    done: "Last.fm connecté",
  },

  globalShortcuts: "Raccourcis globaux",
  globalShortcutsEnable: "Piloter Seaglass depuis n'importe quelle app",
  globalShortcutsHint:
    "Ces combinaisons marchent même quand la fenêtre n'a pas le focus. Les touches média du clavier n'en ont pas besoin.",
  globalActions: {
    playPause: "Lecture / pause",
    next: "Titre suivant",
    previous: "Titre précédent",
    volumeUp: "Monter le volume",
    volumeDown: "Baisser le volume",
    like: "Aimer le titre en cours",
    showWindow: "Afficher la fenêtre",
  },
  shortcutNone: "Aucun",
  shortcutRecord: (action: string) => `Choisir le raccourci : ${action}`,
  shortcutRecording: "Appuyez sur une combinaison…",
  shortcutClear: (action: string) => `Retirer le raccourci : ${action}`,
  shortcutTaken: "Déjà utilisé par une autre application.",
  shortcutDuplicate: (action: string) => `Déjà utilisé pour « ${action} ».`,
  shortcutNeedsModifier: "Ajoutez Ctrl, Alt ou Windows.",
  shortcutUnsupported: "Cette touche ne peut pas servir de raccourci global.",
  shortcutRecordHint: "Échap pour annuler, Retour arrière pour retirer.",
  shortcutsReset: "Combinaisons par défaut",

  updates: "Mises à jour",
  checkUpdates: "Vérifier les mises à jour",
  upToDate: "Seaglass est à jour.",
  updateReady: "Une nouvelle version est prête à être installée.",
  updateAvailable: "Une nouvelle version est disponible.",
  updateDownloading: (v: string) => `Version ${v} disponible, téléchargement en cours…`,
  updateAuto: "Vérification automatique au démarrage puis toutes les 6 heures.",
  updateManualOnly: "Vérification automatique désactivée : vérifiez avec le bouton.",
  autoUpdates: "Mises à jour automatiques",
  autoUpdatesHint: (server: string) => `Au démarrage puis toutes les 6 heures, sur ${server}.`,
  updatesManual:
    "Cette version de Seaglass ne se met pas à jour toute seule (sous Linux, seule l'AppImage le fait) : télécharger les nouvelles versions sur la page de Seaglass.",
  checking: "Vérification…",
  check: "Vérifier",
  checkFailed: (e: string) => `Vérification des mises à jour impossible : ${e}`,

  tidalLinks: "Liens TIDAL",
  tidalLinksLabel: "Ouvrir les liens TIDAL dans Seaglass",
  tidalLinksOn: "Activé : un lien TIDAL touché (WhatsApp, navigateur…) ouvre sa page dans l'app.",
  tidalLinksOff:
    "Désactivé : les liens TIDAL s'ouvrent dans le navigateur. Dans le réglage, « Ajouter des liens », puis cochez tidal.com.",
  tidalLinksEnable: "Activer",
  tidalLinksChange: "Modifier",

  androidAuto: "Android Auto",
  androidAutoHint:
    "Les épingles s'affichent dans la voiture une fois Seaglass ouvert sur le téléphone. Installée hors du Play Store, l'app n'apparaît dans Android Auto qu'après avoir activé « Sources inconnues » : réglages d'Android Auto, touchez 10 fois « Version », puis menu ⋮ › Paramètres pour les développeurs.",

  playHistory: "Historique d'écoute",
  playHistoryHint:
    "Gardé dans Seaglass, pour « Écoutés dans Seaglass », « À la une » et les statistiques ; échangé seulement avec l'appareil lié (ordinateur ↔ téléphone). Cet historique n'est pas envoyé à TIDAL, qui reçoit chaque écoute à part, comme avec ses applications. Effacer n'efface que cet appareil.",
  clearPlayHistory: "Effacer",
  clearPlayHistoryConfirm: "Effacer toutes les écoutes de cet appareil ? C'est définitif.",
  playHistoryCleared: "Historique d'écoute effacé",
  playHistoryBackup:
    "« Exporter la bibliothèque », plus bas, en garde une copie. « Importer » remet les écoutes de son fichier «\u00a0listening-history.json\u00a0» ; celles déjà présentes ne sont pas comptées deux fois.",
  importPlayHistory: "Importer…",
  playHistoryImported: ({ added, known, tooOld, invalid }: HistoryImport) => {
    const s = added > 1 ? "s" : "";
    const parts = [added ? `${num(added)} écoute${s} ajoutée${s}` : "Aucune écoute à ajouter"];
    if (known) parts.push(`${num(known)} déjà présente${known > 1 ? "s" : ""}`);
    if (tooOld) {
      const p = tooOld > 1 ? "s" : "";
      parts.push(`${num(tooOld)} trop ancienne${p} pour être gardée${p}`);
    }
    if (invalid) parts.push(`${num(invalid)} illisible${invalid > 1 ? "s" : ""}`);
    return parts.join(", ");
  },
  playHistoryFileTooLarge:
    "Fichier trop volumineux pour un historique d'écoute : choisissez « listening-history.json » dans le dossier d'un export",

  whatsNew: "Nouveautés",
  whatsNewHint: "L'essentiel de la dernière mise à jour qui en apportait.",
  showWhatsNew: "Afficher",
  changelog: "Journal des versions",
  changelogHint: "Les changements de chaque version qui concernent cet appareil.",
  showChangelog: "Afficher",
  hideChangelog: "Masquer",
  publishedOn: (date: string) => `publiée le ${date}`,
  logs: "Journaux",
  logsHint:
    "Gardés sur cet appareil seulement. Pour signaler un bug, copiez le journal ou le rapport de plantage et collez-le dans l'issue.",
  copyLog: "Copier le journal",
  copyCrash: "Copier le dernier rapport de plantage",
  openLogDir: "Ouvrir le dossier",
  noCrash: "Aucun plantage enregistré",
  logCopied: "Journal copié",
  crashCopied: "Rapport de plantage copié",
  logUnavailable: "Journal indisponible",
  crashed: "Seaglass s'est fermé de façon inattendue — copier le rapport",

  libraryExport: "Exporter la bibliothèque",
  libraryExportHint:
    "Titres likés, albums, artistes, playlists (avec leurs titres) et historique d'écoute, en JSON et en CSV, dans le dossier Seaglass de Documents. Métadonnées seulement : aucun fichier audio.",
  exportLibrary: "Exporter",
  exportProgress: (done: number, total: number) => `Playlists : ${done} / ${total}`,
  exportDone: (playlists: number, tracks: number, plays: number) =>
    `Bibliothèque exportée : ${num(tracks)} titre${tracks > 1 ? "s" : ""} liké${tracks > 1 ? "s" : ""}, ${num(playlists)} playlist${playlists > 1 ? "s" : ""}, ${num(plays)} écoute${plays > 1 ? "s" : ""}`,
  exportFailed: (titles: string[]) =>
    `Playlists illisibles, laissées de côté : ${titles.join(", ")}`,
  exportTruncated:
    "Une liste ou une playlist dépasse 10 000 éléments : le reste n'est pas exporté.",

  backup: "Sauvegarde des réglages",
  backupHint:
    "Thème, couleurs, épingles, accueil, tris et réglages de lecture, en texte à coller dans Seaglass sur un autre appareil. Ni compte, ni file, ni historique.",
  copySettings: "Copier mes réglages",
  settingsCopied: "Réglages copiés",
  importSettings: "Importer…",
  importPlaceholder: "Collez ici des réglages copiés depuis Seaglass",
  applyImport: "Appliquer",
  settingsImported: (applied: number, ignored: string[]) =>
    `${applied} réglage${applied > 1 ? "s" : ""} repris` +
    (ignored.length ? ` ; ignorés : ${ignored.join(", ")}` : ""),

  about: "À propos",
  account: "Compte",
  disclaimer: "Client non officiel, non affilié à TIDAL.",
  clientNotice:
    "Seaglass se connecte avec l'identifiant de l'app Android de TIDAL, que TIDAL n'autorise pas pour d'autres apps : l'utiliser peut aller contre les conditions d'utilisation de TIDAL.",
  clientNoticeMore: "En savoir plus",
  streamingOnly: "Streaming uniquement : aucun flux n'est téléchargé ni enregistré sur disque.",
  license: "Licence GPL-3.0. Lecture assurée par mpv.",
  website: "Site web",
  sourceCode: "Code source",
  reportIssue: "Signaler un bug ou proposer une idée",
  reportIssueHint: "Un compte GitHub est nécessaire pour ouvrir une issue.",

  update: {
    ready: "Mise à jour prête",
    available: "Mise à jour disponible",
    download: (mb: string | null) =>
      mb ? `Télécharger et installer (${mb} Mo)` : "Télécharger et installer",
    downloading: "Téléchargement…",
    current: (version: string) => `Version actuelle : ${version}`,
    playbackStops: "La lecture s'arrêtera le temps de l'installation (quelques secondes).",
    installing: "Installation…",
    install: "Installer et redémarrer",
    later: "Plus tard",
    laterHint: "Elle s'installera à la fermeture de l'app",
    guide: "Voir le guide",
    refused: {
      unverified:
        "Android a refusé la mise à jour : le développeur de Seaglass n'est pas enregistré auprès de Google. Le guide explique comment l'autoriser.",
      blocked:
        "La vérification des applications d'Android a refusé la mise à jour. Le guide explique quoi faire.",
      offline:
        "Android a besoin d'une connexion pour vérifier la mise à jour. Vérifiez la vôtre, puis réessayez.",
      incomplete:
        "Android n'a pas pu terminer la vérification de la mise à jour. Réessayez dans un moment.",
    },
  },
};

export const en: typeof fr = {
  startup: "Startup",
  autostart: "Launch Seaglass when you sign in",
  autostartHint:
    "Seaglass then starts minimized to the notification area. A Windows setting: it can also be changed in Task Manager.",

  window: "Window",
  closeAction: "Close the window",
  closeActionHint:
    "What the close button does. The notification area icon shows the window and controls playback.",
  closeActions: { quit: "Quit Seaglass", tray: "Minimize to the notification area" },
  closeActionNotes: {
    quit: "Playback stops with the app.",
    tray: "The music keeps playing; “Quit” in the icon's menu closes the app.",
  },

  discord: "Discord",
  discordPresence: "Show what you're playing on Discord",
  notifications: "Notifications",
  releaseNotifications: "New releases",
  releaseNotificationsHint:
    "A notification when a followed artist releases an album, EP or single. Checked at startup, then every 6 hours, while the app is running.",
  releaseNotificationsHintMobile:
    "A notification when a followed artist releases an album, EP or single. Checked every 6 hours while the app is running; the “New releases” channel can be set in Android settings.",
  discordHint:
    "Your friends see “Listening to Seaglass” with the title, artist and cover. Nothing while paused. The Discord app must be running on this PC.",
  discordAccounts: "Discord accounts",
  discordAccountsHint:
    "The accounts that show what you're playing. A new account stays off until you turn it on.",
  discordAccount: (name: string) => `Show what you're playing on the account ${name}`,
  discordUnnamed: "Unnamed account",

  listenbrainz: {
    title: "ListenBrainz",
    hint: "Sends your listens to ListenBrainz, an open listening history service. A track counts after half its length or 4 minutes. Off until a token is pasted.",
    token: "User token",
    tokenHint: "Copy it from listenbrainz.org, Settings › User token. It stays on this device.",
    connect: "Check and connect",
    connecting: "Checking…",
    connected: (user: string) => `Connected: ${user}`,
    pending: (n: number) => `${num(n)} ${n === 1 ? "listen" : "listens"} waiting to be sent`,
    refused: "ListenBrainz refuses this token: paste a new one to resume sending.",
    disconnect: "Remove",
    disconnectHint: "Listens not sent yet are dropped.",
    done: "ListenBrainz connected",
  },

  lastfm: {
    title: "Last.fm",
    hint: "Sends your listens to Last.fm. A track counts after half its length or 4 minutes.",
    connect: "Connect Last.fm",
    reconnect: "Reconnect Last.fm",
    starting: "Opening…",
    pendingAuth: "Approve Seaglass in your browser, then click “Finish”.",
    finish: "Finish",
    finishing: "Checking…",
    copyLink: "Copy link",
    linkCopied: "Link copied",
    cancel: "Cancel",
    connected: (user: string) => `Connected: ${user}`,
    pending: (n: number) => `${num(n)} ${n === 1 ? "listen" : "listens"} waiting to be sent`,
    refused: "Last.fm refuses this session: reconnect to resume sending.",
    stopped: "Last.fm refuses this build's API credentials: sending is paused.",
    disconnect: "Remove",
    disconnectHint: "Listens not sent yet are dropped.",
    done: "Last.fm connected",
  },

  globalShortcuts: "Global shortcuts",
  globalShortcutsEnable: "Control Seaglass from any app",
  globalShortcutsHint:
    "These combinations work even when the window isn't focused. The keyboard's media keys don't need them.",
  globalActions: {
    playPause: "Play / pause",
    next: "Next track",
    previous: "Previous track",
    volumeUp: "Volume up",
    volumeDown: "Volume down",
    like: "Like the current track",
    showWindow: "Show the window",
  },
  shortcutNone: "None",
  shortcutRecord: (action: string) => `Choose the shortcut: ${action}`,
  shortcutRecording: "Press a combination…",
  shortcutClear: (action: string) => `Remove the shortcut: ${action}`,
  shortcutTaken: "Already used by another application.",
  shortcutDuplicate: (action: string) => `Already used for “${action}”.`,
  shortcutNeedsModifier: "Add Ctrl, Alt or Windows.",
  shortcutUnsupported: "This key can't be used as a global shortcut.",
  shortcutRecordHint: "Esc to cancel, Backspace to remove.",
  shortcutsReset: "Default combinations",

  updates: "Updates",
  checkUpdates: "Check for updates",
  upToDate: "Seaglass is up to date.",
  updateReady: "A new version is ready to install.",
  updateAvailable: "A new version is available.",
  updateDownloading: (v: string) => `Version ${v} available, downloading…`,
  updateAuto: "Checked automatically at startup, then every 6 hours.",
  updateManualOnly: "Automatic checks are off: use the button.",
  autoUpdates: "Automatic updates",
  autoUpdatesHint: (server: string) => `At startup, then every 6 hours, from ${server}.`,
  updatesManual:
    "This build of Seaglass does not update itself (on Linux, only the AppImage does): download new versions from the Seaglass page.",
  checking: "Checking…",
  check: "Check",
  checkFailed: (e: string) => `Could not check for updates: ${e}`,

  tidalLinks: "TIDAL links",
  tidalLinksLabel: "Open TIDAL links in Seaglass",
  tidalLinksOn: "On: tapping a TIDAL link (WhatsApp, browser…) opens its page in the app.",
  tidalLinksOff:
    "Off: TIDAL links open in the browser. In the settings page, choose “Add links”, then tick tidal.com.",
  tidalLinksEnable: "Turn on",
  tidalLinksChange: "Change",

  androidAuto: "Android Auto",
  androidAutoHint:
    "Your pins show up in the car once Seaglass is open on the phone. Installed outside the Play Store, the app only appears in Android Auto after turning on “Unknown sources”: in Android Auto's settings, tap “Version” 10 times, then ⋮ menu › Developer settings.",

  playHistory: "Listening history",
  playHistoryHint:
    "Kept in Seaglass, for “Played in Seaglass”, “Featured” and the stats; only exchanged with the linked device (computer ↔ phone). This history is not sent to TIDAL, which is told of each listen separately, as with its own apps. Clearing only clears this device.",
  clearPlayHistory: "Clear",
  clearPlayHistoryConfirm: "Clear every play on this device? This cannot be undone.",
  playHistoryCleared: "Listening history cleared",
  playHistoryBackup:
    "“Export library”, below, keeps a copy of it. “Import” puts back the plays of its “listening-history.json” file; those already here are not counted twice.",
  importPlayHistory: "Import…",
  playHistoryImported: ({ added, known, tooOld, invalid }: HistoryImport) => {
    const parts = [added ? `${num(added)} play${added > 1 ? "s" : ""} added` : "No play to add"];
    if (known) parts.push(`${num(known)} already here`);
    if (tooOld) parts.push(`${num(tooOld)} too old to be kept`);
    if (invalid) parts.push(`${num(invalid)} unreadable`);
    return parts.join(", ");
  },
  playHistoryFileTooLarge:
    "File too large for a listening history: choose “listening-history.json” in the folder of an export",

  whatsNew: "What's new",
  whatsNewHint: "The highlights of the last update that had some.",
  showWhatsNew: "Show",
  changelog: "Changelog",
  changelogHint: "What changed in each version, for this device.",
  showChangelog: "Show",
  hideChangelog: "Hide",
  publishedOn: (date: string) => `released ${date}`,
  logs: "Logs",
  logsHint:
    "Kept on this device only. To report a bug, copy the log or the crash report and paste it into the issue.",
  copyLog: "Copy log",
  copyCrash: "Copy last crash report",
  openLogDir: "Open folder",
  noCrash: "No crash recorded",
  logCopied: "Log copied",
  crashCopied: "Crash report copied",
  logUnavailable: "Log unavailable",
  crashed: "Seaglass closed unexpectedly — copy the report",

  libraryExport: "Export library",
  libraryExportHint:
    "Liked tracks, albums, artists, playlists (with their tracks) and listening history, as JSON and CSV, in the Seaglass folder of Documents. Metadata only: no audio files.",
  exportLibrary: "Export",
  exportProgress: (done: number, total: number) => `Playlists: ${done} / ${total}`,
  exportDone: (playlists: number, tracks: number, plays: number) =>
    `Library exported: ${num(tracks)} liked ${tracks === 1 ? "track" : "tracks"}, ${num(playlists)} ${playlists === 1 ? "playlist" : "playlists"}, ${num(plays)} ${plays === 1 ? "play" : "plays"}`,
  exportFailed: (titles: string[]) => `Unreadable playlists, skipped: ${titles.join(", ")}`,
  exportTruncated: "A list or a playlist has more than 10,000 items: the rest is not exported.",

  backup: "Settings backup",
  backupHint:
    "Theme, colors, pins, home, sorting and playback settings, as text to paste into Seaglass on another device. No account, queue or history.",
  copySettings: "Copy my settings",
  settingsCopied: "Settings copied",
  importSettings: "Import…",
  importPlaceholder: "Paste settings copied from Seaglass here",
  applyImport: "Apply",
  settingsImported: (applied: number, ignored: string[]) =>
    `${applied} ${applied === 1 ? "setting" : "settings"} restored` +
    (ignored.length ? `; ignored: ${ignored.join(", ")}` : ""),

  about: "About",
  account: "Account",
  disclaimer: "Unofficial client, not affiliated with TIDAL.",
  clientNotice:
    "Seaglass signs in with the identifier of TIDAL's Android app, which TIDAL has not authorized for other apps: using it may go against TIDAL's terms of use.",
  clientNoticeMore: "Learn more",
  streamingOnly: "Streaming only: no stream is downloaded or saved to disk.",
  license: "Licensed under GPL-3.0. Playback by mpv.",
  website: "Website",
  sourceCode: "Source code",
  reportIssue: "Report a bug or suggest an idea",
  reportIssueHint: "Opening an issue requires a GitHub account.",

  update: {
    ready: "Update ready",
    available: "Update available",
    download: (mb: string | null) =>
      mb ? `Download and install (${mb} MB)` : "Download and install",
    downloading: "Downloading…",
    current: (version: string) => `Current version: ${version}`,
    playbackStops: "Playback will stop during the installation (a few seconds).",
    installing: "Installing…",
    install: "Install and restart",
    later: "Later",
    laterHint: "It will install when you close the app",
    guide: "Open the guide",
    refused: {
      unverified:
        "Android refused the update: Seaglass's developer is not registered with Google. The guide explains how to allow it.",
      blocked: "Android's app verification refused the update. The guide explains what to do.",
      offline: "Android needs a connection to check the update. Check yours, then try again.",
      incomplete: "Android could not finish checking the update. Try again in a moment.",
    },
  },
};
