// Lyrics of the current track (gitea#5), read once for every place that needs them (#473).

import { untrack } from "svelte";
import { commands, type Lyrics, type TrackId } from "../ipc";
import { player } from "./player.svelte";
import { remoteControl } from "./remoteControl.svelte";

class LyricsStore {
  /** Track they were last asked for. */
  trackId = $state<TrackId | null>(null);
  status = $state<"loading" | "ready" | "error">("loading");
  /** `null` once `ready`: the track has none. */
  found = $state.raw<Lyrics | null>(null);
}

export const lyrics = new LyricsStore();

/** Track whose lyrics are followed: the computer's with the remote control. */
export const lyricsTrack = (): TrackId | null =>
  remoteControl.isComputer ? (remoteControl.view?.now?.id ?? null) : player.currentTrackId;

/** One request per track: nothing is asked again for the same one, except after an error. An answer
 *  that arrives after a track change is ignored. */
export async function loadLyrics(id: TrackId | null): Promise<void> {
  if (id === lyrics.trackId && lyrics.status !== "error") return;
  lyrics.trackId = id;
  lyrics.status = "loading";
  lyrics.found = null;
  if (id === null) return;
  try {
    const found = await commands.lyrics(id);
    if (lyrics.trackId !== id) return;
    lyrics.found = found;
    lyrics.status = "ready";
  } catch {
    if (lyrics.trackId === id) lyrics.status = "error";
  }
}

/** Keeps the lyrics of the current track read while the component is there and `wanted`. To be
 *  called during its initialization. */
export function followLyrics(wanted: () => boolean = () => true) {
  $effect.pre(() => {
    if (!wanted()) return;
    const id = lyricsTrack();
    void untrack(() => loadLyrics(id));
  });
}

/** Whether the lyrics panel of "Now playing" gives way to the usual layout (#473): the track has
 *  none. While they load, the layout stays as it `was`, or it would close and open again at each
 *  track. Not on the track `openedOn`, where the panel was opened by hand: it says there are none. */
export function lyricsGiveWay(was: boolean, openedOn: TrackId | null): boolean {
  const id = lyricsTrack();
  if (id === null || lyrics.trackId !== id || lyrics.status === "loading") return was;
  return lyrics.status === "ready" && lyrics.found === null && openedOn !== id;
}
