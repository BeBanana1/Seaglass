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

for file in "$relay" "$app"; do
  # An empty extraction on both sides would pass for an agreement.
  if ! code "$file" | grep -q 'enum FromHost'; then
    echo "::error file=$file::the messages were not found: fix scripts/check-protocol.sh"
    exit 1
  fi
done

if ! diff -u --label "$relay" --label "$app" <(code "$relay") <(code "$app"); then
  echo "::error::$relay and $app differ: the app and the relay would no longer understand each other"
  exit 1
fi
echo "Relay protocol: both copies agree."
