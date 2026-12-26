#!/usr/bin/env bash
# Tries the macOS app built by `.github/workflows/macos-app.yml` (#371), since nobody on the project
# owns a Mac: signature, minimum system, launch as from the Finder, bundled mpv started and
# answering, and stopped when the app is killed.
# Usage: bash scripts/macos-smoke.sh <Seaglass.app> <folder for the screenshot and the log>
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
codesign --verify --deep --strict --verbose=2 "$app" || problem "signature refused"

echo "==> minimum system"
minimum=$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$app/Contents/Info.plist")
needed=$(find "$app/Contents/MacOS" "$app/Contents/Helpers" -type f -exec vtool -show-build {} \; |
    awk '$1 == "minos" { print $2 }' | sort -V | tail -1)
echo "announced $minimum, needed $needed"
[ -n "$needed" ] || problem "vtool found no minimum system in the executables"
[ "$(printf '%s\n%s\n' "$minimum" "$needed" | sort -V | tail -1)" = "$minimum" ] ||
    problem "the app announces macOS $minimum but holds code for $needed"

echo "==> audio devices seen by mpv"
"$app/Contents/Helpers/mpv/mpv" --no-config --audio-device=help || true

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

screencapture -x "$out/seaglass.png" || echo "::warning::no screenshot"

echo "==> crash"
kill -9 "$main"
for _ in $(seq 10); do
    [ -z "$(mpv_pid)" ] && break
    sleep 1
done
[ -z "$(mpv_pid)" ] || fail "mpv outlives a crash of the app"
echo "mpv stopped with the app"

[ "$problems" -eq 0 ] || fail "$problems problem(s) above"
