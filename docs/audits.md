# Audits

Seaglass implementation notes, read on demand (index in [`AGENTS.md`](../AGENTS.md)).

## Android performance audit of 2026-12-22 (0.5.225)

Audit at `f4f2614`, limited to Android and centred on performance: the Media3 engine and its Kotlin bridge, what the Rust side does at launch and in the background, the WebView UI, and the build. It starts from what `#276` and `#277` already fixed or deferred ([`android.md`](android.md)) and does not list it again without new evidence. No code was changed.

**The S21 was not connected**, so nothing here was measured on a phone; `#310`, `#312`, `#313` and `#315` were measured on it the day after (results in each entry, details in [`android.md`](android.md), "Measurements of 2026-12-23"). UI figures come from the production demo build (`vite build --mode demo`, `?platform=android&long=<n>`) in a headless Edge on the PC, 360 × 800, CPU slowed 4 times: 2 runs per version, the slower one given (themes: median of 5; one run where stated), with 2 or 3 browsers side by side. They compare two versions of the code, with about 15 % of noise, and do not predict phone times. Checks run: `cargo fmt -- --check`, `pnpm check`, `pnpm test`, `cargo audit` (no vulnerability, the same 9 warnings), `pnpm audit` (root: none). Clippy and `cargo test` were not run here; CI passed on this commit.

Findings, by expected gain, filed as `#307` to `#315`. "Measured" means with the method above, "read" means established from the code only, "to confirm" needs the S21:

- **Medium, read: the home page waits for three requests in a row** (`#310`; `App.svelte`, `onMount`; `tidal/session.rs`, `restore`; `Home.svelte`, `load`).
  - The page mounts, runs its 12 `init*` calls, then `auth_status` refreshes the token (`auth.tidal.com`), then reads `sessions` (`api.tidal.com`); only then does Home mount and ask for its feed. Nothing starts the session earlier: the only other launch task that needs it, the feed watch, sleeps 20 s first.
  - Existing S21 figures leave room: queue restored at 360–630 ms, home shown at 1.6–2 s.
  - No copy of the home page is kept, unlike playlists and library tabs. Offline, launch ends on the sign-in page with an error, although those copies exist.
  - Once the session is set, `likes`, `later_ids` and the linked computer's state are asked at the same time as the feed.
  - **Partly fixed in 0.5.230**: the token is refreshed while the page loads and `sessions` no longer holds back the home page (first cards 1,579 → 1,278 ms on the S21). **Rest fixed in 0.5.234**: the app opens on a saved home page, also offline (`tidal.md`, "Saved home"; gain not measured on the S21 yet).
  - Options, from the smallest. Starting `current_session()` from `setup`, once the Keystore and TLS are ready (the `OnceCell` already merges the calls), saves at most the time the page takes to ask for it, a few hundred ms. Keeping the user id and country, and checking `sessions` in the background, removes one request. Only a saved home page (per account and language, shown then refreshed) removes the wait for the network; mix images are signed URLs, which turned out to last more than a month. **Measured since**: first cards 1.6 s after the launch, of which 1.1 s is these three requests. The first option would save about 0.35 s, the second 0.26 s, the third about 1.1 s. Offline, the sign-in page is confirmed.
- **Medium, measured: sorting or filtering a long list builds it twice** (`#307`; `TrackList.svelte`, the `$effect` that sets `rendered = FIRST_ROWS`). The effect runs after the DOM update: every row of the new list is first created in one block, then all but 40 are removed, then they are created again in steps. This cancels the chunked rendering of gitea#181 exactly when the list is long. With `$effect.pre` instead (one word, tried on a copy), on the liked tracks:

  | Sort by title | Rows created | Longest block | List complete |
  |---|---|---|---|
  | 500 tracks | 960 → 500 | 726 → 167 ms | 2.1 → 0.9 s |
  | 1,000 tracks | 1,960 → 1,000 | 1,200 → 240 ms | 2.5 → 1.4 s |
  | 2,000 tracks | 3,959 → 2,000 | 3,316 → 604 ms | 6.6 → 4.1 s |

  Each letter typed in the filter costs the same way (first letter, 2,000 tracks: 2.6 → 0.5 s). On a playlist page, row keys survive a sort: the rows are moved, then all but 40 removed and created again. The block is shorter there (0.9 s for 2,000 tracks, one run); the change was not measured on that page.
- **Medium, measured: any change to a long list loses the scroll position** (`#307`; same effect in `TrackList.svelte`: it runs for every new `tracks` array, and going back to 40 rows shortens the page).
  - Editing one of your playlists: with 500 tracks, "Move up" or "Remove from this playlist" on a track around 19,700 px leaves the page at 6,733 (one run each). By reading, undoing a removal and removing a selection do the same.
  - Liked tracks: the first opening after each launch shows the saved copy, then replaces it with the list just read, even when identical. Refresh, the same path, goes from 20,000 to 6,331 px with 500 to 2,000 tracks, and rebuilds every row but 40.
  - `$effect.pre` does not fix this one. `TrackList` should go back to 40 rows for another list, sort or filter, not for an edit or a refresh; keeping the current array when the list read again is equal (`library.svelte.ts`, `apply`) also avoids the rebuild.
- **Low to medium, read: the liked tracks are downloaded whole at the first opening after each launch** (`#309`): about 119 KB per 100 tracks, never compressed (`tidal.md`), so ~2.4 MB for 2,000. `favorites/ids`, already read at every sign-in, could tell whether the list changed. It includes unavailable tracks, so compare it with the ids saved at the last full read, not with the list. **Fixed in 0.5.231** with something simpler: the list has an ETag.
- **Low to medium, measured: long lists sit in deep `$state` proxies** (`#308`; `Playlist.svelte`, `page`; `library.svelte.ts`). They are only ever replaced whole, so `$state.raw`, already used for the player, is enough: about 20 % less script time on sort, filter and refresh with 2,000 tracks, little above the noise.
- **Low, read: the buffered part of the progress bar is up to a second late** (`#311`; `Playback.kt`, `sendPosition`; `player/actor.rs`, `TIME_EMIT_INTERVAL`). `cached` arrives just after `position`, inside the 250 ms limit, so it only leaves at the actor's next wake-up (first written here as 2 s; its 1 s tick runs during playback, so 1 s at most). One event for both, already on the `#276` list as an optimization, also fixes this.
- **Low, read, to confirm: the init segment is downloaded twice before a track starts** (`#312`; `tidal/api.rs`, `check_init_segment`), once by Rust for the DRM guard, then by Media3 over its own connection. That is one more round trip to the CDN between the tap and the sound. The guard itself must stay; Media3 parses the same segment (`Format.drmInitData`, to check), so the check could move there. **Measured since**, on Wi-Fi: 56 ms out of 446 between the track change and the sound (median), either 16 to 24 ms (probably a connection still open) or 42 to 138. Not measured on mobile data.
- **Low, read, to confirm: burst buffering may stop working on the heaviest hi-res tracks** (`#313`; `Playback.kt`, `TARGET_BUFFER_BYTES`). By calculation, 64 MiB hold less than the 60 s minimum above ~9 Mbit/s: loading would then go on in small steps and keep the radio awake. **Measured since: it does not happen.** 9 Mbit/s is out of reach: uncompressed 24/192 stereo is 9.2, and the heaviest FLAC found among 24 searches of loud 24/192 music is 6.0. At that bitrate the app still downloads in bursts, about 4 s out of every 36.
- **Low, a choice: the APK could be half the size to download** (`#314`). In 0.5.209, `libseaglass_lib.so` is 20.5 MB of the 23.4 MB, stored uncompressed; deflated, it is 8.2 MB. `useLegacyPackaging = true` would bring each update to ~11 MB, but Android then keeps an extracted copy (more storage, longer install). Worth it only if update size matters more. **Done in 0.5.235**, the maintainer's choice: 11.2 MB to download, 8.5 MB more on the S21, and the install is not longer ([`android.md`](android.md), "APK size").
- **Low, read: changing the system font or display size** recreates the activity and reloads the page (`#315`; `configChanges` has neither `fontScale` nor `density`). **Confirmed since.** Adding both keeps the page and follows the display size, but the text then keeps its old size: the WebView only reads `fontScale` when it is created. **Fixed in 0.5.229**, which passes it on.

Evidence for items already deferred in `#276` and `#277`:

- **Lazy theme stylesheets: not worth it for the cold start.** Without the 20 `themes/*.css` (90 KB of 339), loading the home page takes 830 ms of main-thread work instead of 863, and a full style recalculation 20 ms instead of 36. Suggest dropping it, given the cascade risk. Lazy views were not measured.
- **Per-track cells for likes:** one like blocks ~100 ms with 2,000 rows rendered, up to ~50 ms with 1,000, nothing notable with 500.
- **Virtualizing lists:** fix the double rendering first, then measure again. **Measured since** on the S21 ([`android.md`](android.md), "WebView work, #277"): fine at 500 tracks, scrolling loses nearly half its frames at 2,000. **Done** past 500 tracks (#345, [`interface.md`](interface.md), "Long lists").

Ruled out:

- **`content-visibility: auto` on `Card`**, as `TrackRow` has: with 1,000 albums it costs 5 to 6 s of layout, either while opening the page or when jumping to the end of the grid, depending on the run. Today, opening takes under 0.4 s of layout and the jump almost none.
- **A large download by the DRM guard:** its 256 KB limit is only a cap. It reads the DASH init segment, and nothing for AAC (BTS) streams.
- **16 KB pages:** the native library's segments are aligned.

Read and sound: `Equalizer.kt`, `EqAudioSink.kt`, `Bridge.kt`, `direct.rs`, `KeyboardInset.kt`, `NowPlayingWidget.kt`; position saved every 10 s at most; the feed (20 s), updates (20 s) and history (5 s) wait before their first request, and scrobbling and the play log only send at launch if listens are left from the previous run; lyrics and progress timers stop while the page is hidden.

Not covered: anything on a device (frames, battery, memory, real cold start), Android Auto, API 24–28, the 0.5.225 APK (only 0.5.209 was at hand), and the themes' animated backgrounds beyond reading them.

## Audit of 2026-12-22 (0.5.217)

Audit at `1f7139f`, one day after the previous one of the whole repository. It therefore re-reads the fixes made since (`#268` to `#272` and `#276` to `#278`, 169 files, PRs `#279` to `#286`), the areas earlier audits never name (TIDAL library writes, scrobbling, import, statistics and recap, smart lists, export), and runs what they left out: the end-to-end suite and the real mpv window. With `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings` (app, `--features e2e`, and relay), `cargo test` (931 app tests, 44 ignored; 38 relay tests), `cargo test live_engine_window -- --ignored` (real mpv), the end-to-end suite (8 of 8, with an already fetched `msedgedriver` of the same major version), `pnpm format:check`, `pnpm check`, `pnpm test` (234 tests), the version check, `cargo audit` (no vulnerability; the same 9 known warnings on the app, none on the relay) and `pnpm audit` (root and `site/`: none; `e2e/`: 1 high, below).

The findings of 2026-12-21 are fixed in the code; two fixes are incomplete (player and UI settings, below). `#275` to `#277` stayed open for measurements on the S21 and are closed since; the ping on mobile data is now `#336`.

Checked and sound:

- **Player and mpv.** Load barrier (`Opening`) on mpv and Media3, IPC timeouts, ordered persistence, play-log worker, device profiles, queue logic.
- **TIDAL library writes.** Playlist edits check the ETag and the track expected at each position; cleanup only selects what it is sure of, and can be undone; folder deletion and backup import are validated; the refresh token's storage does not race with a sign-out.
- **Scrobbling, history and statistics.** Batch isolation, expiry, backoff and account change; migrations, sync cursors and sanitizing of received batches; calendar periods in local time, daylight saving included.
- **Network.** Sealed local calls and their refusals, slots and failure counting, relay limits and timeouts, bounded reads; links from other services (allowed hosts, `https` only, no redirect, 2 MB cap).
- **Updates and Android.** Installer signature on desktop; manifest, size and SHA-256 of the APK, single install session; Kotlin changes since `df6b275`.
- **Frontend, scripts and CI.** Changes since `df6b275`; library export (CSV formulas, file names).

Findings, by priority, filed as `#288` to `#295` and fixed in the pull requests stacked on `#296` (merge order in each). "Shown" means reproduced with a throwaway test, "read" means established from the code only:

- **Medium, shown: a track that cannot be played leaves the previous one playing** (`#289`; `player/playback.rs`, `on_track_failed`). When the refused track is the last of the queue, or a single track clicked while another plays, nothing sends `Op::Stop`: the UI shows the new track (or none, if its metadata is not cached yet) as playing at 0:00 while the engine continues the old one. Pause only asks for the refused track again; the sound stops at the third failure or at the end of the old track. On the end-to-end build, with a 404 on the stream: `paused: false`, engine not idle, unchanged after a first Pause, stopped by the second. `stream_url` returning `None` leaves the same state.
- **Medium, shown: `e2e/` has a high advisory** (`#288`; `GHSA-wp8c-jm64-5g84`, `parse5` below 8.1.1 through `webdriverio` and `cheerio`). Development only, nothing shipped, but CI audits `e2e/` since `#271`: the next app PR and the weekly run fail. An override in `e2e/pnpm-workspace.yaml`, like the two already there, should do.
- **Low to medium, read: any 400, 401 or 403 from the token endpoint erases the refresh token** (`#290`; `tidal/auth.rs`, `token_error`). The comment says "400 `invalid_grant`", the code does not look at the OAuth error: a 403 from a proxy, a VPN exit or a firewall page forces a new sign-in.
- **Low to medium, read: one failed request ends a whole playlist import** (`#292`; `foreign/import.rs`, `retry`). Only a 429 is retried; a timeout or a 5xx on one track of up to 500 loses the others.
- **Low, shown: a pin, home layout or list sort can be lost** (`#291`; `ui.svelte.ts`, `ui.settings.pins = await …` and the four like it; incomplete part of `#271`). JavaScript evaluates `ui.settings` before the `await`: if another setting changes meanwhile, the answer lands on the replaced object, and the next save sends the old list (shown for a pin, on screen and in the saved settings). The window is one IPC call.
- **Low, read: Play no longer tries a lost connection again at once** (`#289`; `player/controls.rs`, `set_paused`; side effect of `#269`). `loading` is true while the retry waits, so an explicit Play (headset, remote control) is ignored, against its own comment.
- **Low, read: Pushkin's backoff survives a good connection** (`#290`; `tidal/pushkin.rs`, `run`). `End::Lost` keeps doubling up to 60 s even after hours connected, and starting playback does not cut the wait: the "one stream per account" notice can come late.
- **Low, read: cleanup shows "no replacement" for tracks it did not look up** (`#294`; `tidal/cleanup/mod.rs`, `report`): past 200 lookups, or after a network error. They are not preselected.
- **Low, read: import matching does not fold accents** (`#293`; `foreign/matching.rs`, `normalize`): "Deja Vu" does not match "Déjà Vu".
- **Low, read: a multiple like or unlike that fails after its first 100 tracks** does not refresh the hearts (`#294`; `commands/collection.rs`, `set_tracks_liked`), and `add_to_playlist` does not say how many tracks went in.
- **Low, read: late or missing background work** (`#295`, the handoff in `#289`). The feed watch backs off up to 6 h with nothing to wake it on sign-in or when the network returns (`commands/feed.rs`, side effect of `#276`); a Linux keyring locked at launch leaves scrobbling off for the session (`scrobble/runner.rs`, `start`); after a handoff, resuming on the same device opens no new play-log session (`player/handoff.rs`).
- **Suspected at first, checked since.** `RemoveNext` sent just as mpv moves to the next track does cut it (shown on a real mpv with a live test, `#289`). Playlists that contain videos are ruled out: `/tracks` keeps a row for each video, at the same position as in `/items` but with another id (6 mixed playlists, editorial and artist; no user playlist at hand), so only an edit on a video's own row is refused, never misapplied. Read and fixed without a reproduction: an automatic radio arriving after the user replayed the last track (`#289`), and a request of the former account finishing after `forget_account` (`#290`).

Not covered:

- code unchanged since `df6b275` that earlier audits read, not read again in full: themes, `site/`, `integrations/car/`, the desktop integrations other than scrobbling, most views and components;
- on-device testing: the S21, Android Auto on the DHU or in a car, and Android API 24–28 devices;
- the live tests that use the real account, several of which write to the library;
- the deployed relay;
- new performance measurements.

## Audit of 2026-12-21 (0.5.209)

Audit of the whole repository at `df6b275`. It covers what changed since the 2026-12-14 audit (`#245` to `#266`: Android Auto caller allowlist, Android CI Rust clippy and plugin Kotlin compile, `car/` split, Media3 1.11 deprecation replacements, relay 0.2.1 and CI version check, docs refresh) and the areas earlier audits left out, notably all 28 Kotlin files of the Android plugin, the player/mpv state machine, desktop integrations, release scripts and CI. With `cargo fmt -- --check`, `cargo clippy --all-targets -- -D warnings` (app, `--features e2e`, and relay), `cargo test` (919 app tests, 44 ignored; 37 relay tests), `pnpm format:check`, `pnpm check`, `pnpm test` (221 tests), `cargo audit` (no vulnerability; the same 9 known warnings on the app, none on the relay) and `pnpm audit` (root, `site/`, `e2e/`: none).

The findings of 2026-12-14 (`#245` to `#249`) are all fixed, with `#246` covering Android Rust clippy and `:tauri-plugin-seaglass-mobile:compileReleaseKotlin` (`:app` stays for follow-up below).

Checked and sound:

- **Android Auto and Media3.**
  - `CarCallers.kt` (`#245`) validates `ControllerInfo.uid` against Android Auto's two production SHA-256 certificates (`hasSigningCertificate` on API 28+, single-signer `GET_SIGNATURES` below), declares `<queries>`, and re-checks on every library callback.
  - `CarLibrary.kt` and `integrations/car/{tree,android}.rs` (`#249`) enforce 20 s timeouts, bounded IDs (<= 64 chars), `MAX_ITEMS = 500`, LRU 1,000, and pin cache bounds (8 pins, 5 min TTL).
  - Media3 1.11.1 replacements (`#259`) compile with `allWarningsAsErrors = true`.
  - JNI 0.22 usage (`direct.rs`, `android.rs`) has no local-ref leaks and does not free `ndk-context`'s global `Context` ref.
  - `Equalizer.kt` / `EqAudioSink.kt` RBJ biquad coefficients, 24-bit sign extension, and volatile profile swaps are sound.
- **Rust, `unsafe` and storage.**
  - All `unsafe` blocks across 13 Rust files (none in `relay/src/`) were checked; no exploitable UB was found.
  - Only one `expect()` remains outside tests (`lib.rs:387`, startup).
  - SQLite uses WAL, `busy_timeout = 5000`, consistent lock ordering, transactional migrations, and bounded tables (`plays` 50k, `scrobbles` and `play_logs` 10k).
  - mpv uses per-launch 128-bit pipe/socket names, Job Object / `PR_SET_PDEATHSIG`, `cache-on-disk=no`, `ytdl=no`, `load-scripts=no`, and loopback-only `serve.rs` with a 128-bit path token.
- **Frontend, web pages, `site/` and CI.**
  - Strict CSPs everywhere (app, Jam/remote pages, `site/` with `no-inline.mjs`), no `innerHTML`, only the two Rust-generated QR `{@html}` SVGs, and no frontend `fetch` to TIDAL.
  - `sealed.js` matches Rust test vectors and CI checks reproducibility.
  - Every GitHub Action is SHA-pinned with `contents: read`, and `e2e/driver.mjs` checks Authenticode before running `msedgedriver.exe`.
  - FR/EN parity is compile-time checked (`svelte-check` and `trf!`), and no secret or key is tracked in Git.

Findings, followed up in `#268` to `#272`:

- **Android plugin (`#268`).**
  - High: `SeaglassPlugin` retains a stale destroyed `Activity` after swipe-from-recents + reopen (`android::keep_alive`), breaking `login`, `scanQr`, `keepScreenOn`, `requestNotifications`, and `installApk` until force-stop; `PluginManager.onWebViewCreated` also skips `plugin.load(newWebView)` so `KeyboardInset.watch` stops updating.
  - High: `SeaglassAudioRenderer.getMediaFormat` calls `MediaFormat.removeKey()` (API 29+) on `minSdk = 24`, crashing with `NoSuchMethodError` on Android 7–9 for non-FLAC software decoding.
  - Medium: untrusted `MediaController` apps receive `DEFAULT_PLAYER_COMMANDS` minus only 5 commands (switch to an allowlist); `QrScanner.active` lockup and `SeaglassPlugin.login` `Dialog`/`Invoke` leak when `MainActivity` is destroyed; `SecretStore.get()` deletes secrets on any `GeneralSecurityException` including transient `KeyStoreException`.
  - Low: `ApkInstaller` `canonicalFile` exception handling and prior-session abandon, `Equalizer` `NaN`/`Infinity` guard, `SeaglassPlugin` case-sensitive `"https"` and process-wide `WebStorage.deleteAllData()`, `LinkHandling` fallback intent, `NowPlayingActivity` `LaunchRequests` consistency, `MainActivity` async back guard, and `CarLibrary.complete` catch-all.
- **Player, mpv, scrobbler, play-log worker, SQLite and desktop integrations (`#269`).**
  - High: stale engine events after `Op::Play` (`loadfile replace`) can skip the new track or corrupt its position; `mpv::ipc::connect` issues 11 `observe_property` commands with no timeout; `scrobble/runner.rs` spins at 100% CPU without backoff if `drop_sent` fails for expired scrobbles.
  - Medium: `player/network.rs` `Episode` misclassifies backward seeks and Repeat One wraps as `EndKind::Short`; `player/report.rs` bypasses backoff on `WAKE`, oscillates batch size on 4xx, and drops HTTP 408; `player/profiles.rs` updates `PlaybackSettings` without `PLAYBACK_SETTINGS_LOCK`; several async commands run synchronous SQLite `set_setting` on Tokio workers; `TogglePause`/`SetPaused(true)` edge case while resolving.
  - Low: `ProcessGuard::set()` close race, unchained `player/persist.rs` writes, `discord/ipc.rs` pipe scanning on handshake failure, redundant `plays_track` index, `import_settings` car notify and `set_language` Tray/ThumbBar refresh, sync log reads in `commands/logs.rs`.
- **Sealed LAN, handoff clients and Jam relay (`#270`).**
  - Medium: unauthenticated `409 clock` response enables LAN MitM future-dated sealed command harvesting; unpenalized `open_lan_request` failures plus cleartext `X-Jam-Lan` allow LAN slot/memory DoS; four unbounded HTTP response reads in `handoff/{lan,transport}.rs`; relay `Rate` `VecDeque` memory amplification inside the 128 MiB container and missing `Ping` timeout in `relay/src/host.rs`.
  - Low: `Owner::set_code` stream-token/SSE revocation, relay `SIGTERM`/`init: true` and Docker limits + `.max_frame_size` + English error strings, `bts.urls[0]` `https://` check, Pushkin `WebSocketConfig` cap, `seaglass://` redaction in `logs/file.rs` and `.without_url()`, local HTTP permit/host/409 polish, `aws_lc_rs::constant_time`.
- **Frontend, remote web page, CI and release scripts (`#271`).**
  - Medium: `NowPlaying` overlay not gated/closed on `session-lost` or `logout`; remote page sliders lack `pointercancel`/`blur` and `#play` jumps progress backward; `pnpm audit --prod` skips shipped `@noble/*` and `svelte` plus `site/` and `e2e/`; Android CI does not compile `:app` Kotlin or merge manifests/resources; `release-linux.ps1` copies `.env` into WSL without deleting it in `linux-build.sh`'s `EXIT` trap.
  - Low: concurrent `setUiSettings` rollback and top-level `matchMedia`, async/timer/double-click polish (`RelaySettings`, `RemotePanel`, `eggs`, `UpdatePrompt`), `ci-changes.sh` shared `site/` assets, `release*.ps1` / `publish-site.ps1` / `protect-signing-key.py` / `e2e/driver.mjs` hardening.
- **Follow-ups, manifests, docs drift and module seams (`#272`).**
  - `serde = "1.0.229"` (yanked) still listed in the three `Cargo.toml` manifests (lockfiles already resolve `1.0.230`); minor `unsafe` polish (`jam/lan.rs`, `thumbbar/icons.rs`, `smtc.rs`); remaining French text (`src-tauri/Cargo.toml` description, `protect-signing-key.py` docstring, stray comments) and 17 bare English command errors; docs drift (`AGENTS.md`, `docs/android.md`, `jam/remote/mod.rs`); modules over 400 non-test lines (`lib.rs`, `scrobble/runner.rs`, `blind/game.rs`, `store/sync.rs`, `PlaybackService.kt`).
- **Local housekeeping.** Two detached worktrees remain under `.claude/worktrees/`, and the 7 local branches are all merged.

Not covered:

- on-device testing: the S21, Android Auto on the DHU or in a car, and Android API 24–28 devices;
- the end-to-end suite and the 44 ignored live tests;
- the deployed relay;
- new performance measurements.

## Audit of 2026-12-14 (0.5.204)

Audit of the whole repository at `f6334e7`. It reads closely what changed since the 2026-12-08 audit (Android Auto `#204`, lost connection retry `#238`, sealed local network calls `#220`, `#226` and `#227`, releases on GitHub only `#232`, queue toast `#239`), and the areas earlier audits left out (themes, `site/`, CI and release scripts). With `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (app, `--features e2e`, and relay), `cargo test` (919 app tests, 44 ignored; 37 relay tests), `pnpm check`, `pnpm test` (221 tests), `pnpm format:check`, the version check, `cargo audit` (no vulnerability; warnings below) and `pnpm audit` (root, `site/`, `e2e/`: none).

The findings of 2026-12-08 are all fixed:

- A scanned QR code only links a local address (`#215`, `scanned_link`).
- Coalesced mpv positions are flushed before any other event, within the same bound (`#216`, tested).
- The relay answers `/version` (`#217`).
- `commands/handoff/` and `handoff/remote/` are split (`#218`, 323 and 246 lines of code at most).
- The owner code no longer travels in clear on the local network: `#220` for the phone, `#227` for the browser remote page.

Checked and sound:

- **Sealed local network calls.**
  - The owner code has 60 bits. The key comes from PBKDF2-HMAC-SHA256 with 100,000 rounds.
  - ChaCha20-Poly1305 binds each packet to its direction with its AAD, and each answer to its request's nonce.
  - The clock window is 5 min, with one retry on the PC's time. Nonces are remembered against replay. Stream tokens are single-use, last 60 s, and 16 at most wait.
  - The key id is compared in constant time and checked before a large body is read.
  - The pin (`#226`) refuses plain HTTP from a PC that answered sealed before. Only the very first link on a hostile network can still be downgraded, as documented.
- **Android Auto** (`integrations/car.rs`).
  - Media ids are parsed there only, and bounded (64 characters of `[A-Za-z0-9-]`).
  - A played id is accepted only for a pin of the settings and a track of its current list.
  - Lists are capped at 500 entries, and the pin cache holds 8 pins for 5 min.
- **Lost connection** (`player/network.rs`).
  - The backoff is bounded (1 to 16 s, then pause), and any new load aborts the pending try.
  - A cut play credits no listen.
  - The stall watchdog runs on the desktop only.
- **Network and storage.** Every non-test `reqwest` client has a timeout. SQL built with `format!` only interpolates constants (`LOCAL`, internal table names).
- **Frontend.**
  - The CSP and capabilities are unchanged, and the only `{@html}` are still the QR SVGs generated in Rust.
  - The UI makes no `fetch` and never reaches TIDAL.
  - Every English dictionary is typed `typeof fr`, so a missing key fails `pnpm check`.
- **Release scripts.** Passwords come from the environment or the credential manager. `keytool` reads its password with `-storepass:env`. The updater key reaches WSL through `WSLENV`, never through a file.
- **`site/`.** No inline code is left (checked at build). The download page only shows HTTPS addresses without userinfo, through `textContent`.
- **CI.** Every action is pinned to a SHA with `contents: read`, a weekly run catches new advisories, and the accessibility audit covers every theme.

Findings, followed up in `#245` to `#249`:

- **The Android Auto library is open to any app** (`#204`, follow-up `#245`).
  - `PlaybackService` is exported, as it must be. Since it became a `MediaLibraryService`, its callback accepts every controller with `DEFAULT_SESSION_AND_LIBRARY_COMMANDS`, and `onGetLibraryRoot`, `onGetChildren` and `onSetMediaItems` never look at the caller's package.
  - Any installed app that declares the `MediaBrowserService` action in its `<queries>` can therefore, with no permission:
    - list the pins and their tracks (liked tracks, "Save for later", smart lists drawn from the listening history);
    - make the app call TIDAL with the user's session;
    - start a pin.
  - `gitea#145` kept every controller (earbuds, lock screen) for the playback commands. Browsing is a separate surface.
  - The usual answer is a caller check on the library calls only, with the playback commands left open: UAMP's `PackageValidator` lets through Android Auto and Automotive by signature, the system, and the app itself. Try it on the DHU and in a car before choosing the allowlist.
- **No Android build in CI** (`#246`).
  - `ci.yml` and `ci-changes.sh` never build for Android. The `#[cfg(target_os = "android")]` code (71 places in 25 files: `android.rs`, `car.rs`'s `browse` / `play` / `notify_changed`, parts of `lib.rs`…) and the plugin's Kotlin (about 3,600 lines) are only compiled by `release-android.ps1`. A break therefore shows up at release time.
  - A `cargo check --target aarch64-linux-android` needs the NDK, because `aws-lc-sys` compiles C; the Ubuntu runner image carries it. A Kotlin compile needs the generated Gradle project.
  - Weigh it against the CI time, behind `ci-changes.sh`.
- **The issue numbers of two trackers mix** (`#247`). The rule in `AGENTS.md` then (a `#n` up to 528 in a commit older than 2026-11-22 is Gitea's) did not cover code and docs, which carry no date. Fixed in #247: Gitea numbers are written `gitea#n` there.
  - `gitea#204` is "Saving a mix" (0.4.78) in `docs/tidal.md` and `LikedIds.ts`.
  - `#204` is Android Auto in `car.rs`, `PlaybackService.kt` and `docs/android.md`.
  - Every new GitHub issue up to 528 would have collided the same way.
- **`serde` 1.0.229 is yanked** (`#248`), with `serde_core` and `serde_derive`, in the app and the relay. `cargo update -p serde` moves to 1.0.230.
- **A defensive gap in `CarLibrary.complete`** (`#249`, like the next two). It drops the pending request and its timeout before reading the items. An item without `id` or `title` would throw and leave the car's future pending forever. Rust always sends both.
- **Module size.**
  - `integrations/car.rs` has 485 lines of code. Its seam is the pure tree (ids, items, cache, tested on the desktop) versus the Android glue (`ensure_signed_in`, `tracks_of`, `play_id`, `browse`, `play`). Splitting there would also drop its nine `cfg_attr(…, allow(dead_code))`.
  - `lib.rs` (510) and `scrobble/runner.rs` (424) are above the threshold too. This audit did not look for their seams.
  - **Settled in #272** (after the 2026-12-21 audit), file by file:
    - `store/sync.rs` was split: checking a batch from another device (`PlayBatch::received`, the `sanitize_*` helpers and their limits) moved to `store/sync/received.rs`. That part cleans untrusted input; the rest of the file stores and reads.
    - `scrobble/runner.rs` was split: the keyring entry (`load`, `save`, `forget`) moved to `runner/credentials.rs`. The file is still at 413 lines; what is left is the send loop (`run`) and the account state it reads, with no further seam.
    - `PlaybackService.kt` was split: `RemotePlayer`, a class of its own (the player the session sees), moved to `RemotePlayer.kt`.
    - `lib.rs` was not split. Most of it is one `run()` that builds the app in order. Splitting it into steps would touch the startup order of three platforms, including Android's IPC readiness and `keep_alive`, for no change in behavior. Revisit with an S21 at hand.
    - `player/blind/game.rs` (417) was not split. It has one responsibility, the round state machine, and its types are that machine's vocabulary.
- **Docs drift.**
  - The layout in `AGENTS.md` lists neither `integrations/car.rs` nor `handoff/lan.rs`.
  - `docs/android.md` still opens its media session bullet with `MediaSessionService`.
  - `page/crypto/entry.js` points to `LAN_ROUNDS`, which is named `LAN_ROUNDS_RELEASE`.
  - Several bullets of `docs/android.md` and `docs/release.md` run to hundreds of words in a single paragraph, which makes them hard to scan and to keep up to date.
- **Synchronous key derivation.** `lan_key_now` (`jam/remote/api/lan.rs`) derives the PBKDF2 key on an async thread when the first sealed call after a launch or a "New code" is a large one. It costs tens of milliseconds, once, and only with handoffs on. This is acceptable.
- **Local housekeeping.** Three stale worktrees sit under `.claude/worktrees/`, and the 131 local branches are all merged.

Not covered:

- on-device testing: the S21, and Android Auto on the DHU or in a car, including whether the TIDAL artwork shows in the car's lists;
- the end-to-end suite and the 44 ignored live tests;
- the deployed relay;
- the Kotlin outside `CarLibrary.kt` and `PlaybackService.kt`;
- new performance measurements.

## Audit of 2026-12-08 (0.5.194)

Audit of the 35 commits since the 2026-12-05 audit: the fixes of `#164` to `#168`, and `#174` to `#212` (remote control of the linked computer from the phone `#176`, volume keys `#192`, immediate SSE and relay push `#189`, QR scanner and easier linking `#178` / `#202`, Media3 float output `#208`, session restore log `#210`, Phosphor icons `#181`). With `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (app, `--features e2e`, and relay), `cargo test` (882 app tests, 36 relay tests), `pnpm check`, `pnpm test` (214 tests), `pnpm format:check`, the version check, `cargo audit` (app and relay: no vulnerability, only the 9 warnings listed below) and `pnpm audit` (root, `site/`, `e2e/`: none).

Checked and sound:

- Remote control stays on the local network: the tunnel's route allowlist is unchanged and tested (`/api/join`, `/api/handoff/*`, `/api/plays/*`).
- `RemoteAction` is validated before sending: seek must be finite and non-negative, and volume goes through `Volume::validate`.
- `SseParser` is bounded at 512 KiB per line and per event. The stream stops when the generation changes.
- On the PC side, SSE streams are capped at 64 and the code is checked before a stream opens, with a write timeout and a keepalive. `/api/join`, `/api/relay` and `/api/state` are rate-limited.
- The `seaglass://link` pre-fill only accepts local addresses (private, CGNAT, link-local, loopback, ULA, `.local`, single label) of bounded length, and never links on its own.
- The tunnel's `Ready` URL is bound to the configured relay.
- The `#210` log line carries no token: `TidalError::Http` has no URL, and `logs::redact` runs on every line.
- Icons are rendered as `<path d>` extracted at build time. The only `{@html}` are the QR SVGs generated in Rust.
- The CSP and capabilities are unchanged, and every GitHub Action is pinned to a SHA.
- CSV formula neutralization is in place, and the relay reads the last `X-Forwarded-For` header.
- In the Android EQ sink (`EqAudioSink`, `Equalizer`), the profile is volatile and rebuilt on the audio thread, the output buffer is held until the sink takes it, and 24-bit samples are sign-extended correctly.

Findings:

- **The QR scan links any host** (`#215`). In `scan_computer_link` → `link_with`, the in-app scanner links whatever `http://` address the QR code holds, with no confirmation, then starts the history sync (`history::spawn`). The `seaglass://link` pre-fill refuses a non-local address. The PC's QR code only ever holds its LAN address (`jam/remote/mod.rs`), so the same `is_local_address` check would cost nothing. An address typed by hand stays unrestricted.
- **mpv event order** (`#216`; `mpv/ipc.rs`, from `#166`). Coalesced `time-pos` and `demuxer-cache-time` events are sent only once the other pending events are drained. A position from the outgoing track can therefore reach the actor after `Advanced`: it shows for a moment, and `maybe_preload` can fire early when the new track is short. Listen counting is not affected, because a backward jump resets it. Not reproduced. A fix: push the coalesced values into the queue before any other event. When the backlog is full, dropping the oldest event can drop `Advanced` or `Ended`. That is an acceptable trade against the former deadlock, and it is logged.
- **Relay redeploy** (`#217`). `#164` changed `relay/`, but `docs/jam.md` still says "to redeploy". The relay does not report its version (`/healthz` answers `ok`), so the deployed state cannot be checked from outside.
- **Commit subjects with a UTF-8 BOM:** `da86c79`, `727b00f` and `f4755c8`. The message file was written by PowerShell 5.1 with a BOM. History was not rewritten.
- **Module size** (`#218`). `commands/handoff.rs` has 404 lines of code, up from 89 before `#176`, `#178` and `#202`. Its seam is linking and the QR scanner versus the handoff and remote commands. `handoff/remote/mod.rs` has 412, and its seam is the watch loop and the SSE stream.
- After `cargo test`, three regenerated bindings with identical content still show as modified until `git add`, despite `eol=lf`. This is harmless.
- Forward compatibility: the ten routes `RemoteAction` sends all exist since before 0.5.171, and the PC only answers 404 to an unknown route or when remote control is off (backend errors are 502). A phone newer than its PC would therefore read a future route as "remote control turned off", which is fatal to the stream. Keep this in mind before adding an action.

Second pass over the whole app for security, stability and performance, with no new defect found:

- **Security.**
  - The app only opens addresses it builds itself (TIDAL sign-in, Rewind checked in `tidal/rewind.rs`, project pages, Last.fm).
  - The UI has no dynamic `href` or `window.open` (only in the dev mock), and the CSP allows scripts from `'self'` only.
  - Data the PC receives from the phone is validated: `Handoff::received` (queue checked, position bounded, 2,500 tracks) and `PlayBatch::received` (counts, dates, IDs, lengths).
  - The MPD server listens on 127.0.0.1 only, with a 128-bit token, 16 connections and a 5 s timeout.
  - APKs are checked against a SHA-256 over HTTPS.
  - The exported Android activities only pre-fill or open things. The sign-in WebView has no file access and no mixed content.
- **Stability.**
  - The only `expect` in shipped code is at startup, and clippy rules out std locks held across an `await`.
  - Heavy SQLite work runs in `spawn_blocking`, with `busy_timeout` set to 5 s.
  - Everything kept on disk is bounded: the scrobble and play-log queues hold 10,000 entries each, the metadata cache is LRU with the queue's tracks pinned, and logs rotate at 4 MiB.
  - The UI's Tauri listeners are released on unmount, and the stores that keep theirs live for the whole app.
  - The `#166` player fixes hold up: resolutions are aborted on reload, a seek is kept while the track loads, and the time-only emit compares only the time.
  - The `#167` backoff is capped (doubling up to 60 s, `Retry-After` up to 10 min, waits over 30 s refused).
  - One small gap: if the bridge call that switches Android's volume-key interception fails, it is only retried at the next state change.
- **Performance.**
  - The remote push runs on change and every 10 s, with views bounded to 50 upcoming entries.
  - The bundled icons add about 96 KB of SVG text out of about 740 KB of JS. They are parsed once and cached, which is acceptable for a local app.
- **Design note, not a defect.** Since `#176`, the phone sends the owner code in clear over the local network on every action and reconnection, not only for handoffs and history syncs. `#62` accepted plain HTTP because of the browser page. The app-to-PC path could instead use the existing AEAD (`sealed`) with a key derived from the code, which the QR code carries optically. A passive listener on a shared Wi-Fi would then no longer get the code that opens `/api/plays/sync`.

Not covered: on-device testing (S21, the real relay), the Android Kotlin code beyond the EQ sink, `LinkActivity` and the volume keys, `site/`, and the themes.

## Audit of 2026-12-05 (0.5.171)

Full-repository security, stability, concurrency, and performance audit (app Rust/Tauri, `relay/`, Android Kotlin/Media3, Svelte frontend, `site/`, release scripts, and CI workflows), with `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (app, `--features e2e`, and relay), `cargo test`, `pnpm check`, `pnpm test`, `pnpm format:check`, `pnpm audit` (root, `site/`, `e2e/`), and `cargo audit` (no vulnerabilities; `pin-project-lite 0.2.17` yanked). Follow-ups tracked in `#164` to `#168`:

- **Security, relay & handoff (`#164`, 0.5.172, `relay/` to redeploy)**: relay `/d/*` missing body-read timeout and `Content-Length` requirement plus global `DEVICE_READ_SLOTS` / upload-budget starvation, unbounded pre-`Hello` WebSocket upgrades in a 128 MiB container, unrate-limited `/j/{id}/api/events`, fail-open `MAX_FAILING_ADDRESSES` in `relay/src/jams.rs`, `X-Forwarded-For` taking the first header instead of the last; unvalidated `RelayRoute.url` and missing `.redirect(Policy::none())` / `.https_only(true)` in handoff; local HTTP `Host` header check (DNS rebinding) and duplicate `Content-Length` rejection; bounded WS configs & spawn concurrency in `jam/relay.rs` and `tunnel.rs`; rate limits on `/api/state`, `/api/join`, `/api/relay`; `relay_settings` health-check redirect/body bounds and load validation; `foreign` port/userinfo and body bounds; `store/sync.rs` `PlayBatch::received` filtering and sanitizing `tracks`/`albums`; CSV formula neutralization in `export.rs`.
- **Android & crash redaction (`#165`, 0.5.173)**: `ApkInstaller.kt` `FLAG_MUTABLE` implicit-intent crash on Android 14+ (`targetSdk = 37`), `logs/report.rs` & `CrashLog.kt` redaction, `PlaybackService` resume / `RemotePlayer` seek guards, WebView login lifecycle/cookie race, ordered JNI `media_session` updates, `apk_update.rs` & Kotlin hardening.
- **Player & mpv stability (`#166`, 0.5.174)**: circular backpressure deadlock in `mpv/ipc.rs`, gapless/preload/stale-event state races, fallback output recovery, per-launch IPC pipe/socket + `prctl` args, SQLite `Queue`/`position` validation, 4 Hz cloning reduction.
- **Storage, TIDAL, scrobbling & integrations (`#167`, 0.5.175)**: parallel 429 escalation + jitter, bounded/cleared `HiresCache`/`TwinCache`, SQLite `spawn_blocking`/indexes/`busy_timeout`, scrobbling race/retry/header bounds, Windows log rotation handle lock, Discord/Tray/SMTC/MPRIS/Settings races & validation.
- **Frontend, `site/` & CI (`#168`, 0.5.176)**: async `.catch()` and unmount staleness races, complete cache clearing on logout/`session-lost`, theme/accent rollback and shared player sync keys, 4 Hz `SignalPath` & idle backdrop animations, `site/` canonical preview/HTTPS link validation, release script & `e2e` Authenticode verification, SHA-pinned GitHub Actions, `pin-project-lite` `0.2.19` update.

## Dependency advisories that cannot be fixed (2026-11-22)

- **`glib` 0.18, RUSTSEC-2024-0429** (unsound `VariantStrIter` iterators, Dependabot asks for `>= 0.20`): pulled in by Tauri itself on Linux (`tauri`, `tauri-runtime-wry`, `wry`, `tao`, `muda`, `webkit2gtk` through `gtk` 0.18, `cargo tree -i glib@0.18.5 --target x86_64-unknown-linux-gnu`). The Rust GTK 3 bindings stopped at 0.18; 0.20 only exists for GTK 4, so no compatible version exists until Tauri moves to GTK 4. Seaglass never calls `VariantStrIter` and the crate is Linux-only. `cargo audit` only warns on it; the Dependabot alert is dismissed as "vulnerable code is not actually used". Recheck when Tauri changes its GTK version.
- Same situation, warnings only: `proc-macro-error` (RUSTSEC-2024-0370, build-time macro, unmaintained, no fixed upgrade).
- **`zbus_names` / `zvariant` / `zvariant_derive`** (RUSTSEC-2026-0371 / 0370 / 0372, D-Bus, Linux, warnings only): no longer maintained on their own, merged into `zbus` 6.0 (advisories of 2026-10-16). Seaglass's MPRIS uses `zbus` 5 and could move, but `tauri-plugin-opener` and `tauri-plugin-single-instance` still pull `zbus` 5 (`cargo tree -i zbus_names@4.3.5 --target x86_64-unknown-linux-gnu`), so the warnings would stay. Recheck when the plugins move to `zbus` 6.
- **`zbus` 4.4.0 and its `zvariant` 4.2.0, RUSTSEC-2026-0724, 0740, 0741 and 0752** (vulnerabilities, medium 5.5, published on 2026-12-26 for the first one, 2026-12-29 for the next two and 2026-12-31 for the last one, Linux only; **ignored in `ci.yml`**, the only ones): a message from another program on the bus can cut the program off from D-Bus, use up its memory or make it panic. With 0752, a service that registers or removes objects while it answers a call can lock up; Seaglass and `tauri-plugin-single-instance` only register theirs at startup (`serve_at` on the connection's builder). No data is exposed.
  - The app has the fix (#424): MPRIS, notifications, `tauri-plugin-opener` and `tauri-plugin-single-instance` use `zbus` 5, now 5.19.3, with `zvariant` 5.15.2: the first versions of their series with the four fixes. The stored session was never concerned: `keyring` goes through `dbus-secret-service` (libdbus).
  - What is left is `zbus` 4.4.0 and `zvariant` 4.2.0, only in `Cargo.lock`, for an optional backend of `keyring` 3 that is not enabled: never compiled (`cargo tree -i zbus@4.4.0 --target x86_64-unknown-linux-gnu` prints nothing).
  - **Remove the four `--ignore`** once `keyring` no longer brings 4.4.0 into the lock file: at each of its updates, run `cargo audit --file src-tauri/Cargo.lock` without them. Until then, they would also hide a return to a `zbus` 5 older than 5.19.3 or a `zvariant` 5 older than 5.15.2.
  - `cargo update -p zbus@<version>` also moved sixteen unrelated crates to other versions of their dependencies already in the lock file, mostly older (`windows-sys` 0.61 to 0.52, `getrandom` 0.4 to 0.3). Only the entries of `zbus`, `zbus_macros`, `zvariant` and `zvariant_utils` were kept, and `cargo tree --locked` accepts the result. Same with 5.19.3.
- **`chrono` 0.4.45, RUSTSEC-2026-0543** (unmaintained, warning only, seen on 2026-11-25): pulled in by `tauri-utils` through `serde_with`, not by Seaglass. Recheck when Tauri drops it.

## Audit of 2026-11-25 (0.5.117)

Audit by reading the code added since 0.4.94 (remote, playback handoff and its relay tunnel, Pushkin, play log, playlist import, relay) and the Windows `unsafe` code, with `fmt`, `clippy`, the tests, `pnpm check`, `pnpm audit` and `cargo audit` (app and relay: no vulnerability). Checked and sound: one `expect` outside tests (startup), `SAFETY` notes on every Windows `unsafe` block, no token in logs (URLs redacted, Pushkin's signed URL kept out of errors), strict CSPs and no `innerHTML` in the guest and remote pages, tunnel route allowlist (tested), tunnel AEAD bound to direction and request with replay refusal, constant-time code comparison, short links of other services only followed to a recognized link, no secret committed.

Fixed in the relay (to redeploy): bodies were buffered before the rate limit and the lookup of their Jam or device, per-address limits counted each IPv6 address on its own, and PC connections were read at any time with 12 MiB messages (details in `docs/jam.md`, "Relay"). Left open at the time: the remote and handoff server speaks plain HTTP on the local network with a long-lived owner code, which since gitea#430 also unlocked the tunnel route (#62, 0.5.118: the route is only handed out during a pairing window, with a new key each time); the owner code and tunnel key stay in SQLite rather than the credential manager (#61, fixed in 0.5.120: moved to the system credential store); the local server's read timeout (#60, fixed in 0.5.119: raised to 20 s for large transfers); files well over 400 lines (`ipc.ts`, `jam.js`, `App.svelte`, #45, split across 0.5.121–0.5.149). Not covered: on-device testing, the Android Kotlin code, `site/`, ListenBrainz and playlist import in detail, the deployed relay.

## Audit of 2026-11-10 (0.4.94)

Audit of the whole project by reading the code, with `fmt`, `clippy`, the tests and `pnpm check`. Nothing serious. Follow-ups in issues gitea#253 to gitea#265: Jam relay reconnection (gitea#253), Android media session commands (gitea#254), frozen or crashed mpv (gitea#255), Jam limits (gitea#256, gitea#257), sign-in page cookies (gitea#258), session rejected midway (gitea#259), saving on close (gitea#260), mpv from `PATH` (gitea#261), small defects (gitea#262), `cargo audit` in CI (gitea#263), frontend tests (gitea#264), this split of the documentation (gitea#265). Checked on that occasion in the Tauri 2.12.5 code: a remote origin (sign-in window) always goes through the ACL, even for the app's own commands. Not covered: `cargo audit` (tool missing), on-device testing, Windows `unsafe` code in detail.

Small defects (gitea#262, 0.4.97): unreadable fragment ignored by the guest page; `https_only(true)` on the TIDAL, other-service links and APK clients (the `tidal/mod.rs` test that targets `127.0.0.1` over HTTP has its own client); `strip_decorations` looks for "feat." with `to_ascii_lowercase`. Android's `FileProvider` is **kept**: wry (`RustWebChromeClient.createImageFile`) uses it for a photo taken from an `<input type="file">`; its paths are narrowed to `getExternalFilesDir(Pictures)` (`res/xml/file_paths.xml`).

## Audit (0.4.57, gitea#144 to gitea#148)

Security and performance audit of 2026-11-03, by reading the code. Nothing serious on the security side (strict CSP, `core:default` capability, mobile plugin with no command for the UI, manifest server token, Keystore). Fixed: signed URLs in network errors (gitea#144), Android sign-in page and backup (gitea#145), Android rendering (gitea#146), position and saving in the background (gitea#147), token refresh and resolution (gitea#148). Ruled out, with the reason in the issue: filtering media session controllers (gitea#145, risk for the Buds and the lock screen), HTTP compression (gitea#148, TIDAL does not compress). Not handled: virtualization of long lists on Android (to be measured on the S21 first).
