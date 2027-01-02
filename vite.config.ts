/// <reference types="vitest/config" />
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { defineConfig, type Plugin } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

const host = process.env.TAURI_DEV_HOST;
// Single source of truth for the version: the VERSION file at the root.
const released = readFileSync(new URL("./VERSION", import.meta.url), "utf8").trim();
// Notes waiting in `changes/` (changes/README.md): `VERSION` is still the last release, so a
// build made from here says it is a later one. Same rule in `src-tauri/build.rs`.
const changes = new URL("./changes", import.meta.url);
const pending =
  existsSync(changes) && readdirSync(changes).some((f) => f.endsWith(".md") && f !== "README.md");
const version = pending ? `${released}+dev` : released;

/** Website demo (#28): `src/lib/mock/fixtures.json` holds the maintainer's library and real
 *  catalog data, so in demo mode it loads as `null` and the mock falls back to the invented
 *  catalog of `mock/demo.ts`. The file's contents are never read. */
function noFixtures(): Plugin {
  const empty = "\0seaglass-no-fixtures";
  return {
    name: "seaglass-demo-no-fixtures",
    enforce: "pre",
    // Resolved to a virtual module: the JSON plugin never sees the real file.
    resolveId(source) {
      if (source.replace(/\\/g, "/").split("?")[0].endsWith("mock/fixtures.json")) return empty;
      if (/(^|\/)fixtures\.json(\?|$)/.test(source)) return empty;
    },
    load(id) {
      if (id === empty) return "export default null;";
    },
  };
}

/** The styles of every component in one file, then the themes': at equal specificity the last one
 *  wins, and it has to be the theme (docs/themes.md, "Cascade"). A build that no longer does it
 *  fails, rather than shipping themes half applied. Any other stylesheet fails it too: that of a
 *  view loaded on demand would be added after the themes. */
function styleOrder(): Plugin {
  const expected = "components, themes";
  // `name-hash.css`, with a hash of 8 characters that may itself hold a dash.
  const nameOf = (path: string) => path.replace(/^.*\//, "").replace(/-.{8}\.css$/, "");
  return {
    name: "seaglass-style-order",
    apply: "build",
    enforce: "post",
    writeBundle(_, bundle) {
      const files = Object.keys(bundle).filter((file) => file.endsWith(".css"));
      const emitted = files.map(nameOf).sort().join(", ");
      const page = bundle["index.html"];
      const html = page?.type === "asset" ? String(page.source) : "";
      const links = [...html.matchAll(/<link\b[^>]*rel="stylesheet"[^>]*>/g)].map(
        ([link]) => /href="([^"]+)"/.exec(link)?.[1] ?? link,
      );
      const linked = links.map(nameOf).join(", ");
      if (emitted !== expected || linked !== expected || files.length !== links.length) {
        throw new Error(
          `Stylesheets: expected "${expected}", built ${files.join(", ")}, in index.html ${links.join(", ")}`,
        );
      }
    },
  };
}

// Options suited to `tauri dev`: fixed port, no console clearing, src-tauri ignored.
export default defineConfig(({ mode }) => {
  const demo = mode === "demo";
  return {
    plugins: [svelte(), styleOrder(), ...(demo ? [noFixtures()] : [])],
    define: { __APP_VERSION__: JSON.stringify(version), __DEMO__: JSON.stringify(demo) },
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
      host: host || "127.0.0.1",
      hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
      watch: { ignored: ["**/src-tauri/**", "**/spike/**"] },
    },
    build: {
      target: "es2022",
      // The demo is served under `img-src 'self'`: the covers stay files, never `data:`.
      ...(demo ? { assetsInlineLimit: 0 } : {}),
      rolldownOptions: {
        output: {
          codeSplitting: {
            groups: [
              // Svelte runtime and Tauri API in their own file (gitea#443).
              { name: "vendor", test: /node_modules/ },
              // Views loaded on demand (#544, `app/lazyViews.svelte.ts`): their code only. The styles
              // of every component stay together in a file loaded at startup, before the one of the
              // themes: after it, they would win over the themes (docs/themes.md, "Cascade").
              { name: "components", test: /\.svelte\?.*type=style/ },
              { name: "themes", test: /\/src\/(app|controls|themes\/[^/]+)\.css$/ },
            ],
          },
        },
      },
    },
    // Frontend tests (gitea#264): pure logic only, without a simulated DOM (`pnpm test`).
    // `css: true` keeps `.css?raw` imports (e.g. `animations.test.ts`) from being stubbed to `""`.
    test: { include: ["src/**/*.test.ts"], environment: "node", css: true },
  };
});
