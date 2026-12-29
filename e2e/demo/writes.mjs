// Routes of the demo server that change the library (`library.mjs`): what the app sends is
// described in `src-tauri/src/tidal/` (`collection.rs`, `folders.rs`, `later.rs`, `blocks.rs`).
import { json, missing, OPEN, route, V1, V2 } from "../http.mjs";

const done = () => json({});
const numbers = (text) => (text ?? "").split(",").filter(Boolean).map(Number);

/** Form fields that carry the id: `trackIds`, `albumIds`, `artistIds`, `uuids`… */
const formIds = (body) => {
  for (const [name, value] of new URLSearchParams(body)) {
    if (name === "uuids") return value.split(",");
    if (/^(track|album|artist)Ids?$/.test(name)) return numbers(value);
  }
  return [];
};

export function writeRoutes(library) {
  const { favorites, later } = library;

  /** Change of one of the user's playlists: refused, like on TIDAL, without its current ETag. */
  const change = (apply) => (m, _url, body, req) => {
    const playlist = library.playlists.get(m[1]);
    if (!playlist?.mine) return missing();
    if (req.headers["if-none-match"] !== `"${playlist.updated}"`) {
      return json({ status: 412, userMessage: "the playlist has changed" }, 412);
    }
    return json(apply(playlist, new URLSearchParams(body), m) ?? {});
  };

  /** Request whose parameters are in the query (v2 API). */
  const query = (apply) => (_m, url) => json(apply(url.searchParams) ?? {});

  const laterIds = (body) => JSON.parse(body).data.map(({ id, type }) => `${type}/${id}`);

  return [
    // Favorites and blocks.
    [
      "POST",
      route(V1, "users/\\d+/(favorites|blocks)/(tracks|albums|artists|playlists)"),
      (m, _url, body) => {
        const list = library[m[1]][m[2]];
        if (!list) return missing();
        // From the last to the first: the first one asked ends up the most recent.
        for (const id of formIds(body).reverse()) list.add(id);
        return done();
      },
    ],
    [
      "DELETE",
      route(V1, "users/\\d+/(favorites|blocks)/(tracks|albums|artists|playlists)/([\\w,-]+)"),
      (m) => {
        const list = library[m[1]][m[2]];
        if (!list) return missing();
        for (const id of m[2] === "playlists" ? m[3].split(",") : numbers(m[3])) list.remove(id);
        return done();
      },
    ],
    [
      "PUT",
      route(V2, "favorites/mixes/add"),
      query((q) =>
        q
          .get("mixIds")
          .split(",")
          .forEach((id) => favorites.mixes.add(id)),
      ),
    ],
    [
      "PUT",
      route(V2, "favorites/mixes/remove"),
      query((q) =>
        q
          .get("mixIds")
          .split(",")
          .forEach((id) => favorites.mixes.remove(id)),
      ),
    ],

    // "Save for later".
    [
      "POST",
      route(OPEN, "userCollectionSaveForLaters/me/relationships/items"),
      (_m, _url, body) => {
        for (const id of laterIds(body)) later.add(id);
        return done();
      },
    ],
    [
      "DELETE",
      route(OPEN, "userCollectionSaveForLaters/me/relationships/items"),
      (_m, _url, body) => {
        for (const id of laterIds(body)) later.remove(id);
        return done();
      },
    ],

    // Playlists.
    [
      "POST",
      route(V1, "playlists/([\\w-]+)"),
      change((p, form) => library.editPlaylist(p, form.get("title"), form.get("description"))),
    ],
    [
      "POST",
      route(V1, "playlists/([\\w-]+)/items"),
      change((p, form) => {
        const at = form.has("toIndex") ? Number(form.get("toIndex")) : undefined;
        const skipDuplicates = form.get("onDupes") === "SKIP";
        const ids = numbers(form.get("trackIds"));
        return { addedItemIds: library.addTracks(p, ids, { at, skipDuplicates }) };
      }),
    ],
    [
      "POST",
      route(V1, "playlists/([\\w-]+)/items/(\\d+)"),
      change((p, form, m) => library.moveTrack(p, Number(m[2]), Number(form.get("toIndex")))),
    ],
    [
      "DELETE",
      route(V1, "playlists/([\\w-]+)/items/([\\d,]+)"),
      change((p, _form, m) => library.removeTracks(p, numbers(m[2]))),
    ],

    // Creating and deleting playlists, folders.
    [
      "PUT",
      route(V2, "my-collection/playlists/folders/create-playlist"),
      query((q) => {
        const p = library.createPlaylist(q.get("name"), q.get("description"), q.get("folderId"));
        return { trn: `trn:playlist:${p.uuid}`, data: { uuid: p.uuid } };
      }),
    ],
    [
      "PUT",
      route(V2, "my-collection/playlists/folders/create-folder"),
      query((q) => {
        const name = q.get("name");
        const id = library.createFolder(name);
        library.file(q.get("trns"), id);
        return { itemType: "FOLDER", trn: `trn:folder:${id}`, name, data: { id, name } };
      }),
    ],
    [
      "PUT",
      route(V2, "my-collection/playlists/folders/rename"),
      query((q) => {
        const id = q.get("trn").replace("trn:folder:", "");
        if (library.folders.has(id)) library.folders.set(id, q.get("name"));
      }),
    ],
    [
      "PUT",
      route(V2, "my-collection/playlists/folders/move"),
      query((q) => library.file(q.get("trns"), q.get("folderId"))),
    ],
    [
      "PUT",
      route(V2, "my-collection/playlists/folders/remove"),
      query((q) => library.remove(q.get("trns"))),
    ],
  ];
}
