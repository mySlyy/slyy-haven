#!/usr/bin/env bash
# Take a signed Slyy Haven through its life on a real macOS login session:
# upgrade from an older havend, crash, login, repair, rollback, uninstall.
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

step "older Haven, with a setting to keep"
"$2" install
old="$("$2" version)"
"$2" config slyyd 127.0.0.1:9
expect "older program" "$data/bin/havend" "$(program)"

step "upgrade: the app takes over"
ditto "$1" "$app"
"$havend" install
expect "version after the upgrade" "$version" "$(running)"
expect "program after the upgrade" "$havend" "$(program)"
expect "command line link" "$havend" "$(readlink "$data/bin/havend")"
grep -q '127.0.0.1:9' "$data/config.json" || fail "the upgrade lost the settings"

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

step "crash: launchd brings it back"
before="$(pid)"; [ -n "$before" ] || fail "no process"
kill -9 "$before"
expect "version after a crash" "$version" "$(running)"
[ "$(pid)" != "$before" ] || fail "the process did not change"

step "log out and in: the agent starts by itself"
launchctl bootout "$label"
for _ in $(seq 20); do launchctl print "$label" >/dev/null 2>&1 || break; sleep 0.5; done
launchctl bootstrap "gui/$(id -u)" "$agent"
sleep 2
[ -n "$(pid)" ] || fail "not started at login"

step "damaged installation: setting up again repairs it"
launchctl bootout "$label"
echo broken > "$agent"
"$havend" status >/dev/null 2>&1 && fail "answers without an agent"
"$havend" install
expect "version after the repair" "$version" "$(running)"

step "rollback to the older Haven and forward again"
"$2" install
expect "program after the rollback" "$data/bin/havend" "$(program)"
expect "older version answers" "$old" "$("$data/bin/havend" version)"
codesign --verify --strict --deep "$app" || fail "the rollback changed the app"
"$havend" install
expect "version after going forward" "$version" "$(running)"

step "uninstall"
"$havend" unpair
"$havend" uninstall
[ ! -e "$agent" ] && [ ! -e "$data/bin" ] || fail "files stay behind"
launchctl print "$label" >/dev/null 2>&1 && fail "the agent is still loaded"
pgrep -x havend && fail "havend still runs"
rm -rf "$app" "$data" "$HOME/Library/Logs/Slyy Haven"
echo "lifecycle: all steps passed" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
