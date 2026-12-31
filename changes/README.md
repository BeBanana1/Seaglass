# Release notes of the next version

One small file per pull request that changes the shipped app. Nobody edits `VERSION` or
`CHANGELOG.md` in a pull request anymore: two open pull requests no longer conflict, and no
longer have to be stacked.

**In a pull request**: add `changes/<issue>-<topic>.md` (`changes/334-menu-keyboard.md`), with
one line per entry, each starting with `- `, written like the entries of
[`CHANGELOG.md`](../CHANGELOG.md):

```markdown
- Android: the menu of a track stays open when the on-screen keyboard is showing (#334).
```

- Users read these lines in the app and on the download page: say what changes for them.
- A prefix limits an entry to one platform: `Android:`, `Windows:`, `Linux:`, `macOS:` or
  `Desktop:` (Windows, Linux and macOS). Without a prefix, it applies to all.
- Nothing visible for users (refactoring, tests in `src-tauri/`)? Write a `- chore: …` entry: it
  goes to the log, but is never shown.
- No file needed for documentation, CI, scripts, the website or the relay.
  `bash scripts/check-version.sh origin/main` says whether one is missing; CI runs the same check.

**At release time**: `pnpm release:prepare` moves every note into a new `CHANGELOG.md` section,
sets the version number and the publication date, deletes the files and opens the pull request
(`docs/release.md`, "Version and notes"). Until then, a build made from the repository shows `<last version>+dev`.
