// Library of the demo account: likes, playlists, folders, "Save for later" and blocks, all of which
// the app can change. Kept in memory: every start of the server begins again from the catalog.
import { randomUUID } from "node:crypto";

export const USER_ID = 4242;

const DAY = 86_400_000;
const iso = (ms) => new Date(ms).toISOString();

let last = 0;
/** Version of a list: the time of its last change, always later than the one before, like TIDAL's
 *  ETags. From one start to the next too, so what the app kept is out of date. */
const version = () => (last = Math.max(Date.now(), last + 1));

/** Ids with the date they were added, the most recent first. */
class DatedIds {
  constructor(entries = []) {
    this.entries = entries;
    this.updated = version();
  }

  get ids() {
    return this.entries.map((e) => e.id);
  }

  add(id) {
    if (this.ids.includes(id)) return;
    this.entries.unshift({ id, addedAt: Date.now() });
    this.updated = version();
  }

  remove(id) {
    this.entries = this.entries.filter((e) => e.id !== id);
    this.updated = version();
  }
}

const dated = (ids) => new DatedIds(ids.map((id, i) => ({ id, addedAt: Date.now() - i * DAY })));

export class Library {
  constructor(catalog) {
    this.catalog = catalog;
    const { tracks, albums, artists, playlists, mixes } = catalog.library;
    this.favorites = {
      tracks: new DatedIds(tracks.map(({ id, addedAt }) => ({ id, addedAt }))),
      albums: dated(albums.map((a) => a.id)),
      artists: dated(artists.map((a) => a.id)),
      playlists: dated(playlists.filter((p) => !p.mine).map((p) => p.uuid)),
      mixes: dated(mixes.map((m) => m.id)),
    };
    this.blocks = { tracks: dated([]), artists: dated([]) };
    /** `<type>/<id>`, as in the official API. */
    this.later = dated(["albums/1006", "tracks/100204", "artists/4"]);
    this.playlists = new Map(
      catalog.playlists.map((p) => [p.uuid, { ...p, folder: null, updated: version() }]),
    );
    /** Id → name. */
    this.folders = new Map();
  }

  /** Playlist in TIDAL's v1 shape. */
  rawPlaylist(p) {
    return {
      uuid: p.uuid,
      title: p.title,
      description: p.description,
      squareImage: p.image,
      numberOfTracks: p.tracks.length,
      numberOfVideos: 0,
      duration: p.tracks.reduce((sum, t) => sum + this.catalog.tracks.get(t.id).duration, 0),
      type: p.mine ? "USER" : "EDITORIAL",
      creator: { id: p.mine ? USER_ID : 0 },
      lastUpdated: iso(p.updated),
    };
  }

  /** Playlists created by the user, then the followed ones. */
  shownPlaylists() {
    const all = [...this.playlists.values()];
    const followed = this.favorites.playlists.ids.map((uuid) => this.playlists.get(uuid));
    return [...all.filter((p) => p.mine), ...followed.filter(Boolean)];
  }

  createPlaylist(title, description, folder) {
    const playlist = {
      uuid: randomUUID(),
      title,
      description,
      image: null,
      mine: true,
      tracks: [],
      folder: this.folders.has(folder) ? folder : null,
      updated: version(),
    };
    // First, like the most recent one on TIDAL.
    this.playlists = new Map([[playlist.uuid, playlist], ...this.playlists]);
    return playlist;
  }

  /** Adds known tracks at `at` (the end by default); returns the ids added. */
  addTracks(playlist, ids, { at = playlist.tracks.length, skipDuplicates }) {
    const there = new Set(playlist.tracks.map((t) => t.id));
    const added = ids.filter((id) => {
      if (!this.catalog.tracks.has(id) || (skipDuplicates && there.has(id))) return false;
      there.add(id);
      return true;
    });
    const entries = added.map((id) => ({ id, addedAt: Date.now() }));
    playlist.tracks.splice(at, 0, ...entries);
    playlist.updated = version();
    return added;
  }

  removeTracks(playlist, indices) {
    playlist.tracks = playlist.tracks.filter((_, i) => !indices.includes(i));
    playlist.updated = version();
  }

  moveTrack(playlist, from, to) {
    const [track] = playlist.tracks.splice(from, 1);
    if (track) playlist.tracks.splice(to, 0, track);
    playlist.updated = version();
  }

  editPlaylist(playlist, title, description) {
    Object.assign(playlist, { title, description, updated: version() });
  }

  createFolder(name) {
    const id = randomUUID();
    this.folders.set(id, name);
    return id;
  }

  /** `trns`: `trn:playlist:<uuid>` and `trn:folder:<id>`, separated by commas. */
  file(trns, folder) {
    for (const [kind, id] of parseTrns(trns)) {
      const playlist = kind === "playlist" && this.playlists.get(id);
      if (playlist) playlist.folder = this.folders.has(folder) ? folder : null;
    }
  }

  remove(trns) {
    for (const [kind, id] of parseTrns(trns)) {
      if (kind === "folder") this.folders.delete(id);
      else if (this.playlists.get(id)?.mine) this.playlists.delete(id);
      else this.favorites.playlists.remove(id);
    }
  }
}

const parseTrns = (trns) =>
  (trns ?? "")
    .split(",")
    .filter(Boolean)
    .map((trn) => trn.split(":").slice(1));
