#!/usr/bin/env bash
# The signed daemon must know its own signed program: started from a shell and,
# installed in Applications, by launchd. If not, say what macOS answers.
# On a CI runner only: it installs and removes the app.
# usage: HAVEN_TEAM_ID=... scripts/small_self_check.sh "<Slyy Haven.app>"
set -uo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] || { echo "on a CI runner only"; exit 2; }
installed="/Applications/Slyy Haven.app"
[ ! -e "$installed" ] || { echo "already installed"; exit 2; }
work=/tmp/haven-self
mkdir -m 700 "$work"
export HAVEN_SOCKET="$work/s" HAVEN_DATA_DIR="$work/data"
gui="gui/$(id -u)" label=ai.slyy.self-check failed=0
trap 'launchctl bootout "$gui/$label" 2> /dev/null; kill $(jobs -p) 2> /dev/null; rm -rf "$work" "$installed"' EXIT

ask() { # <how it was started> <program>
  for _ in $(seq 50); do [ -S "$HAVEN_SOCKET" ] && break; sleep 0.1; done
  local answer
  for _ in 1 2 3; do
    answer="$("$2" call link/status < /dev/null)"
    [[ "$answer" == *unpaired* ]] || { failed=1; echo "FAIL $1"; continue; }
    echo "ok   $1: $answer"
  done
  cat "$work/log"
}

"$1/Contents/MacOS/havend" serve 2> "$work/log" &
ask "from a shell" "$1/Contents/MacOS/havend"
kill %1; wait 2> /dev/null
rm -f "$HAVEN_SOCKET" "$work/log"

ditto "$1" "$installed"
program="$installed/Contents/MacOS/havend"
python3 - "$work/agent.plist" "$program" "$work" "$label" <<'P'
import os, plistlib, sys
out, program, work, label = sys.argv[1:]
plistlib.dump({'Label': label, 'ProgramArguments': [program, 'serve'], 'RunAtLoad': True,
    'Sockets': {'Listeners': {'SockPathName': work + '/s', 'SockPathMode': 0o600}},
    'StandardErrorPath': work + '/log',
    'EnvironmentVariables': {'MallocNanoZone': '0', 'HAVEN_DATA_DIR': work + '/data'}}, open(out, 'wb'))
P
launchctl bootstrap "$gui" "$work/agent.plist"
ask "from launchd" "$program"
[ $failed = 1 ] || exit 0

xcrun clang -Wall "$(dirname "$0")/signature_status.c" -framework Security -framework CoreFoundation -o "$work/status"
"$work/status" "$HAVEN_SOCKET" "$HAVEN_TEAM_ID" | tee "$work/said"
"$program" verify-peer "$(tail -1 "$work/said")"; echo " exit $?"
codesign --verify --strict --verbose=4 "$program"
launchctl print "$gui/$label" | grep -iE "state|limit|exit|spawn|umask" | head -20
log show --last 2m --style compact --predicate 'eventMessage CONTAINS "havend" OR process == "havend"' | tail -60 | cut -c1-260
exit 1
