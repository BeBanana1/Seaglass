#!/usr/bin/env bash
# Checks that src-tauri/Cargo.lock holds a crate at a given version or above, within the same major
# version. For the advisories ignored in ci.yml: `cargo audit --ignore` also silences them for the
# versions the app compiles, so a downgrade of those would pass unseen.
#
# Usage: check-lock-floor.sh <crate> <x.y.z> [<crate> <x.y.z>...]
# Fails if a version of that major is lower, or if there is none (the check would mean nothing).
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

(($# > 0 && $# % 2 == 0)) || { echo "usage: $0 <crate> <x.y.z>..." >&2; exit 2; }
failed=0
while (($#)); do
  crate=$1 floor=$2
  shift 2
  versions=$(tr -d '\r' < src-tauri/Cargo.lock |
    awk -v name="name = \"$crate\"" '$0 == name { getline; gsub(/version = |"/, ""); print }' |
    grep -E "^${floor%%.*}\." || true)
  if [[ -z "$versions" ]]; then
    echo "::error file=src-tauri/Cargo.lock::no $crate ${floor%%.*}.x: update this check (ci.yml, \"Dependencies\")."
    failed=1
  fi
  for version in $versions; do
    # `~` sorts before everything: a prerelease (5.19.3-alpha.1) is below its release.
    if [[ "$(printf '%s\n%s\n' "$floor" "${version/-/\~}" | sort -V | head -n1)" != "$floor" ]]; then
      echo "::error file=src-tauri/Cargo.lock::$crate $version is below $floor, which fixes advisories ignored in ci.yml."
      failed=1
    else
      echo "$crate $version >= $floor: OK."
    fi
  done
done
exit "$failed"
