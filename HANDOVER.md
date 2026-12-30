# Slyy Haven for macOS: handover

State of 30 December 2026. Branch `ci/small-haven`; code at [`a866379`](https://github.com/mySlyy/slyy-haven/commit/a8663796a90c1ea493962d0ebbdea052f86dfd47). macOS development by the previous owner has stopped. This file is the entry point for the new macOS owner.

Facts are marked where it matters: **[Mac]** seen on a real macOS runner, **[Linux]** tested on Linux with stand-ins for macOS, **[estimate]** calculated, not measured.

## Contents

1. [Executive summary](#1-executive-summary)
2. [Development history](#2-development-history)
3. [Pull requests](#3-pull-requests)
4. [Architecture and repository](#4-architecture-and-repository)
5. [Haven Lite: current implementation](#5-haven-lite-current-implementation)
6. [Build, packaging and distribution](#6-build-packaging-and-distribution)
7. [Size and performance](#7-size-and-performance)
8. [Installer in the desktop apps](#8-installer-in-the-desktop-apps)
9. [Testing and known issues](#9-testing-and-known-issues)
10. [Server-side dependencies](#10-server-side-dependencies)
11. [Windows alignment](#11-windows-alignment)
12. [Remaining work and ownership](#12-remaining-work-and-ownership)
13. [What is not in this repository](#13-what-is-not-in-this-repository)

## 1. Executive summary

Haven is a small background program on the user's computer. Slyy apps such as Mailr ask it for AI answers over a local socket. Haven checks which app is asking, asks the user for permission once, and forwards the request over one authenticated connection to the user's own server, the DART. Apps never see the server's address or a credential.

There are two versions of the macOS app:

| | Haven 0.3.2 | Haven Lite (100 KB) |
| --- | --- | --- |
| Where | Pull requests [#16](https://github.com/mySlyy/slyy-haven/pull/16) to [#21](https://github.com/mySlyy/slyy-haven/pull/21) | This branch, no pull request |
| State | Works, CI green on macOS 15 | **Does not work on a Mac yet** |
| Download, signed | 245,562 bytes | 91,888 bytes |
| `havend`, signed | 248,880 bytes | 97,872 bytes |
| Needs | Decisions on hub ADRs 0016, 0017, 0018 | The fix below, a server change, decision on ADR 0019 |

**The blocker.** When launchd starts the installed, signed Haven Lite daemon, it refuses its own `havend call`. The same build started from a shell, before installation, accepts it. The app therefore shows "Haven could not start". See [9.3](#93-open-defect-the-daemon-refuses-its-own-program-under-launchd).

**Production readiness.** Neither version is ready for customers. 0.3.2 is a release candidate: it needs review, three decisions, a test on a real Mac against a real DART, and a published server that can pair. Haven Lite is an experiment.

**Do first**

1. Fix the launchd defect. Until then no other Haven Lite result on a Mac counts.
2. Get decisions on ADR 0018 and 0019, including the 56-bit pairing secret ([5.4](#54-pending-security-decisions)). They decide which of the two versions ships.
3. Get the pairing commands of slyyd published ([section 10](#10-server-side-dependencies)). Without them no Haven can pair with a published server.

## 2. Development history

| Step | Where | What changed, and why | Trade-off |
| --- | --- | --- | --- |
| Local broker | #1 to #6, from 28 Nov 2026 | `havend` identifies apps by code signature and keeps permissions per app. Contract types are generated from the hub | |
| Link to the server | #8 | RACP over TLS, pairing, chat forwarding | |
| No tray, macOS only | #7, #11, #13, #14 | The tray app was built and removed again (ADR 0009). Linux and Windows left the code (ADR 0011). `havend` ships alone, signed and notarized | Pairing and permissions only in the terminal |
| Signature check in a child process | #12 | The Security framework stays out of the memory of the daemon | One process start per new connection |
| **[v0.1.0](https://github.com/mySlyy/slyy-haven/releases/tag/v0.1.0)**, 6 Dec 2026 | `387e4cc` | First and only release: zip of 243,059 bytes, `havend` about 466 KB, no window | Cannot run agent tasks |
| App runs | #16 | `assist/run`, `assist/cancel`, `app_tools/call`: an app can use the agent in the DART and lend it tools | More memory in use |
| App with a window, 0.3.0 | #17 | Setup, pairing and permissions without a terminal, disk image | 564,743 bytes to download, a second program in the app |
| One-line pairing code | #18 | `slyy_...` in place of a JSON object | Still about 125 characters, to be pasted |
| Clear states | #19 | The window says what is wrong and what to do. CI tests the way from the disk image to an answer in Mailr | |
| Below 250 KB, 0.3.2 | #20 | Rust's standard library is compiled along for size without panic texts, signature without spare room, LZMA disk image | Compiler version is pinned and uses `RUSTC_BOOTSTRAP` |
| Direct IP address | #21 | A DART at an IP address is known by the fingerprint in the pairing code instead of a public authority. Host names still work | No authority can revoke a key. A new address needs new pairing |
| **Haven Lite** | this branch | New daemon and window: IP address only, server known by its key only, typed code of 32 or 36 characters | See below |

**Evaluation builds**, made for people to try, not for merging:

| Branch | Commit | Run | Result |
| --- | --- | --- | --- |
| [`evaluation/ip-connection`](https://github.com/mySlyy/slyy-haven/tree/evaluation/ip-connection) (0.3.1-ip.1) | `8e59df7` | [52482146765](https://github.com/mySlyy/slyy-haven/actions/runs/52482146765) | failed |
| [`evaluation/direct-ip-0.3.2`](https://github.com/mySlyy/slyy-haven/tree/evaluation/direct-ip-0.3.2) (0.3.2-ip.2) | `369ae37` | [52514916548](https://github.com/mySlyy/slyy-haven/actions/runs/52514916548) | passed |

**From 250 KB to 100 KB.** Trimming could not get there: Rust's standard library, two TLS trust paths, DNS, proxy handling and a SwiftUI window of 347 KB set the floor. The direction was to remove the DNS code and the certificate checks, to aim at 100 KB for the program and for the download, and to make pairing as simple as with Bluetooth. What changed and what it costs:

| Change | Reason | Cost |
| --- | --- | --- |
| No DNS, no proxy | Every user has their own DART with an address | Macs paired by host name pair again. No shared host names, no HTTPS proxies |
| Certificate checks replaced by a key comparison | The code already identifies the server by its key | Name, issuer, dates and purpose of a certificate are ignored. TLS itself stays |
| Typed code | Can be read out and typed | The one-time secret has 56 bits instead of 256 |
| `no_std` Rust, one thread | Size | More low-level code to maintain |
| Window in AppKit and Objective-C | SwiftUI window: 346,864 bytes. This one: 96,624 | Manual memory management |

## 3. Pull requests

### 3.1 Open: #16 to #21

All are stacked: each one targets the branch of the one before. All are open, unreviewed, mergeable, with the checks `portable`, `fuzz` and `macos` green on the head commit.

| PR | Branch → base | Head | CI | Contents | Depends on |
| --- | --- | --- | --- | --- | --- |
| [#16](https://github.com/mySlyy/slyy-haven/pull/16) Serve app runs: assist/run, assist/cancel and app tools | `release/0.2.0` → `main` | `7a89a91` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52488921948) | Agent runs for apps. Also fixes a crash that nightly fuzzing found (pairing time with multi-byte characters) | |
| [#17](https://github.com/mySlyy/slyy-haven/pull/17) Slyy Haven app: setup, pairing and permissions without a terminal | `feat/macos-app` → `release/0.2.0` | `ac4aaaf` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52488927696) | SwiftUI app, disk image, install and uninstall | #16, ADR 0017 |
| [#18](https://github.com/mySlyy/slyy-haven/pull/18) Accept a pairing code in one string | `feat/pairing-code` → `feat/macos-app` | `3db8c10` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52489033319) | Decoder for `slyy_...` codes | #17, ADR 0016 |
| [#19](https://github.com/mySlyy/slyy-haven/pull/19) Clearer states in the window, and a check of the whole way in CI | `feat/clearer-states` → `feat/pairing-code` | `fccbed5` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52514850490) | Window texts and states, `journey_check.py` | #18 |
| [#20](https://github.com/mySlyy/slyy-haven/pull/20) Download and havend below 250 KB each, less memory (draft) | `feat/250-kb` → `feat/clearer-states` | `c1f4582` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52514860468) | Size and memory work, CI limits | #19 |
| [#21](https://github.com/mySlyy/slyy-haven/pull/21) Proposal: trust a server at an IP address by its key (draft) | `feat/ip-trust` → `feat/250-kb` | `ce0a395` | [passed](https://github.com/mySlyy/slyy-haven/actions/runs/52605175617) | Direct IP connection next to host names | #20, ADR 0018 |

**Recommendations.** None of this has been carried out.

| PR | Recommendation | Why |
| --- | --- | --- |
| #16 | Merge first | Independent of all open decisions, and `main` still has the crash it fixes |
| #17, #18, #19 | Merge in this order after ADR 0017 and 0016 | They are the only app that works today. If Haven Lite replaces it, the texts, states, icon, packaging and checks stay in use, the SwiftUI code goes |
| #20 | Merge after #19 | Build flags, signing and disk image are the basis of Haven Lite too |
| #21 | Keep open until ADR 0018 and 0019 are decided | Merge if 0018 is accepted. Close if 0019 is accepted: Haven Lite replaces its trust code |
| this branch | Keep. Open a pull request on `feat/ip-trust` or its successor once the launchd defect is fixed | It contains all of #16 to #21, so it cannot be merged to `main` on its own without them |
| `evaluation/*` | Do not merge. Delete when nobody uses the builds any more | Merges of the pull requests plus version numbers |

Overlap: #18 (code format) and #21 (trust) are replaced by `crates/haven-lite` if ADR 0019 is accepted. #17 is replaced by [`window/`](window/) as far as SwiftUI is concerned.

With squash merges, retarget and rebase the next pull request after each merge. Otherwise it shows the merged commits again.

### 3.2 Merged: #1 to #15

`main` is at [`2a9f38f`](https://github.com/mySlyy/slyy-haven/commit/2a9f38fe385cf713dff781f58d5b906d6f65d899).

| PR | Contents |
| --- | --- |
| [#1](https://github.com/mySlyy/slyy-haven/pull/1), [#2](https://github.com/mySlyy/slyy-haven/pull/2) | Permissions per app and app identity; types generated from the contract |
| [#3](https://github.com/mySlyy/slyy-haven/pull/3), [#4](https://github.com/mySlyy/slyy-haven/pull/4) | Fixes from the [code review](docs/CRIE/2026-11-29.md) |
| [#5](https://github.com/mySlyy/slyy-haven/pull/5), [#6](https://github.com/mySlyy/slyy-haven/pull/6), [#13](https://github.com/mySlyy/slyy-haven/pull/13) | Decisions and documents |
| [#7](https://github.com/mySlyy/slyy-haven/pull/7), [#9](https://github.com/mySlyy/slyy-haven/pull/9), [#11](https://github.com/mySlyy/slyy-haven/pull/11) | Tray app, its new name, its removal together with signed releases of `havend` |
| [#8](https://github.com/mySlyy/slyy-haven/pull/8) | Link to slyyd, pairing, chat |
| [#10](https://github.com/mySlyy/slyy-haven/pull/10) | Debug build of `havend` for the CI of other apps |
| [#12](https://github.com/mySlyy/slyy-haven/pull/12) | Signature check in a child process |
| [#14](https://github.com/mySlyy/slyy-haven/pull/14) | macOS only, contracts pinned to hub `8c74030` |
| [#15](https://github.com/mySlyy/slyy-haven/pull/15) | MIT licence |

## 4. Architecture and repository

### 4.1 Components

```
 user's Mac                                             user's own server (DART)
┌───────────────────────────────────────────┐          ┌────────────────────────────────┐
│ Mailr, Writer, other Slyy apps            │          │ slyyd                          │
│   │ haven.v1.1, JSON lines                │          │  pairing, devices, budgets     │
│   ▼ Unix socket, checked signature        │          │  model gateway (provider keys) │
│ havend ── Keychain (device token)         │  RACP    │   │ stdio                      │
│   │  └─ grants.json, config.json          │  over    │   ▼                            │
│   └───────────────────────────────────────┼─ WSS ───►│ pi (agent loop, unmodified)    │
│ Slyy Haven.app: setup, code, permissions  │  + TLS   │   │                            │
└───────────────────────────────────────────┘          └───┼────────────────────────────┘
                                                           ▼ model providers
```

| Part | Responsibility | Repository |
| --- | --- | --- |
| `havend` | Identify apps, keep permissions, hold the device token, one link to the DART, forward chats and runs | this one |
| Slyy Haven.app | Install the launch agent, enter the code, decide requests, show the state, uninstall. Runs only while its window is open | this one |
| slyyd | Entry point of the DART: TLS, pairing, devices, sessions, provider keys, budgets | [mySlyy/slyyd](https://github.com/mySlyy/slyyd) |
| pi | Agent loop, unmodified upstream, started by slyyd | upstream |
| DART | The server of one user: slyyd and pi | [ADR 0012](https://github.com/mySlyy/.github/blob/main/docs/adr/0012_dart_is_slyyd_and_upstream_pi.md) |
| Mailr | Uses Haven for its assistant | [mySlyy/slyy-mailr](https://github.com/mySlyy/slyy-mailr), default branch `main-mac` |
| Writer | Has a seam for an assistant, does not use Haven yet | [mySlyy/Writer](https://github.com/mySlyy/Writer) |
| slyy-desktop | Should go through Haven (ADR 0003), not done | [mySlyy/slyy-desktop](https://github.com/mySlyy/slyy-desktop) |

### 4.2 Interfaces

| Interface | Form | Definition |
| --- | --- | --- |
| App to Haven | `haven.v1.1`: JSON-RPC, one message per line, on `~/Library/Group Containers/W5FXZ96W6V.ai.slyy/haven.sock` | [contracts/haven.v1.schema.json](contracts/haven.v1.schema.json) |
| Haven to DART | RACP: JSON-RPC over WebSocket, path `/v1/racp/ws`, subprotocol `pi-racp.v1.jsonrpc` | [contracts/racp.v1.schema.json](contracts/racp.v1.schema.json) |
| Window to Haven 0.3.2 | Runs the `havend` command line | [macos/](macos/) |
| Window to Haven Lite | `havend socket` and `havend call <method>` | [window/main.m](window/main.m) |

Both contracts are written in the hub, [mySlyy/.github](https://github.com/mySlyy/.github), and copied here. [contracts/hub_ref](contracts/hub_ref) names the hub commit. CI compares them. Change them in the hub first.

Methods served: `haven/initialize`, `grants/request|list|decide|revoke`, `link/pair|unpair|status`, `models/list`, `chat/stream|cancel`, `assist/run|cancel`, `config/get`. Haven sends `grants/decided`, `link/changed`, `chat/delta`, `assist/event` and `app_tools/call`. Not served by Haven Lite although in the contract: `config/set`, which the command line of 0.3.2 uses, and `assist/confirm`, which waits for slyyd.

### 4.3 Connection flow

```
app            havend                      user / window              DART
 │ connect ─────►│ same user? signature of Slyy?                       │
 │ grants/request►│── open the app ────────►│ Allow / Don't Allow      │
 │◄ grants/decided│◄── grants/decide ───────│                          │
 │               │── TCP, TLS handshake ───────────────────────────────►│
 │               │   stop at the server's certificate                   │
 │               │   compare its public key: wrong → close, no token   │
 │               │── finish handshake, upgrade with the token ─────────►│
 │ chat/stream ─►│── completion/stream ────────────────────────────────►│
 │◄ chat/delta ──│◄─ stream ───────────────────────────────────────────│
```

### 4.4 Permissions and lifecycle

- A caller must be the same user and be signed with Team ID `W5FXZ96W6V`. Its key in all files is `team:W5FXZ96W6V/<identifier>`. Only `ai.slyy.havend` counts as Haven itself and may decide, revoke, pair or unpair.
- The first request of an app opens the window. Permissions are per app and per model class, plus one for agent runs. A request lapses after an hour, a refusal holds for 24 hours, revoking takes effect at the next call.
- launchd owns the socket and starts `havend` from `~/Library/LaunchAgents/ai.slyy.havend.plist`. It restarts it after a crash.
- State: `~/Library/Application Support/Slyy Haven/` with `config.json` (server, key fingerprints), `grants.json` and `audit.jsonl`. Log: `~/Library/Logs/Slyy Haven/havend.log`. Token: Keychain, service `ai.slyy.haven`, account `device-token`.
- Uninstall (Haven Lite): `link/unpair`, `launchctl bootout`, remove agent, state and log, app to the Trash. See `uninstall:`, `unload:` and `remove:` in [window/main.m](window/main.m#L332). The DART keeps listing the Mac until someone removes it there.

### 4.5 Directories

| Path | Contents | Used by |
| --- | --- | --- |
| [crates/haven-lite](crates/haven-lite) | The small daemon | Lite |
| [window](window) | The small window, German and English | Lite |
| [crates/havend](crates/havend) | Daemon and command line of 0.3.2 | 0.3.2 |
| [crates/haven-core](crates/haven-core) | Portable parts: contract types, JSON, HTTP, WebSocket, RACP, hashes | 0.3.2, tests of Lite |
| [macos](macos) | SwiftUI app: `HavenSetup` (logic) and `SlyyHaven` (views) | 0.3.2 |
| [packaging/macos](packaging/macos) | Entitlements, Info.plist, layout of the disk image | both |
| [scripts](scripts) | Build, notarize, sizes, checks on a Mac | both; `small_*` is Lite |
| [contracts](contracts) | Vendored contracts | both |
| [fuzz](fuzz) | Fuzz targets for `haven-core` | 0.3.2 |
| [docs/spec.md](docs/spec.md) | Requirements and decisions for Haven | describes 0.3.2, **not** Lite |
| [docs/release.md](docs/release.md) | Release steps for 0.3.2, what a DART needs | 0.3.2 |
| [docs/user_guide.md](docs/user_guide.md), [German](docs/user_guide.de.md) | For users | 0.3.2 |

Files of the small daemon, all in `crates/haven-lite/src`:

| File | Lines | What |
| --- | --- | --- |
| [main.rs](crates/haven-lite/src/main.rs) | 95 | Commands `serve`, `socket`, `call`, `verify-peer` |
| [server.rs](crates/haven-lite/src/server.rs) | 833 | The poll loop, app connections, methods |
| [link.rs](crates/haven-lite/src/link.rs) | 920 | Link to the DART, pairing, chats, reconnection |
| [conn.rs](crates/haven-lite/src/conn.rs) | 519 | TCP, TLS steps, WebSocket, comparison of the key |
| [code.rs](crates/haven-lite/src/code.rs) | 249 | The typed pairing code |
| [runs.rs](crates/haven-lite/src/runs.rs) | 602 | Agent runs and the tools of apps |
| [peer.rs](crates/haven-lite/src/peer.rs) | 141 | Who is calling. **The open defect shows here** |
| [state.rs](crates/haven-lite/src/state.rs) | 333 | Permissions, pairing, audit file |
| [macos.rs](crates/haven-lite/src/macos.rs) | 400 | SecureTransport, Keychain, Security framework |
| [keychain.rs](crates/haven-lite/src/keychain.rs) | 77 | Keychain calls on a short thread |
| [sys.rs](crates/haven-lite/src/sys.rs), [os.rs](crates/haven-lite/src/os.rs), [text.rs](crates/haven-lite/src/text.rs), [json.rs](crates/haven-lite/src/json.rs) | 959 | System calls, platform switch, strings, JSON |

### 4.6 Architecture decisions

| ADR | Subject | Status |
| --- | --- | --- |
| [0003](https://github.com/mySlyy/.github/blob/main/docs/adr/0003_all_clients_through_haven.md) | All clients go through Haven | accepted |
| [0005](https://github.com/mySlyy/.github/blob/main/docs/adr/0005_haven_slyyd_link.md) | Link between Haven and slyyd, trusted certificate plus pin | accepted |
| [0008](https://github.com/mySlyy/.github/blob/main/docs/adr/0008_app_assist_on_pi_host.md) | Agent runs for apps | accepted |
| [0009](https://github.com/mySlyy/.github/blob/main/docs/adr/0009_haven_without_tray.md) | No tray app | accepted; 0017 amends it |
| [0011](https://github.com/mySlyy/.github/blob/main/docs/adr/0011_macos_only_v1.md) | v1 is macOS only | accepted; affects the Windows work |
| [0012](https://github.com/mySlyy/.github/blob/main/docs/adr/0012_dart_is_slyyd_and_upstream_pi.md), [0013](https://github.com/mySlyy/.github/blob/main/docs/adr/0013_slyyd_size_budget.md) | What a DART runs; size of slyyd | accepted |
| 0016 | One short pairing code (`slyy_...`) | proposed, [hub #22](https://github.com/mySlyy/.github/pull/22), draft |
| 0017 | Haven gets a window | proposed, [hub #24](https://github.com/mySlyy/.github/pull/24), draft |
| 0018 | A DART at an IP address is trusted by its key | proposed, [hub #23](https://github.com/mySlyy/.github/pull/23), draft |
| 0019 | Typed code, only the key counts. Amends 0005, 0016, 0018 | proposed, **not published** |
| 0020 | Every desktop app brings Haven along | proposed, **not published** |

Haven Lite implements 0019 and therefore departs from the accepted ADR 0005.

## 5. Haven Lite: current implementation

| | |
| --- | --- |
| Repository | [mySlyy/slyy-haven](https://github.com/mySlyy/slyy-haven) |
| Branch | [`ci/small-haven`](https://github.com/mySlyy/slyy-haven/tree/ci/small-haven) |
| Based on | `ce0a395`, head of #21 |
| Last code commit | `a866379` |
| Changes against #21 | [compare](https://github.com/mySlyy/slyy-haven/compare/feat/ip-trust...ci/small-haven) |

Commits, oldest first: `366296b` daemon, `c9ea817` `havend socket`, `ebf1a61` window, `9042f2f` and `f6d5e78` uninstall and re-pairing texts, `18a357b` CI job, `02a5b04` JSON limit, `08536d8` CI with Mailr's client code, `a024279` Applications folder, `9922a5b` memory measurement, `9a5ef26` CI check of the signed daemon, `a866379` macOS's error code in the log.

### 5.1 Connection, TLS and certificates

- Address: IPv4 or IPv6 literal with optional port. A name is refused; there is no resolver, no proxy and no SNI. The typed code itself holds IPv4 only.
- TLS stays. The implementation is Apple's SecureTransport, at most TLS 1.2, deprecated by Apple. 0.3.2 uses the same.
- The handshake stops when the server has sent its certificate. Haven takes the public key out of it and compares its SHA-256 (over the SubjectPublicKeyInfo) with what it knows. If it is wrong, or is not a P-256 key, the connection closes before a token or any request is sent. If it is right, the handshake goes on and proves that the server holds the private key. Only then does Haven send a token.
- Not looked at: name, issuer, expiry date, purpose of the certificate.
- A release build cannot open a connection without TLS. The switch for tests, `HAVEN_TEST_PLAIN`, exists in debug builds only.

### 5.2 Pairing code

`slyyd pair --typed` makes the code, [`code.rs`](crates/haven-lite/src/code.rs) reads it. Crockford's base 32: no I, L, O, U; typed O counts as 0, I and L as 1; case, spaces and hyphens do not matter.

| Bits | Content |
| --- | --- |
| 4 | Version: 4 = port 443 (32 characters), 5 = a port follows (36 characters) |
| 32 | IPv4 address |
| 16 | Port, version 5 only |
| 56 | One-time secret |
| 60 | Tag: first 60 bits of HMAC-SHA256, key = secret, text = `slyy pairing 1 <host[:port]> ` followed by the 32 bytes of SHA-256 of the server's public key |
| 8 or 12 | Check: first bits of SHA-256 over the bits before, padded with zeros. Finds typing errors before anything is sent |

1. Haven checks the code and connects to the address.
2. It calculates the tag with the key the server shows. If it differs, it stops (`hint: KEY`). The server has seen the start of a TLS handshake and nothing else.
3. It sends the pairing token `ppt1.<secret in hex>`. slyyd accepts it once, for at most 10 minutes.
4. slyyd answers with a device token, `pdt1.` with 256 random bits. Haven stores it in the Keychain and the full 256-bit fingerprint of the key in `config.json`.

Test material: [known-code.txt](crates/haven-lite/tests/known-code.txt), a maker in Rust ([tests/common/code.rs](crates/haven-lite/tests/common/code.rs)) and one in Python (`typed_code` in [small_mac_check.py](scripts/small_mac_check.py)).

### 5.3 After pairing

| Subject | Behaviour |
| --- | --- |
| Reconnection | By itself, after 0.5 to 30 seconds. Ping every 25 seconds. Requests time out after 15 seconds |
| Revocation at the server | slyyd closes with code 4401. Haven stops trying; the window says the Mac is no longer connected and asks for a new code |
| Certificate renewed with the same key | No effect |
| Key rotation | `config.json` has room for a next key (`spki_next`), and Haven accepts it if it is there, for example from a 0.3.2 pairing. **The typed code carries no next key**, so a Mac paired that way has to pair again when the server's key changes |
| Lost server key | Every device pairs again |
| Recovery on the Mac | A new code repairs a lost or changed connection. Permissions stay. It does not help if Haven is turned off in Login Items, or if `config.json` or `grants.json` is damaged: then the daemon stops on purpose and the window shows "Haven could not start" |
| Keychain | Same entry as 0.3.2, readable by programs with the entitlement in [havend.entitlements](packaging/macos/havend.entitlements) |
| Apps that send too much | Limits for message size, JSON depth and values, waiting output, number of apps and runs |

**Compatibility**

| With | Result |
| --- | --- |
| Apps using haven.v1.1 | Unchanged, same socket |
| Mac with 0.3.2 paired by IP address and fingerprint | Goes on without a new code. Designed so; the check for it on a Mac fails because of the open defect |
| Mac paired by host name | Pair again. The window says why |
| Mac paired by IP address without a fingerprint | Pair again. The window says only that it cannot confirm the server, which is misleading |
| Back to 0.3.2 | Pairing and permissions stay on the Mac. **0.3.2 also checks the certificate's address, dates and purpose**, so by its code it refuses a server with the certificate from `dart-key.sh`, which names no address. The way back works only with a certificate as in [docs/release.md](docs/release.md#ip-address-proposed-hub-adr-0018). Not shown on a Mac |
| Old codes (JSON, `slyy_...`) | Not accepted |
| Servers without `slyyd pair --typed` | Cannot pair with Haven Lite |

### 5.4 Pending security decisions

**These are not approved. Haven Lite must not become the default before the security and the architecture owner have agreed.**

| Decision | 0.3.2 | Haven Lite |
| --- | --- | --- |
| **Strength of the one-time pairing secret** | 256 bits | **56 bits** |
| Check of the server while pairing | 256-bit fingerprint | 60-bit tag; 256 bits after pairing |
| What makes a server the right one | Trusted certificate plus pin, or the key at an IP address (#21) | Its key alone |

What 56 bits mean: the secret works once and lives for at most 10 minutes. slyyd allows 10 wrong attempts per minute and address and at most 32 open codes. Guessing over the network is not practical under these limits, but they are what the safety rests on, so a server without them would be unsafe. A server in between cannot use the tag for guessing, because Haven sends it nothing. 20 more bits cost 4 more characters.

Unchanged: whoever sees the code first can use it, so it must reach the user over a channel they trust.

## 6. Build, packaging and distribution

### 6.1 From a clean checkout

Haven Lite. Needs a Mac with Apple silicon, Xcode command line tools and `rustup`. The script installs Rust 1.99.0 itself. The minimum system is macOS 13.

```sh
git clone -b ci/small-haven https://github.com/mySlyy/slyy-haven && cd slyy-haven
cargo clippy -p haven-lite --all-targets -- -D warnings
env -u HAVEN_TEAM_ID cargo test -p haven-lite      # macOS, or Linux with OpenSSL 3; also needs python3 and openssl
python3 scripts/check_window_strings.py
HAVEN_TEAM_ID=W5FXZ96W6V scripts/small-macos.sh dist   # makes "dist/Slyy Haven.app"
```

`HAVEN_TEAM_ID` is compiled in. With it, the daemon accepts only programs signed by that team, so an unsigned build with it refuses everything. Without it, the daemon goes by the path of the program; use that for local work only.

Haven 0.3.2:

```sh
HAVEN_TEAM_ID=W5FXZ96W6V scripts/build-macos.sh
scripts/bundle-macos.sh <havend> <SlyyHaven> <output folder>
```

[build-macos.sh](scripts/build-macos.sh) uses `RUSTC_BOOTSTRAP=1` on a pinned stable compiler to build the standard library along. Raise the version on purpose and look at the size.

### 6.2 Signing, notarization, disk image

The commands are in [small.yml](.github/workflows/small.yml) (Lite) and [ci.yml](.github/workflows/ci.yml) (0.3.2). In short, for Lite:

1. `codesign --force --options runtime --timestamp --signature-size 9216 --pagesize 16384`, first `havend` with `--identifier ai.slyy.havend` and the entitlements, then the app.
2. [scripts/notarize.sh](scripts/notarize.sh) on the app. It submits, waits and staples.
3. [scripts/dmg-macos.sh](scripts/dmg-macos.sh), sign the image, notarize it.

`--signature-size` leaves no spare room. If signing fails after a change of the certificate, raise it.

### 6.3 Workflows

| Workflow | Runs on | Does |
| --- | --- | --- |
| [ci.yml](.github/workflows/ci.yml) | Pull requests, pushes to `main`, by hand, nightly at 03:17 UTC (fuzzing) | 0.3.2: contracts, tests, fuzzing, signed app and disk image, lifecycle, window and journey checks |
| [small.yml](.github/workflows/small.yml) | Every push to `ci/small-haven` | Haven Lite: everything in one macOS job. A new push cancels a run in progress |

A commit message with `[skip ci]` starts no run. Use it for documentation on this branch.

Names of the repository settings. The values are only in the settings of the repository.

| Kind | Names |
| --- | --- |
| Secrets | `APPLE_CERT_P12_BASE64`, `APPLE_CERT_PASSWORD`, `APPLE_NOTARY_KEY_P8_BASE64`, `APPLE_NOTARY_KEY_ID`, `APPLE_NOTARY_ISSUER_ID` |
| Variables | `APPLE_TEAM_ID`; `SLYY_MACOS_RUNNER` (optional, a different runner for `ci.yml`) |

### 6.4 Builds to download

| Build | Run | Artifact | Until |
| --- | --- | --- | --- |
| Haven Lite, signed and notarized, **does not work** | [52784693151](https://github.com/mySlyy/slyy-haven/actions/runs/52784693151) | `small-haven` | 30 Mar 2027 |
| 0.3.2 with direct IP (#21) | [52605175617](https://github.com/mySlyy/slyy-haven/actions/runs/52605175617) | `slyy-haven-mac-apple-silicon` | 29 Mar 2027 |
| 0.3.2 without direct IP (#20) | [52514860468](https://github.com/mySlyy/slyy-haven/actions/runs/52514860468) | `slyy-haven-mac-apple-silicon` | 29 Mar 2027 |
| 0.1.0 | [release](https://github.com/mySlyy/slyy-haven/releases/tag/v0.1.0) | zip with `havend` | stays |

`small.yml` downloads the 0.3.2 app from run 52605175617 for its upgrade check (`OLD_RUN`). That stops working on 29 March 2027; point it to a newer run before.

There is no update function. A new version is a new disk image, or comes with an app once [section 8](#8-installer-in-the-desktop-apps) is done.

## 7. Size and performance

All sizes in bytes. 1 KB of memory = 1,024 bytes.

| Signed and notarized [Mac] | 0.3.0 | 0.3.2 (#21) | Haven Lite |
| --- | --- | --- | --- |
| Download (disk image) | 564,743 | 245,562 | **91,888** |
| `havend` | 510,960 | 248,880 | **97,872** |
| Window program | | 346,864 (in #20) | 96,624 |
| Installed app, all files | 1,016,847 | 629,599 | 216,508 |
| Memory of `havend`, idle | 1,713 KB | 1,377 KB | **not measured** |
| Memory, 5 apps connected | 2,161 KB | 1,553 KB | **not measured** |

Memory cannot go below 250 KB on macOS: a program that does nothing but sleep takes 913 KB on the same runner. That was measured with a memory zone that Haven's launch agent turns off, so the number is not directly comparable with the table.

| Target | Achieved? |
| --- | --- |
| Download below 250 KB | Yes, 0.3.2 |
| Program (`havend`) below 250 KB | Yes, 0.3.2 |
| Program below 100 KB | By size yes (97,872). The build does not work under launchd yet |
| Download below 100 KB | By size yes (91,888), same reservation |
| Installed app below 100 KB | **No** (216,508). It was not confirmed whether the target includes the window |
| DNS code removed | Yes in Haven Lite |
| Certificate code removed | Yes in Haven Lite, replaced by the comparison of the key. TLS stays |
| Pairing as simple as Bluetooth | Partly: one typed code of 32 or 36 characters, no number comparison |

[Linux], simulated model: 150 chats left the memory of the daemon at 1,140 KB; pairing 21 to 74 ms; reconnection 0.7 to 0.8 s. These say nothing about a Mac.

**Room left.** Program files on Apple silicon grow in steps of 16,384 bytes. The code segment of `havend` is full except for about 1,600 bytes [estimate, from a cross build]. One byte more moves the program to about 115,000 bytes [estimate]. The fix for the open defect has to fit in there. The job's step "Size" shows the segments and fails above 99,999.

**What made it small:** no standard library, one thread, one poll loop, TLS, hashes and Keychain from the system, constants moved into a page that exists anyway, signature without spare room, one checksum per 16 KB page, no debugger tables, LZMA disk image.

## 8. Installer in the desktop apps

Goal: a user installs Mailr or Writer and gets Haven with it, once per Mac, always the newest version. This is separate work. **All of it is on local branches that are not on GitHub.** [Section 13](#13-what-is-not-in-this-repository) says how to get it.

| Repository | Branch | Head | Based on | Contents |
| --- | --- | --- | --- | --- |
| slyy-haven | `feat/shared-installer` | `325a5cf` | `c1f4582` (#20) | `crates/haven-installer`, `docs/desktop_apps.md`, scripts, CI steps |
| slyy-mailr | `feat/bring-haven` | `ea4c00d` | `e84505f` (`main-mac`, 1.15.7) | Starts the installer, then connects (`App/Sources/AppModel.swift`); download step in `build.yml` |
| Writer | `feat/bring-haven` | `5003a9d` | `889e623` (`main`, 0.1.8) | Starts the installer (`App/Sources/SlyyWriterApp.swift`); download step in `build.yml` |
| hub | `adr/shared-haven-installer` | `71b3cef` | `39b5770` | ADR 0020 |

```
Slyy Mailr.app / Slyy Writer.app                         sandboxed
└─ Contents/XPCServices/SlyyHavenInstaller.xpc           not sandboxed, takes no input
   └─ Resources/Slyy Haven.tar.xz                        signed, notarized
        ↓ lock, compare versions, check signature, swap, start, wait for an answer
/Applications/Slyy Haven.app                             one copy for all apps
```

| Subject | Behaviour |
| --- | --- |
| Version | Newest wins, never a downgrade. The same version is left alone |
| Damaged, unsigned or foreign copy | Replaced |
| Several copies | The newest valid one is used |
| No rights for `/Applications` | `~/Applications` |
| Interruption | Every step leaves a usable state. One installer at a time (file lock), at most two minutes |
| Rollback | The old app is kept until the new one answers, at most 20 seconds. If not, it comes back and that version is tried again after 24 hours |
| Permissions | Pairing, permissions, settings and Keychain are not touched |
| Turned off in Login Items | Stays off |
| Removing an app | Haven stays |
| Uninstalling Haven | Only from Haven. The next app start installs it again, not paired |

**Tested** [Linux]: `cargo test -p haven-installer` passes. `scripts/installer_test.py` passes 40 of 40 situations with the real installer and stand-ins for signatures, `launchctl` and Haven. WriterKit's tests pass. Of 356 tests of SlyyMailKit 25 were skipped and **3 failed; the cause was not established**, so check them on a Mac against `main-mac`.

**Not tested**: anything on a Mac. `scripts/installer_check.py` (two sandboxed apps, real signatures, launchd) has never run. slyy-desktop has nothing yet. Writer brings Haven but does not use it.

To reproduce, on the branch: `cargo test -p haven-installer`, then `cargo build -p haven-installer && python3 scripts/installer_test.py target/debug/SlyyHavenInstaller`.

**To finish**

1. Push the four branches. Pushing starts no CI in slyy-haven: open a pull request or start `ci.yml` by hand. `installer_check.py` is part of it.
2. Decide ADR 0020 and whether uninstalling Haven should count for all apps.
3. Publish a Haven release with `slyy-haven-installer-<version>.zip`.
4. Set `HAVEN_VERSION` and `HAVEN_SHA256` in `build.yml` of Mailr and Writer. Both are empty now, which builds the apps without Haven.
5. Check once by hand on a real Mac that updating Haven from Mailr raises no question (App Management).
6. For Haven Lite: give it a version above 0.3.2, tell users paired by host name before, adapt `INSTALLER_LIMIT`, and release no larger Haven with a higher version later.

Added to each app: about 360,000 bytes installed and 270,000 to download with 0.3.2, about 135,000 to download with Haven Lite [estimate].

## 9. Testing and known issues

### 9.1 Runs of this branch

No run was in progress at handover. [All runs of the branch](https://github.com/mySlyy/slyy-haven/actions?query=branch%3Aci%2Fsmall-haven).

| Run | Commit | Result |
| --- | --- | --- |
| [52774021854](https://github.com/mySlyy/slyy-haven/actions/runs/52774021854) | `02a5b04` | cancelled by the next push |
| [52774248313](https://github.com/mySlyy/slyy-haven/actions/runs/52774248313) | `08536d8` | failed: deprecated AppKit call, fixed in `a024279` |
| [52776554089](https://github.com/mySlyy/slyy-haven/actions/runs/52776554089) | `a024279` | cancelled by the next push |
| [52776653393](https://github.com/mySlyy/slyy-haven/actions/runs/52776653393) | `9922a5b` | failed: first full run, the open defect |
| [52782798792](https://github.com/mySlyy/slyy-haven/actions/runs/52782798792) | `9a5ef26` | cancelled after its first finding: works from a shell |
| [**52784693151**](https://github.com/mySlyy/slyy-haven/actions/runs/52784693151) | `a866379` | **failed: latest, details below** |

### 9.2 State of the tests

Haven Lite, on macOS 15 (GitHub's runner), run 52784693151:

| Step [Mac] | Result |
| --- | --- |
| clippy, window texts | passed |
| `cargo test -p haven-lite`: 31 tests, real SecureTransport, unsigned build | passed |
| Build, signature, notarization of app and image, Gatekeeper | passed |
| Sizes | passed |
| Signed daemon answers its own program, started from a shell | passed, 3 of 3 |
| The same, started by launchd | **failed**, 3 of 3 |
| The same with the app from the notarized image | **failed** |
| Upgrade from 0.3.2, crash, rollback, removal, pairing, uninstall ([small_mac_check.py](scripts/small_mac_check.py)) | **failed at the upgrade**: "Haven could not start". 0.3.2 before it installed and paired. The rest did not run |
| In use with Mailr's client code ([small_journey_check.py](scripts/small_journey_check.py)) | **failed at the start** for the same reason. The rest did not run |

Haven Lite on Linux, with stand-ins for Keychain, launchd and signatures and with OpenSSL for TLS:

| Check [Linux] | Result |
| --- | --- |
| Tests | 31 of 31 |
| Mailr's client code, real slyyd, real pi, **simulated** model and mailbox | 28 of 28 steps, twice |
| The window under GNUstep, driven by mouse and keyboard ([window/tests](window/tests)) | all steps. Shows behaviour, not appearance |

Haven 0.3.2, run [52605175617](https://github.com/mySlyy/slyy-haven/actions/runs/52605175617) [Mac]: unit tests, lifecycle (install, upgrade, rollback, uninstall), window and journey checks passed. The server and the model in these checks are stand-ins ([stand_in_slyyd.py](scripts/stand_in_slyyd.py)).

**Never tested**

- Haven Lite on a Mac beyond the table above, and on macOS 13, 14 or a person's own Mac
- Haven Lite against a real DART
- VoiceOver with the new window
- Sleep and wake, change of network on a real Mac, several users on one Mac
- The installer on a Mac

### 9.3 Open defect: the daemon refuses its own program under launchd

**What happens.** The signed daemon in `/Applications`, started by launchd, refuses its own signed `havend call` every time and logs `refused a program that Slyy did not sign`. The window depends on that call, so it shows "Haven could not start". The same build started from a shell, from the build folder or the disk image, accepts its own `havend call`. Two things differ between these cases, the place and the way of starting. Whether other signed apps are refused is not known; Mailr's client code never got that far.

**Reproduce.** Needs a build with `HAVEN_TEAM_ID`, signed by that team, on a Mac. [small_self_check.sh](scripts/small_self_check.sh) does it both ways and prints the diagnosis. It refuses to run outside CI, because it installs the app in `/Applications` and removes it. By hand:

```sh
"/Applications/Slyy Haven.app/Contents/MacOS/havend" call link/status < /dev/null   # with the launch agent loaded
tail ~/Library/Logs/Slyy\ Haven/havend.log
```

**How the check works.** `identify` in [peer.rs](crates/haven-lite/src/peer.rs#L62) compares the user, reads the audit token of the caller, and starts `havend verify-peer <token>` with a pipe for the answer. The child asks the Security framework and prints the identifier, or macOS's error code since `a866379`. `Check::result` ([peer.rs](crates/haven-lite/src/peer.rs#L90)) reads it.

**Evidence from run 52784693151**

| Observation | Meaning |
| --- | --- |
| No line `signature check: <code>` in the log | The child gave no error code. macOS did not reject a signature there |
| [signature_status.c](scripts/signature_status.c), asked about the daemon under launchd, gets 0 from all calls and the identifier `ai.slyy.havend` | The daemon's own signature is fine, and so is its token as a client sees it. The token the daemon reads for its callers was not measured |
| `havend verify-peer <token>` by hand prints the identifier, exit code 0 | The child works when a shell starts it |
| `codesign --verify --strict` accepts the program | |
| The refusals come at once | Not the 5 second limit |
| The system log shows no signature check by a child for the three refused calls | The child probably did not run or ended early |
| Right after that, when `signature_status` connects to the same daemon, a new `havend` process appears in the system log and does a signature check | Probably the daemon's child for this connection. The log names no parent. If so, starting a child works under launchd, and the question is what is different about the calls before. The result of this check was not logged |

So the refusal seems to come from `identify` before macOS judges anything, or from a child that ends without output.

**Ruled out:** notarization and the disk image (it fails before both); page size of the signature and entitlements (same as 0.3.2).

**Unlikely:** the Security calls (the order differs from [0.3.2](crates/havend/src/peer.rs), but `signature_status` uses the same order as Haven Lite and succeeds); wrong code from the compiler and the logic itself (checked by hand in the disassembly and in a Linux build with a Team ID and a stand-in for signatures; neither is in CI).

**Not ruled out:** the place of installation. Every failure ran from `/Applications`, every success from another folder. `havend serve` from `/Applications` in a shell was never tried.

**Tried:** `9a5ef26` added the check to CI, `a866379` logs macOS's code. Both are diagnosis. **There is no fix yet.**

**Next step.** Separate place and way of starting: run the installed file from a shell. Then make the refusal say why. `identify` turns four different failures into the same refusal: wrong user, no audit token, no pipe, no child. Log which one it was, with `errno` or the result of `posix_spawn`, and the exit status of a child without output. Known differences to 0.3.2, which works under launchd:

- [`sys::spawn`](crates/haven-lite/src/sys.rs#L225) also opens descriptor 0 and opens `/dev/null` for reading and writing
- it does so in the order 0, 1, 2. If the pipe itself had a number from 0 to 2, because the daemon has one of them closed, `/dev/null` would overwrite it before the child starts. Not checked, and the process seen in the system log speaks against it
- the path of the program comes from `proc_pidpath` instead of `current_exe` with resolved links

Keep the rule that everything except a clear yes is a refusal. Do not work around the check.

### 9.4 Other known issues

| Issue | Reproduce | State |
| --- | --- | --- |
| Nightly fuzzing on `main` fails now and then ([example](https://github.com/mySlyy/slyy-haven/actions/runs/52733274527)) | `cargo fuzz` on the targets in [fuzz](fuzz) | #16 fixes one finding, a crash in the pairing time. Whether every nightly failure has this cause was not checked |
| `haven uninstall` of 0.1.0 leaves the socket file behind | see the release notes | harmless |
| 0.3.2 without #21 refuses a server that signed its own certificate | pair with an IP address | intended, ADR 0005 |

### 9.5 Before a production release

- [ ] The launchd defect is fixed and has a check that fails without the fix
- [ ] `small.yml` is green in every step, on the commit that ships
- [ ] ADRs decided: 0017 for the window; 0016 and 0018, or 0019
- [ ] The 56-bit secret is approved, or the code is longer
- [ ] slyyd with the pairing commands is released and runs in a DART
- [ ] A person tested on their own Mac against a real DART: first install, Gatekeeper, local network question, pairing, permission, answer, sleep, restart of Mac and server, revocation, uninstall
- [ ] Upgrade from 0.3.2 with a pairing, and back
- [ ] macOS 13 tested, or the minimum raised
- [ ] VoiceOver and keyboard
- [ ] A version above all builds that left CI
- [ ] [docs/spec.md](docs/spec.md), [docs/release.md](docs/release.md) and the user guides describe what ships
- [ ] The steps in [docs/release.md](docs/release.md#checklist)

## 10. Server-side dependencies

slyyd is in [mySlyy/slyyd](https://github.com/mySlyy/slyyd). Its published `main` (`51d7a80`) relays connections, refuses to serve TLS and knows no pairing. **No Haven with pairing works against it.** Everything newer is local: 50 commits, the newest is `66b3633`.

| Need | Commits | Haven 0.3.2 | Haven Lite |
| --- | --- | --- | --- |
| Devices, RACP server, model gateway | `efc6459` to `e4e0283` | yes | yes |
| Agent runs with pi | `59f4c92`, `cf7b5bc` to `a353fb0` | for runs | for runs |
| TLS | `8deb9fc` | yes | yes |
| Codes with lifetime, `slyyd pair` without a restart | `acce831`, `e81acc5`, `4ab8cfe` | useful: `slyyd --pair` prints a JSON code at start | yes |
| One-line code `slyy_...` | `03cfb57` | useful (#18): the JSON code works too | no |
| `slyyd devices`: list and remove | `aad0686` | useful | useful |
| `slyyd pair --typed`, `scripts/dart-key.sh` | `66b3633` | no | **yes** |

On a server that has all of it:

```sh
sudo -u slyyd scripts/dart-key.sh /var/lib/slyyd       # once: own P-256 key and certificate
slyyd --listen 0.0.0.0:8443 --data-dir /var/lib/slyyd \
  --tls-cert /var/lib/slyyd/tls.crt --tls-key /var/lib/slyyd/tls.key --public-host 203.0.113.7 \
  --model-url http://127.0.0.1:<port>/v1 --model-fast <model>   # provider key: SLYYD_MODEL_KEY
sudo slyyd pair --data-dir /var/lib/slyyd --typed      # one code, 10 minutes
sudo slyyd devices --data-dir /var/lib/slyyd           # list; --remove <id> revokes
```

`203.0.113.7` is an example address. Agent runs need more flags, see `slyyd --help`. Without `--typed`, `slyyd pair` prints the `slyy_...` code that 0.3.2 takes. 0.3.2 needs a different certificate than the one from `dart-key.sh`: with the server's address in it, see [docs/release.md](docs/release.md#ip-address-proposed-hub-adr-0018). Back up `tls.key`: a new key means pairing every device again.

**How to get the changes without the unrelated work.** The 50 commits also contain provider and budget work that has nothing to do with Haven. They were not published.

- For work on the Mac no slyyd is needed. The stand-in server in [scripts](scripts) accepts typed codes and is what CI uses.
- The change for typed codes is one commit, 395 added lines in 9 files. It is preserved as a patch on its own and applies on `aad0686`. Without the commits before, it does not build.
- To write it again on another base, [5.2](#52-pairing-code), the maker and the known code in the tests are enough. The server also has to enforce: one use, at most 10 minutes, 10 wrong attempts per minute and address, at most 32 open codes, a P-256 key.
- The previous owner has no write access to slyyd. Its maintainer has to take the commits, best as separate pull requests: server and TLS, pairing commands, devices, typed code.

Tests of slyyd with all commits: 200 of 200 [Linux].

## 11. Windows alignment

The macOS owner owns this repository's `havend`, `haven-lite`, `window`, `macos`, packaging and `small.yml`. The Windows owner owns the Windows daemon, transport, window and installer. Haven Lite for Windows has not been started. Earlier Windows experiments (named pipe, TLS) exist locally, are based on `main` and are not part of this handover.

| Shared | Where | Rule |
| --- | --- | --- |
| Contracts `haven.v1.1` and RACP | hub, [contracts](contracts) | Change in the hub, for both |
| Pairing code | [code.rs](crates/haven-lite/src/code.rs), [known-code.txt](crates/haven-lite/tests/known-code.txt) | Same format and same test on both |
| Trust: only the server's key counts | [conn.rs](crates/haven-lite/src/conn.rs) | Same rule and same order: compare first, then send |
| Limits, timeouts, permission rules | [link.rs](crates/haven-lite/src/link.rs), [runs.rs](crates/haven-lite/src/runs.rs), [state.rs](crates/haven-lite/src/state.rs) | Same behaviour |
| Texts and states of the window | [de.lproj](window/de.lproj/Localizable.strings), [main.m](window/main.m) | Same words, native look |
| Update rules | `version.rs` and the situations of `installer_test.py` in the installer branch | Same rules |

| Code | On Windows |
| --- | --- |
| `code.rs`, `json.rs`, `text.rs`, `runs.rs`, most of `state.rs`, the protocol part of `link.rs` and `conn.rs` | Reusable after separating file and socket calls |
| `os.rs` | The place for a Windows part, as `macos.rs` and the Linux stand-in show |
| `macos.rs`, `keychain.rs`, `sys.rs`, `peer.rs`, the poll loop in `server.rs`, `window/` | New: Schannel, Credential Manager or DPAPI, named pipe, Authenticode, Win32 |

The user should see the same on both systems: open the app, type one code, allow an app once, connected again by itself after that.

**To decide together:** ADR 0011 says v1 is macOS only; the length of the pairing secret; whether `haven-lite` becomes a shared crate and who reviews changes to it; one version number for both or not; which app signature Windows accepts.

## 12. Remaining work and ownership

| # | Task | Owner | Start at |
| --- | --- | --- | --- |
| 1 | Fix the launchd defect | macOS | [peer.rs](crates/haven-lite/src/peer.rs#L62), [sys.rs](crates/haven-lite/src/sys.rs#L225), [9.3](#93-open-defect-the-daemon-refuses-its-own-program-under-launchd) |
| 2 | Decide ADR 0018 and 0019, with the 56-bit secret | architecture and security | [5.4](#54-pending-security-decisions) |
| 3 | Merge #16; decide 0016 and 0017, then #17 to #20 | repository maintainer | [section 3](#3-pull-requests) |
| 4 | Publish the slyyd commits | slyyd maintainer | [section 10](#10-server-side-dependencies) |
| 5 | All steps of `small.yml` green, measure memory | macOS | [small_mac_check.py](scripts/small_mac_check.py) |
| 6 | Test on a person's Mac with a real DART | macOS | [9.5](#95-before-a-production-release) |
| 7 | Push the installer branches and run them on a Mac | macOS, with the owners of Mailr and Writer | [section 8](#8-installer-in-the-desktop-apps) |
| 8 | Bring spec, release guide and user guides up to Haven Lite, if it ships | macOS | [docs](docs) |
| 9 | Remove `crates/havend` and `macos/`, if Haven Lite ships | macOS | after a release that users have |
| 10 | Haven for Windows | Windows | [section 11](#11-windows-alignment) |

**Customer-ready or not**

| Part | State |
| --- | --- |
| `havend` 0.1.0 | Released, terminal only, no agent runs |
| Haven 0.3.2, #16 to #20 | Release candidate. Works in CI, not tested with a real DART by users, not approved |
| Direct IP, #21 | Proposal. Works in CI, trust change not approved |
| Haven Lite | Experiment. Does not work under launchd |
| Installer in apps | Experiment. Never ran on a Mac |
| `slyyd pair --typed` | Prototype, local |

**Technical debt and limits**

- SecureTransport is deprecated and ends at TLS 1.2. The way out is Network.framework; its size has not been measured here.
- Two daemons and two windows in one repository until one is chosen.
- `RUSTC_BOOTSTRAP` and a pinned compiler; 1,600 bytes of room.
- [window/main.m](window/main.m) manages memory by hand.
- `conn.rs` and `json.rs` of Haven Lite are new parsers of network data and have no fuzz targets. The existing ones cover `haven-core`.
- The signature path with a Team ID has no automated test: CI runs the tests without one.
- `audit.jsonl` only grows; nothing rotates it.
- Apple silicon only.

**Security.** The device token only leaves the Keychain after the server's key has been checked. Codes and tokens are not logged. Apps are identified by signature, not by name. Nobody but the user can revoke a stolen server key: it needs a new key and new pairing. A separate review of Haven Lite found no serious defect; an external review has not taken place.

**Architecture decisions still needed:** ADR 0016 to 0020; how a sleeping DART is woken without a host name; whether each DART gets its own address or a port on a shared one; what "100 KB" includes.

## 13. What is not in this repository

These exist only on the previous owner's computer. Each is preserved as a git bundle and as a patch, with checksums, and has to be handed over as files or be pushed.

| File | Contents | Needs in the clone |
| --- | --- | --- |
| `haven-installer.bundle` | slyy-haven `feat/shared-installer`, 4 commits | `c1f4582`, on GitHub |
| `mailr-bring-haven.bundle` | slyy-mailr `feat/bring-haven`, 2 commits | `e84505f`, on GitHub |
| `writer-bring-haven.bundle` | Writer `feat/bring-haven`, 2 commits | `889e623`, on GitHub |
| `adr-0018-0019-trust.bundle` | hub `proposal/short-trust`: ADR 0018 (also in hub #23) and 0019 | `39b5770`, on GitHub |
| `adr-0020-installer.bundle` | hub `adr/shared-haven-installer`: ADR 0020 | `39b5770`, on GitHub |
| `slyyd-typed-pairing-only.patch` | The typed code alone, on `aad0686` | the commits before it |
| `slyyd-short-pairing-with-stack.bundle` | All 50 commits of slyyd. **Contains unrelated unpublished work**; give it only to the maintainer of slyyd | `51d7a80`, on GitHub |

To use a bundle in a clone of its repository:

```sh
git bundle verify haven-installer.bundle
git fetch haven-installer.bundle feat/shared-installer:feat/shared-installer
```

All results marked [Linux], among them those in sections 7 and 8, come from runs on that computer and have no public log. The tests of the daemon can be repeated from this branch. The run with a real slyyd needs the server commits.
