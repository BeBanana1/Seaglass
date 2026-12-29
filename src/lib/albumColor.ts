/** Color of the current cover, used by the themes (`--album`). Without one, the theme's own: that of
 *  the track before would stay otherwise (#460). */
export function setAlbumColor(color: string | null | undefined) {
  const { style } = document.documentElement;
  if (color) style.setProperty("--album", color);
  else style.removeProperty("--album");
}
