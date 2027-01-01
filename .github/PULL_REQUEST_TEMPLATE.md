Closes #

**What changes**


**How it was checked**

- [ ] `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm format`, `pnpm check`, `pnpm test`
- [ ] Tried in the app (platform: ) or in the preview (`pnpm dev`)

**Checklist** (see CONTRIBUTING.md)

- [ ] Release note added in `changes/` if the shipped app changes (`VERSION` and `CHANGELOG.md` untouched), and a highlight in `changes/highlights/` for a main new feature
- [ ] `relay/Cargo.toml` and `relay/Cargo.lock` bumped if `relay/` or `src-tauri/src/jam/page/` changes
- [ ] Regenerated `src/lib/bindings/` committed if Rust IPC types changed
- [ ] What was learned (endpoint, pitfall, measurement) added to the area's file in `docs/`
- [ ] UI strings added in both French and English
