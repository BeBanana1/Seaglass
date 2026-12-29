# Security policy

## Supported versions

Only the latest published version gets fixes (see [`CHANGELOG.md`](CHANGELOG.md); the app updates itself). Older versions are not patched.

## Reporting a vulnerability

**Do not open a public issue** for a vulnerability, and do not include exploit details in a public comment.

Instead, write to **seaglass-security@proton.me** (Proton Mail: you can write from a Proton address for end-to-end encryption). Please include:

- what is affected (version, platform: Windows, macOS, Linux or Android) and what an attacker could do;
- how to reproduce it;
- whether it is already public or known to others.

You will get an answer within a week. Once a fix is published, the issue can be described publicly, with credit if you want it.

## Scope

In scope, for example:

- leaking the TIDAL tokens, ListenBrainz/Last.fm credentials, or remote/handoff owner code and tunnel key (kept in the system credential store), signed stream URLs, or anything that should stay on the device;
- the local servers: the Jam (`jam/`), the remote control and the playback handoff (`jam/remote/`, `handoff/`), the manifest server for mpv (`mpv/serve.rs`);
- the Jam relay (`relay/`) and the end-to-end encryption of the handoff tunnel (`handoff/sealed.rs`);
- the update chain: signature checks of the desktop updater and of the Android APK (`updater.rs`, `apk_update.rs`);
- on Android, what other apps can reach: the media library service (`PlaybackService`, browsed by Android Auto) and the activities that receive `seaglass://` links, shared text and `tidal.com` links;
- anything that lets a web page, a Jam guest or another local process run commands in the app.

Out of scope:

- the TIDAL API itself, and the fact that Seaglass uses identifiers of TIDAL's Android client (documented in the README);
- the unsigned Windows installer (SmartScreen warning) and the macOS app, which is not notarized (macOS refuses its first launch), already known;
- vulnerabilities in mpv, WebView2, WebKit (macOS), WebKitGTK or Android System WebView, unless Seaglass makes them reachable in a way it should not; report those upstream.

Past audits and what they ruled out are listed in [`docs/audits.md`](docs/audits.md).
