// Listening history in the mock backend: play history, stats, recap, smart lists,
// ListenBrainz and Last.fm.

import { fx, params, type Handlers } from "./core";
import type {
  AlbumSummary,
  CustomSmartList,
  CustomSmartListInput,
  HistoryImport,
  LastFmStatus,
  ListenBrainzStatus,
  SmartPreset,
} from "../ipc";

let nextCustomSmartId = 2;
let customSmartLists: CustomSmartList[] = [
  {
    id: "smart-custom-0000000000000001",
    name: "Hi-Res favorites",
    rules: [{ kind: "liked", period: null }, { kind: "hiResOnly" }],
    sort: "recentlyLiked",
    limit: 50,
  },
];

const SMART_PRESETS: SmartPreset[] = [
  {
    list: "topMonth",
    rules: [{ kind: "playCount", op: "atLeast", count: 1, period: { kind: "lastDays", days: 30 } }],
    sort: "mostPlayed",
    limit: 50,
  },
  {
    list: "onRepeat",
    rules: [{ kind: "playCount", op: "atLeast", count: 3, period: { kind: "lastDays", days: 7 } }],
    sort: "mostPlayed",
    limit: 50,
  },
  {
    list: "forgotten",
    rules: [
      { kind: "playCount", op: "atLeast", count: 5, period: null },
      { kind: "notPlayedFor", months: 6 },
    ],
    sort: "mostPlayed",
    limit: 50,
  },
  {
    list: "neverPlayed",
    rules: [
      { kind: "liked", period: null },
      { kind: "playCount", op: "atMost", count: 0, period: null },
    ],
    sort: "recentlyLiked",
    limit: 100,
  },
];

function cloneInput(raw: unknown): CustomSmartListInput {
  return JSON.parse(JSON.stringify(raw)) as CustomSmartListInput;
}

/** Mock listening history (gitea#202): a few albums from the fixtures. */
export let playedAlbums: AlbumSummary[] = fx.search.albums.slice(0, 5);

// `?listenbrainz=1`: account connected; `=refused`: token refused since (gitea#431).
const lbParam = params.get("listenbrainz");
let listenbrainz: ListenBrainzStatus = {
  user: lbParam ? "seaglass-fan" : null,
  refused: lbParam === "refused",
  pending: lbParam ? 3 : 0,
};

// `?lastfm=1`: account connected; `=refused`: session refused; `=stopped`: build API credentials refused; `=pending`: waiting for browser auth (#154).
const lfmParam = params.get("lastfm");
const MOCK_LASTFM_AUTH_URL = "https://www.last.fm/api/auth/?api_key=mock&token=mock-token";
let lastfm: LastFmStatus = {
  user: lfmParam && lfmParam !== "pending" ? "seaglass-fan" : null,
  refused: lfmParam === "refused",
  stopped: lfmParam === "stopped",
  pending: lfmParam && lfmParam !== "pending" ? 2 : 0,
  authUrl: lfmParam === "pending" ? MOCK_LASTFM_AUTH_URL : null,
};

export const historyHandlers: Handlers = {
  play_history: () => ({ recent: playedAlbums, top: playedAlbums.slice(0, 2) }),
  clear_play_history: () => void (playedAlbums = []),
  // #346: only counts, nothing is added. Refuses the files the backend refuses.
  import_play_history: ({ text }) => {
    let plays: unknown;
    try {
      plays = JSON.parse(String(text)).plays;
    } catch {
      // Not JSON: refused below.
    }
    if (!Array.isArray(plays)) throw new Error("this file is not a Seaglass listening history");
    const added = Math.ceil(plays.length / 2);
    const known = plays.length - added;
    return { added, known, tooOld: 0, invalid: 0 } satisfies HistoryImport;
  },
  play_stats: ({ period }) => {
    if (playedAlbums.length === 0)
      return { plays: 0, seconds: 0, unknown: 0, tracks: [], albums: [], artists: [] };
    const scale =
      ({ week: 1, month: 4, year: 30, all: 40 } as Record<string, number>)[String(period)] ?? 1;
    const tracks = fx.search.tracks
      .slice(0, 12)
      .map((item, i) => ({ item, plays: (12 - i) * scale }));
    const artists = fx.search.artists
      .slice(0, 6)
      .map((a, i) => ({ item: a, plays: (9 - i) * scale }));
    return {
      plays: tracks.reduce((n, t) => n + t.plays, 0),
      seconds: tracks.reduce((n, t) => n + t.plays * t.item.duration, 0),
      unknown: period === "all" ? 37 : 0,
      tracks,
      albums: playedAlbums.map((item, i) => ({ item, plays: (8 - i) * scale })),
      artists,
    };
  },
  // Recap (gitea#417): the last two months and their year, with figures from the fixtures.
  recap_periods: () => {
    if (playedAlbums.length === 0) return [];
    const now = new Date();
    const prev = new Date(now.getFullYear(), now.getMonth() - 1, 1);
    const months = [now, prev].map((d) => ({ year: d.getFullYear(), month: d.getMonth() + 1 }));
    const out: { year: number; month: number | null }[] = [];
    for (const m of months) {
      if (out.at(-1)?.year !== m.year) out.push({ year: m.year, month: null });
      out.push(m);
    }
    return out;
  },
  recap: ({ month }) => {
    const scale = month == null ? 12 : 1;
    const tracks = fx.search.tracks
      .slice(0, 10)
      .map((item, i) => ({ item, plays: (14 - i) * scale }));
    const artists = fx.search.artists
      .slice(0, 6)
      .map((item, i) => ({ item, plays: (11 - i) * scale }));
    const hours = Array.from(
      { length: 24 },
      (_, h) => Math.round((h >= 8 ? 3 : 0) + (h >= 18 ? 6 : 0) + (h === 22 ? 4 : 0)) * scale,
    );
    const weekdays = [5, 4, 6, 4, 9, 12, 8].map((n) => n * scale);
    const days =
      month == null ? 12 : new Date(new Date().getFullYear(), Number(month), 0).getDate();
    const timeline = Array.from({ length: days }, (_, i) =>
      month == null ? 40 + ((i * 37) % 60) : (i * 7) % 5 === 0 ? 0 : 3 + ((i * 5) % 9),
    );
    return {
      plays: tracks.reduce((n, t) => n + t.plays, 0),
      seconds: tracks.reduce((n, t) => n + t.plays * t.item.duration, 0),
      unknown: 0,
      days: month == null ? 214 : 23,
      tracks,
      albums: playedAlbums.map((item, i) => ({ item, plays: (9 - i) * scale })),
      artists,
      newArtists: artists.slice(3).map((a) => ({ ...a, plays: a.plays - 3 })),
      newArtistCount: 7 * scale,
      newTrackCount: 31 * scale,
      weekdays,
      hours,
      topWeekday: 5,
      topHour: 22,
      timeline,
      // Hours spread over each day in proportion to that day's plays.
      grid: weekdays.map((w) => hours.map((h) => Math.round((h * w) / 60))),
      streak: month == null ? 19 : 9,
      topDay: { track: tracks[1].item, plays: 7, date: `${new Date().getFullYear()}-03-14` },
      firstTrack: tracks[4]?.item ?? null,
      audio: {
        known: 96 * scale,
        hires: 41 * scale,
        lossless: 49 * scale,
        lossy: 6 * scale,
        bitPerfect: 58 * scale,
        bitPerfectSeconds: 58 * 230 * scale,
        formats: [
          { codec: "flac", bitDepth: 16, sampleRate: 44100, plays: 49 * scale },
          { codec: "flac", bitDepth: 24, sampleRate: 96000, plays: 23 * scale },
          { codec: "flac", bitDepth: 24, sampleRate: 48000, plays: 12 * scale },
          { codec: "flac", bitDepth: 24, sampleRate: 192000, plays: 6 * scale },
          { codec: "mp4a.40.2", bitDepth: null, sampleRate: 44100, plays: 6 * scale },
        ],
      },
    };
  },
  // Smart lists (gitea#383): empty while the history is, like the real backend.
  smart_list: ({ list }) => {
    if (playedAlbums.length === 0) return [];
    const offset =
      ({ topMonth: 0, onRepeat: 2, forgotten: 4, neverPlayed: 6 } as Record<string, number>)[
        String(list)
      ] ?? 0;
    return fx.search.tracks.slice(offset, offset + 8);
  },
  custom_smart_lists: () => customSmartLists,
  custom_smart_list: ({ id }) => customSmartLists.find((l) => l.id === String(id)) ?? null,
  create_custom_smart_list: ({ input }) => {
    const clean = cloneInput(input);
    const id = `smart-custom-${String(nextCustomSmartId++).padStart(16, "0")}`;
    const created: CustomSmartList = { id, ...clean };
    customSmartLists = [...customSmartLists, created];
    return created;
  },
  update_custom_smart_list: ({ id, input }) => {
    const clean = cloneInput(input);
    const target = String(id);
    const existing = customSmartLists.find((l) => l.id === target);
    if (!existing) throw new Error("smart list not found");
    const updated: CustomSmartList = { id: target, ...clean };
    customSmartLists = customSmartLists.map((l) => (l.id === target ? updated : l));
    return updated;
  },
  delete_custom_smart_list: ({ id }) => {
    customSmartLists = customSmartLists.filter((l) => l.id !== String(id));
  },
  custom_smart_list_tracks: ({ id }) => {
    const list = customSmartLists.find((l) => l.id === String(id));
    if (!list || playedAlbums.length === 0) return [];
    let tracks = [...fx.search.tracks];
    for (const rule of list.rules) {
      if (rule.kind === "hiResOnly") tracks = tracks.filter((t) => t.hires);
      if (rule.kind === "explicit") tracks = tracks.filter((t) => t.explicit === rule.explicit);
    }
    return tracks.slice(0, list.limit);
  },
  smart_list_presets: () => SMART_PRESETS,
  // A token containing "bad" is refused, as by `validate-token`.
  listenbrainz_status: () => listenbrainz,
  listenbrainz_connect: ({ token }) => {
    const value = String(token).trim();
    if (!value || /\s/.test(value)) throw "jeton ListenBrainz invalide : collez-le tel quel";
    if (value.includes("bad"))
      throw "jeton refusé par ListenBrainz : copiez-le depuis vos réglages ListenBrainz";
    listenbrainz = { user: "seaglass-fan", refused: false, pending: listenbrainz.pending };
    return listenbrainz;
  },
  listenbrainz_disconnect: () => (listenbrainz = { user: null, refused: false, pending: 0 }),
  lastfm_status: () => lastfm,
  lastfm_auth_start: () => (lastfm = { ...lastfm, authUrl: MOCK_LASTFM_AUTH_URL }),
  lastfm_auth_finish: () =>
    (lastfm = {
      user: "seaglass-fan",
      refused: false,
      stopped: false,
      pending: lastfm.pending,
      authUrl: null,
    }),
  lastfm_auth_cancel: () => (lastfm = { ...lastfm, authUrl: null }),
  lastfm_disconnect: () =>
    (lastfm = { user: null, refused: false, stopped: false, pending: 0, authUrl: null }),
};
