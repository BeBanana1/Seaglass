// Where the cover of the current track shows on desktop (#470): the sidebar or the player bar.
// Decided once, in `App`, for both: never in the two, nor in neither.

/** Window height from which the sidebar has room for it: three or four pins stay in view above it,
 *  two in Neumorph. Lower, it goes back to the player bar rather than squeeze them. */
export const SIDEBAR_COVER_ROOM = "(min-height: 680px)";

export function coverInSidebar(at: {
  /** The setting. */
  wanted: boolean;
  /** The window matches `SIDEBAR_COVER_ROOM`. */
  roomy: boolean;
  /** Signed out, there is no sidebar. */
  signedIn: boolean;
  /** The whole test stays in the bar, its answers included. */
  blindTest: boolean;
  /** `null`: nothing plays, or the album has no cover. An empty frame that large says nothing. */
  coverUrl: string | null | undefined;
}): boolean {
  return at.wanted && at.roomy && at.signedIn && !at.blindTest && !!at.coverUrl;
}
