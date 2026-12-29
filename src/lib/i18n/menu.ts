// Context menus (tracks, cards) and action buttons (heart, pin, Follow).

export const fr = {
  play: "Lire",
  removeFromQueue: "Retirer de la file",
  moveUp: "Monter",
  moveDown: "Descendre",
  playNext: "Lire ensuite",
  addToQueue: "Ajouter à la file",
  // Toast of "Play next" / "Add to queue" on one track (#239).
  trackQueued: (title: string, next: boolean) =>
    next ? `« ${title} » sera lu ensuite` : `« ${title} » ajouté à la file`,
  unlike: "Retirer des titres likés",
  like: "Ajouter aux titres likés",
  addToPlaylist: "Ajouter à une playlist…",
  removeFromPlaylist: "Retirer de cette playlist",
  // "Save for later" (gitea#196), tracks and cards.
  saveForLater: "Enregistrer pour plus tard",
  removeFromLater: "Retirer de « Plus tard »",
  trackRadio: "Radio du titre",
  goToAlbum: "Aller à l'album",
  goToArtist: "Aller à l'artiste",
  goTo: (name: string) => `Aller à ${name}`,
  // Blocks (gitea#334): offered by neither mixes nor radios, on every device.
  blockTrack: "Bloquer ce titre",
  blockArtist: (name: string) => `Bloquer ${name}`,
  trackBlocked: (title: string) => `« ${title} » ne sera plus proposé`,
  artistBlocked: (name: string) => `${name} ne sera plus proposé`,
  trackInfo: "Infos du titre",
  copyLink: "Copier le lien",
  // "Now playing" card as an image (gitea#518).
  shareImage: "Copier en image",
  imageCopied: "Image copiée",
  // Playlist folders (gitea#331).
  moveToFolder: "Déplacer vers un dossier…",
  pin: "Épingler dans la barre latérale",
  unpin: "Désépingler de la barre latérale",
  // Favorite albums, artists and playlists (gitea#81), headers and the cards' menu.
  open: "Ouvrir",
  addToLibrary: "Ajouter à la bibliothèque",
  removeFromLibrary: "Retirer de la bibliothèque",
  follow: "Suivre",
  following: "Suivi",
  unfollow: "Ne plus suivre",
  artistRadio: "Radio de l'artiste",
  // Multiple selection (gitea#332): menu of a selected track and action bar.
  select: "Sélectionner",
  selection: {
    count: (n: number) => (n > 1 ? `${n} titres sélectionnés` : "1 titre sélectionné"),
    label: (n: number) => (n > 1 ? `${n} titres` : "1 titre"),
    likeAll: "Ajouter aux titres likés",
    unlikeAll: "Retirer des titres likés",
    selectAll: "Tout sélectionner",
    clear: "Annuler la sélection",
    queued: (n: number, next: boolean) =>
      next
        ? n > 1
          ? `${n} titres seront lus ensuite`
          : "1 titre sera lu ensuite"
        : n > 1
          ? `${n} titres ajoutés à la file`
          : "1 titre ajouté à la file",
    liked: (n: number) => (n > 1 ? `${n} titres likés` : "1 titre liké"),
    unliked: (n: number) =>
      n > 1 ? `${n} titres retirés des favoris` : "1 titre retiré des favoris",
    removed: (n: number) =>
      n > 1 ? `${n} titres retirés de la playlist` : "1 titre retiré de la playlist",
    removedUnsure: "Des titres ont peut-être été retirés de la playlist",
    removedPartly: (error: string) => `Tous les titres n'ont pas été retirés : ${error}`,
    restored: (n: number, skipped: number) =>
      `${n} ${n > 1 ? "titres remis" : "titre remis"} dans la playlist ; ${skipped} ${skipped > 1 ? "titres indisponibles n'ont" : "titre indisponible n'a"} pas pu revenir`,
    restoredPartly: (n: number, error: string) =>
      `${n} ${n > 1 ? "titres remis" : "titre remis"} dans la playlist, puis : ${error}`,
  },
};

export const en: typeof fr = {
  play: "Play",
  removeFromQueue: "Remove from queue",
  moveUp: "Move up",
  moveDown: "Move down",
  playNext: "Play next",
  addToQueue: "Add to queue",
  trackQueued: (title: string, next: boolean) =>
    next ? `“${title}” will play next` : `Added “${title}” to the queue`,
  unlike: "Remove from liked tracks",
  like: "Add to liked tracks",
  addToPlaylist: "Add to playlist…",
  removeFromPlaylist: "Remove from this playlist",
  saveForLater: "Save for later",
  removeFromLater: "Remove from Save for later",
  trackRadio: "Track radio",
  goToAlbum: "Go to album",
  goToArtist: "Go to artist",
  goTo: (name: string) => `Go to ${name}`,
  blockTrack: "Block this track",
  blockArtist: (name: string) => `Block ${name}`,
  trackBlocked: (title: string) => `“${title}” won't be suggested any more`,
  artistBlocked: (name: string) => `${name} won't be suggested any more`,
  trackInfo: "Track info",
  copyLink: "Copy link",
  shareImage: "Copy as image",
  imageCopied: "Image copied",
  moveToFolder: "Move to folder…",
  pin: "Pin to sidebar",
  unpin: "Unpin from sidebar",
  open: "Open",
  addToLibrary: "Add to library",
  removeFromLibrary: "Remove from library",
  follow: "Follow",
  following: "Following",
  unfollow: "Unfollow",
  artistRadio: "Artist radio",
  select: "Select",
  selection: {
    count: (n: number) => (n > 1 ? `${n} tracks selected` : "1 track selected"),
    label: (n: number) => (n > 1 ? `${n} tracks` : "1 track"),
    likeAll: "Add to liked tracks",
    unlikeAll: "Remove from liked tracks",
    selectAll: "Select all",
    clear: "Clear selection",
    queued: (n: number, next: boolean) =>
      next
        ? n > 1
          ? `${n} tracks will play next`
          : "1 track will play next"
        : n > 1
          ? `${n} tracks added to the queue`
          : "1 track added to the queue",
    liked: (n: number) => (n > 1 ? `${n} tracks liked` : "1 track liked"),
    unliked: (n: number) =>
      n > 1 ? `${n} tracks removed from liked tracks` : "1 track removed from liked tracks",
    removed: (n: number) =>
      n > 1 ? `${n} tracks removed from the playlist` : "1 track removed from the playlist",
    removedUnsure: "Some tracks may have been removed from the playlist",
    removedPartly: (error: string) => `Not every track was removed: ${error}`,
    restored: (n: number, skipped: number) =>
      `${n} ${n === 1 ? "track" : "tracks"} put back in the playlist; ${skipped} unavailable ${skipped === 1 ? "track" : "tracks"} could not come back`,
    restoredPartly: (n: number, error: string) =>
      `${n} ${n === 1 ? "track" : "tracks"} put back in the playlist, then: ${error}`,
  },
};
