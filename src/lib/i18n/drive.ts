// Drive mode (gitea#193, Android): screen, tiles, pin button.

export const fr = {
  open: "Mode conduite",
  close: "Quitter le mode conduite",
  nothing: "Rien en lecture",
  empty:
    "Aucune tuile. Ajoutez une playlist, un album, un mix, vos titres likés ou « Plus tard » avec le bouton Épingler de leur page. Un appui long sur une pochette le propose aussi.",
  pin: "Ajouter au mode conduite",
  unpin: "Retirer du mode conduite",
  pinned: (label: string) => `« ${label} » ajouté au mode conduite`,
  unpinned: (label: string) => `« ${label} » retiré du mode conduite`,
  full: (max: number) => `Le mode conduite a déjà ${max} tuiles : retirez-en une d'abord`,
  openPage: (label: string) => `Ouvrir « ${label} »`,
  moveUp: "Avancer",
  moveDown: "Reculer",
  remove: "Retirer",
};

export const en: typeof fr = {
  open: "Driving mode",
  close: "Exit driving mode",
  nothing: "Nothing playing",
  empty:
    "No tiles yet. Add a playlist, an album, a mix, your liked tracks or “Later” with the Pin button on their page. A long press on a cover offers it too.",
  pin: "Add to driving mode",
  unpin: "Remove from driving mode",
  pinned: (label: string) => `“${label}” added to driving mode`,
  unpinned: (label: string) => `“${label}” removed from driving mode`,
  full: (max: number) => `Driving mode already has ${max} tiles: remove one first`,
  openPage: (label: string) => `Open “${label}”`,
  moveUp: "Move earlier",
  moveDown: "Move later",
  remove: "Remove",
};
