# Haven comes with every Slyy app (macOS)

Every Slyy desktop app brings Slyy Haven along. When the app starts, it installs Haven if it is missing and updates it if it is older. All apps share the one Haven. The user sees no question and no window.

Status: works in the tests listed [below](#tests), most of which run on Linux with stand-ins. **It has not run on a Mac yet.**

## How it works

```
Slyy Mailr.app, Slyy Writer.app, …            sandboxed
└─ Contents/XPCServices/SlyyHavenInstaller.xpc   not sandboxed, signed by Haven's CI
   ├─ MacOS/SlyyHavenInstaller
   └─ Resources/Slyy Haven.tar.xz                Haven's app, notarized and stapled
        ↓ lock, compare, check the signature, swap, start, check that it answers
/Applications/Slyy Haven.app                     the one shared copy
```

A sandboxed app cannot install anything. A service in its bundle has a sandbox of its own, or none, as here. The app can only tell it to run. It takes no path, version or other input, so an app that was taken over cannot make it install anything but the Haven that came with it.

Nothing of it stays in memory: the service ends after its answer. It needs no network and no administrator.

| What it finds | What it does |
| --- | --- |
| No Haven | Installs it in `/Applications`, or in `~/Applications` if this user may not write there |
| An older one | Replaces it where it is |
| The same version or a newer one | Leaves it alone. Starts it if it does not run |
| A copy that is damaged, incomplete or not signed by Slyy | Replaces it |
| Several copies | Uses the newest valid one |
| `havend` without the app (`docs/install_macos.md`) | Newer or the same: leaves it alone. Older: installs the app, and the old path becomes a link to its `havend` |
| An older one that this user may not replace | Uses it as it is |
| Haven turned off in Login Items | Leaves it off |

Pairing, permissions, settings and the Keychain entry are not in the app, and the installer does not touch them.

## Add it to an app

1. Put `SlyyHavenInstaller.xpc` from a release of this repository into `Contents/XPCServices` before the app is signed. Do not sign it again. `build.yml` in Mailr and Writer has the step; it needs the version and the SHA-256 of the zip.
2. Send it one empty message when the app starts:

   ```swift
   let installer = xpc_connection_create("ai.slyy.haven.installer", nil)
   xpc_connection_set_event_handler(installer) { @Sendable _ in }
   xpc_connection_resume(installer)
   xpc_connection_send_message_with_reply(installer, xpc_dictionary_create(nil, nil, 0), nil) { @Sendable _ in
       // Haven can be used now
   }
   ```

The handler is called in every case, also if the service is missing. An app that uses Haven waits for it before it connects; others need not wait. The answer has `state`: `ready`, `older` (an older Haven runs and could not be replaced), `off` (turned off in Login Items) or `failed`. The apps do not show it. For support: `log show --last 1h --predicate 'process == "SlyyHavenInstaller"'`.

An app without a sandbox can run the program instead: `SlyyHavenInstaller install` prints the state.

## Versions

- The version in `Cargo.toml` is the version of everything: `havend`, app and installer. The installer refuses a Haven of any other version.
- Order: `0.3.2-rc.1` < `0.3.2` < `0.3.10`.
- **Every build for users needs a higher version than all before.** A build with the same number replaces nothing.
- An app that brings an old Haven does no harm: the newer one stays.
- An app cannot choose the version, so a newer Haven has to work with older apps: `haven.v1` must stay compatible.

### The 100 KB Haven (`haven-lite`)

It can take the place of the current one: same app, agent, socket, settings and Keychain entry. Its agent is the same as the one this installer writes. Before it goes to users:

1. **Its version must be higher than 0.3.2.** It is 0.3.2 as well now, and no installer replaces a Haven of the same version.
2. No larger Haven may follow with a higher version, unless it accepts the same pairings. Otherwise the apps bring that one back.
3. A Mac paired by host name has to be paired again after the change. The apps make the change without asking, so users need to hear of it before.
4. `scripts/installer-macos.sh` takes its app as it is. Adapt `INSTALLER_LIMIT`.

## Interruption and rollback

Each step leaves the Mac in a state from which the next start of any Slyy app goes on. A file lock lets one installer work at a time; the others wait and find the work done. After two minutes an installer gives up, whatever it waits for, so an app always gets its answer.

The new Haven is unpacked next to the old one and checked. Then both change places in one step (`renamex_np`). The old one stays in the hidden folder `.Slyy Haven.<user id>` until the new one answers on the socket with its version. If it does not within 20 seconds, the old one comes back, and this version is tried again after 24 hours. `installer.lock` in `~/Library/Application Support/Slyy Haven` notes that.

If the old one does not start either, it stays in place and the state is `failed`.

**To take back a release that starts but is bad**, publish the old code under a higher version and update the apps with it. An older Haven installed by hand stays only until the next Slyy app starts.

## Signatures

Before a Haven is used or put in place, all of these must hold (`signed_version` in `os/macos.rs`): Apple's Developer ID chain, Slyy's Team ID, the identifier `ai.slyy.haven`, every file as signed, all architectures, nested code. A build without a Team ID installs nothing.

macOS lets an app change another one only if both come from the same team ([App Management](https://developer.apple.com/videos/play/wwdc2022/10096/)). Haven and the installer have the same Team ID, so there should be no question.

## Removing

Removing an app does not touch Haven. Only **Uninstall Slyy Haven…** in Haven removes it. If other Slyy apps are still there, the next one that starts installs it again, without pairing and permissions. Who wants to keep Haven from running turns it off in System Settings, Login Items; the installer respects that. Whether an uninstall should count as a no for all apps is open.

## Sizes

| | Bytes |
| --- | --- |
| `SlyyHavenInstaller`, without signature | 123,264 |
| Haven 0.3.2 (630,665 signed), packed | 222,564 (as zip: 285,309) |
| Added to an app, with signature | about 360,000 installed, 270,000 in the download (estimate) |
| The same with the 100 KB Haven | about 135,000 in the download (estimate) |

CI measures the signed service; the gate is `INSTALLER_LIMIT`.

If Haven is up to date, a start costs one signature check and one question on the socket.

## Tests

| | Where | Result |
| --- | --- | --- |
| `cargo test -p haven-installer` | Linux and macOS | passes on Linux |
| `scripts/installer_test.py`: 40 situations, among them interruption at every step, many apps at once, no rights, damaged or unsigned copies, rollback | Linux. The installer is real. Signatures, `launchctl` and Haven are stand-ins | 40 of 40 |
| `scripts/installer_check.py`: two sandboxed apps, real signatures, launchd and folders | GitHub's Mac, in `ci.yml` | **never run** |

## Not known or not covered

- Everything that only a Mac can show: the XPC service from a sandboxed app, the signature check, launchd, sizes with signature.
- App Management on the Mac of a real user. GitHub's Macs may allow more. Check once by hand: install an old Haven, start a new Mailr, see that no question appears.
- Several users on one Mac: Haven in `/Applications` can be updated by the user who installed it. The others keep using it, also if it is older than what their app brings.
- An update restarts Haven. An answer that is being written ends with an error; the apps connect again by themselves.
- Apple silicon only, like Haven.

## The same on Windows

Nothing here runs on Windows. The rules and the tests carry over, the means do not:

| Rule | macOS | Windows |
| --- | --- | --- |
| Newest version wins, never downgrade | `version.rs`, `Mac::ensure` | the same code |
| One installer at a time | `flock` | a named mutex for this user, `Local\` |
| Shared place, no administrator | `/Applications`, `~/Applications` | `%LOCALAPPDATA%\Programs\Slyy Haven` |
| Only what Slyy signed | Developer ID and Team ID | `WinVerifyTrust` and the certificate's publisher |
| Replace in one step, keep the old one | `renamex_np` | A running program can be renamed but not replaced. Stop Haven, rename the old folder, rename the new one into place. The two steps need a check at the next start |
| Start at login and on demand | launchd owns the socket | a task or `Run` entry at login; apps start Haven if its pipe is missing |
| Haven runs in the right version | `haven/initialize` on the socket | the same on the pipe |
| Respect "turned off" | `SMAppService` | the entry under `StartupApproved` |
| The apps' sandbox | XPC service | none, so the app runs `SlyyHavenInstaller install` |

`scripts/installer_test.py` describes the situations. Its names are a list of what the Windows installer has to pass.
