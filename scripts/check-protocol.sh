#!/usr/bin/env bash
# The messages between the app and the relay exist twice, as the relay is a crate of its own (#546):
# `relay/src/protocol.rs` and `src-tauri/src/jam/protocol.rs`. Fails when they differ in anything but
# the comments, the layout and the tests. Usage: `bash scripts/check-protocol.sh`.
# Run by the `linux` and `relay` jobs: a change of one side only starts one of them.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

relay=relay/src/protocol.rs
app=src-tauri/src/jam/protocol.rs

# The code alone, one piece per line whatever rustfmt did: a comment inside a variant is enough to
# spread it over several lines, with a trailing comma.
code() {
  tr -d '\r' <"$1" |
    sed -E '/^#\[cfg\(test\)\]/,$d; s@(^|[[:space:]])//.*$@@' |
    tr -s '[:space:]' ' ' |
    sed -E 's/, ?([])}])/ \1/g; s/([{},;]|\)\]) ?/\1\n/g' |
    sed -E 's/^ +//; s/ +$//; /^$/d'
}

relay_code=$(code "$relay")
app_code=$(code "$app")

# The first and the last message: a comparison of files read in part, or not at all, would pass for an
# agreement. Here-strings, not pipes: `grep -q` stops reading early, which `pipefail` takes for a failure.
complete() {
  if ! grep -q 'enum FromHost' <<<"$2" || ! grep -q 'enum ToDevice' <<<"$2"; then
    echo "::error file=$1::the messages were not found: fix scripts/check-protocol.sh"
    exit 1
  fi
}
complete "$relay" "$relay_code"
complete "$app" "$app_code"

if ! diff -u --label "$relay" --label "$app" <(echo "$relay_code") <(echo "$app_code"); then
  echo "::error::$relay and $app differ: the app and the relay would no longer understand each other"
  exit 1
fi
echo "Relay protocol: both copies agree."
