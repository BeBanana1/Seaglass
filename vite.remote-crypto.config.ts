// The remote control page's sealed calls (#227): `page/crypto/entry.js` and the `@noble`
// libraries it imports, built into one IIFE (`sealed.js`, global `SeaglassSealed`) that
// `page/script.rs` includes. `pnpm build:remote-crypto`; the output is committed, and CI
// rebuilds it to check it is up to date (docs/jam.md).
import { defineConfig } from "vite";

const dir = "src-tauri/src/jam/remote/page/crypto";

export default defineConfig({
  publicDir: false,
  logLevel: "warn",
  build: {
    target: "es2020",
    outDir: dir,
    emptyOutDir: false,
    copyPublicDir: false,
    minify: true,
    reportCompressedSize: false,
    // The libraries' MIT notice: after minifying, which would drop it.
    rolldownOptions: {
      output: {
        postBanner:
          "/*! Built by `pnpm build:remote-crypto` from entry.js: do not edit. Includes " +
          "@noble/hashes and @noble/ciphers, (c) 2022 Paul Miller (https://paulmillr.com), " +
          "MIT License. */",
      },
    },
    lib: {
      entry: `${dir}/entry.js`,
      name: "SeaglassSealed",
      formats: ["iife"],
      fileName: () => "sealed.js",
    },
  },
});
