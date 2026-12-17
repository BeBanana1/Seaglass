#!/usr/bin/env bash
# Checks that the Jam relay's version went up if the relay changed (#264): `GET /version`
# reports `relay/Cargo.toml`'s version, and it alone says whether a redeploy is due
# (relay/README.md, "Version"). Run by CI on pull requests (`relay` job, full history);
# usable locally: `bash scripts/check-relay-version.sh <base-commit> [<head>]`, for example
# `bash scripts/check-relay-version.sh origin/main`.
#
# Fails if `git diff <base>...<head>` (from their merge base) touches `relay/` or the guest page
# the relay embeds (`src-tauri/src/jam/page/`) while `relay/Cargo.toml`'s version at <head> is
# not greater than at that merge base. Every file counts except Markdown (`relay/README.md`):
# the lockfile changes the binary, the Dockerfile and `docker-compose.yml` the deployment, and
# comments in the page's scripts are served to guests as they are.
# Without a base (push to main, scheduled or manual run): nothing to compare. A base given but
# not in the history fails, rather than passing without checking anything (shallow checkout).
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

base=${1:-}
head=${2:-HEAD}
if [[ -z "$base" ]]; then
  echo "No base commit: nothing to compare."
  exit 0
fi
for rev in "$base" "$head"; do
  if ! git cat-file -e "$rev^{commit}" 2>/dev/null; then
    echo "::error::$rev is not in the history: fetch it (full history in CI: fetch-depth: 0)."
    exit 1
  fi
done
# From where <head> forked off <base>: a local branch behind `origin/main` must not count the
# relay changes made on `main` since. In CI <head> is the PR's merge commit, whose parent is
# <base>, so nothing changes there.
base=$(git merge-base "$base" "$head" || echo "$base")

changed=$(git diff --name-only "$base" "$head" -- relay/ src-tauri/src/jam/page/ \
  ':(exclude,glob)**/*.md')
if [[ -z "$changed" ]]; then
  echo "No relay change: OK."
  exit 0
fi

# The `version` key of the `[package]` table, not a dependency's. Empty if the file is missing.
version_at() {
  { git show "$1:relay/Cargo.toml" 2>/dev/null || true; } | awk '
    /^[[:space:]]*\[/ { in_package = ($0 ~ /^[[:space:]]*\[package\][[:space:]]*$/); next }
    in_package && /^[[:space:]]*version[[:space:]]*=/ {
      sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit
    }'
}

before=$(version_at "$base")
after=$(version_at "$head")
if [[ -z "$after" ]]; then
  echo "::error::No [package] version in relay/Cargo.toml at $head."
  exit 1
fi
if [[ -z "$before" ]]; then
  echo "No relay/Cargo.toml at the base: new relay, version $after."
  exit 0
fi

newest=$(printf '%s\n%s\n' "$before" "$after" | sort -V | tail -n1)
if [[ "$after" == "$before" || "$newest" != "$after" ]]; then
  echo "::error::The Jam relay changed but relay/Cargo.toml's version went from $before to $after: move it to the next version (and its own entry in relay/Cargo.lock)."
  echo "Relay files changed:"
  echo "$changed" | sed 's/^/  /'
  exit 1
fi
echo "Relay version $before -> $after: OK."
