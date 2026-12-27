#!/usr/bin/env bash
# The macOS app as the updater downloads it (#371): a `.app.tar.gz`, which the plugin unpacks over
# the installed app. Unpacked again here: its signature must survive the trip.
# Usage: bash scripts/macos-archive.sh <Seaglass.app> <archive>
set -euo pipefail

app=${1%/}
archive=$2
copy=$(mktemp -d)
trap 'rm -rf "$copy"' EXIT

# Without this variable, macOS's `tar` adds a `._` file per extended attribute: the updater would
# write them in the app, whose signature allows no extra file.
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$(dirname "$app")" "$(basename "$app")"

tar -xzf "$archive" -C "$copy"
codesign --verify --deep --strict "$copy/$(basename "$app")" || {
    echo "::error::the app taken out of $archive has lost its signature"
    exit 1
}
echo "$(basename "$archive"): $(du -h "$archive" | cut -f1 | tr -d ' ')"
