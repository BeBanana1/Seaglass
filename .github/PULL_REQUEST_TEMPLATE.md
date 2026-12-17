Closes #

**What changes**


**How it was checked**

- [ ] `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm format`, `pnpm check`, `pnpm test`
- [ ] Tried in the app (platform: ) or in the preview (`pnpm dev`)

**Checklist** (see CONTRIBUTING.md)

- [ ] `VERSION`, `src-tauri/Cargo.toml` and `CHANGELOG.md` updated if the shipped app changes
- [ ] `relay/Cargo.toml` and `relay/Cargo.lock` bumped if `relay/` or `src-tauri/src/jam/page/` changes
- [ ] Regenerated `src/lib/bindings/` committed if Rust IPC types changed
- [ ] What was learned (endpoint, pitfall, measurement) added to the area's file in `docs/`
- [ ] UI strings added in both French and English
