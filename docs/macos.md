# macOS (#371)

Status: the CI builds a `.app` for Apple silicon with mpv inside, starts it on its runner and can hand it to testers (see "The app built by the CI"). **No release yet**, and nothing tried by hand on a Mac: nobody on the project owns one. The steps left are in #371, the reasons behind the plan in #362.

## What differs from the other desktops

| Area | macOS | State |
|---|---|---|
| Audio output | `--ao=coreaudio`, `coreaudio/` entries of mpv's device list (`mpv/device.rs`) | written, not tried |
| Default device name | unknown (`system_default_id` returns `None`), as on Linux | as is |
| Exclusive mode | not offered (`player/exclusive.rs`) | step 4 |
| mpv | bundled in `Contents/Helpers/mpv/` (see below); `PATH` otherwise, enough from a terminal only: an app opened from the Finder does not have Homebrew's folder there | tried in the CI |
| Stopping mpv on a crash | mpv quits when the connection held by the app closes (`mpv/lifeline.rs`): neither Job Object nor `prctl` here | tried in the CI (`kill -9`) |
| mpv IPC | Unix socket in the temporary folder, with a short name (see below) | tested in the CI |
| Tokens | Keychain (`keyring`, `apple-native`) | written, not tried |
| Sign-in | in a window of the app, with a link to the system browser under the button (`login_method`; the browser flow is Linux's, [`linux.md`](linux.md)): WebKit too, which TIDAL's bot check ended up blocking on Linux | not tried |
| Media controls, notifications | none | step 3 |
| Notification area icon (menu bar), Discord presence, launch at startup, global shortcuts | the same code as the other desktops, already active | the menu bar icon shows in the CI; the rest not tried (step 3) |
| Language | `LANG`, which an app opened from the Finder does not have: English unless chosen in the settings | step 3 |
| Updates | off (`updater::supported`): `latest.json` has no macOS version | step 5 |

## The bundled mpv

- **Where it comes from**: the mpv project's own release for Apple silicon, pinned by its SHA-256 in `scripts/mpv-macos.lock`. `scripts/macos-mpv.sh` checks it, takes the executable and its `lib/` out of `mpv.app` and signs the executable again (its signature covered `mpv.app`'s `Info.plist`). It also signs an empty app around them: `codesign` refuses any file that is not code in `Contents/Helpers`, and mpv's `lib/` holds a `.gitkeep`. Not Homebrew's: its libraries are at fixed paths, outside the app.
- **Which file**: `macos-15-arm`, the oldest system among mpv's builds. It is built for the exact macOS of mpv's own CI, 15.8.1 for v0.42.0, hence `minimumSystemVersion`; `scripts/macos-mpv.sh` fails if a new mpv needs a newer one.
- **Why `Contents/Helpers/mpv/`** (`bundle.macOS.files`) and not Tauri's `externalBin`: that one goes to `Contents/MacOS`, where a process belongs to the app's bundle. mpv creates an `NSApplication`, so it could show a second Seaglass icon in the Dock. From there, macOS sees it as a `UIElement`, without an icon (checked by the smoke test).
- **Stopping it on a crash**: mpv's `--input-ipc-client=fd://0` quits the player when that connection closes (documented, `quit_on_close` in mpv's `input/ipc-unix.c`). Its standard input is one end of a socket pair and the kernel closes the app's end however the app ends. A frozen mpv would stay, unlike with a Job Object. The code is the same on Linux, where its tests run too (`cargo test live_lifeline -- --ignored` with a real mpv).

## The app built by the CI

`.github/workflows/macos-app.yml`, no cache, not a required check:

- **On a pull request** that touches how the app is built or how mpv is started: build, then `scripts/macos-smoke.sh` (signature, launch through LaunchServices as from the Finder, bundled mpv answering, no Dock icon of its own, `kill -9` of the app). The run keeps a screenshot and the log (`smoke`), not the app: it has no TIDAL client id.
- **For a tester**: Actions › macOS app › Run workflow. The run then also holds `Seaglass_<version>_<commit>_macos-arm64.zip`, kept 30 days; downloading it takes a GitHub account. It needs the repository secrets `TIDAL_CLIENT_ID` and `TIDAL_CLIENT_SECRET` (same values as in `.env`), otherwise it fails at once. They are only read by this manual run, never on a pull request.

**Opening it**: ad hoc signature, not notarized, so macOS refuses the first launch. The tester unzips it, moves it to Applications, opens it once, then allows it in System Settings › Privacy & Security › Open Anyway ([Apple's page](https://support.apple.com/en-au/102445)).

**A macOS job that never starts** is GitHub short of Apple silicon machines, not our files (seen several times on 2026-12-26). It gets a machine within seconds, after a few minutes (5 seen), or not at all: it then fails after 15 minutes with "The job was not acquired by Runner of type hosted even after multiple attempts". Run it again: Re-run failed jobs. GitHub's notice is about all arm64 machines; whether `macos-15` or the Intel ones wait less was not measured here.

## Pitfalls

- **`hardenedRuntime` is off**: Tauri turns it on by default, and it refuses libraries that are not signed by the same team. An ad hoc signature has no team: mpv could not load its own. To turn back on with a paid certificate, which notarization needs, signing mpv's libraries with it too.
- **The Keychain knows an app by its signature**: an ad hoc one changes with every build, so macOS may ask for the session password again after an update. To check with a tester.
- **A socket path is limited to 103 bytes** (104 with its final zero; 108 on Linux). The temporary folder, `/var/folders/<2>/<30>/T/`, takes 49, and `seaglass-mpv-<pid>-<seq>-<32 hex>.sock` 58 more: mpv could not have created it. Hence `sg-` as `PIPE_PREFIX` on macOS, checked by `socket_path_is_short_enough`, which opens a real socket. That makes 97 bytes with a 5-digit pid, so 6 to spare: a longer `TMPDIR` or `XDG_RUNTIME_DIR` would not fit. If it ever happens, writing the random part in base64url (22 characters instead of 32) frees 10 without losing entropy.
- **`not(windows)` often meant Linux**: the operating system reported to TIDAL's play log, the platform of the version log, the credential store named in errors. New code says `target_os = "linux"` when it means Linux.

## Working on it without a Mac

The `macos` job of `ci.yml` (clippy, tests) and `macos-app.yml` (the app) are the only compilers: `aws-lc-sys` and SQLite compile C for the target, which needs Apple's SDK. Push to the pull request and read the job's log.
