/** Buttons of a track row, by what they do. */
export interface RowButtons<T> {
  play: T | undefined;
  /** None, one or several: they must not shift what comes after them. */
  artists: T[];
  actions: T[];
}

/** Button of the row `to` that does what `focused` did in the row `from`, which moved or went away
 *  (#413). An artist missing there gives way to the last one, or to Play: never to an action, which
 *  Enter would run. */
export function sameButton<T>(focused: T, from: RowButtons<T>, to: RowButtons<T>): T | undefined {
  const action = from.actions.indexOf(focused);
  if (action >= 0) return to.actions.at(action - from.actions.length);
  const artist = from.artists.indexOf(focused);
  if (artist >= 0 && to.artists.length > 0) {
    return to.artists[Math.min(artist, to.artists.length - 1)];
  }
  return to.play;
}
