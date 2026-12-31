// Fake TIDAL server of the demo app: the invented catalog of the website demo, its covers, and a
// library the app can change. Reads are here, what changes the library in `writes.mjs`.
// Shapes: `docs/tidal.md` and the parsers of `src-tauri/src/tidal/`.
import { json, playLogRoute, missing, OPEN, route, serve, tokenRoute, V1, V2 } from "../http.mjs";
import { cover, loadCatalog } from "./catalog.mjs";
import { Library, USER_ID } from "./library.mjs";
import { biography, credits, lyrics, nextArtist } from "./texts.mjs";
import { writeRoutes } from "./writes.mjs";

/** Also in the `csp` of `tauri.demo.conf.json`. Fixed: the app keeps the addresses of covers from
 *  one launch to the next (queue, saved pages). */
export const PORT = 4791;

const SESSION = { userId: USER_ID, countryCode: "CH" };
/** Modules of `pages/album`, recognized by these ids (`tidal/album_related.rs`). */
const BY_ARTIST_MODULE = "3f410242-777b-43b6-9acf-6ed91cb95327";

const iso = (ms) => new Date(ms).toISOString();

/** The part of `items` that `limit` and `offset` ask for. */
function page(items, url) {
  const offset = Number(url.searchParams.get("offset") ?? 0);
  const limit = Number(url.searchParams.get("limit") ?? 100);
  const shown = items.slice(offset, offset + limit);
  return { limit, offset, totalNumberOfItems: items.length, items: shown };
}

/** Answer with an ETag: 304 if the app already has this version. */
function versioned(updated, body, req) {
  const etag = `"${updated}"`;
  return req.headers["if-none-match"] === etag
    ? json(null, 304, { etag })
    : json(body, 200, { etag });
}

/** A fixed order that looks shuffled, for the radio of `seed`. */
const shuffled = (items, seed) =>
  [...items].sort((a, b) => ((a.id * 31 + seed) % 97) - ((b.id * 31 + seed) % 97) || a.id - b.id);

/** Stream of a track. Never opened: the fake engine only reads its length and sample rate
 *  (`src-tauri/src/e2e/engine.rs`). */
function playback(track, url) {
  const hires =
    track.mediaMetadata.tags.includes("HIRES_LOSSLESS") &&
    url.searchParams.get("audioquality") === "HI_RES_LOSSLESS";
  const sampleRate = hires ? 96_000 : 44_100;
  const manifest = {
    mimeType: "audio/flac",
    codecs: "flac",
    encryptionType: "NONE",
    urls: [`https://demo.invalid/${track.id}.flac?seconds=${track.duration}&rate=${sampleRate}`],
  };
  return {
    trackId: track.id,
    assetPresentation: "FULL",
    audioMode: "STEREO",
    audioQuality: hires ? "HI_RES_LOSSLESS" : "LOSSLESS",
    manifestMimeType: "application/vnd.tidal.bts",
    manifest: Buffer.from(JSON.stringify(manifest)).toString("base64"),
    bitDepth: hires ? 24 : 16,
    sampleRate,
    trackReplayGain: -7.2,
    trackPeakAmplitude: 0.97,
    albumReplayGain: -7.8,
    albumPeakAmplitude: 0.99,
  };
}

function readRoutes(catalog, library) {
  const { artists, albums, albumTracks, tracks, topTracks, mixes } = catalog;
  const allTracks = [...tracks.values()];
  const track = (id) => tracks.get(id);
  /** Handler of a path whose first group is a numeric id of `map`. */
  const one = (map, body) => (m, url, _body, req) => {
    const item = map.get(Number(m[1]));
    return item ? json(body(item, url, req)) : missing();
  };
  const own = (artist, wanted = () => true) =>
    [...albums.values()]
      .filter((a) => a.artists[0].id === artist.id && wanted(a))
      .sort((a, b) => b.releaseDate.localeCompare(a.releaseDate));
  const isSingle = (album) => album.type !== "ALBUM";

  const artistAlbums = (artist, url) => {
    switch (url.searchParams.get("filter")) {
      case "EPSANDSINGLES":
        return page(own(artist, isSingle), url);
      // "Appears on": the albums of the artist after this one.
      case "COMPILATIONS":
        return page(own(nextArtist(artist, artists)), url);
      default:
        return page(
          own(artist, (a) => !isSingle(a)),
          url,
        );
    }
  };

  /** Mix, with its images at their full address, as TIDAL gives them. */
  const rawMix = (mix, req) => {
    const at = (size) => ({
      url: `http://${req.headers.host}/resources.tidal.com/images/${mix.image.replaceAll("-", "/")}/${size}x${size}.jpg`,
    });
    return {
      id: mix.id,
      title: mix.title,
      subTitle: mix.subtitle,
      images: { SMALL: at(320), MEDIUM: at(640), LARGE: at(1500) },
      mixType: mix.mixType,
    };
  };

  /** Item of the home of the website demo, in the shape of TIDAL's feed. */
  const homeItem = (item, req) => {
    const data = {
      album: () => albums.get(item.id),
      artist: () => artists.get(item.id),
      playlist: () => library.rawPlaylist(library.playlists.get(item.uuid)),
      mix: () => rawMix(mixes.get(item.id), req),
    }[item.kind];
    return { type: item.kind.toUpperCase(), data: data() };
  };

  /** Home in two pages, like the real one. */
  const home = (url, req) => {
    const middle = Math.ceil(catalog.home.length / 2);
    const first = !url.searchParams.get("cursor");
    const rows = first ? catalog.home.slice(0, middle) : catalog.home.slice(middle);
    return {
      items: rows.map((row) => ({
        moduleId: row.key,
        title: row.title,
        items: row.items.map((item) => homeItem(item, req)),
      })),
      page: { cursor: first ? "second-page" : null },
    };
  };

  const search = (url) => {
    const found = catalog.search(url.searchParams.get("query") ?? "");
    return {
      tracks: page(
        found.tracks.map((t) => track(t.id)),
        url,
      ),
      albums: page(
        found.albums.map((a) => albums.get(a.id)),
        url,
      ),
      artists: page(
        found.artists.map((a) => artists.get(a.id)),
        url,
      ),
      playlists: page(
        found.playlists.map((p) => library.rawPlaylist(library.playlists.get(p.uuid))),
        url,
      ),
    };
  };

  /** Handler of a path whose first group is a playlist. */
  const playlist = (body) => (m, url, _body, req) => {
    const found = library.playlists.get(m[1]);
    return found ? versioned(found.updated, body(found, url), req) : missing();
  };
  const playlistTracks = (p) =>
    p.tracks.map((t) => ({ ...track(t.id), dateAdded: iso(t.addedAt) }));
  const asItem = (item) => ({ item, type: "track" });

  /** Favorites or blocks: `{created, item}`, the most recent first. */
  const listed = (list, find, url) =>
    page(
      list.entries.map((e) => ({ created: iso(e.addedAt), item: find(e.id) })),
      url,
    );
  const strings = (list) => list.ids.map(String);

  const folderItem = (id, name) => ({
    itemType: "FOLDER",
    trn: `trn:folder:${id}`,
    name,
    parent: null,
    data: { id, name },
  });
  const filedPlaylist = (p) => ({
    itemType: "PLAYLIST",
    trn: `trn:playlist:${p.uuid}`,
    name: p.title,
    parent: p.folder ? { id: p.folder, name: library.folders.get(p.folder) } : null,
    data: library.rawPlaylist(p),
  });
  const folders = () => [...library.folders].map(([id, name]) => folderItem(id, name));
  const folderContents = (url) => {
    const folder = url.searchParams.get("folderId") ?? "root";
    const inside = library
      .shownPlaylists()
      .filter((p) => (p.folder ?? "root") === folder)
      .map(filedPlaylist);
    if (folder !== "root") return inside;
    return url.searchParams.get("includeOnly") === "FOLDER" ? folders() : [...folders(), ...inside];
  };

  const contributions = (artist) =>
    allTracks.flatMap((t) => {
      const roles = credits(t, artists)
        .filter((c) => c.contributors.some((p) => p.id === artist.id))
        .map((c) => ({ name: c.type, category: c.type, categoryId: 1 }));
      return roles.length ? [{ type: "track", item: t, roles }] : [];
    });

  return [
    // Covers, any size: the same drawing. `*`: the shared card draws them on a canvas.
    [
      "GET",
      /^\/resources\.tidal\.com\/images\/([a-z0-9/]+)\/(?:\d+x\d+|origin)\.jpg$/,
      (m) => {
        const file = cover(m[1].replaceAll("/", "-"));
        const headers = { "content-type": "image/svg+xml", "access-control-allow-origin": "*" };
        return file ? json(file, 200, headers) : missing();
      },
    ],

    // Home, feed, search.
    ["GET", route(V2, "home/feed/static"), (_m, url, _b, req) => json(home(url, req))],
    [
      "GET",
      route(V2, "feed/activities"),
      () =>
        json({
          activities: catalog.feed.map(({ occurredAt, seen, item }) => ({
            followableActivity: {
              activityType: "NEW_ALBUM_RELEASE",
              occurredAt: iso(occurredAt),
              album: albums.get(item.id),
            },
            seen,
          })),
          stats: { totalNotSeenActivities: catalog.feed.filter((f) => !f.seen).length },
        }),
    ],
    ["GET", route(V1, "search"), (_m, url) => json(search(url))],

    // Albums.
    [
      "GET",
      route(V1, "albums"),
      (_m, url) => {
        const ids = url.searchParams.get("ids");
        // By barcode (`upc=`): none here.
        if (!ids) return json(page([], url));
        return json(ids.split(",").flatMap((id) => albums.get(Number(id)) ?? []));
      },
    ],
    ["GET", route(V1, "albums/(\\d+)"), one(albums, (a) => a)],
    [
      "GET",
      route(V1, "albums/(\\d+)/tracks"),
      one(albums, (a, url) => page(albumTracks.get(a.id), url)),
    ],
    [
      "GET",
      route(V1, "albums/(\\d+)/items/credits"),
      one(albums, (a, url) =>
        page(
          albumTracks.get(a.id).map((t) => ({ ...asItem(t), credits: credits(t, artists) })),
          url,
        ),
      ),
    ],
    [
      "GET",
      route(V1, "pages/album"),
      (_m, url) => {
        const album = albums.get(Number(url.searchParams.get("albumId")));
        if (!album) return missing();
        const byArtist = {
          type: "ALBUM_LIST",
          showMore: { apiPath: `pages/data/${BY_ARTIST_MODULE}` },
          pagedList: { items: own(album.artists[0]) },
        };
        return json({ rows: [{ modules: [byArtist] }] });
      },
    ],

    // Artists.
    ["GET", route(V1, "artists/(\\d+)"), one(artists, (a) => a)],
    [
      "GET",
      route(V1, "artists/(\\d+)/toptracks"),
      one(artists, (a, url) => page(topTracks.get(a.id).map(track), url)),
    ],
    ["GET", route(V1, "artists/(\\d+)/albums"), one(artists, artistAlbums)],
    ["GET", route(V1, "artists/(\\d+)/bio"), one(artists, (a) => biography(a, own(a), artists))],
    [
      "GET",
      route(V1, "artists/(\\d+)/similar"),
      one(artists, (a, url) =>
        page(
          [...artists.values()].filter((x) => x.id !== a.id),
          url,
        ),
      ),
    ],
    [
      "GET",
      route(V1, "artists/(\\d+)/radio"),
      one(artists, (a, url) => page(shuffled(allTracks, a.id), url)),
    ],
    [
      "GET",
      route(V1, "pages/contributor"),
      (_m, url) => {
        const artist = artists.get(Number(url.searchParams.get("artistId")));
        if (!artist) return missing();
        const items = contributions(artist);
        const pagedList = { items, totalNumberOfItems: items.length };
        return json({
          rows: [
            { modules: [{ type: "CONTRIBUTOR_HEADER", artist }] },
            { modules: [{ type: "ITEM_LIST_WITH_ROLES", pagedList }] },
          ],
        });
      },
    ],

    // Tracks.
    [
      "GET",
      route(V1, "tracks"),
      (_m, url) =>
        json(
          page(
            allTracks.filter((t) => t.isrc === url.searchParams.get("isrc")),
            url,
          ),
        ),
    ],
    ["GET", route(V1, "tracks/(\\d+)"), one(tracks, (t) => t)],
    ["GET", route(V1, "tracks/(\\d+)/credits"), one(tracks, (t) => credits(t, artists))],
    ["GET", route(V1, "tracks/(\\d+)/playbackinfopostpaywall"), one(tracks, playback)],
    [
      "GET",
      route(V1, "tracks/(\\d+)/lyrics"),
      (m) => {
        const found = tracks.has(Number(m[1])) && lyrics(track(Number(m[1])));
        return found ? json(found) : missing();
      },
    ],
    [
      "GET",
      route(V1, "tracks/(\\d+)/radio"),
      one(tracks, (t, url) =>
        page([t, ...shuffled(allTracks, t.id).filter((x) => x.id !== t.id)], url),
      ),
    ],

    // Mixes.
    [
      "GET",
      route(V1, "pages/mix"),
      (_m, url, _b, req) => {
        const mix = mixes.get(url.searchParams.get("mixId"));
        if (!mix) return missing();
        return json({ rows: [{ modules: [{ type: "MIX_HEADER", mix: rawMix(mix, req) }] }] });
      },
    ],
    [
      "GET",
      route(V1, "mixes/(\\w+)/items"),
      (m, url) => {
        const mix = mixes.get(m[1]);
        return mix ? json(page(mix.tracks.map(track).map(asItem), url)) : missing();
      },
    ],
    [
      "GET",
      route(V2, "favorites/mixes"),
      (_m, _url, _b, req) =>
        json({
          items: library.favorites.mixes.ids.map((id) => rawMix(mixes.get(id), req)),
          cursor: null,
        }),
    ],
    [
      "GET",
      route(V2, "favorites/mixes/ids"),
      () => json({ content: library.favorites.mixes.ids, cursor: null }),
    ],

    // Playlists and their folders.
    ["GET", route(V1, "playlists/([\\w-]+)"), playlist((p) => library.rawPlaylist(p))],
    [
      "GET",
      route(V1, "playlists/([\\w-]+)/tracks"),
      playlist((p, url) => page(playlistTracks(p), url)),
    ],
    [
      "GET",
      route(V1, "playlists/([\\w-]+)/items"),
      playlist((p, url) => page(playlistTracks(p).map(asItem), url)),
    ],
    [
      "GET",
      route(V1, "playlists/([\\w-]+)/recommendations/items"),
      playlist((p, url) => {
        const there = new Set(p.tracks.map((t) => t.id));
        const others = shuffled(allTracks, p.tracks.length).filter((t) => !there.has(t.id));
        return page(others.map(asItem), url);
      }),
    ],
    [
      "GET",
      route(V2, "my-collection/playlists/folders"),
      (_m, url) => json({ items: folderContents(url), cursor: null }),
    ],
    [
      "GET",
      route(V2, "my-collection/playlists/folders/flattened"),
      () =>
        json({
          items: [...folders(), ...library.shownPlaylists().map(filedPlaylist)],
          cursor: null,
        }),
    ],

    // Library.
    [
      "GET",
      route(V1, "users/\\d+/favorites/ids"),
      () =>
        json({
          TRACK: strings(library.favorites.tracks),
          ALBUM: strings(library.favorites.albums),
          ARTIST: strings(library.favorites.artists),
          PLAYLIST: strings(library.favorites.playlists),
        }),
    ],
    [
      "GET",
      route(V1, "users/\\d+/(favorites|blocks)/(tracks|albums|artists)"),
      (m, url, _b, req) => {
        const list = library[m[1]][m[2]];
        return list
          ? versioned(
              list.updated,
              listed(list, (id) => catalog[m[2]].get(id), url),
              req,
            )
          : missing();
      },
    ],
    [
      "GET",
      route(V1, "users/\\d+/playlistsAndFavoritePlaylists"),
      (_m, url) =>
        json(
          page(
            library.shownPlaylists().map((p) => ({
              type: p.mine ? "USER_CREATED" : "USER_FAVORITE",
              playlist: library.rawPlaylist(p),
            })),
            url,
          ),
        ),
    ],
    [
      "GET",
      route(OPEN, "userCollectionSaveForLaters/me/relationships/items"),
      () =>
        json({
          data: library.later.entries.map((e) => {
            const [type, id] = e.id.split("/");
            return { id, type, meta: { addedAt: iso(e.addedAt) } };
          }),
          links: {},
        }),
    ],
  ];
}

/** `port` 0: any free one, for the tests. */
export async function startDemoServer(port = PORT) {
  const catalog = await loadCatalog();
  const library = new Library(catalog);
  const routes = [
    tokenRoute(SESSION),
    ["GET", route(V1, "sessions"), () => json(SESSION)],
    playLogRoute,
    ...readRoutes(catalog, library),
    ...writeRoutes(library),
  ];
  return { ...(await serve(routes, port)), catalog, library };
}
