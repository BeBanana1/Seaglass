# Audits

Seaglass implementation notes, read on demand (index in [`AGENTS.md`](../AGENTS.md)).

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
- Same situation, warnings only: `proc-macro-error` (build-time macro), `zbus_names` / `zvariant` / `zvariant_derive` (D-Bus, Linux), all unmaintained, no fixed upgrade.
- **`chrono` 0.4.45, RUSTSEC-2026-0543** (unmaintained, warning only, seen on 2026-11-25): pulled in by `tauri-utils` through `serde_with`, not by Seaglass. Recheck when Tauri drops it.

## Audit of 2026-11-25 (0.5.117)

Audit by reading the code added since 0.4.94 (remote, playback handoff and its relay tunnel, Pushkin, play log, playlist import, relay) and the Windows `unsafe` code, with `fmt`, `clippy`, the tests, `pnpm check`, `pnpm audit` and `cargo audit` (app and relay: no vulnerability). Checked and sound: one `expect` outside tests (startup), `SAFETY` notes on every Windows `unsafe` block, no token in logs (URLs redacted, Pushkin's signed URL kept out of errors), strict CSPs and no `innerHTML` in the guest and remote pages, tunnel route allowlist (tested), tunnel AEAD bound to direction and request with replay refusal, constant-time code comparison, short links of other services only followed to a recognized link, no secret committed.

Fixed in the relay (to redeploy): bodies were buffered before the rate limit and the lookup of their Jam or device, per-address limits counted each IPv6 address on its own, and PC connections were read at any time with 12 MiB messages (details in `docs/jam.md`, "Relay"). Left open at the time: the remote and handoff server speaks plain HTTP on the local network with a long-lived owner code, which since #430 also unlocked the tunnel route (#62, 0.5.118: the route is only handed out during a pairing window, with a new key each time); the owner code and tunnel key stay in SQLite rather than the credential manager (#61, fixed in 0.5.120: moved to the system credential store); the local server's read timeout (#60, fixed in 0.5.119: raised to 20 s for large transfers); files well over 400 lines (`ipc.ts`, `jam.js`, `App.svelte`, #45, split across 0.5.121–0.5.149). Not covered: on-device testing, the Android Kotlin code, `site/`, ListenBrainz and playlist import in detail, the deployed relay.

## Audit of 2026-11-10 (0.4.94)

Audit of the whole project by reading the code, with `fmt`, `clippy`, the tests and `pnpm check`. Nothing serious. Follow-ups in issues #253 to #265: Jam relay reconnection (#253), Android media session commands (#254), frozen or crashed mpv (#255), Jam limits (#256, #257), sign-in page cookies (#258), session rejected midway (#259), saving on close (#260), mpv from `PATH` (#261), small defects (#262), `cargo audit` in CI (#263), frontend tests (#264), this split of the documentation (#265). Checked on that occasion in the Tauri 2.12.5 code: a remote origin (sign-in window) always goes through the ACL, even for the app's own commands. Not covered: `cargo audit` (tool missing), on-device testing, Windows `unsafe` code in detail.

Small defects (#262, 0.4.97): unreadable fragment ignored by the guest page; `https_only(true)` on the TIDAL, other-service links and APK clients (the `tidal/mod.rs` test that targets `127.0.0.1` over HTTP has its own client); `strip_decorations` looks for "feat." with `to_ascii_lowercase`. Android's `FileProvider` is **kept**: wry (`RustWebChromeClient.createImageFile`) uses it for a photo taken from an `<input type="file">`; its paths are narrowed to `getExternalFilesDir(Pictures)` (`res/xml/file_paths.xml`).

## Audit (0.4.57, #144 to #148)

Security and performance audit of 2026-11-03, by reading the code. Nothing serious on the security side (strict CSP, `core:default` capability, mobile plugin with no command for the UI, manifest server token, Keystore). Fixed: signed URLs in network errors (#144), Android sign-in page and backup (#145), Android rendering (#146), position and saving in the background (#147), token refresh and resolution (#148). Ruled out, with the reason in the issue: filtering media session controllers (#145, risk for the Buds and the lock screen), HTTP compression (#148, TIDAL does not compress). Not handled: virtualization of long lists on Android (to be measured on the S21 first).
