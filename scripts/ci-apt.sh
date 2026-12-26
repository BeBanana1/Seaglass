#!/usr/bin/env bash
# System libraries of the `linux` CI job, installed in the background (docs/release.md, "`apt-get`
# in the background"). For GitHub's Ubuntu runners: sudo without a password, Ubuntu's servers
# listed in /etc/apt/apt-mirrors.txt.
#
#   bash scripts/ci-apt.sh start <package>…   starts the installation and returns at once
#   bash scripts/ci-apt.sh wait               shows its log live, then exits with its code
#
# The downloads are bounded, and tried again from other servers. The installation is not: `dpkg`
# must never be killed halfway. It no longer needs the network.
#
# For tests: CI_APT_BOUNDS (seconds for `update` and the packages, first then second try) and
# CI_APT_DEADLINE (seconds `wait` waits, more than the sum of the bounds and the installation).
set -euo pipefail

bounds=${CI_APT_BOUNDS:-45 90 90 240}
deadline=${CI_APT_DEADLINE:-600}
log=/tmp/apt.log
pid=/tmp/apt.pid
result=/tmp/apt.result # "<exit code> <seconds>", written at the end

# Ubuntu's own sources only: the image also has packages.microsoft.com, which none of our packages
# come from and which changing Ubuntu's server would not help.
apt=(
  apt-get -y
  -o Dir::Etc::sourcelist=/etc/apt/sources.list.d/ubuntu.sources
  -o Dir::Etc::sourceparts=/dev/null
)

phase() { # <name> <command>…
  local name=$1 start=$SECONDS rc=0
  shift
  echo "== $(date -u +%T) $name"
  "$@" || rc=$?
  echo "== $(date -u +%T) $name: exit code $rc after $((SECONDS - start)) s"
  return "$rc"
}

# `timeout` exits with 124 when the bound is reached. Without `Error-Mode`, `update` succeeds even
# when it could not download the lists.
update() { # <seconds>
  phase "update (at most $1 s)" timeout -k 10 "$1" \
    "${apt[@]}" -o APT::Update::Error-Mode=any update
}
download() { # <seconds> <package>…
  local bound=$1
  shift
  phase "download (at most $bound s)" timeout -k 10 "$bound" \
    "${apt[@]}" install --no-install-recommends --download-only "$@"
}

# As root, called by `start`.
install() { # <the four bounds> <package>…
  local update1=$1 download1=$2 update2=$3 download2=$4 mirrors=/etc/apt/apt-mirrors.txt
  shift 4
  # Otherwise it restarts systemd-networkd and systemd-resolved at the end, which cuts the network
  # of the steps running at the same time ("Temporary failure in name resolution").
  export NEEDRESTART_SUSPEND=1
  echo "Servers:"
  cat "$mirrors" || true
  if ! { update "$update1" && download "$download1" "$@"; }; then
    # The first server is the cloud's own (Azure or AWS, depending on the runner). Packages already
    # downloaded are kept, not a partial one: its server may have sent anything.
    echo "::warning title=apt-get::Failed or too slow, trying again from archive.ubuntu.com"
    printf '%s\tpriority:%s\n' \
      https://archive.ubuntu.com/ubuntu/ 1 https://security.ubuntu.com/ubuntu/ 2 > "$mirrors"
    rm -rf /var/cache/apt/archives/partial
    update "$update2" || echo "Going on with the lists already there"
    download "$download2" "$@"
  fi
  phase installation "${apt[@]}" install --no-install-recommends --no-download "$@"
}

case ${1:-} in
  start)
    shift
    rm -f "$result"
    : > "$log" # here, not only in the background: `wait` may come before that has started
    # `--wait`: with job control (an interactive shell), `setsid` forks, and `$!` would be a process
    # that ends at once instead of the one `wait` follows (#353).
    # shellcheck disable=SC2016,SC2086 # expanded by the inner bash; four words
    setsid --wait bash -c '
      rc=0
      sudo bash "$0" install "$@" || rc=$?
      echo "$rc $SECONDS" > '"$result"'
    ' "$0" $bounds "$@" < /dev/null > "$log" 2>&1 &
    echo $! > "$pid"
    ;;
  install)
    shift
    install "$@"
    ;;
  wait)
    start=$SECONDS
    # Live, so that a step cancelled or killed here has already shown the log.
    echo "::group::apt-get log"
    timeout "$deadline" tail -n +1 -f --pid="$(cat "$pid")" "$log" &
    # `|| true`: with `set -e`, a failed `kill` would replace the exit code.
    trap 'kill "$!" 2> /dev/null || true; exit 130' INT TERM
    wait "$!" || true
    trap - INT TERM
    echo "::endgroup::"
    if [ ! -f "$result" ]; then
      echo "::error title=apt-get::No result after $((SECONDS - start)) s of waiting, see the log above"
      exit 1
    fi
    read -r rc secs < "$result"
    echo "apt-get took $secs s, of which $((SECONDS - start)) s waited for here"
    exit "$rc"
    ;;
  *)
    echo "Usage: ci-apt.sh start <package>… | wait" >&2
    exit 2
    ;;
esac
