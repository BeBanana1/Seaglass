// Enlarged cover (#494), shown by components/CoverView.svelte, opened by components/CoverButton.svelte.

/** `url`: the image already on screen, shown until a larger one is there. */
export interface EnlargedCover {
  url: string;
  title: string;
}

export const coverView = $state<{ cover: EnlargedCover | null }>({ cover: null });

export function openCover(cover: EnlargedCover) {
  coverView.cover = cover;
}

export function closeCover() {
  coverView.cover = null;
}
