# Seaglass

Unofficial TIDAL client for Windows, macOS, Linux and Android, with a fully custom UI and lossless / bit-perfect playback handed to mpv on desktop (Media3 on Android).
Personal project, Windows first.

> Status: current version in `VERSION`, log in [`CHANGELOG.md`](CHANGELOG.md) (a published version has a `v<version>` tag). Phases 0 to 5 shipped (WASAPI exclusive mode in 0.5.0, gitea#245). Android APK (gitea#24, [`docs/android.md`](docs/android.md)), Linux AppImage (gitea#17, [`docs/linux.md`](docs/linux.md)) and macOS disk image (#371, [`docs/macos.md`](docs/macos.md)) are shipped and updated alongside Windows (`pnpm release:all`).

This file holds the instructions for any coding agent. It only keeps what matters for every task. Implementation notes live in `docs/`: see "Documentation" below and read the area's file before touching it. What is specific to one tool stays in its own file (`CLAUDE.md` and `.claude/` for Claude Code, `GEMINI.md` for Gemini CLI).

## Non-negotiable principles

1. **Streaming only.** No downloading, exporting or caching of audio streams on disk. No DRM circumvention: if a stream is protected by Widevine, it is not played, and a clear error is raised.
2. **Rust is the source of truth.** The UI has no business logic: it displays the state received from the backend and sends commands. It never talks to TIDAL or mpv directly.
3. **Everything TIDAL-related lives in `src-tauri/src/tidal/`.** It is an undocumented private API that can change at any time: the rest of the code only depends on the types in `tidal::models`, never on raw JSON formats.
4. **No secrets in the repository.** Client ID / secret in `.env` (gitignored) or environment variables. User tokens in the system credential store (`keyring` on Windows Credential Manager / macOS Keychain / Linux Secret Service, Android Keystore). Never log a token, even truncated.
5. **No TIDAL name or logo** in the app name, icon or window title. The notice "Unofficial client, not affiliated with TIDAL" appears in Settings › About and in the README.

## Stack

| Layer | Choice |
|---|---|
| App | Tauri 2 |
| Backend | Rust stable, `tokio`, `serde`, `reqwest` (rustls), `thiserror` + `anyhow`, `tracing`, `base64`, `rand` (codes, nonces, shuffle), `sha2` (PKCE, APK checksums), `icu_normalizer` (titles compared without accents, already compiled by `url`, #293) |
| Frontend | Svelte 5 + TypeScript + Vite, `pnpm`, `vitest` tests, Prettier (+ `prettier-plugin-svelte`), `@phosphor-icons/core` (dev only: SVG icon assets bundled at build time, #181), `axe-core` (dev only: accessibility audit, #113), `pixelmatch` + `pngjs` (dev only: visual comparison), `@noble/hashes` + `@noble/ciphers` (dev only: built into the remote page's committed `sealed.js`, `pnpm build:remote-crypto`, #227) |
| Audio | mpv driven over JSON IPC (named pipe on Windows, Unix socket on Linux and macOS; shipped with the app on Windows, next to it, and on macOS, in `Contents/Helpers/mpv/`; the system's on Linux); Media3 on Android |
| Storage | SQLite (`rusqlite`) for the queue, settings and metadata cache |
| Secrets | `keyring` (Windows Credential Manager, Linux Secret Service via `sync-secret-service`, macOS Keychain via `apple-native`) and Android Keystore |
| Integrations | Windows SMTC (`windows` crate), MPRIS on Linux (`zbus` 5, already pulled in by the plugins, gitea#312), Now Playing and notifications on macOS (`objc2-media-player` and `objc2-user-notifications`, with `objc2`, `objc2-foundation` and `block2`, already pulled in by Tauri, #371), notification area icon (`tauri`, `tray-icon` feature), Discord presence (hand-written IPC, gitea#215), ListenBrainz (gitea#431) and Last.fm (`md-5`, #154) scrobbling |
| Type generation | `ts-rs` (dev-dependency only: TypeScript types for the UI from the Rust ones, #44) |
| End-to-end tests | WebDriver for WebView2 (`msedgedriver`, fetched to match the runtime, attached to the app), `webdriverio` in its own package `e2e/`, `e2e` Cargo feature (fake TIDAL server and engine, #111) |
| Website | Astro + Starlight in `site/` (own package, not shipped in the app, #18) |
| Updates | `tauri-plugin-updater` (signed NSIS installer, Linux AppImage and macOS app, `latest.json` manifest) and Android APK updates (`apk_update.rs`, `android.json`, GitHub releases #141) |
| System | `tauri-plugin-autostart` (launch at startup, driven from Rust only), `tauri-plugin-single-instance` (single instance, gitea#83), `tauri-plugin-opener` (links in the browser, from Rust only, gitea#188), `tauri-plugin-global-shortcut` (global shortcuts, from Rust only, gitea#413), `qrcode` without its default features (Jam QR code as SVG, gitea#25), `tokio-tungstenite` (connection to the Jam relay, gitea#25; with `rustls`, `rustls-platform-verifier` and `futures-util` as direct dependencies, already compiled by `reqwest`), `aws-lc-rs` (ChaCha20-Poly1305 end-to-end encryption for handoff/history tunnel, gitea#430), `jni` + `ndk-context` + `tauri-plugin-seaglass-mobile` (Android native bridge) |

Ask before adding a dependency that is not in this list. Asking is not avoiding: when a maintained, standard package does exactly the job, propose it rather than hand-writing and maintaining a local equivalent (a generation script, a copied file, a reimplementation). Weigh and state in the proposal: maintenance and popularity, GPL-compatible license, transitive dependencies and install scripts, build-time only vs shipped, cost in compile time and bundle / APK size. Prefer a dev-only or build-time dependency over a runtime one; for Rust, check whether a crate already compiled by the stack covers it first.

## Target layout

```
seaglass/
├─ AGENTS.md                # instructions for any coding agent (this file)
├─ CLAUDE.md                # Claude Code only: imports AGENTS.md, adds its own specifics
├─ GEMINI.md                # Gemini CLI only: same, for Gemini
├─ CHANGELOG.md              # version log
├─ changes/                  # release notes of the next version, one file per PR, and highlights/ for "What's new" (changes/README.md)
├─ docs/                     # implementation notes per area (see "Documentation")
├─ .github/                  # CI (workflows/ci.yml, workflows/visual.yml, workflows/macos-app.yml, workflows/macos-themes.yml, workflows/codeql.yml, dependabot.yml), issue and PR templates
├─ scripts/                  # release, Android/Linux/site publishing, screenshots, CI helpers
├─ spike/                    # phase 0: throwaway Python scripts
├─ relay/                    # Jam relay (gitea#25): separate crate, Docker behind Caddy
├─ e2e/                      # end-to-end smoke tests (#111): fake TIDAL server, WebdriverIO, own package; demo/: the demo app (`pnpm demo:app`)
├─ site/                     # project website (gitea#517): Astro + Starlight (#18), own package, scripts/publish-site.ps1
├─ src/                      # Svelte frontend
│  ├─ app/                   # App.svelte's logic: shell state, Android Back, outside requests, window events
│  ├─ lib/ipc.ts             # typed wrappers for Tauri commands and events
│  ├─ lib/bindings/          # `ts-rs` generated TypeScript types from Rust
│  ├─ controls.css           # styles of the play button, progress bar and volume chosen per theme (#527)
│  ├─ lib/eggs/              # easter eggs (dates, soundtracks)
│  ├─ lib/icons/             # bundled Phosphor SVG icon assets (#181)
│  ├─ lib/transport.ts       # real invoke/listen, or a mock backend outside Tauri (dev)
│  ├─ lib/mock/              # mock backend + fixtures.json (gitignored) to preview the UI
│  ├─ lib/stores/            # mirror of the backend state (player, queue, library, ui, nav, remoteControl…)
│  ├─ lib/i18n.svelte.ts     # current language and `t` dictionary; state + strings per area in lib/i18n/
│  ├─ components/            # including backdrops/ (per-theme backgrounds) and equalizer/
│  ├─ themes/                # 20 theme stylesheets (overrides per class); 3 more families only in app.css: 23 families, 40 variants
│  └─ views/                 # Home, Search, Album, Artist, Playlist, Library, Folder, NowPlaying, Queue, Settings, CustomSmartList…
└─ src-tauri/
   ├─ mpv/seaglass.conf        # mpv config dedicated to the app
   └─ src/
      ├─ lib.rs              # Tauri setup, task startup
      ├─ content.rs          # filter on offered content (explicit gitea#368, AI gitea#369)
      ├─ engine.rs           # playback engine contract (`Op`, `Event`, `Engine` trait)
      ├─ android.rs          # Android JNI bridge helpers (secrets, links, shortcuts, crash setup, remote volume keys)
      ├─ media3.rs           # Android Media3 engine (plugin `plugins/seaglass-mobile`)
      ├─ updater.rs          # Desktop self-updates (`latest.json` manifest)
      ├─ apk_update.rs       # Android app updates (`android.json` manifest, APK, GitHub releases #141)
      ├─ export.rs           # library export (JSON and CSV) + export/history.rs (listening history, read back too, #346)
      ├─ batch.rs            # size of the batches a send queue posts (scrobblers, play log, #269)
      ├─ servers.rs          # built-in addresses of the online services (updates, relay), from the build
      ├─ text.rs             # text compared without case or accents (search, import, blind test)
      ├─ version.rs          # version numbers compared (APK updates, "What's new")
      ├─ utc.rs              # UTC dates without a date crate (crash reports, export)
      ├─ jam/                # Jam (gitea#25): api.rs (shared rules), backend.rs (the app's side), server.rs (local network), relay.rs (online), page/, remote/ (remote control, gitea#336)
      ├─ logs/               # on-disk log, crash reports (gitea#192)
      ├─ i18n.rs             # effective language, translated messages (`tr`, `trf!`), TIDAL locale
      ├─ commands/           # handler.rs (list of every command), auth.rs, player.rs, catalog.rs, collection.rs, custom_smart_lists/, settings/ (playback.rs, system.rs…)…: validate input then delegate
      ├─ tidal/              # auth.rs, api.rs, session.rs (sign-in state, token refresh) + restoring.rs (stored session at launch, #310), request.rs (authenticated calls), catalog.rs, home.rs (paged home), playlist.rs (cached pages), mix.rs (mixes, radios), hires.rs + twin.rs (hi-res editions), credits.rs, raw.rs (raw JSON), paging.rs (paged lists), models/, cache.rs, manifest.rs (DRM), soundtracks.rs (curated soundtracks, gitea#399), folders.rs (playlist folders, gitea#331), playlog.rs (play log reported to TIDAL, #34), pushkin.rs + pushkin/lifecycle.rs (one stream per account, #35)
      ├─ player/             # actor.rs, command.rs (`Cmd`), dispatch.rs, emit.rs (what goes out), playback.rs (engine window), resolve.rs (stream of a track), controls.rs, queue.rs, state.rs, eq.rs, equalizer.rs, exclusive.rs, blind/…
      ├─ mpv/                # engine.rs (mpv engine), process.rs, ipc.rs, events.rs, device.rs (outputs), exclusive.rs, filters.rs + chains.rs (`af`), job.rs / lifeline.rs (mpv stops with the app: Windows / macOS), appimage_env.rs, serve.rs (MPDs served over local HTTP)
      ├─ store/              # SQLite (including snapshots.rs, smart_rules/, scrobbles.rs…)
      ├─ e2e/                # `e2e` feature only (#111): in-memory keyring, fake engine; tidal/e2e.rs routes TIDAL to the fake server
      ├─ tls.rs              # TLS config of the app's WebSockets (Jam relay, tunnel, Pushkin)
      ├─ handoff/            # playback handoff and in-app remote control with the linked computer (gitea#414, #176, #192): transport.rs, credentials.rs, sealed.rs, lan.rs (sealed calls on the local network), find.rs (the computer at a new address, #388), local_network.rs (Android's permission, #385), history.rs, remote/
      ├─ foreign/            # links from other services: Jam (gitea#229, links.rs, meta.rs, matching.rs), playlist import (gitea#328, playlists.rs, import.rs)
      └─ integrations/       # mod.rs (NowPlaying, Observers), smtc.rs, mpris/ (Linux), tray.rs, menu_bar.rs and media_center/ (macOS, #371), thumbbar/, notify/, hotkeys.rs, media_session.rs, car/ (Android Auto, #204), page_visibility.rs, discord/ (Discord presence), scrobble/ (ListenBrainz gitea#431, Last.fm #154)
```

## Player architecture

- **Single actor.** One tokio task owns `Player` (queue + state). Everything goes through an `mpsc::Sender<Cmd>`: UI commands, engine events, SMTC. No `Mutex` on the player state.
- **Playback engine** (`engine.rs`, 0.4.42, gitea#24): the actor only sends semantic operations (`Op::Play`, `Preload`, `RemoveNext`, `DropPrevious`, `Seek`, `LoopCurrent`, `Volume`, `CurrentFilters`…) and receives already translated `Event`s (`Position`, `Advanced`, `Ended(End::Eof | OutputFailed | Error)`, `Stopped`…). `mpv/engine.rs` (`MpvEngine`) translates both ways (`commands`, `translate`, pure tested logic; `cargo test live_engine_window -- --ignored --nocapture` with a real mpv). No mpv JSON command outside `mpv/`. Android's Media3 engine implements the same `Engine` trait. `AudioDevice` and `CacheSize` stay in `mpv` (desktop settings).
- **Queue** (`player/queue.rs`):
  - `context: Vec<TrackId>` (original album / playlist), `order: Vec<usize>` (play order, shuffled or not), `pos`
  - `manual: VecDeque<Entry>` takes priority over the context ("Play next" = `push_front`, "Add to queue" = `push_back`; each `Entry` pairs a `TrackId` with its `Origin`)
  - `history: Vec<Entry>` for "Previous", independent of shuffle
  - `repeat: Off | All | One`
  - Shuffle = Fisher-Yates over the remaining tracks, current track first. Turning shuffle off restores the original order at the current track.
- **mpv window of at most 2 entries**: current track + next one. Stream URLs are signed and expire, so nothing further is ever loaded.
  - Preload the next one (`loadfile <url> append`) when `duration - time_pos < 30 s`.
  - On `playlist-pos == 1`: advance the queue, `playlist-remove 0`, the slot of the next track (`player/next_slot.rs`) is empty again.
  - **Any change to the queue** (play next, shuffle, removal, repeat) → `playlist-clear` if a next track is loaded: it keeps the entry being played. Never `playlist-remove 1`, which can cut a track mpv has just moved to (#289).
- **Repeat One** = `loop-file=inf` on the mpv side, no reload.
- **Previous**: if `time_pos > 3 s`, seek to 0, otherwise the last track of `history` with `loadfile … replace`.
- **Playback error** (`end-file` reason `error`): request a URL again once, then skip to the next track and emit a `toast` event.
- **To the UI**: `player-state` event emitted only when the state changed, with `time_pos` limited to about 4 Hz. The UI estimates the position between events and follows it with a timer (`followPosition`: a few updates per second, no frame loop, stopped while the page is hidden). The queue list goes out in a separate `queue-state` event, emitted only when the queue changes (otherwise it would be resent 4 times per second).
- **Persistence**: queue and position saved in SQLite (2 s debounce), restored paused at startup.

## Roadmap

0. ~~**Spike**~~ ✅: Python script `spike/play.py` with `tidalapi`: sign-in, fetching a track's manifest, playback in mpv. DRM-free FLAC streams confirmed with the PKCE client.
1. ~~**Skeleton**~~ ✅: Tauri + Svelte, `mpv/` module (process + IPC + events), `login` (PKCE), `search`, `play`, `toggle_pause`, `seek` commands. Minimal player actor (one track at a time).
2. ~~**Queue**~~ ✅: `queue.rs` (tested), gapless, retry on error, repeat One through `loop-file`, SQLite persistence.
3. ~~**Views**~~ ✅: home, multi-type search, album, artist, playlist, library (playlists, albums, artists, tracks).
4. ~~**Integrations + UI**~~ ✅: SMTC; Seaglass / Studio / Atelier / Acidwave / Surrealism themes, "Now playing" view, signal path, keyboard shortcuts. Discord presence in 0.4.92 (gitea#215); ListenBrainz (gitea#431) and Last.fm (#154) scrobbling.
5. ~~**Polish**~~ ✅: NSIS installer, bundled mpv + Job Object, signed updates, release script; update hosting (v0.4.4 published); CI; mixes and radios (0.4.8); WASAPI exclusive mode (0.5.0, gitea#245).

## Documentation

Implementation notes, read on demand: verified endpoints, measurements, pitfalls, classes overridden by themes, procedures.

| File | Content | Read before touching |
|---|---|---|
| [`docs/player.md`](docs/player.md) | mpv (options, cache, normalization, output device, AVX2), manifests and pipe, queue and persistence, queue commands, volume, sleep timer, automatic radio, suggestions, listening history, hi-res edition | `player/`, `mpv/`, `engine.rs`, `store/` |
| [`docs/tidal.md`](docs/tidal.md) | spike results, sign-in and DRM guard, catalog endpoints, feed, mixes, lyrics, library writes, "Save for later", track info and credits, backend performance | `tidal/`, `commands/catalog.rs`, `commands/collection.rs` |
| [`docs/interface.md`](docs/interface.md) | navigation, settings, shortcuts, preview without Tauri (URL parameters), CSP, pages and lists, context menu, pasted links, list performance, language | `src/` outside themes, `commands/settings/`, `i18n.rs` |
| [`docs/themes.md`](docs/themes.md) | tokens, backgrounds, accent color, cascade, notes on each theme, overridden classes | `src/themes/`, `app.css`, `components/backdrops/`, and before renaming a component class |
| [`docs/system.md`](docs/system.md) | SMTC, MPRIS, Discord presence, global shortcuts, notification area, launch at startup, logs and crash reports, desktop performance measurements | `integrations/` (desktop), `logs/` |
| [`docs/linux.md`](docs/linux.md) | what differs on Linux (audio output, stopping mpv, exclusive mode), building and testing in WSL | desktop `cfg(not(windows))` code, a Linux package |
| [`docs/macos.md`](docs/macos.md) | what differs on macOS (#371), the bundled mpv, updates, releases, the app built by the CI, working without a Mac | `cfg(target_os = "macos")` code, the `macos` CI job, `macos-app.yml`, `scripts/macos-*.sh`, `scripts/release-macos.ps1` |
| [`docs/android.md`](docs/android.md) | Android app status, Media3 engine, media session, native bridge, secrets, touch layout, APK distribution, building and testing on the S21 | `media3.rs`, `android.rs`, `plugins/seaglass-mobile/`, `gen/android/`, `data-platform="android"` styles |
| [`docs/jam.md`](docs/jam.md) | local and online Jam, guest API, safeguards, relay, links from other services, remote control | `jam/`, `foreign/`, `relay/` |
| [`docs/release.md`](docs/release.md) | NSIS installer, bundled mpv, updates, signing, release scripts, release on the forge, CI | `scripts/`, `updater.rs`, `tauri*.conf.json`, `.github/` |
| [`docs/self-hosting.md`](docs/self-hosting.md) | step-by-step guide to build, sign and distribute your own Seaglass (links to the files above) | a build or release variable, key or script step, to keep the guide in step |
| [`docs/audits.md`](docs/audits.md) | past audits and what they ruled out | a security or performance question already settled |

## Commands

PowerShell on Windows.

```powershell
# Spike
python -m venv spike\.venv; spike\.venv\Scripts\Activate.ps1
pip install -r spike\requirements.txt
python spike\play.py login --pkce
python spike\play.py search "<query>"
python spike\play.py probe <id>
python spike\play.py play <id> --exclusive

# App (from phase 1)
pnpm install
pnpm tauri dev
cd src-tauri; cargo fmt; cargo clippy --all-targets -- -D warnings; cargo test
cargo test live_catalog -- --ignored --nocapture   # real endpoints (session required)
cargo test dump_ui_fixtures -- --ignored          # UI preview data
pnpm format                                       # Prettier on src/ and e2e/ (CI: pnpm format:check)
pnpm check
pnpm test                                         # frontend tests (vitest)
node scripts/visual-diff.mjs --base=origin/main    # what changed on screen (docs/interface.md, "Visual comparison")
pnpm --dir e2e build; pnpm --dir e2e test          # end-to-end smoke tests, Windows (docs/release.md)
pnpm demo:app                                     # real app on an invented catalog, no account (docs/interface.md, "Demo app")
pnpm --dir site dev                               # website (build: `build`, then `preview` under the server's CSP)
pnpm release                                      # signed installer in release/ (see docs/release.md)
pnpm release:prepare                              # version number + CHANGELOG.md section from changes/, and its pull request
pnpm release:prepare -Publish                     # the same, then waits for the merge and runs release:all -Publish
pnpm release:all -Publish                         # Windows + Android + Linux (WSL) + macOS (GitHub, docs/macos.md), tag, GitHub release
```

## Conventions

- Frontend: Prettier (`pnpm format`, width 100, `.prettierrc.json`) must pass `pnpm format:check`, run by CI. `.editorconfig` covers the other files. The commit that formatted everything is listed in `.git-blame-ignore-revs` (`git config blame.ignoreRevsFile .git-blame-ignore-revs`).
- Rust: `cargo fmt` and `clippy -D warnings` must pass. No `unwrap()` / `expect()` outside tests and initialization. Typed errors with `thiserror` in modules, `anyhow` only at the boundaries.
- Tauri commands return `Result<T, String>` or a serializable error, never panic.
- Types shared between UI and Rust are defined on the Rust side. Those deriving `ts_rs::TS` (in tests only) are generated into `src/lib/bindings/` by `cargo test` and re-exported by `src/lib/ipc.ts` (#44, #112, `docs/interface.md`). A new IPC type derives `ts_rs::TS` too; the few left hand-written in `ipc.ts` say why.
- Unit tests are mandatory for `player/queue.rs` (shuffle, repeat, manual queue, previous): it is pure logic, with no mpv or network.
- **Language**: identifiers, code, docs (`*.md`), comments, `tracing` log messages and untranslated technical error details, commit messages, issues and PRs in English. Everything is in English since #8: French left in code is data, test values or the French half of a UI string. A message shown to the user goes through `tr` / `trf!`, never a bare French or English string. UI strings stay translated in `src/lib/i18n/` and `src-tauri/src/i18n.rs` (French and English). `CHANGELOG.md` is in English too: the app shows it to everyone, whatever its language.
- Commits follow Conventional Commits (`feat(player): …`).
- **Version**: `VERSION` at the root is the source of truth, shown in the app header (followed by `+dev` between two releases). `0.<minor>.<patch>` before 1.0: a release with new features raises the minor (`pnpm release:prepare -Minor`), one that only fixes raises the patch. **A pull request never touches it**: every change set that modifies the shipped app (code, config, dependencies) adds a release note `changes/<issue>-<topic>.md` instead ([`changes/README.md`](changes/README.md)), none for documentation alone (`*.md`), CI or scripts. CI checks it ("Version check" in `docs/release.md`). `pnpm release:prepare` turns the notes into a version (`VERSION`, `src-tauri/Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`); `tauri.conf.json` has no version and takes Cargo's.
- License GPL-3.0 (`LICENSE`).

## Issues and pull requests

- **Repository**: [`BeBanana1/Seaglass`](https://github.com/BeBanana1/Seaglass) on GitHub (issues, PRs, CI, releases). The former Gitea repository is a private archive (`docs/maintainer.md`). In code and docs, a Gitea issue or PR is written `gitea#n` and a bare `#n` is always a GitHub one (#247). Two places keep the old form: commit messages older than 2026-11-22 and `CHANGELOG.md` entries up to 0.5.106, whose `#n` (up to 528) are Gitea's.
- **Labels**: `platform/android` | `platform/windows` | `platform/linux` | `platform/macos` (one at most; none = all), `type/bug` | `feature` | `improvement` | `perf` | `security` | `chore` | `docs` (one), `area/player` | `tidal` | `ui` | `theme` | `library` | `release` | `ci` (several allowed), `status/needs-info` | `blocked` | `wontdo` | `duplicate` (one at most; GitHub does not enforce it). On a pull request, `visual-ok` accepts the changes that the `Visual` check found (the maintainer's call). Every issue created or handled gets at least one `type/` and one `area/`; `status/needs-info` when it waits for an answer from the maintainer or the reporter, removed once they answered; `status/wontdo` on a rejected proposal.
- To handle an issue: read it with its comments, **set its status to In progress right away, before working on the plan** (next point), post a comment with the plan before coding, work on an `issue-<n>-<topic>` branch, reference the issue in the commit (`fix(ui): … (#8)`) and open a PR to `main` with `Closes #<n>`. Answer in the issue when a question comes up rather than guessing.
- **Issue status**: GitHub's native **Status** field of the issue (Draft, Backlog, Todo, In progress, In review, Done…), neither a label (do not create a `status/in-progress` one) nor a Project board. `gh issue edit` has no option for it (gh 2.108): use the GraphQL mutation `setIssueStatus`, which takes the id of a status, found by its name in `planningStatuses`. Needs write access to the repository. Only In progress is set by hand: GitHub moves the issue to In review when a ready pull request is linked to it (`Closes #<n>`), and to Done when it is closed. The feature is in public preview: if the call fails, look at the current schema and fix this point.

  ```powershell
  # Same GH_TOKEN as for any other gh call. The values go through -f / -F: quotes inside the query break in one PowerShell version or the other.
  $n = 123; $status = 'In progress'
  $r = (gh api graphql -f o=BeBanana1 -f r=Seaglass -F n=$n -f query='query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){issue(number:$n){id} planningStatuses(first:20){nodes{id name}}}}' | ConvertFrom-Json).data.repository
  $s = ($r.planningStatuses.nodes | Where-Object name -eq $status).id
  gh api graphql -f i=$($r.issue.id) -f s=$s -f query='mutation($i:ID!,$s:ID!){setIssueStatus(input:{issueId:$i,statusId:$s}){clientMutationId}}'
  gh api repos/BeBanana1/Seaglass/issues/$n --jq .status.name   # check: In progress
  ```
- **Several issues in a row**: open each issue's PR as soon as its branch is verified and pushed, before moving to the next one, so that CI jobs spread out instead of piling up at the end. Branch each one off `main`: release notes are separate files, so PRs no longer conflict on the version. Stack a PR on another one only when its code needs it, and then state the merge order in each description. On GitHub, a stacked PR only moves its base to `main` when the branch below it is deleted on merge ("Automatically delete head branches"); otherwise it merges into that branch and never reaches `main` (seen with #2): check the base before merging.

## Way of working (for coding agents)

- Provide **complete files** when modified, not partial patches.
- Shell commands in PowerShell.
- Before implementing anything that depends on a TIDAL endpoint, check its real behavior (spike or test request) rather than assuming it.
- Keep modules small: past about 400 lines of code (not counting tests, generated types, i18n dictionaries and fixtures), look for a natural seam (a separate responsibility, a group of commands, a transport) and propose a split along it. No seam, no split: line count alone is not a reason.
- **Documentation**: this file stays short. What is learned while handling an issue (verified endpoint, measurement, pitfall, decision and its reason) goes into the area's file in `docs/`, in the same PR. Fix or remove what is outdated rather than appending.
- **Changelog**: a PR writes its entry in `changes/` (one line, with the issue number; platform prefixes `Android:`, `Windows:`, `Linux:`, `macOS:`, `Desktop:`; `chore:` when users see nothing of it), never in `CHANGELOG.md`: `pnpm release:prepare` moves the entries there and writes the "(published <YYYY-MM-DD>)" marker the app's parser reads. A new feature or big change most users should know about also gets a highlight, in French and English, for the "What's new" dialog shown after an update (`changes/highlights/`, #515).
- Update the "Status" line and the roadmap of this file at the end of each phase.
- `CONTRIBUTING.md` restates the conventions for human contributors, `SECURITY.md` the reporting policy, `.github/ISSUE_TEMPLATE/` and `.github/PULL_REQUEST_TEMPLATE.md` the forms: update them when a convention here changes.
- **Tool-specific files**: this file is shared by every agent. A rule that only one tool can follow (its subagents, its import syntax, its signature) goes into that tool's own file (`CLAUDE.md` for Claude Code, `GEMINI.md` for Gemini CLI), never here; a rule that applies to every agent goes here, never only in a tool's file.

## Maintainer setup

Accounts, tools and devices specific to the maintainer (GitHub access as BeBanana1 with a signature, Gitea archive, answering in French, test devices) are in [`docs/maintainer.md`](docs/maintainer.md). An agent working for the maintainer reads it at the start of every session; a contributor's agent can ignore it.
