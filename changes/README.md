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

**Highlights** (#515): after an update, the app opens a "What's new" dialog with the few things worth
trying. A pull request that adds one also adds `changes/highlights/<issue>-<topic>.json`, next to its
note:

```json
{
  "platforms": ["desktop"],
  "icon": "pin",
  "action": "go.library",
  "en": { "title": "Pin by drag and drop", "text": "Drag an album onto…", "button": "Open your library" },
  "fr": { "title": "Épinglez par glisser-déposer", "text": "Glissez un album…", "button": "Ouvrir la bibliothèque" }
}
```

- Only a new feature or a big change that most users would want to know about: no fix, no small
  improvement. Aim for five per release at most; a release without any shows nothing.
- `platforms` (optional, all by default): `desktop`, `windows`, `linux`, `macos`, `android`.
- `icon` (a name from `src/lib/icons/`) or `theme` (an identifier, shown as a thumbnail): one of the two.
- `action` (optional): an action of `src/lib/actions.ts`, run by the button; `button` is then
  required in both languages. The button is hidden where the action is not available.
- A title of 60 characters at most, a text of 240 at most, in both languages.
- Several pull requests about one feature share one file: edit it rather than adding another.
- `cargo test whats_new` and `pnpm test` check the files; `pnpm dev` with `?whatsnew` shows them,
  and `pnpm demo:app --whats-new` in the real app.

**At release time**: `pnpm release:prepare` moves every note into a new `CHANGELOG.md` section and every
highlight into `src-tauri/highlights.json`, sets the version number and the publication date, deletes the
files and opens the pull request
(`docs/release.md`, "Version and notes"). Until then, a build made from the repository shows `<last version>+dev`.
