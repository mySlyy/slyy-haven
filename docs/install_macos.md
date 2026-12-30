# havend without the app (macOS)

For administrators and developers. Users install the app: [user guide](user_guide.md), [Anleitung](user_guide.de.md).

`havend`, signed by Slyy (Developer ID, Team `W5FXZ96W6V`) and notarized by Apple, is the whole of Haven: daemon, CLI and installer. The app carries the same file and is only its window. Here it runs as a per-user launch agent and you talk to it with its CLI. Installing the app later takes over from this install and keeps its state.

Needs macOS 13+, Apple silicon (arm64 build only for now).

## 1. Get it

From the [releases](https://github.com/mySlyy/slyy-haven/releases); candidates are marked as pre-release (`v0.2.0-rc.1`).

```sh
tag=v0.2.0-rc.1
gh release download "$tag" -R mySlyy/slyy-haven -p 'havend-*-macos-arm64.zip*'
shasum -a 256 -c havend-*-macos-arm64.zip.sha256
ditto -x -k havend-*-macos-arm64.zip .      # -> ./havend
```

A build that is not released: the CI artifact of the latest green `main` run.

```sh
id=$(gh run list -R mySlyy/slyy-haven -w ci -b main -s success -L 1 --json databaseId -q '.[0].databaseId')
gh run download "$id" -R mySlyy/slyy-haven -n havend-macos-arm64
ditto -x -k havend-macos-arm64.zip .      # -> ./havend
```

## 2. Check it is ours

```sh
codesign --verify --strict ./havend && codesign -dv --verbose=2 ./havend 2>&1 | grep -E 'Identifier|TeamIdentifier|Authority=Developer'
```

Expect `Identifier=ai.slyy.havend`, `TeamIdentifier=W5FXZ96W6V`, `Authority=Developer ID Application: Ashant Chalasani (W5FXZ96W6V)`. Anything else: do not install. The binary cannot be stapled (bare binaries can't); macOS checks the notarization online on first run.

## 3. Install and start

```sh
./havend install
```

- copies itself to `~/Library/Application Support/Slyy Haven/bin/havend` (0700)
- writes `~/Library/LaunchAgents/ai.slyy.havend.plist` (0600): starts at login, restarts after a crash
- loads the agent now and waits until the socket answers (well under a second)
- socket `~/Library/Group Containers/W5FXZ96W6V.ai.slyy/haven.sock` (0600, shared with Slyy apps via the app group); launchd creates and holds it, so apps can connect even while `havend` restarts after a crash (launchd waits at most 10 s between restarts)
- log `~/Library/Logs/Slyy Haven/havend.log`

No admin rights, nothing outside your home folder. Running `install` again with a newer `havend` replaces the binary and restarts the agent (that is the update path).

Shortcut for the rest of this page (add to `~/.zshrc`):

```sh
alias haven="$HOME/Library/Application Support/Slyy Haven/bin/havend"
```

## 4. Activate

Before you start: the Mac must reach the DART's address. For a DART with a hostname, macOS must trust its certificate. Proposed (hub ADR 0018): for a DART with an IP address, the fingerprint in the pairing code takes the place of that trust, and macOS still checks the address and dates of the certificate. Haven has no switch to skip these checks.

```sh
haven status                        # "running; …"
pbpaste | haven pair -              # the copied pairing code; not in the shell history
haven doctor                        # pairing, link state, token present (never its value)
```

`haven doctor` ends with `link: connected`. The pairing code works once, for at most 10 minutes. `sudo slyyd pair --data-dir <dir>` on the server prints one; both its forms work here, `slyy_…` and the JSON object.

## 5. Approve apps

Without the app there is no consent window: an app (Mailr, …) that asks for access waits as a pending request. The log shows `consent needed: <name> (<app key>) asks …; request r1`.

```sh
haven grants list                   # pending requests + apps with access
haven grants approve r1             # or: haven grants deny r1 (24 h cooldown)
haven grants revoke 'team:W5FXZ96W6V/ai.slyy.mailr'
```

An app that asks for `agent` (Mailr's assistant) wants to start runs in your DART: while a run lasts, the agent can read what the app offers it, for Mailr the open mail and a search in the mailbox. It cannot send mail; a reply or an appointment is a proposal you accept in the app. Revoking the grant ends its runs at once.

Trust the app key, not the name: `team:<TeamID>/<bundle id>` is a verified signature; the name is the app's own claim. A release `havend` admits only apps signed by the Slyy Team ID, so unsigned apps never get as far as a request.

## 6. Uninstall

```sh
haven unpair                        # optional: deletes the device token from the Keychain (local only;
                                    #   revoke the device at Slyyd/DART as well)
haven uninstall                     # unloads the agent, removes plist and binary
```

State (`~/Library/Application Support/Slyy Haven`: grants, pairing; no secrets), the socket folder and the log stay. Delete them by hand for a full removal.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| `haven status`: not running | `launchctl print gui/$(id -u)/ai.slyy.havend` (state, last exit code); the log |
| `install` says "does not answer" | the log; `launchctl print gui/$(id -u)/ai.slyy.havend` (`last exit code`) |
| CLI says the socket belongs to another user | `HAVEN_SOCKET` set in your shell points elsewhere; unset it (launchd itself shows as uid 0 and is accepted) |
| `haven pair` fails with a TLS error | the address in the code and the way there (VPN). Hostname: macOS must trust the certificate, so Safari must open `https://<hostname>/` without a certificate warning. IP address with a fingerprint in the code: the certificate must be valid today and issued for this address; a warning in Safari is expected |
| `link: connecting` for more than half a minute | the DART is off or not reachable; Haven keeps trying, at least every 30 s |
| `link: repair_needed` | the DART's key is not one of the two in the pairing. Ask whoever runs the DART; if the change was planned, pair again |
| `link: revoked` | this device was removed at the DART; pair again |
| Mailr's assistant says access was denied, but `haven grants list` shows its grant | the DART does not list Mailr's app key for agents |
| An app sees "Haven not installed" | the app's Team ID / app group must match `W5FXZ96W6V.ai.slyy` |

## Security notes

- Download only over HTTPS from GitHub (`gh` does); step 2 is the check that you got Slyy's build and not a tampered one (man-in-the-middle on the download is the main risk; the signature check defeats it).
- The socket is reachable only by your user (0600, same-uid check). With the Team ID, only Slyy-signed apps are admitted; only `havend` itself (signature `ai.slyy.havend`) may decide grants, change config or pair.
- No secrets on disk: the only one, the Slyyd device token, sits in your login Keychain.
