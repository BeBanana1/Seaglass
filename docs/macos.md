# macOS (#371)

Status: the code compiles and its tests run in the CI, on Apple silicon. **Nothing to install yet**, and nothing tried on a real Mac: nobody on the project owns one. The steps left are in #371, the reasons behind the plan in #362.

## What differs from the other desktops

| Area | macOS | State |
|---|---|---|
| Audio output | `--ao=coreaudio`, `coreaudio/` entries of mpv's device list (`mpv/device.rs`) | written, not tried |
| Default device name | unknown (`system_default_id` returns `None`), as on Linux | as is |
| Exclusive mode | not offered (`player/exclusive.rs`) | step 4 |
| mpv | the one in `PATH`: enough from a terminal, but an app opened from the Finder does not have Homebrew's folder there | bundled in step 2 |
| Stopping mpv on a crash | nothing: neither Job Object nor `prctl` | step 2 |
| mpv IPC | Unix socket in the temporary folder, with a short name (see below) | tested in the CI |
| Tokens | Keychain (`keyring`, `apple-native`) | written, not tried |
| Sign-in | the app's window, as on Windows | not tried |
| Media controls, notifications | none | step 3 |
| Notification area icon (menu bar), Discord presence, launch at startup, global shortcuts | the same code as the other desktops, already active | not tried, to watch on the first run (steps 2 and 3) |
| Language | `LANG`, which an app opened from the Finder does not have: English unless chosen in the settings | step 3 |
| Updates | off (`updater::supported`): `latest.json` has no macOS version | step 5 |

## Pitfalls

- **A socket path is limited to 103 bytes** (104 with its final zero; 108 on Linux). The temporary folder, `/var/folders/<2>/<30>/T/`, takes 49, and `seaglass-mpv-<pid>-<seq>-<32 hex>.sock` 58 more: mpv could not have created it. Hence `sg-` as `PIPE_PREFIX` on macOS, checked by `socket_path_is_short_enough`, which opens a real socket. That makes 97 bytes with a 5-digit pid, so 6 to spare: a longer `TMPDIR` or `XDG_RUNTIME_DIR` would not fit. If it ever happens, writing the random part in base64url (22 characters instead of 32) frees 10 without losing entropy.
- **`not(windows)` often meant Linux**: the operating system reported to TIDAL's play log, the platform of the version log, the credential store named in errors. New code says `target_os = "linux"` when it means Linux.

## Working on it without a Mac

The `macos` job of `ci.yml` is the only compiler: `aws-lc-sys` and SQLite compile C for the target, which needs Apple's SDK. Push to the pull request and read the job's log.
