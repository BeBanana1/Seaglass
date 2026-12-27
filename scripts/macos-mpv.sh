#!/usr/bin/env bash
# Fetches the mpv bundled in the macOS app (#371) and unpacks it to `src-tauri/binaries/macos/mpv/`
# (gitignored), where `tauri.macos.conf.json` takes it: the executable and its `lib/` folder.
# Only the file pinned in `scripts/mpv-macos.lock` is accepted, checked before it is opened.
# On macOS only (`codesign`, `otool`). Usage: bash scripts/macos-mpv.sh
set -euo pipefail

fail() { echo "ERROR: $*" >&2; exit 1; }

[ "$(uname -s)" = Darwin ] || fail "to run on macOS"
cd "$(git rev-parse --show-toplevel)"

lock=scripts/mpv-macos.lock
value() { sed -n "s/^$1=//p" "$lock" | tr -d '\r'; }
version=$(value version)
url=$(value url)
sha256=$(value sha256)
[ -n "$version" ] && [ -n "$url" ] && [ -n "$sha256" ] || fail "$lock is incomplete"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

echo "==> $url"
curl -fsSL --retry 3 -o "$work/mpv.zip" "$url"
actual=$(shasum -a 256 "$work/mpv.zip" | cut -d' ' -f1)
[ "$actual" = "$sha256" ] || fail "SHA-256 $actual, $lock expects $sha256"

# The zip holds a tar.gz, which keeps the permissions, which holds mpv.app.
mkdir "$work/zip" "$work/app"
unzip -q "$work/mpv.zip" -d "$work/zip"
archive=$(find "$work/zip" -name '*.tar.gz' -print -quit)
[ -n "$archive" ] || fail "no tar.gz in the zip: $(ls "$work/zip")"
tar -xzf "$archive" -C "$work/app"
from="$work/app/mpv.app/Contents/MacOS"
[ -x "$from/mpv" ] && [ -d "$from/lib" ] || fail "mpv.app does not have the expected layout"

dest=src-tauri/binaries/macos/mpv
rm -rf "$dest"
mkdir -p "$dest"
cp "$from/mpv" "$dest/mpv"
cp -R "$from/lib" "$dest/lib"
# Left from mpv's own repository: `codesign` refuses a file that is not code in `Contents/Helpers`.
find "$dest" -name .gitkeep -delete
# Signed as the executable of mpv.app, whose Info.plist is not here: signed again, ad hoc too.
codesign --force -s - "$dest/mpv"

# Everything it loads is in `lib/` or part of macOS: a Homebrew path would only work on mpv's CI.
outside=$(find "$dest" -type f -exec otool -L {} + | awk '/^\t/ { print $1 }' |
    grep -vE '^(/usr/lib/|/System/|@executable_path/|@rpath/|@loader_path/)' | sort -u || true)
[ -z "$outside" ] || fail "libraries outside the bundle: $outside"

# The oldest macOS it was built for, against the one the app announces.
minimum=$(sed -n 's/.*"minimumSystemVersion": "\([0-9.]*\)".*/\1/p' src-tauri/tauri.macos.conf.json)
needed=$(find "$dest" -type f -exec vtool -show-build {} \; |
    awk '$1 == "minos" { print $2 }' | sort -V | tail -1)
[ -n "$minimum" ] && [ -n "$needed" ] || fail "minimum system unknown (app '$minimum', mpv '$needed')"
[ "$(printf '%s\n%s\n' "$minimum" "$needed" | sort -V | tail -1)" = "$minimum" ] ||
    fail "mpv needs macOS $needed, tauri.macos.conf.json announces $minimum"

output=$("$dest/mpv" --no-config --version)
case "$output" in
    "$version "*) ;;
    *) fail "version '${output%%$'\n'*}', $lock expects '$version'" ;;
esac
# Signed inside an empty app, as in the real one: a file `codesign` refuses shows here, not at the
# end of a 7-minute build.
try="$work/Try.app"
mkdir -p "$try/Contents/MacOS" "$try/Contents/Helpers"
cp "$dest/mpv" "$try/Contents/MacOS/try"
cp -R "$dest" "$try/Contents/Helpers/mpv"
/usr/libexec/PlistBuddy -c 'Add :CFBundleExecutable string try' \
    -c 'Add :CFBundleIdentifier string dev.seaglass.try' "$try/Contents/Info.plist"
codesign --force -s - "$try"
codesign --verify --deep --strict "$try"

echo "==> ${output%%$'\n'*}, $(du -sh "$dest" | cut -f1) in $dest"
