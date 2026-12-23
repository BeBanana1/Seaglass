// Home page: the copy of the last launch (#310), then what TIDAL gives, kept between two visits.

import {
  commands,
  PLAY_HISTORY_KEY,
  type AlbumSummary,
  type HomeSection,
  type PlayHistory,
} from "../ipc";
import { i18n, t } from "../i18n.svelte";
import { ui } from "./ui.svelte";

/** Featured album of this launch, among the candidates: "Skip" then goes through the others. */
const FIRST_FEATURED = Math.floor(Math.random() * 1000);

class Home {
  /** Every section in the chosen order, hidden ones included. Only ever replaced whole. */
  rows = $state.raw<HomeSection[] | null>(null);
  /** Only without a page to show. */
  error = $state<string | null>(null);
  /** Most played albums in the app (gitea#202). */
  topPlayed = $state.raw<AlbumSummary[]>([]);
  /** Album shown, kept when the list of candidates changes. */
  featuredId = $state<number | null>(null);

  readonly visible = $derived((this.rows ?? []).filter((r) => !r.hidden));

  /** Most played albums, then those of the sections shown, without duplicates, with the title
   *  of their row (gitea#185, gitea#202). */
  readonly candidates = $derived.by(() => {
    const seen = new Set<number>();
    const list: { album: AlbumSummary; context: string }[] = [];
    for (const album of this.topPlayed) {
      if (seen.has(album.id)) continue;
      seen.add(album.id);
      list.push({ album, context: t.views.home.mostPlayed });
    }
    for (const row of this.visible) {
      for (const item of row.items) {
        if (item.kind !== "album" || seen.has(item.id)) continue;
        seen.add(item.id);
        list.push({ album: item, context: row.title });
      }
    }
    return list;
  });

  /** Featured album: picked at random once per launch, then "Skip" advances. Once shown, it stays
   *  the same when the rest of the home page arrives (`featuredId`). */
  readonly featured = $derived(
    ui.settings.home.featuredHidden || this.candidates.length === 0
      ? null
      : (this.candidates.find((c) => c.album.id === this.featuredId) ??
          this.candidates[FIRST_FEATURED % this.candidates.length]),
  );
}

export const home = new Home();

/** Language of `rows`: the titles come from the service. */
let lang: string | null = null;
/** `rows` is the copy of the last launch, or lacks what a failed read did not bring. */
let stale = false;
let loading: Promise<string | null> | null = null;
/** Changes when the home being read is not wanted anymore: signed out, other language. */
let generation = 0;
/** Changes at each sign-out only: the listening history has no language. */
let account = 0;
/** `topPlayed` and the local row were just read, with the copy. */
let historyRead = false;

export function clearHome() {
  generation++;
  account++;
  historyRead = false;
  loading = null;
  lang = null;
  stale = false;
  home.rows = null;
  home.error = null;
  home.topPlayed = [];
  home.featuredId = null;
}

export interface HomeCopy {
  rows: HomeSection[];
  /** Read with the copy: the featured album depends on it, and must not change right after. */
  history: PlayHistory | null;
}

/** What the last launch kept, `null` without a stored session or without a copy (#310). */
export async function readHomeCopy(): Promise<HomeCopy | null> {
  try {
    const [rows, history] = await Promise.all([
      commands.cachedHome(),
      commands.playHistory().catch(() => null),
    ]);
    return rows && { rows, history };
  } catch (e) {
    console.warn("home copy", e);
    return null;
  }
}

export function showHomeCopy({ rows, history }: HomeCopy) {
  lang = i18n.lang;
  stale = true;
  home.topPlayed = history?.top ?? [];
  historyRead = history !== null;
  home.rows = rows;
}

/** Reads the home page unless it is already there and up to date. Returns the error, if any: the
 *  page shown stays, and the next call tries again. */
export function loadHome(): Promise<string | null> {
  if (lang !== i18n.lang) {
    generation++;
    loading = null;
    home.rows = null;
    lang = i18n.lang;
  }
  if (loading) return loading;
  if (home.rows && !stale) return Promise.resolve(null);
  const reading = read(generation).finally(() => {
    if (loading === reading) loading = null;
  });
  loading = reading;
  return reading;
}

/** Reads it again, for a change only the backend knows the effect of. */
export async function reloadHome(): Promise<string | null> {
  const asked = account;
  // The read in progress may have missed the change.
  await loading;
  if (asked !== account) return null;
  stale = true;
  return loadHome();
}

/** First page, then the whole home page if there are more pages (gitea#207). With a page on screen,
 *  the first one alone would make it shrink then grow again: it is only replaced by the whole. */
async function read(asked: number): Promise<string | null> {
  home.error = null;
  const kept = home.rows !== null;
  try {
    let feed = await commands.home();
    if (asked !== generation) return null;
    if (feed.more) {
      if (!kept) {
        stale = true;
        home.rows = feed.sections;
      }
      feed = await commands.homeRest();
      if (asked !== generation) return null;
    }
    // Still incomplete, a page failed: worth showing only when there was nothing before.
    if (!feed.more || !kept) replace(feed.sections);
    stale = feed.more;
    return null;
  } catch (e) {
    if (asked !== generation) return null;
    const error = String(e);
    if (!home.rows) home.error = error;
    return error;
  }
}

function replace(rows: HomeSection[]) {
  home.featuredId = home.featured?.album.id ?? home.featuredId;
  // Often the page already shown: the same array leaves it as it is (like the library, #308).
  if (JSON.stringify(rows) !== JSON.stringify(home.rows)) home.rows = rows;
}

export function skipFeatured() {
  const { candidates, featured } = home;
  if (!featured) return;
  home.featuredId = candidates[(candidates.indexOf(featured) + 1) % candidates.length].album.id;
}

/** On a visit: nothing to do on the first one when the app opened on the copy. */
export function visitPlayHistory() {
  if (historyRead) historyRead = false;
  else void refreshPlayHistory();
}

/**
 * Local listening history (gitea#202), reread on every visit: TIDAL's home page stays kept
 * in memory, but "Listened to in Seaglass" follows the plays made since. The section
 * only appears at the next full load if the history was empty.
 */
export async function refreshPlayHistory() {
  const asked = account;
  try {
    const history = await commands.playHistory();
    if (asked !== account) return;
    home.topPlayed = history.top;
    if (!home.rows) return;
    const items = history.recent.map((a) => ({ kind: "album" as const, ...a }));
    home.rows = home.rows
      .map((r) => (r.key === PLAY_HISTORY_KEY ? { ...r, items } : r))
      .filter((r) => r.key !== PLAY_HISTORY_KEY || r.items.length > 0);
  } catch (e) {
    console.warn("listening history", e);
  }
}
