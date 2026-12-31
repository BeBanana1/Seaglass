# Self-hosting Seaglass

How to build, sign and distribute your own Seaglass, with your own update folder and, if you want them, your own Jam relay, Discord application and Last.fm API account. Nothing in the code or the scripts depends on the author's server: every address and key is read at build time.

This guide is the path from start to finish. Each step links to the file that documents it in detail, which stays the reference: if the two disagree, trust the linked file (and open an issue).

The release scripts are PowerShell and run on **Windows**; the Linux AppImage is built in WSL from the same PC, and the macOS app, optional, by your repository's GitHub Actions.

## 1. Prerequisites

- **Build tools**: "Requirements (development)" in the [README](../README.md) for Windows (Rust, Visual Studio Build Tools, Node.js, pnpm, mpv). Android: SDK, NDK and JDK, see [`android.md`](android.md). Linux: a WSL distribution matching the oldest glibc you support (Ubuntu 22.04 by default), see [`linux.md`](linux.md), "Release". macOS: no Mac needed, but a GitHub repository with Actions and a few secrets, see [`macos.md`](macos.md), "Releases".
- **mpv for the installer**: the Windows release bundles the mpv found in `PATH` (or `SEAGLASS_MPV_PATH`) only if it matches [`scripts/mpv.lock`](../scripts/mpv.lock): [`release.md`](release.md), "Bundled mpv".
- **TIDAL client identifiers**: "TIDAL client identifiers" in the [README](../README.md). Read what they imply before distributing a build: they are TIDAL's, not this project's, and they end up inside your binary.

Start by checking that a development build works (`pnpm install`, `pnpm tauri dev`, sign in, play a track) before setting up anything below.

## 2. The `.env` file

Copy [`.env.example`](../.env.example) to `.env` at the root (gitignored). It has two kinds of values:

- **Built into the app** by `src-tauri/build.rs`: `TIDAL_CLIENT_ID` / `TIDAL_CLIENT_SECRET`, `SEAGLASS_UPDATE_BASE_URL`, `SEAGLASS_UPDATER_PUBKEY`, `SEAGLASS_RELAY_BASE_URL` / `SEAGLASS_RELAY_KEY`, `DISCORD_CLIENT_ID`, `LASTFM_API_KEY` / `LASTFM_API_SECRET`. Changing one means a new build: installed copies keep what they were built with.
- **Read by the release scripts only**, never built in: `SEAGLASS_RELEASE_DEST` / `SEAGLASS_RELEASE_DEST_URL`, `SEAGLASS_SITE_DEST`, `SEAGLASS_MACOS_RELEASE` and `SEAGLASS_GITHUB_*` (read from the environment or `.env` via `Get-ReleaseSetting`), plus `SEAGLASS_SIGNING_KEY` and the Android key settings (read from the environment only, listed at the bottom of `.env.example`).

An empty value turns the feature off: no update address = no update offered, no relay = local Jam only, no Discord identifier = setting hidden, no Last.fm credentials = setting hidden.

## 3. Signing keys

Two keys, both **outside the repository**, both to **back up**: an installed copy only accepts updates signed by the key it was built with. Losing a key means every user has to uninstall and reinstall by hand.

- **Updater key** (Windows installer, Linux AppImage and macOS app):

  ```powershell
  pnpm tauri signer generate -w $HOME\.tauri\seaglass.key
  ```

  The scripts read the private key from `SEAGLASS_SIGNING_KEY` (default `~/.tauri/seaglass.key`) and build in the public key from the `.pub` next to it (or `SEAGLASS_UPDATER_PUBKEY`). Password handling: [`release.md`](release.md), "Signing" and "Key password".
- **Android keystore**: created once with `keytool`, its password in the environment, the Credential Manager or typed at each build: [`android.md`](android.md), "Distribution".

## 4. Update hosting

The simplest is your **GitHub releases** (second bullet): no server at all. Otherwise you need a **public folder served over HTTPS**, without authentication (the app reads it anonymously; what protects updates is the signature, not access to the folder: [`release.md`](release.md), "No authentication on that folder").

- `SEAGLASS_UPDATE_BASE_URL`: the public address of that folder, for example `https://updates.example.org/seaglass` (no trailing `/`). Built into the app.
- **Or your GitHub releases** (#141): `SEAGLASS_UPDATE_BASE_URL=https://github.com/<owner>/<repo>/releases/latest/download`, the same repository as `SEAGLASS_GITHUB_REPO` (the scripts check it). `scripts/github-release.ps1` attaches manifests pointing to the release's own files and only marks it "Latest" once they are all up, so the apps download from GitHub. Leave `SEAGLASS_RELEASE_DEST` unset and nothing goes to a server (#232): the GitHub release is the publication, and a failure to create it stops the script. Set it only to also keep a copy on a server (for copies built with that server's address); its public address then goes in `SEAGLASS_RELEASE_DEST_URL`. Publish with `release-all.ps1`: a platform missing from the latest release has no manifest there.
- `SEAGLASS_RELEASE_DEST` (required with a server folder, optional with GitHub): where the scripts copy to, the same folder seen from your PC: a local or UNC path, or an scp target (`user@host:/srv/updates/seaglass` or an `~/.ssh/config` alias). A deploy user with only write access to that folder is enough.

With a server folder, the scripts upload, for each version: `<version>/` with the installer, the APK, the AppImage, the macOS files and their signatures, then the manifests `android.json`, `linux.json`, `macos.json`, `windows.json` and, last, `latest.json` (the desktop updater's manifest). A client never sees a manifest before the file it points to.

Minimal Caddy block (any static HTTPS server works):

```caddyfile
updates.example.org {
    handle_path /seaglass/* {
        root * /srv/updates/seaglass
        header /*.json Cache-Control "no-cache"
        file_server
    }
}
```

`no-cache` on the manifests makes clients see a new version at once. The author's full configuration, with security headers and the website on the same domain: [`release.md`](release.md), "Caddy block".

**Website** (optional): `scripts/publish-site.ps1` publishes `site/` to `SEAGLASS_SITE_DEST`: [`release.md`](release.md), "Website". When it builds the site, it reads the manifests `windows.json`, `android.json`, `linux.json` and `macos.json` at `SEAGLASS_UPDATE_BASE_URL` (your latest GitHub release, or your server folder) and writes them into the download page (#232), so the page shows the release that was latest at that moment: `release-all.ps1 -Publish` republishes the site after each release when `SEAGLASS_SITE_DEST` is set. It also builds the app demo served at `/try/` from your latest `v*` tag; that folder needs its own CSP (same section).

## 5. Releasing

1. `pnpm release:prepare`, then merge its pull request into `main`: "Publishing a version" in the [README](../README.md). It opens the pull request itself with `SEAGLASS_GITHUB_REPO` and a token that has "Pull requests: Read and write" (step 3); without that repository, push the branch yourself. With `-Publish`, it waits for the merge and goes on to step 3.
2. Build everything without publishing:

   ```powershell
   pnpm release:all
   ```

   Windows installer, APK, then AppImage in WSL (`-SkipLinux` to leave it out). With `SEAGLASS_MACOS_RELEASE=1`, the macOS app too, built by GitHub (`-SkipMacos`). A failed build publishes nothing.
3. Publish:

   ```powershell
   pnpm release:all -Publish
   ```

   Uploads to `SEAGLASS_RELEASE_DEST` if it is set (Windows last, since its `latest.json` also announces the AppImage), sets and pushes the `v<version>` tag, then creates a GitHub release with the same files. macOS is added to it afterwards if GitHub's Mac was late ([`macos.md`](macos.md), "Releases"). For that release: `SEAGLASS_GITHUB_REPO` (`owner/name`) and a fine-grained token of that repository with "Contents: Read and write", and "Pull requests: Read and write" for step 1 (`SEAGLASS_GITHUB_TOKEN` or the Credential Manager entry `seaglass-github-token`). Without a server folder, that release is the publication and its failure stops the script; with one, the updates are already online and a failed GitHub release is only a warning. `release:all` has no `-SkipGitHubRelease`: to publish to a folder only, build with `pnpm release:all` (no `-Publish`), then run the per-platform scripts with `-PublishOnly -SkipGitHubRelease` on that same commit (Android, Linux, macOS, then Windows last) and `scripts/publish-site.ps1` if `SEAGLASS_SITE_DEST` is set.

Every option (`-PublishOnly`, `-Notes`, per-platform scripts): [`release.md`](release.md), "Full release" and "GitHub release".

## 6. Optional services

- **Jam relay** (online Jam and playback handoff between the computer and the phone): a small Rust server in Docker behind Caddy. Generate a key (`openssl rand -hex 32`), put the same value in `relay/.env` and in the app's `.env` (`SEAGLASS_RELAY_KEY`), with `SEAGLASS_RELAY_BASE_URL` = the relay's public address, the same as its `RELAY_PUBLIC_URL`: the app refuses a relay that gives another address than the one it was reached at. Deployment step by step: [`relay/README.md`](../relay/README.md). Users can also pick another relay, or none, in Settings › Connections › Relay.
- **Discord presence**: create an application in the Discord Developer Portal and put its numeric Application ID in `DISCORD_CLIENT_ID`. Its name is what Discord shows ("Listening to …"). Details: [`system.md`](system.md), "Discord presence".
- **Last.fm scrobbling**: each build needs its own Last.fm API account (`https://www.last.fm/api/account/create`), with its `LASTFM_API_KEY` and `LASTFM_API_SECRET` in `.env` (the API secret is embedded in the binary and can be extracted, which is standard for native Last.fm clients). Without both, the setting is hidden. Details: [`system.md`](system.md), "Last.fm".

## 7. Checks

- **Updates**: install a build of version N from your folder, publish N+1, then start the installed copy. About 20 seconds later it offers "Install and restart" (desktop) or the new APK (Android). Nothing offered: check that `<SEAGLASS_UPDATE_BASE_URL>/latest.json` (or `android.json`) opens in a browser and names the new version, and that the installed build was made with your `.env` and your key (a build signed by another key is never offered).
- **Manifests online**: `curl -sI <SEAGLASS_UPDATE_BASE_URL>/latest.json` answers `200`.
- **Relay**: `curl https://<relay>/healthz` answers `ok` and `/version` the relay's version and commit (#217); then start an online Jam in the app (not "On the local network") and open its link from a phone on mobile data.
- **Discord**: with Discord open on the same computer, play a track: the presence appears after a few seconds.
- **Last.fm**: in Settings › Connections › Last.fm, connect an account, play past the scrobble threshold, and confirm the scrobble appears in your Last.fm history.
