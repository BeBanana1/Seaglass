#!/usr/bin/env bash
# Tries the updates of the macOS app on the runner (#371): Seaglass in /Applications, two newer
# versions of it published one after the other on this machine. The first is installed when the app
# quits ("Later"), the second by "Install and restart".
# The app must have been built with the public half of <key>, and with $SEAGLASS_UPDATE_BASE_URL.
# Usage: bash scripts/macos-update-test.sh <Seaglass.app> <private key> <output folder>
set -euo pipefail

built=$(cd "$1" && pwd -P)
export TAURI_SIGNING_PRIVATE_KEY_PATH=$2
mkdir -p "$3"
out=$(cd "$3" && pwd)
base=$SEAGLASS_UPDATE_BASE_URL
app=/Applications/Seaglass.app
name=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$built/Contents/Info.plist")
log="$HOME/Library/Logs/dev.seaglass.app/seaglass.log"

fail() { echo "::error::$*"; exit 1; }
# Before anything else: `finish` deletes it.
[ ! -e "$app" ] || fail "$app is already there"
work=$(mktemp -d)
mkdir "$work/served"

app_pid() { pgrep -o -f "^$app/Contents/MacOS/$name" || true; }
installed() { /usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist"; }
# until_true <seconds> <command>: true as soon as the command is.
until_true() {
    for _ in $(seq "$1"); do
        if "${@:2}"; then return 0; fi
        sleep 1
    done
    return 1
}

server=
finish() {
    status=$?
    screencapture -x "$out/7-update.png" || true
    cp "$log" "$out/seaglass-update.log" 2>/dev/null || true
    # The previous launch's too: the update is installed by it.
    [ "$status" -eq 0 ] || cat "${log%.log}.old.log" "$log" 2>/dev/null || true
    pkill -9 -f "^$app/Contents/" || true
    [ -z "$server" ] || kill "$server" || true
    rm -rf "$app" "$work" || true
    exit "$status"
}
trap finish EXIT

# The same app under another number, signed again: Info.plist is covered by the signature. The
# program inside keeps its own number, so it goes on finding the published version newer.
publish() {
    echo "==> version $1 published"
    rm -rf "$work/new"
    mkdir "$work/new"
    ditto "$built" "$work/new/Seaglass.app"
    /usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $1" \
        "$work/new/Seaglass.app/Contents/Info.plist"
    codesign --force --sign - "$work/new/Seaglass.app"
    archive="$work/served/$1.app.tar.gz"
    bash scripts/macos-archive.sh "$work/new/Seaglass.app" "$archive"
    pnpm tauri signer sign --password= --app-version "$1" "$archive" > /dev/null
    jq -n --arg version "$1" --arg url "$base/$1.app.tar.gz" --arg signature "$(cat "$archive.sig")" \
        '{ version: $version, notes: "- Test", pub_date: "2026-01-01T00:00:00Z",
           platforms: { "darwin-aarch64": { signature: $signature, url: $url } } }' \
        > "$work/served/latest.json"
}

downloaded() { grep -q "version $1 ready" "$log" 2>/dev/null; }
start() {
    open "$app"
    until_true 30 test_running || fail "the app does not start"
    # First check 20 s after the start.
    until_true 60 downloaded "$1" || fail "version $1 was not downloaded"
}
test_running() { [ -n "$(app_pid)" ]; }
test_stopped() { [ -z "$(app_pid)" ]; }
check_installed() {
    [ "$(installed)" = "$1" ] || fail "version $(installed) installed instead of $1"
    codesign --verify --deep --strict "$app" || fail "the installed update has lost its signature"
    if xattr "$app" | grep -q quarantine; then fail "macOS would ask again to allow the app"; fi
    echo "version $1 installed"
}

ditto "$built" "$app"
python3 -m http.server --bind 127.0.0.1 --directory "$work/served" "${base##*:}" 2> "$out/server.log" &
server=$!

publish 98.0.0
start 98.0.0
main=$(app_pid)
osascript -e 'with timeout of 20 seconds' \
    -e "tell application \"System Events\" to tell (first process whose unix id is $main)" \
    -e 'set frontmost to true' -e 'delay 1' -e 'keystroke "q" using command down' \
    -e 'end tell' -e 'end timeout'
until_true 20 test_stopped || fail "cmd Q did not quit the app"
check_installed 98.0.0

publish 99.0.0
start 99.0.0
main=$(app_pid)
sleep 2
screencapture -x "$out/8-update-offered.png" || true
echo "==> Install and restart"
# The page's button, as a screen reader finds it. Prints "clicked", or the buttons it saw.
click_install() {
    osascript 2>&1 <<SCRIPT || true
set seenButtons to {}
with timeout of 30 seconds
    tell application "System Events" to tell (first process whose unix id is $main)
        set frontmost to true
        set allElements to entire contents of window 1
        repeat with oneElement in allElements
            set itsLabel to ""
            try
                if role of oneElement is "AXButton" then
                    set itsName to name of oneElement
                    set itsDescription to description of oneElement
                    set itsLabel to (itsName as text) & "/" & (itsDescription as text)
                    set end of seenButtons to itsLabel
                end if
            end try
            if itsLabel contains "Install and restart" then
                click oneElement
                return "clicked"
            end if
        end repeat
        set total to count of allElements
    end tell
end timeout
set AppleScript's text item delimiters to ", "
return "not among the buttons of " & total & " elements: " & (seenButtons as text)
SCRIPT
}
# WebKit describes its page only once something has asked for it: the first answer has the window's
# own buttons, nothing of the page.
clicked=
deadline=$((SECONDS + 60))
while [ "$SECONDS" -lt "$deadline" ]; do
    clicked=$(click_install)
    [ "$clicked" != clicked ] || break
    # Gone before it could answer the click.
    if ! kill -0 "$main" 2>/dev/null; then clicked=clicked; break; fi
    echo "$clicked"
    sleep 1
done
[ "$clicked" = clicked ] || fail "button to install the update: $clicked"
restarted() { [ -n "$(app_pid)" ] && [ "$(app_pid)" != "$main" ]; }
until_true 40 restarted || fail "the app did not start again"
check_installed 99.0.0
mpv_running() { pgrep -f "^$app/Contents/.*Helpers/mpv/mpv " > /dev/null; }
until_true 30 mpv_running || fail "the updated app did not start mpv"
sleep 5
[ -n "$(app_pid)" ] || fail "the app stopped after its update"
echo "started again as process $(app_pid)"
