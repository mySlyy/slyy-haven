#!/usr/bin/env bash
# Set up Haven and connect it with its window, as a user does: open the app,
# click Set Up Haven, paste a pairing code, press Return. The server is
# scripts/stand_in_slyyd.py. Every step is also a picture.
#
# It installs Haven for the current user, so it runs only on GitHub's
# throwaway runners and refuses where a Haven is already installed. The
# program that runs it needs the Accessibility permission.
# usage: scripts/window_check.sh "<Slyy Haven.app>" <output folder>
set -euo pipefail
[ "${RUNNER_ENVIRONMENT:-}" = "github-hosted" ] || { echo "only on a GitHub-hosted runner"; exit 2; }
app="/Applications/Slyy Haven.app"
havend="$app/Contents/MacOS/havend"
[ ! -e "$HOME/Library/LaunchAgents/ai.slyy.havend.plist" ] && [ ! -e "$app" ] || { echo "Haven is already installed here"; exit 2; }
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$2"
pictures="$(cd "$2" && pwd)"

fail() { screencapture -x "$pictures/failed.png" || true; echo "::error::window: $*"; exit 1; }
# window.applescript <verb> <text>: "see" waits for a text, "click" presses a button.
window() { osascript "$here/window.applescript" "$@" || fail "cannot $1 '$2'"; }
picture() { sleep 1; screencapture -x "$pictures/$1.png"; }

port=8766
slyyd="$(mktemp -d)"
touch "$slyyd/log"
python3 "$here/stand_in_slyyd.py" "$port" "$slyyd" & server=$!
# The app comes later; what is not there yet is not an error.
trap 'kill "$server" 2>/dev/null || true; pbcopy </dev/null
	pkill -x SlyyHaven || true
	"$app/Contents/MacOS/havend" uninstall >/dev/null 2>&1 || true; rm -rf "$app"' EXIT
for _ in $(seq 60); do grep -q ready "$slyyd/log" && break; sleep 0.5; done
paired() { grep -c '^paired$' "$slyyd/log" || true; }

ditto "$1" "$app"
open "$app"
window see "Welcome to Slyy Haven"
picture 1-welcome
window click "Set Up Haven"
window see "Connect to your Slyy server"
picture 2-connect

printf 'not a code' | pbcopy
window paste "Pairing code"
window see "This is not a complete pairing code"
[ "$(paired)" = 0 ] || fail "paired without a code"
picture 3-not-a-code

printf '%s' '{"slyy":1,"url":"ws://127.0.0.1:'$port'/v1/racp/ws","token":"ppt1.for-the-window-check","exp":"2099-01-01T00:00:00.000Z"}' | pbcopy
window paste "Pairing code"
window see "Check that this is your server"
picture 4-check-the-server
window press return
window see "No apps yet"
[ "$(paired)" = 1 ] || fail "expected one pairing, got $(paired)"
picture 5-connected

osascript -e 'quit app id "ai.slyy.haven"'
"$havend" unpair
"$havend" uninstall
echo "window: set up and connected by hand" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
