#!/system/bin/sh
# Measures over a window: CPU (utime+stime) of the app and of its WebView renderer
# process, busiest threads, bytes received on Wi-Fi (wlan0) and mobile data (rmnet*),
# battery charge counter, frames (gfxinfo).
# Usage (gitea#451, #114, see docs/android.md "Performance measurements"):
#   adb push scripts/android-perf.sh /data/local/tmp/
#   adb shell [PKG=<package>] sh /data/local/tmp/android-perf.sh <seconds> [nogfx]
#   adb shell sh /data/local/tmp/android-perf.sh start [nogfx]   # then unplug, measure...
#   adb shell sh /data/local/tmp/android-perf.sh stop [nogfx]    # ...and read after
# `nogfx`: does not reset or read the frame counters (measurement with the screen off).
# `start` / `stop`: the window spans two adb sessions, so the phone can be unplugged in
# between (real battery discharge, #114). The app must not restart meanwhile (same pid).
PKG=${PKG:-dev.seaglass.app}  # another app: PKG=com.aspiro.tidal sh ...
DIR=/data/local/tmp
A=$(pidof $PKG)
[ -z "$A" ] && { echo "$PKG is not running"; exit 1; }
APPUID=$(stat -c %u /proc/$A)
TAG="u0a$((APPUID - 10000))i"
R=$(dumpsys activity processes 2>/dev/null | grep -o "[0-9]*:com.google.android.webview:sandboxed[^/]*/$TAG" | head -1 | cut -d: -f1)
HZ=100
cpu() { awk '{print $14+$15}' /proc/$1/stat; }
threads() { for t in /proc/$1/task/*; do awk -v p=$2 '{c=$0; sub(/^[0-9]+ \(/,"",c); n=c; sub(/\).*/,"",n); sub(/^[^)]*\) /,"",c); split(c,f," "); print p":"$1, f[12]+f[13], n}' $t/stat 2>/dev/null; done; }
# Bytes received by interfaces whose name starts with $1 (wlan0, rmnet).
net() { awk -v i="$1" '{sub(/^ +/,""); n=$0; sub(/:.*/,"",n); if (index(n,i)==1) {sub(/^[^:]*:/,""); split($0,f," "); s+=f[1]}} END {printf "%.0f", s}' /proc/net/dev; }
# Battery charge counter (µAh) and level (%).
charge() { dumpsys battery | awk -F': ' '/Charge counter/ {print $2; exit}'; }
level() { dumpsys battery | awk -F': ' '/^ *level/ {print $2; exit}'; }
# 1 when powered (AC or USB): the charge counter then says nothing about the app.
powered() { dumpsys battery | awk -F': ' '/(AC|USB) powered: true/ {p=1} END {print p+0}'; }
snapshot() {
  threads $A app > $1.th; [ -n "$R" ] && threads $R rnd >> $1.th
  echo "$A $(cpu $A) $( [ -n "$R" ] && cpu $R || echo 0) $(net wlan0) $(net rmnet) $(date +%s) $(charge) $(level) $(powered)" > $1
}

case "$1" in
  start)
    [ "$2" != "nogfx" ] && dumpsys gfxinfo $PKG reset >/dev/null
    snapshot $DIR/perf0
    echo "started: app=$A renderer=$R battery $(level) % ($(charge) uAh)"
    exit 0 ;;
  stop)
    [ -f $DIR/perf0 ] || { echo "no start snapshot: run 'start' first"; exit 1; }
    MODE=$2 ;;
  *)
    D=${1:-60}; MODE=$2
    [ "$MODE" != "nogfx" ] && dumpsys gfxinfo $PKG reset >/dev/null
    snapshot $DIR/perf0
    sleep $D ;;
esac

snapshot $DIR/perf1
read p0 a0 r0 w0 m0 t0 c0 l0 u0 < $DIR/perf0
read p1 a1 r1 w1 m1 t1 c1 l1 u1 < $DIR/perf1
[ "$p0" != "$p1" ] && echo "WARNING: the app restarted during the window ($p0 -> $p1): CPU figures are wrong"
S=$((t1 - t0))
echo "window ${S}s app=$A renderer=$R"
awk -v a=$((a1-a0)) -v r=$((r1-r0)) -v s=$S -v hz=$HZ -v w=$((w1-w0)) -v m=$((m1-m0)) 'BEGIN{printf "CPU app %.1f %% of one core, renderer %.1f %%, total %.1f %% ; received wlan0 %.0f KB, mobile %.0f KB (%.2f Mbit/s)\n", a/hz/s*100, r/hz/s*100, (a+r)/hz/s*100, w/1024, m/1024, (w+m)*8/s/1000000}'
[ -n "$c0" ] && [ -n "$c1" ] && awk -v c0=$c0 -v c1=$c1 -v l0=$l0 -v l1=$l1 -v s=$S 'BEGIN{d=(c0-c1)/1000; printf "battery %d %% -> %d %%, %.1f mAh used (%.1f mA average)\n", l0, l1, d, d/(s/3600)}'
[ "$u0$u1" != "00" ] && echo "(powered at the start or the end: the battery figures do not measure a discharge)"
awk 'NR==FNR {b[$1]=$2; next} {d=$2-b[$1]; if (d>0) {$2=""; printf "%6.1f %% %s\n", d/'$HZ'/'$S'*100, $0}}' $DIR/perf0.th $DIR/perf1.th | sort -rn | head -8
echo "memory (KB): app $(awk '/VmRSS/{print $2}' /proc/$A/status) RSS, renderer $( [ -n "$R" ] && awk '/VmRSS/{print $2}' /proc/$R/status) RSS"
dumpsys meminfo $A | grep -E "TOTAL PSS|^ *Java Heap:|^ *Native Heap:|^ *Graphics:"
if [ "$MODE" != "nogfx" ]; then dumpsys gfxinfo $PKG | grep -E "Total frames rendered|Janky frames|50th|90th|95th|99th|Number Missed Vsync|Number Slow UI|Number Frame deadline" | grep -v legacy | head -10; fi
