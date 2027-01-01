# Contributing to Seaglass

Thanks for your interest. Seaglass is a personal project kept by one maintainer: bug reports, ideas and pull requests are welcome, and every change goes through a review before it is merged.

## Before you start

- Read the five **non-negotiable principles** at the top of [`AGENTS.md`](AGENTS.md). In short: streaming only (nothing downloaded or cached on disk, no DRM circumvention), Rust is the source of truth (the UI has no business logic), everything TIDAL-related lives in `src-tauri/src/tidal/`, no secret in the repository, no TIDAL name or logo in the app's identity. A change that breaks one of them will not be merged.
- For anything bigger than a small fix, **open an issue first** and describe what you want to do: it avoids work that would be refused for a reason you could not know.
- New dependencies: the allowed stack is listed in `AGENTS.md` › Stack. Ask in the issue before adding anything else. That is not a reason to avoid one: when a maintained, standard package does exactly the job, propose it (with its license, footprint and whether it ships in the app) rather than hand-writing an equivalent.
- Before touching an area, read its notes in [`docs/`](docs/) (the table in `AGENTS.md` › Documentation says which file covers what). They record verified endpoints, measurements and pitfalls.

## Setting up

Follow "Requirements (development)" and "Getting started" in the [README](README.md), including "TIDAL client identifiers". You need a TIDAL subscription to test playback.

Without Tauri, the interface runs on mock data in a browser: `pnpm dev`, then `http://127.0.0.1:1420/?theme=studio&route=album`. The URL parameters are listed in [`docs/interface.md`](docs/interface.md) ("Preview without Tauri"). It is the fastest way to work on the UI and the themes. To run the real app, Rust backend included, without a TIDAL account: `pnpm demo:app` ("Demo app" in the same file; no sound).

The website (`site/`, Astro + Starlight) is a separate package: `pnpm --dir site install`, then `pnpm --dir site dev` while writing a page. Before a pull request that touches it, `pnpm --dir site build` (CI runs it: it fails if a page has inline code the server's CSP would block) and `pnpm --dir site preview` to see the build under that CSP ([`docs/release.md`](docs/release.md), "Website").

## Checks

Everything must pass before a pull request (CI runs the same):

```powershell
cd src-tauri; cargo fmt; cargo clippy --all-targets -- -D warnings; cargo test
pnpm format
pnpm check
pnpm test
```

`pnpm format` runs Prettier on `src/` and `e2e/`; CI runs `pnpm format:check` and fails on unformatted code. To keep `git blame` useful across the commit that formatted the whole frontend, run once: `git config blame.ignoreRevsFile .git-blame-ignore-revs`.

On Windows, the end-to-end smoke tests (`e2e/`, the real app against a fake TIDAL server, no account needed) also run in CI: `pnpm --dir e2e install`, `pnpm --dir e2e build` and `pnpm --dir e2e test`. They also run next to an installed Seaglass, which they never touch ([`docs/release.md`](docs/release.md), "End-to-end tests").

CI also compiles the Android-only code (`android` job: clippy for `aarch64-linux-android`, then the plugin's Kotlin). Before a pull request that touches `#[cfg(target_os = "android")]` code or `src-tauri/plugins/seaglass-mobile/`, the same check runs locally without building an APK: [`docs/android.md`](docs/android.md), "Checking the Android code without a release".

Tests marked `#[ignore]` (`cargo test live_… -- --ignored`) call the real TIDAL API or a real mpv, and some **modify the account**: read the test before running it.

## Conventions

- **Language**: code, comments, logs, docs, commits, issues and pull requests in English. Everything is in English: French in the code is only data, test values or the French half of a UI string. User-facing strings go through the dictionaries (`src/lib/i18n/` for the UI, `tr` / `trf!` in Rust) with both French and English.
- **Rust**: no `unwrap()` / `expect()` outside tests and initialization; typed errors with `thiserror` in modules, `anyhow` only at the boundaries. Tauri commands return `Result<T, String>` or a serializable error, never panic.
- **Shared types** are defined in Rust. Every new IPC type must derive `ts_rs::TS`: `cargo test` generates them into `src/lib/bindings/` (commit them; CI fails if they differ) and `src/lib/ipc.ts` re-exports them; only a few documented exceptions remain hand-written there.
- **Tests**: required for pure logic (the queue in `player/queue.rs` in particular). Frontend tests sit next to their module (`src/lib/<module>.test.ts` or `src/lib/stores/<store>.test.ts`).
- **Themes** override components by class name: before renaming a CSS class, check [`docs/themes.md`](docs/themes.md) and `src/themes/`.
- **Small modules**: past about 400 lines of code (tests, generated types, i18n dictionaries and fixtures not counted), look for a natural seam (a separate responsibility, a group of commands, a transport) and split along it. Without one, leave the file whole: line count alone is not a reason.

## Commits and pull requests

- Commits follow [Conventional Commits](https://www.conventionalcommits.org/) with a scope: `fix(player): …`, `feat(ui): …`, `docs: …`. Reference the issue: `fix(ui): … (#123)`.
- One branch per issue, named `issue-<n>-<topic>`, and a pull request to `main` with `Closes #<n>` (from a fork if you are not a collaborator). CI (GitHub Actions) must pass.
- The project's former Gitea repository is now a private archive. In code and docs its issues and PRs are written `gitea#n`; a bare `#n` is a GitHub issue or PR. Commit messages older than 2026-11-22 and `CHANGELOG.md` entries up to 0.5.106 still write Gitea numbers (up to 528) as `#n`.
- **Release note**: any change to the shipped app (code, config, dependencies) adds a small file `changes/<issue>-<topic>.md` with a one-line entry (prefix `Android:`, `Windows:`, `Linux:`, `macOS:` or `Desktop:` when it concerns one platform only; users read it in the app): see [`changes/README.md`](changes/README.md). Do not edit `VERSION` or `CHANGELOG.md`: the number is set when a release is prepared. Documentation alone (`*.md`) needs no note. CI checks this (`scripts/check-version.sh`). A new feature or big change most users should know about also gets a highlight in `changes/highlights/`, for the "What's new" dialog shown after an update.
- **Jam relay version**: any change to `relay/` or to the guest page it embeds (`src-tauri/src/jam/page/`), Markdown aside, bumps the version in `relay/Cargo.toml` and the crate's own entry in `relay/Cargo.lock` (`cargo check` in `relay/`), so that the relay's `/version` says a redeploy is due. CI checks this (`scripts/check-relay-version.sh`).
- **Visual comparison**: a pull request that touches the UI is compared on screen with its base, in every theme. A red `visual` check means that something looks different: open the report attached to the run. If that is what you wanted, say so in the pull request; the maintainer adds the label `visual-ok`.
- What you learn while working (verified endpoint, measurement, pitfall, decision and its reason) goes into the area's file in `docs/`, in the same pull request.

## AI assistants

The maintainer works with coding agents: [`AGENTS.md`](AGENTS.md) holds the instructions they share, `CLAUDE.md` and `.claude/` what is specific to Claude Code, `GEMINI.md` what is specific to Gemini CLI, and [`docs/maintainer.md`](docs/maintainer.md) the parts specific to the maintainer's machine and accounts. The issues, comments and pull requests an agent writes on the maintainer's account end with "— Bebanana's <agent> companion" (for example "— Bebanana's Claude companion"). Contributions made with an assistant are welcome under the same rules; you stay responsible for what you submit and must have checked it.

## License

By contributing, you agree that your contribution is licensed under the [GPL-3.0](LICENSE), like the rest of the project.
