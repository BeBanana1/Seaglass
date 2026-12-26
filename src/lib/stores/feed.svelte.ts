// Feed (gitea#81), kept between two visits like the home page, and its new items (gitea#415): mirror
// of the counter held by the backend (`feed-unseen` event, emitted after each read of the feed and
// every 6 h), shown on the navigation's badge.

import { commands, events, type FeedItem } from "../ipc";
import { i18n } from "../i18n.svelte";

export const feed = $state<{ unseen: number }>({ unseen: 0 });

let kept: FeedItem[] | null = null;
/** Language of `kept`: the mixes' subtitles come from the service. */
let lang: string | null = null;
/** Changes at each sign-out: what was asked before is the former account's (#349). */
let account = 0;

export async function initFeed() {
  await events.onFeedUnseen((count) => {
    feed.unseen = count;
  });
}

/** Feed of the last visit, `null` when it has to be read: never opened, other language or
 *  something new. It only changes once a day otherwise. */
export function keptFeed(): FeedItem[] | null {
  if (lang !== i18n.lang || feed.unseen > 0) kept = null;
  return kept;
}

/** Reads the feed for the page that shows it. Opening the page counts as reading it, unless it was
 *  left (`left`) before anything was there to see. `null`: not wanted anymore. */
export async function openFeed(left: () => boolean): Promise<FeedItem[] | null> {
  const asked = account;
  const askedLang = i18n.lang;
  const unwanted = () => asked !== account || left();
  let items: FeedItem[];
  try {
    items = await commands.feed();
  } catch (e) {
    if (unwanted()) return null;
    throw e;
  }
  if (unwanted()) return null;
  lang = askedLang;
  // The "New" badges stay shown during this visit, not the next one.
  kept = items.map((entry) => ({ ...entry, seen: true }));
  if (items.some((entry) => !entry.seen)) {
    commands.markFeedSeen().catch((e) => console.warn("feed not marked as seen", e));
  }
  return items;
}

/** On sign-out. */
export function clearFeed() {
  account++;
  kept = null;
  lang = null;
  feed.unseen = 0;
}
