import { commands } from "./ipc";
import { t } from "./i18n.svelte";
import { player } from "./stores/player.svelte";
import { pushToast } from "./stores/toasts.svelte";

/** Tracks of the list between two suggestions: as `SuggestionInterval` on the Rust side. */
export const MIN_SUGGESTION_INTERVAL = 1;
export const MAX_SUGGESTION_INTERVAL = 50;

/** What the suggestions button says (`PlayerState.suggestions`): `null` where the list takes none
 *  (#438). */
export const suggestionsLabel = (suggestions: boolean | null): string =>
  suggestions === null
    ? t.player.suggestionsNone
    : suggestions
      ? t.player.suggestionsOn
      : t.player.suggestionsOff;

/** Suggestions button. Where the list takes none, says why: a phone shows no tooltip. */
export async function toggleSuggestions(): Promise<void> {
  const { suggestions } = player.state;
  if (suggestions === null) {
    pushToast({ level: "info", message: t.player.suggestionsNone });
    return;
  }
  await commands.setSuggestions(!suggestions);
}
