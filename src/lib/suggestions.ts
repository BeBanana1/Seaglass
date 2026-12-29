import { commands, type PlayerState } from "./ipc";
import { t } from "./i18n.svelte";
import { platform } from "./platform.svelte";
import { player } from "./stores/player.svelte";
import { queue } from "./stores/queue.svelte";
import { remoteControl } from "./stores/remoteControl.svelte";
import { pushToast } from "./stores/toasts.svelte";

/** Tracks of the list between two suggestions: as `SuggestionInterval` on the Rust side. */
export const MIN_SUGGESTION_INTERVAL = 1;
export const MAX_SUGGESTION_INTERVAL = 50;

/** What the suggestions button says. An album, a mix or a radio has a choice of its own (#475):
 *  said, or finding them off again on the next one would be a surprise. */
export function suggestionsLabel(
  state: Pick<PlayerState, "suggestions" | "suggestionsOnlyFor">,
): string {
  const { suggestions, suggestionsOnlyFor: only } = state;
  if (only) return t.player.suggestionsOnlyFor[only](suggestions);
  return suggestions ? t.player.suggestionsOn : t.player.suggestionsOff;
}

/** Suggestions button. A phone shows no tooltip: turned on for one list only, it is said once. */
export async function toggleSuggestions(): Promise<void> {
  const { suggestions, suggestionsOnlyFor } = player.state;
  await commands.setSuggestions(!suggestions);
  if (platform.mobile && !suggestions && suggestionsOnlyFor) {
    const message = suggestionsLabel({ suggestions: true, suggestionsOnlyFor });
    pushToast({ level: "info", message });
  }
}

/** The current track is a suggestion (#476). The remote control knows nothing of the computer's, and
 *  during a blind test, the queue is the one set aside: it says nothing of the track revealed.
 *  `player.state` last: it changes 4 times per second, and is only read while a suggestion plays. */
export const suggestionPlaying = (): boolean =>
  queue.view.suggestedNow && !remoteControl.isComputer && !player.state.blindTest;
