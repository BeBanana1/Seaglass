#!/usr/bin/env bash
# The files of a macOS release (#371), from what `pnpm tauri build --bundles app,dmg` made:
#   Seaglass_<version>_aarch64.dmg          what people download
#   Seaglass_<version>_aarch64.app.tar.gz   what the updater downloads, signed later on the PC
#   build.json                              what scripts/release-macos.ps1 checks before signing
# Usage: bash scripts/macos-package.sh <folder of the bundles> <output folder>
set -euo pipefail

bundles=$1
version=$(tr -d '[:space:]' < VERSION)
dmg="Seaglass_${version}_aarch64.dmg"
archive="Seaglass_${version}_aarch64.app.tar.gz"
mkdir -p "$2"
out=$(cd "$2" && pwd)

fail() { echo "::error::$*"; exit 1; }

echo "==> archive of the updater"
bash scripts/macos-archive.sh "$bundles/macos/Seaglass.app" "$out/$archive"

echo "==> disk image"
cp "$bundles/dmg/$dmg" "$out/$dmg"
mount=$(mktemp -d)
trap 'hdiutil detach -quiet "$mount" || true; rmdir "$mount" || true' EXIT
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$out/$dmg"
ls -l "$mount"
codesign --verify --deep --strict "$mount/Seaglass.app" || fail "signature refused in the disk image"
[ -L "$mount/Applications" ] || fail "no shortcut to Applications in the disk image"

echo "==> build.json"
sha() { shasum -a 256 "$out/$1" | cut -d' ' -f1; }
# A value of `.env`, which the build compiled in (`build.rs`).
value() { sed -n "s/^$1=//p" .env; }
# Of the other settings, only the names: the values are secrets.
jq -n \
    --arg version "$version" \
    --arg commit "$(git rev-parse HEAD)" \
    --arg base "$(value SEAGLASS_UPDATE_BASE_URL)" \
    --arg key "$(value SEAGLASS_UPDATER_PUBKEY)" \
    --arg settings "$(sed -n 's/=.*//p' .env)" \
    --arg dmg "$dmg" --arg dmg_sha "$(sha "$dmg")" \
    --arg archive "$archive" --arg archive_sha "$(sha "$archive")" \
    '{
        version: $version,
        commit: $commit,
        updateBaseUrl: $base,
        updaterPubkey: $key,
        settings: ($settings | split("\n") | map(select(. != ""))),
        files: { ($dmg): $dmg_sha, ($archive): $archive_sha }
    }' | tee "$out/build.json"
