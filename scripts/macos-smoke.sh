#!/usr/bin/env bash
# Tries the macOS app built by `.github/workflows/macos-app.yml` (#371), since nobody on the project
# owns a Mac: signature, launch as from the Finder, bundled mpv started and
# answering, menus, keyboard and window as a person would use them, mpv stopped when the app is
# killed, then started again on a Mac in French.
# Usage: bash scripts/macos-smoke.sh <Seaglass.app> <folder for the screenshots and the log>
set -euo pipefail

# Physical path: the one `pgrep` sees.
app=$(cd "$1" && pwd -P)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
log="$HOME/Library/Logs/dev.seaglass.app/seaglass.log"

fail() { echo "::error::$*"; exit 1; }
# Reported at the end, the rest is still tried: a run is long to get.
problems=0
problem() { echo "::error::$*"; problems=$((problems + 1)); }
# Oldest process whose command line matches, nothing without one.
pid_of() { pgrep -o -f "$1" || true; }
app_pid() { pid_of "^$app/Contents/MacOS/$name"; }
mpv_pid() { pid_of "^$app/Contents/.*Helpers/mpv/mpv "; }
# Someone at the keyboard: System Events, which GitHub's machines let `osascript` drive.
ui() {
    osascript -e "with timeout of 20 seconds" \
        -e "tell application \"System Events\" to tell (first process whose unix id is $main) to $1" \
        -e "end timeout" || echo "refused"
}
shot() { screencapture -x "$out/$1.png" || echo "::warning::no screenshot"; }
expect() { [ "$2" = "$3" ] || problem "$1: '$2' instead of '$3'"; }

finish() {
    status=$?
    cp "$log" "$out/seaglass.log" 2>/dev/null || true
    echo "--- log of the app"
    cat "$log" 2>/dev/null || echo "(none)"
    pkill -9 -f "^$app/Contents/" || true
    exit "$status"
}
trap finish EXIT

echo "==> signature"
codesign --verify --deep --strict --verbose=1 "$app" || problem "signature refused"

echo "==> audio devices seen by mpv"
"$app/Contents/Helpers/mpv/mpv" --no-config --audio-device=help || true

echo "==> exclusive mode"
# A device held by a first player is not reserved for the second one, which plays on without any
# sound. The app only knows it from these words of mpv's log (`mpv/exclusive.rs`): a new mpv could
# change them. On the first device: the runner's last one, "Null Audio Device", cannot be opened.
helper="$app/Contents/Helpers/mpv/mpv"
output=$("$helper" --no-config --audio-device=help | sed -n "s/^ *'\(coreaudio\/[^']*\)'.*/\1/p" | awk 'NR == 1')
reserve() {
    "$helper" --no-config --no-terminal --ao=coreaudio --audio-exclusive=yes "--audio-device=$output" \
        --loop-file=inf "--log-file=$out/exclusive-$1.log" /System/Library/Sounds/Submarine.aiff &
}
refused() { grep -q 'ao/coreaudio_exclusive\] failed to set hogmode' "$out/exclusive-$1.log"; }
if [ -n "$output" ]; then
    reserve 1; first=$!
    sleep 3
    reserve 2; second=$!
    sleep 3
    kill -9 "$first" "$second" || problem "mpv stopped by itself in exclusive mode"
    wait "$first" "$second" 2>/dev/null || true
    if refused 1; then problem "mpv could not reserve $output"; fi
    refused 2 || problem "mpv did not say that $output was held by another player"
    echo "$output: reserved, then refused to a second player"
else
    problem "no CoreAudio output"
fi

echo "==> launch"
# Through LaunchServices, as from the Finder: `PATH` has no Homebrew folder. The client id is not a
# real one: the app needs one to start, and stays signed out.
open -n --env TIDAL_CLIENT_ID=smoke-test "$app"
for _ in $(seq 60); do
    [ -n "$(mpv_pid)" ] && break
    sleep 1
done
main=$(app_pid)
mpv=$(mpv_pid)
[ -n "$main" ] || fail "the app is not running"
[ -n "$mpv" ] || fail "the bundled mpv was not started"
[ "$(ps -o ppid= -p "$mpv" | tr -d ' ')" = "$main" ] || problem "mpv is not a child of the app"

# An mpv that does not answer within 5 s of trying is stopped by the app (`mpv/ipc.rs`).
sleep 15
[ "$(app_pid)" = "$main" ] || fail "the app stopped"
[ "$(mpv_pid)" = "$mpv" ] || fail "mpv was stopped or restarted: no answer over IPC?"
grep -q 'mpv: mpv (bundled)' "$log" || problem "the log does not mention the bundled mpv"
echo "app $main, mpv $mpv"

echo "==> Dock"
# A second icon would show for mpv if macOS took it for an app of its own.
kind=$(lsappinfo list | grep "pid = $mpv " || true)
echo "mpv: ${kind:-not an app for LaunchServices}"
case "$kind" in *'type="Foreground"'*) problem "mpv has its own Dock icon" ;; esac

shot 1-launch

echo "==> menus"
menus=$(ui 'get name of menu bar items of menu bar 1')
echo "$menus"
case "$menus" in *Seaglass*Controls*Window*) ;; *) problem "our menus are not in the menu bar" ;; esac
for menu in Seaglass View Window; do
    echo "$menu: $(ui "get name of menu items of menu 1 of menu bar item \"$menu\" of menu bar 1")"
done

echo "==> settings (cmd ,)"
ui 'set frontmost to true'
ui 'keystroke "," using command down'
sleep 3
shot 2-settings

echo "==> window closed (cmd W), then shown again from the Dock"
expect "windows before" "$(ui 'count windows')" 1
ui 'keystroke "w" using command down'
sleep 2
[ "$(app_pid)" = "$main" ] || fail "closing the window quit the app"
expect "windows once closed" "$(ui 'count windows')" 0
# What a click on the Dock icon of a running app sends.
open "$app"
sleep 3
expect "windows after the Dock" "$(ui 'count windows')" 1

echo "==> app hidden (cmd H), then Seaglass started again"
ui 'keystroke "h" using command down'
sleep 2
expect "app shown once hidden" "$(ui 'get visible')" false
# Not through LaunchServices, which would show the app itself: the second process hands over to the
# first one and ends, as the menu bar icon or a global shortcut ask for the window.
TIDAL_CLIENT_ID=smoke-test "$app/Contents/MacOS/$name" &
second=$!
sleep 4
if kill "$second" 2>/dev/null; then problem "the second launch did not hand over"; fi
expect "app shown after the second launch" "$(ui 'get visible')" true
expect "windows after the second launch" "$(ui 'count windows')" 1

echo "==> same thing in full screen"
ui 'keystroke "f" using {control down, command down}'
sleep 4
shot 3-fullscreen
ui 'keystroke "w" using command down'
sleep 4
shot 4-fullscreen-closed
expect "app shown once closed" "$(ui 'get visible')" false
open "$app"
sleep 4
shot 5-fullscreen-again
expect "app shown after the Dock" "$(ui 'get visible')" true
[ "$(app_pid)" = "$main" ] || fail "the app stopped"

echo "==> crash"
kill -9 "$main"
for _ in $(seq 10); do
    [ -z "$(mpv_pid)" ] && break
    sleep 1
done
[ -z "$(mpv_pid)" ] || fail "mpv outlives a crash of the app"
echo "mpv stopped with the app"

echo "==> on a Mac in French"
# As the system passes an app the language chosen for it. `LANG` stays unset, as from the Finder.
open -n --env TIDAL_CLIENT_ID=smoke-test "$app" --args -AppleLanguages "(fr)"
for _ in $(seq 60); do
    [ -n "$(mpv_pid)" ] && break
    sleep 1
done
main=$(app_pid)
[ -n "$main" ] || fail "the app does not start again after a crash"
sleep 5
menus=$(ui 'get name of menu bar items of menu bar 1')
echo "$menus"
case "$menus" in *Commandes*) ;; *) problem "the menus are not in French" ;; esac
shot 6-french

# Outside a bundle, the app does without notifications (`integrations/notify/center.rs`). This one is
# in a bundle.
if grep -q 'not in an app bundle' "$log"; then problem "the app does not see its own bundle"; fi

[ "$problems" -eq 0 ] || fail "$problems problem(s) above"
