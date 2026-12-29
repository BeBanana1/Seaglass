// The demo server alone, without the app: its catalog holds together, and its library takes the
// changes the way the app sends them.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { startDemoServer } from "./server.mjs";
import { lyrics } from "./texts.mjs";

const API = "api.tidal.com/v1";
const API2 = "api.tidal.com/v2";
const FOLDERS = `${API2}/my-collection/playlists/folders`;
const LATER = "openapi.tidal.com/v2/userCollectionSaveForLaters/me/relationships/items";

let server;
let token;

const ask = (path, { method = "GET", form, json, etag } = {}) =>
  fetch(`${server.url}/${path}`, {
    method,
    headers: {
      ...(token && { authorization: `Bearer ${token}` }),
      ...(etag && { "if-none-match": etag }),
    },
    body: form ? new URLSearchParams(form) : json && JSON.stringify(json),
  });

const read = async (path, options) => {
  const resp = await ask(path, options);
  assert.equal(resp.status, 200, `${options?.method ?? "GET"} ${path}`);
  return resp.json();
};

before(async () => {
  server = await startDemoServer(0);
  const session = await read("auth.tidal.com/v1/oauth2/token", {
    method: "POST",
    form: { grant_type: "refresh_token", refresh_token: "e2e-refresh-token" },
  });
  token = session.access_token;
});

after(() => server?.close());

/** Every image id and address found in an answer. */
function images(value, found = new Set()) {
  if (Array.isArray(value)) value.forEach((v) => images(v, found));
  else if (value && typeof value === "object") {
    for (const [name, v] of Object.entries(value)) {
      if (["cover", "picture", "squareImage"].includes(name) && v) {
        found.add(`${server.url}/resources.tidal.com/images/${v.replaceAll("-", "/")}/320x320.jpg`);
      } else if (name === "url") found.add(v);
      else images(v, found);
    }
  }
  return found;
}

test("nothing is answered without the token", async () => {
  const resp = await fetch(`${server.url}/${API}/albums/1001`);
  assert.equal(resp.status, 401);
});

test("every cover of the home and of the catalog is served", async () => {
  const pages = await Promise.all([
    read(`${API2}/home/feed/static`),
    read(`${API2}/home/feed/static?cursor=second-page`),
    read(`${API2}/favorites/mixes`),
    read(`${API}/users/4242/playlistsAndFavoritePlaylists`),
    ...[...server.catalog.artists.keys()].map((id) => read(`${API}/artists/${id}`)),
    ...[...server.catalog.albums.keys()].map((id) => read(`${API}/albums/${id}`)),
  ]);
  const found = images(pages);
  assert.ok(found.size >= 16, `${found.size} covers`);
  for (const url of found) {
    const resp = await fetch(url);
    assert.equal(resp.status, 200, url);
    assert.equal(resp.headers.get("content-type"), "image/svg+xml");
    await resp.arrayBuffer();
  }
});

test("each album has the tracks and the length it announces", async () => {
  for (const id of server.catalog.albums.keys()) {
    const album = await read(`${API}/albums/${id}`);
    const { items } = await read(`${API}/albums/${id}/tracks`);
    assert.equal(items.length, album.numberOfTracks);
    assert.equal(
      items.reduce((sum, t) => sum + t.duration, 0),
      album.duration,
    );
  }
});

test("a stream says how long its track lasts", async () => {
  const track = await read(`${API}/tracks/100102`);
  const info = await read(
    `${API}/tracks/100102/playbackinfopostpaywall?audioquality=HI_RES_LOSSLESS`,
  );
  const [address] = JSON.parse(Buffer.from(info.manifest, "base64")).urls;
  assert.match(address, /^https:/);
  assert.equal(new URL(address).searchParams.get("seconds"), String(track.duration));
  assert.equal(info.bitDepth, 24);
});

test("a like is listed first, and changes the version of the list", async () => {
  const path = `${API}/users/4242/favorites/tracks`;
  const first = await ask(path);
  const etag = first.headers.get("etag");
  await first.arrayBuffer();
  assert.equal((await ask(path, { etag })).status, 304);
  await read(path, { method: "POST", form: { trackIds: "100105", onArtifactNotFound: "FAIL" } });
  const changed = await ask(path, { etag });
  assert.equal(changed.status, 200);
  assert.equal((await changed.json()).items[0].item.id, 100105);
  await read(`${path}/100105`, { method: "DELETE" });
  const ids = await read(`${API}/users/4242/favorites/ids`);
  assert.ok(!ids.TRACK.includes("100105"));
});

test("a playlist is created, filled, sorted, filed and deleted", async () => {
  const created = await read(`${FOLDERS}/create-playlist?name=Mine&description=&folderId=root`, {
    method: "PUT",
  });
  const path = `${API}/playlists/${created.data.uuid}`;
  const change = async (at, options) => {
    const head = await ask(path);
    await head.arrayBuffer();
    return read(`${path}${at}`, { ...options, etag: head.headers.get("etag") });
  };
  const add = (trackIds) =>
    change("/items", { method: "POST", form: { trackIds, onDupes: "SKIP" } });
  const tracks = async () => (await read(`${path}/tracks`)).items.map((t) => t.id);

  assert.deepEqual((await add("100101,100102,100103")).addedItemIds, [100101, 100102, 100103]);
  // Already there, and twice in the same request.
  assert.deepEqual((await add("100102,100201,100201")).addedItemIds, [100201]);
  await change("/items/0", { method: "POST", form: { toIndex: "2" } });
  assert.deepEqual(await tracks(), [100102, 100103, 100101, 100201]);
  await change("/items/0,3", { method: "DELETE" });
  assert.deepEqual(await tracks(), [100103, 100101]);
  const stale = await ask(path, { method: "POST", form: { title: "No" }, etag: '"1"' });
  assert.equal(stale.status, 412);

  const trn = `trn:playlist:${created.data.uuid}`;
  const folder = await read(`${FOLDERS}/create-folder?name=Folder&folderId=root&trns=${trn}`, {
    method: "PUT",
  });
  const inside = await read(`${FOLDERS}?folderId=${folder.data.id}`);
  assert.deepEqual(
    inside.items.map((i) => i.trn),
    [trn],
  );
  await read(`${FOLDERS}/remove?trns=${trn},${folder.trn}`, { method: "PUT" });
  assert.equal((await ask(path)).status, 404);
  assert.deepEqual((await read(`${FOLDERS}?folderId=root&includeOnly=FOLDER`)).items, []);
});

test("a character cut between two chunks of a request is kept", async () => {
  const query = "name=Before&description=&folderId=root";
  const { data } = await read(`${FOLDERS}/create-playlist?${query}`, { method: "PUT" });
  const path = `${API}/playlists/${data.uuid}`;
  const head = await ask(path);
  await head.arrayBuffer();
  const bytes = Buffer.from("title=Été&description=");
  const cut = bytes.indexOf(0xc3) + 1;
  const resp = await fetch(`${server.url}/${path}`, {
    method: "POST",
    headers: { authorization: `Bearer ${token}`, "if-none-match": head.headers.get("etag") },
    duplex: "half",
    body: new ReadableStream({
      async start(controller) {
        controller.enqueue(bytes.subarray(0, cut));
        // Long enough to leave in a chunk of its own.
        await new Promise((r) => setTimeout(r, 50));
        controller.enqueue(bytes.subarray(cut));
        controller.close();
      },
    }),
  });
  assert.equal(resp.status, 200);
  assert.equal((await read(path)).title, "Été");
  const trn = `trn:playlist:${data.uuid}`;
  await read(`${FOLDERS}/remove?trns=${trn}`, { method: "PUT" });
});

test("the time of a line of lyrics carries over to the next minute", () => {
  // Second line at 59.996 s.
  const [, second] = lyrics({ id: 2, duration: 821.94 }).subtitles.split("\n");
  assert.match(second, /^\[01:00\.00\] /);
});

test("an item is saved for later, then removed", async () => {
  const item = { data: [{ id: "1002", type: "albums" }] };
  await read(LATER, { method: "POST", json: item });
  assert.equal((await read(LATER)).data[0].id, "1002");
  await read(LATER, { method: "DELETE", json: item });
  assert.ok(!(await read(LATER)).data.some((e) => e.id === "1002"));
});

test("the listens sent are all acknowledged", async () => {
  const entry = (n) => `SendMessageBatchRequestEntry.${n}`;
  const resp = await ask("ec.tidal.com/api/event-batch", {
    method: "POST",
    form: {
      [`${entry(1)}.Id`]: "a-1",
      [`${entry(1)}.MessageBody`]: "{}",
      [`${entry(2)}.Id`]: "b-2",
    },
  });
  const ids = [...(await resp.text()).matchAll(/<Id>([^<]*)<\/Id>/g)].map((m) => m[1]);
  assert.deepEqual(ids, ["a-1", "b-2"]);
});

test("no request of these tests went to an unknown route", () => {
  assert.deepEqual(server.unknown, []);
});
