#!/usr/bin/env bash
# Take a signed Slyy Haven through its life on a real macOS login session:
# upgrade from an older paired havend, server and network trouble, crash, login,
# repair, rollback, uninstall, installing again, coming with the first Slyy app
# and going with the last. The device key is in the real login keychain; the
# server is scripts/stand_in_slyyd.py.
#
# It installs Haven for the current user, so it runs only on GitHub's
# throwaway runners and refuses where a Haven is already installed.
# usage: scripts/lifecycle_check.sh "<Slyy Haven.app>" <older havend>
set -euo pipefail
[ "${RUNNER_ENVIRONMENT:-}" = "github-hosted" ] || { echo "only on a GitHub-hosted runner"; exit 2; }
app="/Applications/Slyy Haven.app"
label="gui/$(id -u)/ai.slyy.havend"
agent="$HOME/Library/LaunchAgents/ai.slyy.havend.plist"
data="$HOME/Library/Application Support/Slyy Haven"
havend="$app/Contents/MacOS/havend"
[ ! -e "$agent" ] && [ ! -e "$app" ] || { echo "Haven is already installed here"; exit 2; }
version="$(plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist")"

step() { echo "--- $*"; }
fail() { echo "::error::lifecycle: $*"; launchctl print "$label" || true; tail -20 "$HOME/Library/Logs/Slyy Haven/havend.log" || true; exit 1; }
pid() { launchctl print "$label" 2>/dev/null | sed -n 's/^[[:space:]]*pid = //p' | head -1; }
running() { "$havend" status --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])'; }
program() { plutil -extract ProgramArguments.0 raw "$agent"; }
expect() { [ "$2" = "$3" ] || fail "$1: expected '$2', got '$3'"; }

port=8765
slyyd="$(mktemp -d)"
code='{"slyy":1,"url":"ws://127.0.0.1:'$port'/v1/racp/ws","token":"ppt1.for-the-lifecycle-check","exp":"2099-01-01T00:00:00.000Z"}'
touch "$slyyd/log"
start_slyyd() {
  local before; before="$(seen ready)"
  python3 "$(dirname "$0")/stand_in_slyyd.py" "$port" "$slyyd" 2>>"$slyyd/errors" & server=$!
  for _ in $(seq 60); do [ "$(seen ready)" -gt "$before" ] && return; sleep 0.5; done
  cat "$slyyd/errors"
  fail "the stand-in server does not start"
}
stop_slyyd() { kill "$server"; wait "$server" 2>/dev/null || true; }
trap 'kill "$server" 2>/dev/null || true' EXIT
link() { "$havend" status --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["link"]["state"])'; }
seen() { grep -c "^$1\$" "$slyyd/log" 2>/dev/null || true; }
# A keychain question would block havend: it then never gets to the state.
wait_link() {
  for _ in $(seq 60); do [ "$(link)" = "$2" ] && return; sleep 0.5; done
  cat "$slyyd/log" "$slyyd/errors" || true
  fail "$1: expected the link to be '$2', it is '$(link)'"
}
# The older version has no state to ask for: count its connections.
wait_older() {
  for _ in $(seq 60); do [ "$(seen connected)" -ge "$1" ] && return; sleep 0.5; done
  fail "the older version does not connect"
}
in_keychain() { security find-generic-password -s ai.slyy.haven >/dev/null 2>&1; }
still_paired() { wait_link "$1" connected; expect "pairings $1" 1 "$(seen paired)"; }

step "older Haven, with a pairing and a setting to keep"
start_slyyd
"$2" install
old="$("$2" version)"
"$2" config slyyd 127.0.0.1:9
expect "older program" "$data/bin/havend" "$(program)"
"$2" pair "$code"
wait_older 1
in_keychain || fail "no device key in the keychain"

step "upgrade: the app takes over"
ditto "$1" "$app"
"$havend" install
expect "version after the upgrade" "$version" "$(running)"
expect "program after the upgrade" "$havend" "$(program)"
expect "command line link" "$havend" "$(readlink "$data/bin/havend")"
grep -q '127.0.0.1:9' "$data/config.json" || fail "the upgrade lost the settings"
still_paired "after the upgrade"

step "the window opens and stays open"
open "$app"
sleep 8
window="$(pgrep -x SlyyHaven)" || fail "the app is not running"
footprint -p "$window" | grep -m1 phys_footprint | sed 's/^/window:/' | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
screencapture -x "${SCREENSHOT:-/dev/null}" || true
osascript -e 'quit app id "ai.slyy.haven"' || kill "$window"
for _ in $(seq 20); do pgrep -x SlyyHaven >/dev/null || break; sleep 0.5; done
pgrep -x SlyyHaven >/dev/null && fail "the app does not quit"
expect "version after closing the window" "$version" "$(running)"

step "the server goes away and comes back"
stop_slyyd
wait_link "without a server" connecting
start_slyyd
still_paired "after the server came back"

step "crash: launchd brings it back"
before="$(pid)"; [ -n "$before" ] || fail "no process"
kill -9 "$before"
expect "version after a crash" "$version" "$(running)"
[ "$(pid)" != "$before" ] || fail "the process did not change"
still_paired "after a crash"

step "log out and in: the agent starts by itself"
launchctl bootout "$label"
for _ in $(seq 20); do launchctl print "$label" >/dev/null 2>&1 || break; sleep 0.5; done
launchctl bootstrap "gui/$(id -u)" "$agent"
sleep 2
[ -n "$(pid)" ] || fail "not started at login"
still_paired "after a login"

step "damaged installation: setting up again repairs it"
launchctl bootout "$label"
echo broken > "$agent"
"$havend" status >/dev/null 2>&1 && fail "answers without an agent"
"$havend" install
expect "version after the repair" "$version" "$(running)"
still_paired "after the repair"

step "setting up twice changes nothing"
"$havend" install
"$havend" install
still_paired "after setting up twice"

step "the app is deleted without uninstalling, and put back"
launchctl bootout "$label"
rm -rf "$app"
ditto "$1" "$app"
"$havend" install
expect "version after putting the app back" "$version" "$(running)"
still_paired "after putting the app back"

step "rollback to the older Haven and forward again"
connections="$(seen connected)"
"$2" install
expect "program after the rollback" "$data/bin/havend" "$(program)"
expect "older version answers" "$old" "$("$data/bin/havend" version)"
wait_older $((connections + 1))
codesign --verify --strict --deep "$app" || fail "the rollback changed the app"
"$havend" install
expect "version after going forward" "$version" "$(running)"
still_paired "after going forward"

step "the server removes this Mac, and a new code connects it again"
kill -USR1 "$server"
wait_link "after the removal" revoked
printf '%s' "$code" | "$havend" pair -
wait_link "after the new pairing" connected
expect "pairings" 2 "$(seen paired)"

step "no code and no device key in the log"
grep -E 'p[pd]t1\.|slyy_' "$HOME/Library/Logs/Slyy Haven/havend.log" && fail "the log contains a credential"

step "uninstall"
"$havend" unpair
expect "link after disconnecting" unpaired "$(link)"
in_keychain && fail "the device key stays in the keychain"
"$havend" uninstall
[ ! -e "$agent" ] && [ ! -e "$data/bin" ] || fail "files stay behind"
launchctl print "$label" >/dev/null 2>&1 && fail "the agent is still loaded"
pgrep -x havend && fail "havend still runs"
rm -rf "$app" "$data" "$HOME/Library/Logs/Slyy Haven"

step "installing again starts from the beginning"
ditto "$1" "$app"
"$havend" install
expect "link after installing again" unpaired "$(link)"
printf '%s' "$code" | "$havend" pair -
wait_link "after installing again" connected
"$havend" unpair
"$havend" uninstall
rm -rf "$app" "$data" "$HOME/Library/Logs/Slyy Haven" "$slyyd"

wait_for() { for _ in $(seq 60); do eval "$2" && return; sleep 0.5; done; fail "$1"; }
host="/Applications/Slyy Check.app"
watch="$HOME/Library/LaunchAgents/ai.slyy.haven.watch.plist"

step "a Slyy app brings Haven"
mkdir -p "$host/Contents/Helpers"
plutil -create xml1 "$host/Contents/Info.plist"
plutil -insert CFBundleIdentifier -string ai.slyy.check "$host/Contents/Info.plist"
ditto "$1" "$host/Contents/Helpers/Slyy Haven.app"
open "$host/Contents/Helpers/Slyy Haven.app"
wait_for "Haven did not move into Applications" 'pgrep -f "^$havend|^$app/Contents/MacOS/SlyyHaven" >/dev/null'
wait_for "the copy inside the app still runs" '! pgrep -f "^$host/" >/dev/null'
codesign --verify --strict --deep "$app" || fail "the copy in Applications is damaged"
xattr -r "$app" | grep -q com.apple.quarantine && fail "the copy still counts as a download"
"$havend" install
open "$app"
wait_for "nothing watches for the last app" '[ -e "$watch" ]'
wait_for "Haven did not notice the app" 'grep -q ai.slyy.check "$data/apps_seen" 2>/dev/null'
osascript -e 'quit app id "ai.slyy.haven"' || pkill -x SlyyHaven || true

step "Haven stays while a Slyy app is there"
"$app/Contents/MacOS/SlyyHaven" --watch 1
expect "version with an app left" "$version" "$(running)"

step "the last Slyy app takes Haven along"
rm -rf "$host"
"$app/Contents/MacOS/SlyyHaven" --watch 1
[ ! -e "$app" ] && [ ! -e "$agent" ] && [ ! -e "$watch" ] && [ ! -e "$data" ] || fail "something of Haven stays"
launchctl print "$label" >/dev/null 2>&1 && fail "the agent is still loaded"
launchctl print "gui/$(id -u)/ai.slyy.haven.watch" >/dev/null 2>&1 && fail "the watch is still loaded"
in_keychain && fail "the device key stays in the keychain"
echo "lifecycle: all steps passed" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
