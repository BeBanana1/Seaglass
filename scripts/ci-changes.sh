#!/usr/bin/env bash
# Which CI jobs a change needs (#24): prints `app=true|false`, `site=…`, `relay=…`, `macos=…`, one
# per line, for `$GITHUB_OUTPUT`. Usage: `bash scripts/ci-changes.sh <base-commit> [<head>]`.
# Without a base (push to main, scheduled or manual run): everything runs, `macos` aside.
#
# - app: anything that the `linux` / `windows` jobs check (Rust, frontend, its tests and mock
#   backend, dependencies). Conservative: a file is "app" unless it is in the list below. The
#   release notes and CHANGELOG.md count too (#353): their check runs in the `linux` job.
# - site: `site/`, `docs/images/*.webp`, and the shared icons copied by `site/scripts/assets.mjs`.
#   relay: `relay/`, and the Jam guest page it embeds (`src-tauri/src/jam/page/`).
# - macos: what the `linux` and `windows` jobs cannot see, and only that: GitHub is short of Macs
#   (docs/macos.md, "GitHub short of Macs"). The Rust files that name macOS, those only compiled
#   there, the dependencies, the settings of its bundle, the `macos` job itself. Not on a push to
#   main, whose pull request has already asked; always on the weekly run and on a manual one.
# - The CI itself (this script, the workflow, the version checks, the system libraries, the
#   accessibility audit) runs everything, `macos` aside.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

all() { printf 'app=true\nsite=true\nrelay=true\nmacos=%s\n' "$1"; }

base=${1:-}
head=${2:-HEAD}
if [[ -z "$base" ]] || ! git cat-file -e "$base^{commit}" 2>/dev/null; then
  if [[ "${GITHUB_EVENT_NAME:-}" == push ]]; then all false; else all true; fi
  exit 0
fi

# What the branch changed since it left the base: a local run against a newer `origin/main` must not
# count what was merged there meanwhile. Without a common commit, the base itself.
base=$(git merge-base "$base" "$head" 2>/dev/null || echo "$base")

# Both paths of a file that moved: out of `src/`, the app lost it (#406).
files=$(git diff --name-only --no-renames "$base" "$head")

# Read at both ends: code for macOS that a change removes counts too.
macos_code() {
  local rust
  mapfile -t rust < <(grep -E '^src-tauri/.*\.rs$' <<<"$files")
  ((${#rust[@]})) || return 1
  local names='target_os = "macos"|target_vendor|not\(any\((windows, target_os = "linux"|target_os = "linux", windows)'
  git grep -qE "$names" "$head" -- "${rust[@]}" || git grep -qE "$names" "$base" -- "${rust[@]}"
}

# A release only changes the version of the app in these two files, and builds it on a Mac anyway.
dependencies() {
  local lines
  lines=$(git diff -U0 "$base" "$head" -- src-tauri/Cargo.toml src-tauri/Cargo.lock |
    grep -E '^[-+][^-+]' | grep -vE '^[-+]version = "[0-9.]+"$' || true)
  [[ -n "$lines" ]]
}

# What the job does on the Mac: neither when it runs nor the comments.
macos_job() {
  git show "$1:.github/workflows/ci.yml" |
    awk '/^  macos:/ { on = 1; next } /^  [^ ]/ { on = 0 } /^    if:/ || /^ *#/ { next } on'
}

# Whole modules only compiled for macOS do not name it: their parent does.
macos_files='^src-tauri/(build\.rs|Info\.plist|tauri(\.macos)?\.conf\.json|\.cargo/.*|src/(mpv/(lifeline|coreaudio)\.rs|integrations/(menu_bar\.rs|media_center/.*|notify/center\.rs)))$'
macos=false
if grep -qE "$macos_files" <<<"$files" || macos_code || dependencies ||
  [[ "$(macos_job "$base")" != "$(macos_job "$head")" ]]; then
  macos=true
fi

if grep -qxE '\.github/workflows/ci\.yml|scripts/ci-(changes|apt)\.sh|scripts/check-((relay-)?version|lock-floor|protocol)\.sh|scripts/(a11y-audit|preview-browser)\.mjs' <<<"$files"; then
  all "$macos"
  exit 0
fi

has() { grep -qE "$1" <<<"$files" && echo true || echo false; }

# Not checked by the app jobs: documentation, website, relay, other CI and repository
# files, release scripts (PowerShell, never run in CI), spike, editor settings. What is left out
# here must be left out by check-version.sh too: its check runs in the `linux` job (#406).
not_app='^(site/|relay/|docs/|spike/|scripts/|\.claude/|\.github/)|\.md$|^(LICENSE|\.env\.example|\.mcp\.json|\.gitignore|\.gitattributes|\.git-blame-ignore-revs|\.editorconfig)$'
notes=$(grep -E '^(CHANGELOG|changes/.+)\.md$' <<<"$files" | grep -vx 'changes/README\.md' || true)
if [[ -n "$notes" ]] || grep -qvE "$not_app" <<<"$files"; then app=true; else app=false; fi

# The site also builds from files it shares with the repository (`site/scripts/assets.mjs`,
# #271, #550): the README screenshots, the app icon, the theme thumbnail styles, and the theme catalog.
site_files='^(site/|docs/images/[^/]*\.webp$|src-tauri/icons/(64x64\.png|app-icon\.svg)$|src/(components/ThemePreview\.svelte|lib/(themes|i18n/settings/themes)\.ts)$)'
printf 'app=%s\nsite=%s\nrelay=%s\nmacos=%s\n' "$app" "$(has "$site_files")" "$(has '^(relay/|src-tauri/src/jam/page/)')" "$macos"
