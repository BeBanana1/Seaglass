# macOS (#371)

Status: released since 0.7.0, for Apple silicon, as a disk image that updates itself (see "Releases"). GitHub builds the app with mpv inside and starts it on its runner (see "The app built by the CI"). Nobody on the project owns a Mac: what was tried by hand comes from a tester, who signed in and played music (December 2026). What is left to try is in the table below, the plan in #371, the reasons behind it in #362.

## What differs from the other desktops

| Area | macOS | State |
|---|---|---|
| Audio output | `--ao=coreaudio`, `coreaudio/` entries of mpv's device list (`mpv/device.rs`) | a FLAC track (16-bit / 44.1 kHz, shared) played by a tester; choosing a device not tried |
| Default device name | its CoreAudio UID (`mpv/coreaudio.rs`, #547), which also gives the pause on unplug and the settings per device with "System default" (see "Default output device") | read in the CI; no device unplugged nor changed by hand |
| Exclusive mode | on a device chosen in Settings only (see "Exclusive mode") | tried in the CI on virtual devices; no DAC, nobody has listened to it |
| mpv | bundled in `Contents/Helpers/mpv/` (see below); `PATH` otherwise, enough from a terminal only: an app opened from the Finder does not have Homebrew's folder there | tried in the CI |
| Stopping mpv on a crash | mpv quits when the connection held by the app closes (`mpv/lifeline.rs`): neither Job Object nor `prctl` here | tried in the CI (`kill -9`) |
| mpv IPC | Unix socket in the temporary folder, with a short name (see below) | tested in the CI |
| Tokens | Keychain (`keyring`, `apple-native`) | still signed in after a restart: to confirm with a tester |
| Sign-in | in a window of the app, with a link to the system browser under the button (`login_method`; the browser flow is Linux's, [`linux.md`](linux.md)): WebKit too, which TIDAL's bot check ended up blocking on Linux | tried by a tester; whether in the window or through the browser is not known |
| Keys | ⌘ instead of Ctrl, a few changed (see "Keys, menus and window") | tested without a Mac; two of them pressed in the CI |
| Menu bar | our own menus, in the app's language (`integrations/menu_bar.rs`) | tried in the CI |
| Closing the window | hides it, the music goes on; ⌘Q quits, the Dock icon shows it again | tried in the CI |
| Icon in the menu bar (the notification area elsewhere) | a silhouette, and any click opens its menu (`integrations/tray.rs`) | shows in the CI |
| Discord presence, launch at startup, global shortcuts | the same code as the other desktops, already active; Discord's socket is in `$TMPDIR`, which `discord/ipc.rs` already looks at | not tried |
| Media keys and Now Playing | `integrations/media_center/` (see "Now Playing, notifications, language") | tested in the CI, no key pressed |
| Notifications | `integrations/notify/center.rs` | written, not tried |
| Language | the first of the system's list we have (`NSLocale::preferredLanguages`: German then French gives French, as for macOS's own panels), or the one chosen for the app in System Settings: an app opened from the Finder has no `LANG` | tried in the CI |
| App Nap | held off during playback | tested in the CI, effect not measured |
| Updates | the plugin replaces the `.app`, then the app restarts (see "Updates") | tried in the CI |

## Keys, menus and window

- **`platform` answers `macos`** (`commands/settings/system.rs`), hence `platform.mac` and `data-platform="macos"`. It stays a desktop: only `platform.mobile` changes the layout.
- **Keys** (`src/lib/shortcuts.ts`, tested): one place recognizes them and gives their text, for every system. Not just ⌘ for Ctrl: ⌘M minimizes a window (mini player: ⇧⌘M, as in Apple's player), ⌥← moves by a word (back and forward: ⌘← and ⌘→, outside text fields only), F11 shows the desktop (full screen: ⌃⌘F, from the system's menu item).
- **Strings** (`src/lib/i18n/mac.ts`): what macOS says differently is laid over the shared dictionaries, so components do not ask for the system. `mac.test.ts` fails when a shared string names Ctrl, Alt, F11, Windows, the notification area, the AppImage or a path with backslashes without a macOS version.
- **Menus** (`integrations/menu_bar.rs`): Tauri's default ones are in English, whatever the app's language, without Settings. Built after the language is known, and again when it changes. An item's identifier is what it does, as JSON: Tauri sends every menu's events to every handler, the notification area icon's included. The module is compiled on every desktop, so that Windows and Linux type-check it.
- **The page sees a key before the menus**: WebKit hands ⌘ combinations to the page, then to the menu bar if nobody called `preventDefault`. A shortcut in both runs once, in the page; the menu's serves when the window is closed.
- **Closing the window**: `CloseAction` is `tray` by default here, and does not need the menu bar icon since the Dock shows the window again (`RunEvent::Reopen`). In full screen the whole app is hidden instead (`AppHandle::hide`): the window alone would leave its empty space on screen. A hidden app (⌘H too) shows no window, whatever they are told: `tray::unhide_app` comes first wherever one is shown (menu bar icon, global shortcut, second launch, notification, mini player).
- **Quit** is our own item: the system's one ends the app without `ExitRequested`, where the mini player's position is saved. Quit in the Dock's menu still goes that way: the queue is saved and mpv stopped (`RunEvent::Exit`), only that position is lost.
- **Preview**: `?platform=macos`.

## Now Playing, notifications, language

- **Crates**: `objc2-media-player` and `objc2-user-notifications`, with only the classes used turned on. Their default features would compile more of them (AVFoundation, CoreLocation…). `souvlaki`, which covers SMTC, MPRIS and macOS at once, was ruled out: older Objective-C crates than Tauri's, and media keys only.
- **What is sent** (`media_center/mod.rs`, tested everywhere): macOS moves the position on by itself, so it is only told of a change or of a jump of more than 1.5 s. The position command is off while nothing plays or the length is unknown (`View::seekable`). `apple.rs` runs on the main thread, where its objects stay (`thread_local`).
- **`setPlaybackState` is required**: iOS deduces it from the audio session, which macOS does not have.
- **Cover**: the text goes out at once, the image when it is received, dropped if the track changed meanwhile. After a failed download, the next change shown (track, pause, jump) asks for it again (#430). Each download has its number: going back to an album, the late failure of its first download must not cancel the second (#459). At most 8 MB; an image without a size, or an artwork macOS refuses, is no cover rather than a crash. `NSImage` is called by name (`class!`) rather than through `objc2-app-kit`, for a single class. macOS may ask for the image from any thread, several at once: each call decodes an `NSImage` of its own from the bytes (#536).
- **Local network** (#536): macOS 15 asks the user before an app reaches it, with the text of `NSLocalNetworkUsageDescription` (`Info.plist`, then `macos/en.lproj/` and `macos/fr.lproj/InfoPlist.strings`, copied by `tauri.macos.conf.json`; English needs its file too, or a Mac set to English then French would find the French one first). The prompt itself was not seen on a Mac yet.
- **mpv would do it too**: it takes the media keys and publishes itself by default. `input-media-keys=no` and `media-controls=no` in `mpv/seaglass.conf`.
- **App Nap** slows down an app that is hidden and silent, and the sound comes from another process: the next track could load late. An `NSProcessInfo` activity is held during playback, without keeping the Mac awake: the audio output already does.
- **Notifications**: macOS asks the user the first time, when the setting is turned on, then remembers. If they refuse, the setting stays on and the log says why nothing shows. The page to open is the notification's identifier (JSON of `LinkTarget`), so that a click works after the app was closed too. **`UNUserNotificationCenter` stops a process that is not in a bundle**: with `tauri dev`, `available` keeps away from it and nothing shows.

## Exclusive mode

mpv's `--audio-exclusive` goes to its `coreaudio_exclusive` output, which reserves the device ("hog mode") and sets it to the rate of the track. Tried with the bundled mpv 0.42.0 on GitHub's macOS 15 and 26, on a virtual device (BlackHole, 2026-12-29): 44.1 then 96 kHz, turned on and off without losing the position, device given back with its former rate on stop and on quit. Two things differ from Windows:

- **Never on the system's default output** (`ExclusiveSupport::ChosenDevice`). As soon as a device is reserved, macOS makes another one its default, and gives it back when it is released. With `audio-device=auto`, mpv opens the output again at the next track of another format, and the music went on **on the other device**. So the mode waits for a device chosen in Settings; with "System default", or when the chosen device is unplugged, playback is shared. When both change, the operations are ordered so that the default output is not reserved even for a moment (`apply_output_device`); the same goes for a device whose own profile is in shared mode (`exclusive_next`), on Windows too. Following the default output ourselves was ruled out: macOS moves it on its own while the device is held, which cannot be told from a choice of the user.
- **A device held by another app does not fail** (`Event::ExclusiveRefused`). mpv only warns (`failed to set hogmode`) and plays on: the position moves, nothing is heard. The app asks for mpv's warnings over IPC (`request_log_messages`, macOS only), recognizes that one (`mpv/exclusive.rs`) and stops as on Windows. `scripts/macos-smoke.sh` checks that the bundled mpv still says it.

Other apps are not silenced as on Windows: macOS sends their sound to its new default output. The device stays reserved while paused. mpv's `current-ao` is then `coreaudio_exclusive`, shown as `coreaudio` like in shared mode: the signal path gives the mode apart.

`cargo test live_exclusive -- --ignored --nocapture` tries both on a real device (`SEAGLASS_TEST_DEVICE`, e.g. `coreaudio/BuiltInSpeakerDevice`; `SEAGLASS_MPV_PATH` for the bundled mpv). On GitHub's machines, `NullAudioDevice_UID` cannot be opened by mpv, and Apple's virtual device only takes 48 and 96 kHz.

**Known limits**: some DACs refuse 24 bits in this mode, mpv not knowing their format ([mpv#4478](https://github.com/mpv-player/mpv/issues/4478)): playback stops with the error message. mpv writes 32-bit floats when the device mixes, which hold 24 bits exactly; it does not say what depth the device itself was set to, so a 16-bit DAC would still be shown as bit-perfect. To try with a tester: the built-in speakers, headphones, a DAC.

## Default output device

`mpv/coreaudio.rs` (#547) asks CoreAudio for the default output and its UID, which mpv puts after `coreaudio/`. Two functions declared by hand rather than `objc2-core-audio`, which would be a new crate for them.

mpv listens to `kAudioHardwarePropertyDefaultOutputDevice` and moves to the new output, but the app does not hear of it: an observed property is only sent when its value changes (`player/client.c`, mpv 0.41), and `audio-device-list` stays the same when another output is chosen with the same devices. The app listens to CoreAudio itself (`Event::DefaultDevice`), otherwise the name would be out of date and the settings per device would go to the wrong one. It waits for 500 ms without another change before telling the player (`settled`): when a device is unplugged, mpv's new list has to come first, since that is what pauses playback.

To try with a tester: headphones unplugged and AirPods put away with "System default" (playback pauses), another output chosen in Control Center (the signal path follows).

## The bundled mpv

- **Where it comes from**: the mpv project's own release for Apple silicon, pinned by its SHA-256 in `scripts/mpv-macos.lock`. `scripts/macos-mpv.sh` checks it, takes the executable and its `lib/` out of `mpv.app` and signs the executable again (its signature covered `mpv.app`'s `Info.plist`). It also signs an empty app around them: `codesign` refuses any file that is not code in `Contents/Helpers`, and mpv's `lib/` holds a `.gitkeep`. Not Homebrew's: its libraries are at fixed paths, outside the app.
- **Which file**: `macos-15-arm`, the oldest system among mpv's builds. It is built for the exact macOS of mpv's own CI, 15.8.1 for v0.42.0, hence `minimumSystemVersion`; `scripts/macos-mpv.sh` fails if a new mpv needs a newer one.
- **Why `Contents/Helpers/mpv/`** (`bundle.macOS.files`) and not Tauri's `externalBin`: that one goes to `Contents/MacOS`, where a process belongs to the app's bundle. mpv creates an `NSApplication`, so it could show a second Seaglass icon in the Dock. From there, macOS sees it as a `UIElement`, without an icon (checked by the smoke test).
- **Stopping it on a crash**: mpv's `--input-ipc-client=fd://0` quits the player when that connection closes (documented, `quit_on_close` in mpv's `input/ipc-unix.c`). Its standard input is one end of a socket pair and the kernel closes the app's end however the app ends. A frozen mpv would stay, unlike with a Job Object. The code is the same on Linux, where its tests run too (`cargo test live_lifeline -- --ignored` with a real mpv).

## Updates

- **What the plugin does**: it takes the new `.app` out of a signed `.app.tar.gz` and swaps it with the installed one, at once on APFS. Where the folder belongs to an administrator, macOS asks for their password; refusing it gives the same error as a folder that cannot be written (`PermissionDenied`, read in the plugin's 2.14.1 source), so the app's own message shows (`install_error`). It does not start the app again: `install_update` does, as on Linux.
- **Not from everywhere** (`updater::replaceable_app`): an app opened from the disk image, or from where the browser put it (macOS then runs a read-only copy, "App Translocation"), cannot be replaced. Nothing is checked there, and Settings › About says to put the app in Applications. Both are recognized by their path: there is nothing in the standard library to ask whether a volume is read-only.
- **No new permission to open**: the plugin writes the files itself, without the quarantine mark a browser leaves, so macOS does not refuse the new version as it does the first one (checked in the CI).
- **The archive is made by macOS's `tar` with `COPYFILE_DISABLE=1`** (`scripts/macos-archive.sh`): otherwise it adds `._` files, which the plugin would write in the app, whose signature allows no extra file. The script unpacks it again and checks the signature. Tauri can make it (`createUpdaterArtifacts`), but then wants the updater's private key, which stays on the PC.

## Releases

Only a Mac can build the app, and the updater's key does not leave the maintainer's PC. So `scripts/release-macos.ps1` has GitHub build it (`macos-app.yml`), then downloads the files, checks them, signs the update and publishes. `release:all` starts that build first, so that the Mac works while the PC builds the rest, and collects it last if it is ready.

**To turn it on**, once:

1. Repository secrets (Settings › Secrets and variables › Actions), same values as in `.env`: `TIDAL_CLIENT_ID` and `TIDAL_CLIENT_SECRET`, plus those `.env` has among `SEAGLASS_RELAY_BASE_URL`, `SEAGLASS_RELAY_KEY`, `DISCORD_CLIENT_ID`, `LASTFM_API_KEY` and `LASTFM_API_SECRET`. The script refuses a build that lacks one of them: the app would silently miss a service. The update address and the public key are not secrets, the script sends them.
2. The token of the releases (`SEAGLASS_GITHUB_TOKEN`) needs "Actions: Read and write" on top of "Contents".
3. `SEAGLASS_MACOS_RELEASE=1` in `.env`. Without it, `release:all` leaves macOS out and `latest.json` does not carry the `macOS:` entries; `-SkipMacos` leaves it out once, entries included, even if it was already built on this commit (#422).

**What is trusted**: a run started by this script, of this repository's workflow, on the very commit being released (`build.json`, checked with the version, the update address, the public key and the SHA-256 of the files). The PC signs what GitHub's machine built, which is more trust in GitHub than for the other platforms: whoever could change that build would have their app signed. The workflow's actions are pinned by commit and mpv by its SHA-256, and a release reads no cache.

**macOS does not hold the others back**: if GitHub has not finished once the PC has, `release:all -Publish` publishes Windows, Android and Linux, then waits for macOS and adds it to the same release (`latest.json` included), and republishes the website last. If the Mac never comes, or its build fails, the others stay published and a warning gives the commands that add macOS later. Without `-Publish`, it waits.

**Adding macOS later**: `powershell -File scripts/release-macos.ps1 -Publish`, then `scripts/publish-site.ps1`, in the folder the release was made from. If `main` has moved on since: `git switch --detach v<version>` first, `git switch main` after; the build then starts from the tag. `github-release.ps1` leaves the packages already online alone, and keeps in `latest.json` the platforms the release serves (from their `.sig`), even if this folder has built something else since.

**When GitHub has no Mac**, the script asks again, up to 7 times (each try takes GitHub about 15 minutes to give up), and stops after 2 h 30. Such a run is a `failure` whose job is `cancelled`, without a runner or a step; a run someone cancelled is `cancelled` itself, and is not asked again. The last run started for the commit is taken as is: `powershell -File scripts/release-macos.ps1 -StartOnly` right after merging the version saves the wait. If it failed for another reason, the script stops and says so; `-StartOnly` (hence `release:all` run again) and `-Rebuild` (after changing a secret too) start a new one.

**Files left by a build that failed, or of another commit** are never published: the update is signed and its key checked before anything goes to `release/<version>/`, and `github-release.ps1` leaves out the files, of any platform, that were not built on the tag's commit without local changes (`release/.build/<platform>.json`; a build erases its marker before replacing its files). `VERSION` stays at the last release until the next one: a build made for a test in between has the same name as the published one.

**Files**: `Seaglass_<version>_aarch64.dmg` for people, `Seaglass_<version>_aarch64.app.tar.gz` and its `.sig` for the updater (`darwin-aarch64` in `latest.json`), `macos.json` for the download page, whose macOS card shows only once a release has it.

Rehearsed on 2026-12-27 with a fake `gh`, a local repository and a throwaway key: build, no Mac then one, GitHub still describing the previous attempt after a rerun, run cancelled by someone, build that fails while the PC builds the rest, refusals (secret missing, other address, key that does not match: nothing left in `release/<version>/`), files of another commit, publication, `release:all` with macOS, without it and with `-SkipMacos`. On 2026-12-28, the same way, a Mac that comes after the others are published (with and without a server copy, `main` moving meanwhile), never, or whose build fails, then macOS added from the tag. With GitHub itself on 2026-12-28, without `-Publish`: a Mac at once, 7 min of build, every secret found, update signed. Published for real since 0.7.0, the same day.

**To rehearse it again**: `powershell -File scripts/release-macos.ps1` publishes nothing, but writes `release/latest.json` and the files of the version in `VERSION`: from a worktree, on a branch pushed to GitHub, rather than in the folder the releases are made from. Its disk image is also the one to give a tester who should get the next version by itself: unlike the one of "Run workflow", it has the update address and key.

## The app built by the CI

`.github/workflows/macos-app.yml`, no cache, not a required check:

- **On a pull request** that touches how the app is built, how mpv is started or what only macOS runs: build, then `scripts/macos-smoke.sh` (signature, launch through LaunchServices as from the Finder, bundled mpv answering, no Dock icon of its own, menus, ⌘, and ⌘W pressed through System Events, window shown again as from the Dock, also from full screen, ⌘H then a second launch, `kill -9` of the app, new launch with French as the language) and `scripts/macos-update-test.sh` (two newer versions served by the runner and signed by a key made for the run: one installed on ⌘Q, the other by "Install and restart"). The run keeps screenshots and the logs (`smoke`), not the app: it has no TIDAL client id, and takes updates over plain HTTP (`dangerousInsecureTransportProtocol`, in that build only).
- **For a tester**: Actions › macOS app › Run workflow, both fields left empty. The run then also holds `Seaglass_<version>_<commit>_aarch64.dmg`, kept 30 days; downloading it takes a GitHub account. It does not update itself. It needs the repository secrets `TIDAL_CLIENT_ID` and `TIDAL_CLIENT_SECRET` (same values as in `.env`), otherwise it fails at once; the others of "Releases" are optional here. They are only read by manual runs, never on a pull request.
- **For a release**: started by `release-macos.ps1` (see "Releases").

**Opening it**: ad hoc signature, not notarized, so macOS refuses the first launch. The tester opens the disk image, drags Seaglass to Applications, opens it there once, then allows it in System Settings › Privacy & Security › Open Anyway ([Apple's page](https://support.apple.com/en-us/102445)).

## GitHub short of Macs

**A macOS job that never starts** is GitHub short of Apple silicon machines, not our files. It gets a machine within seconds, after a few minutes, or not at all: it then fails after 15 minutes with "The job was not acquired by Runner of type hosted even after multiple attempts". Run it again: Re-run failed jobs. From 2026-12-26 to 28, 19 of our 69 requests got none, about one in two over the last day. GitHub says more Macs come in January, without a promise ([discussion 211885](https://github.com/orgs/community/discussions/211885)). Its Intel machines are said to wait less ([runner-images 15291](https://github.com/actions/runner-images/issues/15291)); not tried here, they would not run our app, built for Apple silicon.

**So a Mac is only asked for what needs one.** The `macos` job of `ci.yml` runs on a pull request that touches (`scripts/ci-changes.sh`):

- a Rust file that names macOS (`target_os = "macos"`, `target_vendor`…), before or after the change, or one only compiled there (`mpv/lifeline.rs`, `mpv/coreaudio.rs`, `integrations/menu_bar.rs`, `media_center/`, `notify/center.rs`): **a new module only compiled for macOS is to be added to that list**;
- the dependencies (`Cargo.toml`, `Cargo.lock`; not a release's version number), `build.rs`, the bundle's settings;
- what the job itself does (not its condition).

Not on a push to `main`, whose pull request has already asked. Of 99 pull requests merged from 2026-12-10 to 28, 84 concerned the app, each a request on the pull request and another on `main`; 28 touch what this rule covers today, a single request each. What it can miss: shared code that only fails to compile, or fails a test, on macOS without naming it. The weekly run and the release's own build catch that; Actions › CI › Run workflow does at any time.

## Pitfalls

- **`hardenedRuntime` is off**: Tauri turns it on by default, and it refuses libraries that are not signed by the same team. An ad hoc signature has no team: mpv could not load its own. To turn back on with a paid certificate, which notarization needs, signing mpv's libraries with it too.
- **The Keychain knows an app by its signature**: an ad hoc one changes with every build, so macOS may ask for the session password again after an update. To check with a tester.
- **A socket path is limited to 103 bytes** (104 with its final zero; 108 on Linux), and mpv's `ipc-unix.c` wants one less: 102 (106 on Linux), `MAX_SOCKET_PATH`. The temporary folder, `/var/folders/<2>/<30>/T/`, takes 49, and `seaglass-mpv-<pid>-<seq>-<32 hex>.sock` 58 more: mpv could not have created it. Hence `sg-` as `PIPE_PREFIX` on macOS, and the 128 random bits in base64url (22 characters, #547): 87 bytes with a 5-digit pid. With a longer `TMPDIR` or `XDG_RUNTIME_DIR`, the socket goes to `/tmp` (`socket_path`), where only its permissions keep other accounts out: the `umask`, 022 by default. `socket_path_is_short_enough` opens a real one.
- **`not(windows)` often meant Linux**: the operating system reported to TIDAL's play log, the platform of the version log, the credential store named in errors. New code says `target_os = "linux"` when it means Linux.
- **The page is invisible to System Events at first**: WebKit turns accessibility on when something first asks for it (`enableAccessibilityIfNecessary` in its `WebViewImpl.mm`), and gives an empty page until its web process has answered. A script that looks for a button of the page asks again until it is there (`scripts/macos-update-test.sh`).

## Working on it without a Mac

The `macos` job of `ci.yml` (clippy, tests; when it runs: "GitHub short of Macs") and `macos-app.yml` (the app) are the only compilers: `aws-lc-sys` and SQLite compile C for the target, which needs Apple's SDK. Push to the pull request and read the job's log.

Code that only calls Apple's frameworks can be type-checked before that, on Linux or in WSL, which spares a wait for a Mac: a scratch crate with the real files, a few stubs for the rest of the app, `objc2` and `block2` with their `gnustep-2-1` feature, and copies of the framework crates (`[patch.crates-io]`) without their `#[link(… kind = "framework")]` lines. `cargo clippy --all-targets` then checks the types, tests included, in seconds. It neither links nor runs anything.
