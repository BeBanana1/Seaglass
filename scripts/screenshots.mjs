// README screenshots (gitea#507): headless Edge or Chrome (`preview-browser.mjs`) on the UI preview
// without Tauri (mock backend, catalog pages only: no account data).
//
//   pnpm vite --port 1420 --strictPort      (in another terminal)
//   node scripts/screenshots.mjs            (writes docs/images/*.webp)
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { eachPage, openStill } from "./preview-browser.mjs";

const PREVIEW = "http://localhost:1420/";
const OUT = join(import.meta.dirname, "..", "docs", "images");
// `eggs=off`: the Interstellar album of the fixtures is a soundtrack (letterbox easter egg).
const COMMON = "lang=en&eggs=off";
const SHOTS = [
  { name: "album-estampe", query: "theme=estampe&route=album", width: 1440, height: 900 },
  { name: "playlist-seaglass", query: "theme=seaglass&route=playlist", width: 1440, height: 900 },
  {
    name: "now-playing-cassette",
    query: "theme=cassette&route=album&nowplaying=1",
    width: 1440,
    height: 900,
  },
  {
    name: "android-midnight",
    query: "theme=midnight&route=album&platform=android",
    width: 412,
    height: 915,
    mobile: true,
  },
];
// Lets the page load its covers before the capture.
const SETTLE_MS = 2000;

/** Images of the viewport still loading or failed, after waiting up to 10 s for them. */
const BROKEN_IMAGES = `(async () => {
  const visible = () => [...document.images].filter((i) => {
    const r = i.getBoundingClientRect();
    return r.width > 0 && r.bottom > 0 && r.top < innerHeight;
  });
  for (let i = 0; i < 50 && visible().some((img) => !img.complete); i++)
    await new Promise((r) => setTimeout(r, 200));
  return visible().filter((img) => !img.complete || img.naturalWidth === 0).length;
})()`;

/** Between two releases, the version of the header ends with "+dev": not for the README. */
const RELEASE_VERSION = `(async () => {
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n; (n = texts.nextNode()); ) n.data = n.data.replace(/^(\\s*v?[\\d.]+)\\+dev/, "$1");
  await document.fonts.ready;
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
})()`;

try {
  await fetch(PREVIEW);
} catch {
  throw new Error(`no preview at ${PREVIEW}: run pnpm vite --port 1420 --strictPort`);
}
await eachPage(SHOTS, 1, async (browser, { name, query, width, height, mobile = false }) => {
  const { send, evaluate } = browser;
  await send("Emulation.setScrollbarsHidden", { hidden: true });
  await send("Emulation.setDeviceMetricsOverride", {
    width,
    height,
    deviceScaleFactor: mobile ? 3 : 1.5,
    mobile,
  });
  await send("Emulation.setTouchEmulationEnabled", { enabled: mobile });
  // A cover from the image CDN sometimes fails: one more load before giving up.
  let broken = 0;
  for (let attempt = 0; attempt < 3; attempt++) {
    await openStill(browser, `${PREVIEW}?${query}&${COMMON}`, SETTLE_MS);
    broken = await evaluate(BROKEN_IMAGES);
    if (broken === 0) break;
  }
  if (broken > 0) throw new Error(`${name}: ${broken} image(s) did not load`);
  await evaluate(RELEASE_VERSION);
  const { data } = await send("Page.captureScreenshot", { format: "webp", quality: 82 });
  writeFileSync(join(OUT, `${name}.webp`), Buffer.from(data, "base64"));
  console.log(`docs/images/${name}.webp`);
});
