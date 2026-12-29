// Announcing a change of track to screen readers (#113). Only a change asked for in the app
// (`trackChange.ts`): announcing every automatic advance would interrupt the user while they
// read something else. The player store calls `noteTrack` with every state it receives.

import type { Track, TrackId } from "./ipc";
import { fullTitle } from "./format";
import { t } from "./i18n.svelte";
import { takeTrackChange } from "./trackChange";

/** Text of the polite live region (`TrackAnnouncer.svelte`). */
export const trackAnnounce = $state({ text: "" });

let pending: ReturnType<typeof setTimeout> | undefined;

export function noteTrack(previous: TrackId | null, track: Track | null, blindTest: boolean) {
  if (!track || !takeTrackChange(previous, track.id, blindTest)) return;
  const text = t.player.nowPlayingAnnounce(
    fullTitle(track),
    track.artists.map((a) => a.name).join(", "),
  );
  // Emptied first: the same text twice in a row (back to the previous track) would otherwise
  // leave the region unchanged, and nothing would be read.
  trackAnnounce.text = "";
  clearTimeout(pending);
  pending = setTimeout(() => (trackAnnounce.text = text), 50);
}
