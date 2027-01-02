#!/usr/bin/env bash
# Checks that a change to the shipped app comes with its release note (`changes/*.md`,
# changes/README.md), and that the version is consistent with the last release.
# Run by CI (full history and tags required: `fetch-depth: 0`); usable locally before a
# PR: `bash scripts/check-version.sh origin/main`.
#
# Usage: check-version.sh [<base>]
#   With a base (a PR): the PR's own changes are checked, so it needs its own note.
#   Without (push to main): everything since the last release (closest `v*` tag).
#
# Fails if:
#   - a note is empty or has a line that is not an entry (`- …`): the app and the release
#     scripts only read those lines;
#   - `VERSION` is lower than the last release, or higher without its CHANGELOG.md section
#     carrying the publication date: only `pnpm release:prepare` changes `VERSION`;
#   - app files changed without a note.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

base=${1:-}
version=$(tr -d '[:space:]' < VERSION)

# --- Format of the notes ---
failed=0
for note in changes/*.md; do
  [[ -e "$note" && "$note" != changes/README.md ]] || continue
  entries=0
  while IFS= read -r line || [[ -n "$line" ]]; do
    line=${line%$'\r'}
    [[ -z "${line//[[:space:]]/}" ]] && continue
    if [[ "$line" == "- "* ]]; then
      entries=$((entries + 1))
    else
      echo "::error file=$note::every line must be an entry starting with \"- \" (one line per entry): $line"
      failed=1
    fi
  done < "$note"
  if ((entries == 0)); then
    echo "::error file=$note::no entry in this note."
    failed=1
  fi
done
((failed == 0)) || exit 1

# --- Version number ---
tag=$(git describe --tags --abbrev=0 --match 'v[0-9]*' HEAD 2>/dev/null || true)
if [[ -z "$tag" ]]; then
  echo "No release tag in the history: nothing to compare."
  exit 0
fi
released=${tag#v}
if [[ "$version" != "$released" ]]; then
  newest=$(printf '%s\n%s\n' "$version" "$released" | sort -V | tail -n1)
  if [[ "$newest" != "$version" ]]; then
    echo "::error::VERSION ($version) is lower than the last release ($tag)."
    exit 1
  fi
  if ! grep -qE "^## ${version//./\\.} \(published [0-9]{4}-[0-9]{2}-[0-9]{2}\)" CHANGELOG.md; then
    echo "::error::VERSION is $version but CHANGELOG.md has no \"## $version (published <date>)\" section. Leave VERSION at $released and add a note in changes/ (changes/README.md): the number is set at release time by \"pnpm release:prepare\"."
    exit 1
  fi
  echo "VERSION $version > last release $released: release being prepared."
fi

# --- A note for every change to the app ---
if [[ -n "$base" ]]; then
  since=$(git merge-base "$base" HEAD)
  what="in this pull request"
  noted=$(git diff --name-only --diff-filter=AM "$since" HEAD -- 'changes/*.md' ':(exclude)changes/README.md')
  # The release PR itself: the notes went into CHANGELOG.md.
  if [[ "$(git show "$since:VERSION" | tr -d '[:space:]')" != "$version" ]]; then
    echo "Release PR for $version: OK."
    exit 0
  fi
else
  since=$tag
  what="since $tag"
  if [[ "$version" != "$released" ]]; then exit 0; fi
  noted=$(git ls-files -- 'changes/*.md' ':(exclude)changes/README.md')
fi

# What does not change the shipped app: documentation (including the README screenshots
# in `docs/images/`), CI, tooling, editor settings (#406), mock backend (removed from the
# production build), frontend tests (gitea#264, outside the bundle), Jam relay (deployed
# separately on the server), project website (gitea#517, published by scripts/publish-site.ps1),
# end-to-end tests (#111, their own package; the `e2e` feature they build is in `src-tauri/` and
# does count), highlights waiting for the next version (#515: about a change that has its own note).
# A prepared version that waits for its publication can still take highlights
# (prepare-release.ps1): they move into the app's file, with no note of their own.
pending=()
[[ "$version" == "$released" ]] || pending=(':(exclude)src-tauri/highlights.json')
changed=$(git diff --name-only "$since" HEAD -- . ${pending[@]+"${pending[@]}"} \
  ':(exclude,glob)**/*.md' \
  ':(exclude)docs/' \
  ':(exclude)changes/highlights/' \
  ':(exclude)LICENSE' \
  ':(exclude).env.example' \
  ':(exclude).github/' \
  ':(exclude)scripts/' \
  ':(exclude)spike/' \
  ':(exclude)relay/' \
  ':(exclude)site/' \
  ':(exclude)e2e/' \
  ':(exclude).claude/' \
  ':(exclude).mcp.json' \
  ':(exclude).gitignore' \
  ':(exclude).gitattributes' \
  ':(exclude).git-blame-ignore-revs' \
  ':(exclude).editorconfig' \
  ':(exclude)src/lib/mock/' \
  ':(exclude,glob)src/**/*.test.ts' \
  ':(exclude)src/lib/testing/')

if [[ -n "$changed" && -z "$noted" ]]; then
  echo "::error::The app changed $what without a release note: add changes/<issue>-<topic>.md (changes/README.md; \"- chore: …\" if users see nothing of it)."
  echo "App files changed $what:"
  echo "$changed" | sed 's/^/  /'
  exit 1
fi
if [[ -n "$changed" ]]; then
  echo "App changed $what, with its note: OK."
else
  echo "No app change $what: OK."
fi
