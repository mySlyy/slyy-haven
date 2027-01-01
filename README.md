# Slyy Haven

One small local service on the user's devices: the only conduit from Slyy apps
(Desktop, Mailr, Shot) to the user's DART, where Slyyd holds the keys, calls models,
runs agents and fetches data. Apps talk to Haven over a local socket (`haven.v1`,
JSON-RPC 2.0). Haven decides which app may do what. Its only secret is its own
device token for Slyyd, kept in the macOS Keychain. macOS only (hub ADR 0011).

Spec, build plan and reviews: [`docs/spec.md`](docs/spec.md), [`docs/build-plan.md`](docs/build-plan.md), [`docs/CRIE/`](docs/CRIE/). Cross-repo decisions: the hub ([mySlyy/.github](https://github.com/mySlyy/.github)) `docs/adr/` and `docs/decisions_open.md`.

## Architecture

Apps (Slyy Desktop, Mailr, Shot) talk only to Haven over the local socket. Haven talks only to
Slyyd, the Rust service in the user's DART. Slyyd holds provider keys, makes model calls, runs
agents (upstream `pi`, which it drives; hub ADR 0012) and fetches data. Haven holds **one
secret**: its own RACP device token (`pdt1.`), in the macOS Keychain. No API keys, no passwords. Mailr keeps its own mail credentials; Slyyd its own MCP auth.
This supersedes the earlier "no keystore" rule: hub ADR 0005 (P2) amends ground rule 11 to "Haven's
only secret is its own device credential".

## Status: phase 3 (Slyyd link) in progress

| Done | Not yet |
| --- | --- |
| JSON codec, JSON-RPC 2.0, HTTP/1.1 head + request writer — dependency-free, fuzzed | `assist/confirm` (haven.v1.1 writes), agent pass-through (phase 4) |
| RACP link to Slyyd (phase 3, see below): pairing, keystore, SPKI pins, `chat/stream` → `completion/stream` | Self-update |
| Socket server, thread per connection, socket mode 0600, same-uid check | Usage view |
| App identity: audit token → code signature vs Slyy Team ID | |
| Per-app grants (classes, agent access), consent requests, deny cooldown, revoke; persisted as JSON (0600) | Secure Enclave device key for Slyyd sign-in |
| `chat/stream` / `chat/cancel` forwarded to Slyyd over RACP; grants checked first | |
| `assist/run` / `assist/cancel` and `app_tools/call` (haven.v1.1): app runs in the DART, see [App runs](#app-runs) | |
| Wire types generated from the hub contract (`haven-core/src/proto.rs`, B1); CI checks pin and output | |
| OS TLS (SecureTransport), HTTPS proxy; `doctor` shows pairing and link state (no secrets) | |
| One signed, notarized `havend` that installs itself as a per-user launch agent (`haven install`, [`docs/install_macos.md`](docs/install_macos.md)) | |
| Slyy Haven app for macOS: setup, pairing, consent, connection state, uninstall ([The app](#the-app-macos)) | |

## haven.v1 methods

| Method | Who | Notes |
| --- | --- | --- |
| `haven/initialize` | any | protocol check; returns caller's app key and grants |
| `models/list` | any | classes and whether this app may use them; `slyyd_configured` = paired (or dev override set) |
| `grants/request` | any | `{classes?, agent?}` → `granted` / `pending` + `request_id`; `GRANT_DENIED` with `data.retry_after` during 24 h after a denial; result arrives as `grants/decided` notification |
| `grants/list` | any / Haven | own grant; Haven's CLI sees all apps and pending requests |
| `grants/decide`, `grants/revoke`, `config/get`, `config/set`, `link/pair`, `link/unpair` | Haven only | Release builds: verified signature `ai.slyy.havend` (the CLI); development builds (no Team ID): the daemon's own executable, which any process of the same user can start (decision P24) |
| `chat/stream` | granted apps | `class` defaults to `smart`; forwarded as RACP `completion/stream` (hub spec 001); result `{stream_id}`, then `chat/delta` notifications to this connection, ending in one with `finish`. `vision` / `embed` answer `PROVIDER_ERROR` (`data.hint` `CAPABILITY_UNAVAILABLE`) until RACP has them |
| `chat/cancel` | granted apps | `{stream_id}` → `{cancelled}`; forwarded as `completion/cancel`; only the connection that started the stream can cancel it. Closing the connection cancels its open streams |
| `link/status` | any | `{state, url, device_id, spki_pinned, racp}`; never the token |
| `assist/run`, `assist/cancel`; `app_tools/call` (Haven → app) | granted apps (`agent`) | haven.v1.1 (hub ADR 0008), see [App runs](#app-runs). `assist` is in `capabilities` while the link is up to a Slyyd that serves it; otherwise `-32601` |
| `assist/confirm` | granted apps (`agent`) | Not served yet (`-32601`): needs data-source writes in Slyyd (slyyd W1-W3) |

Error codes: `-32001` PROTOCOL_MISMATCH, `-32002` NOT_INITIALIZED, `-32003` GRANT_DENIED,
`-32004` FORBIDDEN, `-32006` PROVIDER_ERROR, `-32007` SLYYD_UNAVAILABLE (`data.configured`),
`-32008` PAIRING_REJECTED, `-32005` BUDGET_EXCEEDED (Slyyd's token budget for this device is used up;
not retriable). Bad params: `-32602`, message names the field.

## Phase 3: link to Slyyd (hub ADR 0005, spec 001)

- **Pairing.** `haven pair -` reads the code from standard input (CLI → `link/pair`). The code is the gateway QR payload
  `{"slyy":1,"url","token":"ppt1.…","exp","spki","spki_next"}` (`exp` ISO 8601; pins are base64
  SHA-256 of the server's SubjectPublicKeyInfo, standard or URL-safe alphabet), or a bare `ppt1.`
  code plus the URL. The URL must be `wss://<host>/v1/racp/ws` (plain `ws://` only to loopback, for
  tests and development). Haven checks `exp`, connects with the pairing token, calls
  `connection/initialize` and `connection/pair` (label "Slyy Haven"; the roles come from the code,
  Haven requires `controller` and never asks for the `terminal` scope, ADR 0007), keeps the
  returned `pdt1.` token in the OS keystore (service `ai.slyy.haven`, account `device-token`) and
  the URL, pins and device id in `config.json` (no secret, written atomically). `haven unpair`
  deletes both. A pairing wins over the developer override `config/set slyyd`
  (`config/get` reports the endpoint in effect); the override alone gives no token, so apps get
  `SLYYD_UNAVAILABLE` with `configured:true`.
- **Trust.** TLS from the OS (WebPKI: trust store + hostname), then, before the token is sent,
  SHA-256 of the leaf certificate's SPKI must equal `spki` or `spki_next` (SecureTransport peer trust →
  `SecCertificateCopyKey`, SPKI rebuilt for EC P-256/P-384 and RSA). No match: no token is sent, state `repair_needed`, no retries until
  paired again; never a WebPKI-only fallback. A code without pins (today's desktop QR) pairs with
  WebPKI only and `link/status` says `spki_pinned:false`.
- **Trust at an IP address** (proposed, hub ADR 0018; IPv4 only). With a pin in the code, the pin takes the place
  of the public authorities: the handshake stops at the server's certificate, its key must match a pin, and the OS
  then checks address, dates and purpose with that one certificate as the only anchor. Without a pin the rule above
  applies. `scripts/ip_trust_check.py` runs this in macOS CI against TLS servers on the same Mac. Reasons,
  trade-offs and open points: [docs/spec.md](docs/spec.md#connection-to-the-dart).
- **Link.** One I/O thread owns the WebSocket (RFC 6455 client in `haven-core/src/ws.rs`, bearer
  in the `Authorization` header only, subprotocol `pi-racp.v1.jsonrpc`, masked frames, 4 MiB
  message cap). Apps never touch it: requests are queued and the thread is woken through a pipe;
  no lock is held during socket I/O. `connection/initialize` + `notifications/initialized` after
  connect, `connection/ping` every 25 s (WebSocket pings answered), reconnect with backoff 1 s → 30 s, half of each wait random.
  An app that asks for something while the link is down shortens the wait to a second. Every
  initialized app gets `link/changed` when `link/status` would answer something new.
  Close 4401 or HTTP 401 on the upgrade (token revoked) → state `revoked`, no retries until paired
  again. In-flight calls fail with `SLYYD_UNAVAILABLE` on disconnect; open streams end with a
  `chat/delta` `finish:"error"`.
- **Mapping.** `chat/stream` → `completion/stream` with `context.requestId` / `idempotencyKey`
  unique per request (random per-process prefix + counter), `app` = the caller's app key,
  `max_tokens` → `maxTokens`; `completion/delta` → `chat/delta` (`streamId` → Haven's own
  `stream_id`). RACP errors: `INVALID_ARGUMENT`, `PAYLOAD_TOO_LARGE`, `IDEMPOTENCY_CONFLICT` →
  `-32602`; `UNAUTHORIZED`, `FORBIDDEN`, `METHOD_NOT_FOUND`, `PROTOCOL_MISMATCH`,
  `AGENT_UNAVAILABLE` → `SLYYD_UNAVAILABLE`; others (`CAPABILITY_UNAVAILABLE`: no model for the class,
  `RATE_LIMITED`, …) → `PROVIDER_ERROR`. `data.hint` carries the RACP code and `(retriable)`.
- <a id="app-runs"></a>**App runs** (`runs.rs`, mapping in `haven-core/src/assist.rs`; hub specs 002, 003).
  `assist/run` → `session/create` (ephemeral, one per run) → `tools/advertise` → `turn/start`;
  `run_id` is the turn's id. `session/event` → `assist/event`; `tool/execute` → `app_tools/call`,
  only for tools the app listed in that run. `FORBIDDEN` → `GRANT_DENIED` (this app may not run
  this agent). Closing the app's connection or revoking its grant cancels its runs. An app
  has at most 3 runs open (`PROVIDER_ERROR`, hint `RATE_LIMITED (retriable)`), so that it cannot
  take every slot of the DART. Haven keeps no prompt, answer or tool result.
- **States** (`link/status`, `haven doctor`): `unpaired`, `paired` (not tried yet), `connecting`,
  `connected`, `revoked`, `repair_needed`.
- **Tests.** `crates/havend/tests/link.rs` runs havend against a mock RACP-WS server
  (plain ws on 127.0.0.1). Pin matching and SPKI rebuilding are unit-tested in `haven-core/src/link.rs`;
  an end-to-end pin test against a real TLS server needs a trust anchor the system store accepts and
  returns with the Network.framework port (P13). Debug builds only:
  `HAVEN_TEST_KEYSTORE_DIR` keeps the token in a file instead of the keystore.

## Contract (B1)

The source of haven.v1 is the hub ([mySlyy/.github](https://github.com/mySlyy/.github) `contracts/haven/v1`).

- `contracts/haven.v1.schema.json`, `contracts/racp.v1.schema.json`: vendored byte for byte; `contracts/hub_ref`: hub commit they came from.
- `crates/haven-core/src/proto.rs` (haven.v1) and `racp.rs` (RACP v1): generated, never edited (`#[rustfmt::skip]`). Decode params and build results with them.
- Change: hub PR first, then copy the schema, set `hub_ref`, and regenerate:
  `python3 <hub>/scripts/gen_contracts.py gen --schema contracts/haven.v1.schema.json --lang rust-haven --out crates/haven-core/src/proto.rs --label contracts/haven/v1/haven.schema.json`
  `python3 <hub>/scripts/gen_contracts.py gen --schema contracts/racp.v1.schema.json --lang rust-haven --out crates/haven-core/src/racp.rs --label contracts/racp/v1/racp.schema.json`
- CI (`Contract check`, one step per contract) fails if a schema does not hash to the hub pin or the generated file differs from the generator output.

## Consumer CI: debug havend (hub spec 003)

Consumers (Mailr, ...) test their client against a real `havend`. The release build admits only signed Slyy apps, so the macOS job also publishes a **debug** build: artifact `havend-debug-macos-arm64` (every CI run; consumers take the latest green `main` run). Debug only: admits unsigned peers, honours `HAVEN_TEST_KEYSTORE_DIR`. Never ship it.

- Download: `gh run download <run-id> -R mySlyy/slyy-haven -n havend-debug-macos-arm64`; latest green main: `gh run list -R mySlyy/slyy-haven -w ci -b main -s success -L 1 --json databaseId -q '.[0].databaseId'`. Artifact zip drops the exec bit: `chmod u+x havend`. Retention 90 days.
- Run: `HAVEN_SOCKET=$T/h.sock HAVEN_DATA_DIR=$T/d HAVEN_TEST_KEYSTORE_DIR=$T/d havend serve`; approve grants with `havend grants approve r1` (same env).
- Reference flow: `scripts/smoke_debug_havend.py <havend>` (S3, G1–G2, `chat/stream` → `SLYYD_UNAVAILABLE` unpaired, `assist/run` → `GRANT_DENIED` without the agent grant, `assist/confirm` → `-32601`, `FORBIDDEN`). CI runs it on the artifact before upload.

## Build

macOS only (hub ADR 0011): `havend` refuses to compile elsewhere. `haven-core` stays portable
(no OS code; Slyyd uses it on Linux), and CI runs its tests, lint and fuzzing on ubuntu.

```sh
cargo test --workspace
cargo build --release              # target/release/havend
HAVEN_SOCKET=/tmp/h.sock target/release/havend &
HAVEN_SOCKET=/tmp/h.sock target/release/havend status
HAVEN_SOCKET=/tmp/h.sock target/release/havend grants list         # pending consent requests
HAVEN_SOCKET=/tmp/h.sock target/release/havend grants approve r1
HAVEN_SOCKET=/tmp/h.sock target/release/havend pair -            # then paste the code; Ctrl-D ends the input
HAVEN_SOCKET=/tmp/h.sock target/release/havend doctor
HAVEN_SOCKET=/tmp/h.sock target/release/havend config slyyd vm.example.com:7443   # dev override
```

The release profile (`opt-level="z"`, fat LTO, `panic="abort"`, strip) is part of the size
budget; do not change it without a size note. What ships comes from `scripts/build-macos.sh`,
which compiles the standard library along ([Size](#size)).

## Size

The download has to stay below 250,000 bytes. Measured on the signed files of 0.3.3 on 2026-12-31:

| | Bytes | Before (0.3.0) | Gate in CI |
| --- | --- | --- | --- |
| Disk image | 245,125 | 564,743 | 250,000 (`DMG_LIMIT`) |
| `havend` | 248,880 | 510,960 | 250,000 (`HAVEND_LIMIT`) |
| App on disk: `havend`, window, icon (18,784), texts | 631,498 | 1,016,847 | 665,600 (`APP_LIMIT`) |

**The installed app is above 250 KB.** It holds two programs, and `havend` alone takes 249 KB of them. Only `havend` without a window would be below. A window written with AppKit in Objective-C would be smaller than the one in SwiftUI, but not small enough: an empty one already has 51 KB.

What makes the difference:

- **Standard library compiled along** (`-Zbuild-std`, `optimize_for_size`, `-Cpanic=immediate-abort`). With the precompiled one `havend` is 250 KB larger; among other things it brings the code that prints backtraces. The compiler is a pinned stable release; Cargo offers this option only with `RUSTC_BOOTSTRAP=1`. A panic still ends `havend`, launchd still starts it again and macOS still writes a crash report, but `havend.log` no longer has the message of the panic. `cargo build --release` works without all this and gives a program that behaves the same.
- **Room for the signature.** `codesign` reserves 18,000 bytes for a signature of 9,061. `SIGNATURE_SIZE` says 9,216. Signing fails if that ever becomes too small.
- **Checksums in the signature** for pages of 16 KB, the size Apple silicon uses, instead of 4 KB.
- **Tables nobody reads**: function starts and exported symbols in both programs, Swift's symbols in the window.
- **Icon** with 64 colours and without the 1024-pixel size; the largest previews use the one with 512.
- **Disk image** without an icon of its own and without a partition map (`-layout NONE`), which only disks need.
- **`havend`'s JSON** read as dictionaries: `Decodable` types cost the window 18 KB of code.

The size of a macOS program moves in steps of 16 KB, because its parts begin on page boundaries. Compare `size -m` (`__text`) for the real cost of a change.
Banned crates are listed in `deny.toml` (tokio, hyper, reqwest, rustls, serde_json, rusqlite, ...).

## Memory

`havend` must stay under 2 MB (phys_footprint, what Activity Monitor shows), idle and in use. CI gates on the signed binary with `scripts/footprint_check.py`: idle `HAVEND_MEM_IDLE_KB`, in use (after 5 app connections) `HAVEND_MEM_IN_USE_KB`. On GitHub's macOS 15 runner it is 1,377 KB idle and 1,569 KB in use (0.3.0: 1,713 and 2,161). A Mac shows 0.25 to 0.5 MB less (2026-12-05).

Almost all of it belongs to macOS. A process that does nothing but sleep takes 913 KB there, and 1,601 KB once Security and CoreFoundation are loaded, which TLS, the Keychain and the signature check need. So 250 KB of memory cannot be reached. Those two were measured with malloc's nano zone, which reserves memory for programs with many small blocks. The launch agent turns it off (`MallocNanoZone=0`), and `havend` takes 0.2 MB less.

After many connections memory levels off (~1.9 MB after 100 on a Mac): freed blocks kept in malloc's per-CPU caches, not a leak (live heap constant at ~80 KB). Not measured yet: paired with an active Slyyd link (TLS).

The code-signature check of a connecting app runs in a child process (`havend verify-peer <audit token>`, `peer.rs` `isolated_identity`): one Developer ID check (Security framework, certificate chain) used to leave ~2 MB of dirty heap in the daemon for good (3.5–4.2 MB in use); now that memory leaves with the child. Cost: one short process per connecting app. Fails closed: spawn error, 5 s timeout or bad output = unverified (refused with a Team ID). The child's answer is hex-encoded, since the peer chooses its own identifier. The CLI checks only the daemon's uid (`identify_uid`), no child.

## Layout

- `crates/haven-core` — JSON, JSON-RPC, HTTP/1.1 head and request writer, grants, WebSocket client framing (`ws`), SHA-1/SHA-256/base64 (`crypto`), pairing/pins/mapping (`link`), generated haven.v1 (`proto`) and RACP v1 (`racp`) types; dependency-free, fuzzed
- `contracts/` — vendored hub schema + `hub_ref`
- `crates/havend` — daemon + CLI (`haven` = symlink or `havend <cmd>`); peer identity, grants state, OS TLS, keystore, RACP link (`link.rs`)
- `macos/`: the Slyy Haven app: `HavenSetup` (logic, no UI, tested on Linux too), `SlyyHaven` (SwiftUI)
- `fuzz/` — cargo-fuzz targets (`json`, `rpc`, `http`, `grants`, `ws`); nightly only for fuzzing
- `packaging/macos/havend.entitlements` — signing entitlements: the app group `<TeamID>.ai.slyy`, where the socket lives and which sandboxed Slyy apps share. Nothing else: no JIT, no unsigned memory. No comments in it, they would become part of the signature
- `packaging/macos/Info.plist`, `scripts/build-macos.sh`, `scripts/bundle-macos.sh`, `scripts/dmg-macos.sh`, `scripts/notarize.sh`: programs, app bundle, disk image, notarization
- `scripts/size-check.sh` — byte budget gate
- `scripts/lifecycle_check.sh`: upgrade, crash, login, repair, rollback and uninstall on a GitHub-hosted runner
- `scripts/window_check.sh`, `scripts/window.swift`: setup, pairing, permissions and trouble in the real window, used the way VoiceOver uses it
- `scripts/journey_check.py`: from the disk image to an answer in Mailr, with `scripts/tls_server.py` (a TLS server with certificates of every kind), `scripts/stand_in_slyyd.py` (a stand-in for Slyyd) and `scripts/mailr_client/` (Mailr's own client code)
- `scripts/check_strings.py`: every text of the app has a German translation
- `scripts/make_icon.py`: draws the app icon
- `scripts/footprint_check.py` — memory gate (idle) + round trip with the CLI, on the shipped binary
- `scripts/smoke_debug_havend.py` — consumer-flow smoke of the debug `havend` artifact (spec 003)

## Install (macOS)

Users: [`docs/user_guide.md`](docs/user_guide.md), [Deutsch](docs/user_guide.de.md). Without the app: [`docs/install_macos.md`](docs/install_macos.md).

`havend install` (`crates/havend/src/install.rs`) copies the binary to `~/Library/Application Support/Slyy Haven/bin/havend` (inside the app it stays in place and that path becomes a link), writes `~/Library/LaunchAgents/ai.slyy.havend.plist` (absolute path, `RunAtLoad`, restart on crash, stderr to `~/Library/Logs/Slyy Haven/havend.log`) and loads it with `launchctl bootstrap gui/<uid>`. Debug builds refuse to install. `AssociatedBundleIdentifiers` ties the agent to the app, so that macOS shows it as Slyy Haven in Login Items and asks for local network access in its name. `havend uninstall` reverses it; state and Keychain token stay.

**launchd owns the socket** (`Sockets` in the plist, mode 0600; `server::listener` takes it with `launch_activate_socket`). macOS guards writes in the app-group container: a launchd-started `havend` that bound the socket itself blocked 3–18 s in `unlink` on the stale socket file. With socket activation, install-to-answer is ~0.4 s, apps can connect while `havend` restarts, and the CLI accepts uid 0 (launchd) as the socket's peer besides its own uid.

## The app (macOS)

`macos/` is a small SwiftUI app: setup, pairing, consent, connection state, uninstall. It adds no second way into Haven:

- It runs the `havend` in its bundle and reads `status --json`; it never opens the socket. Deciding, pairing and revoking stay with the signature `ai.slyy.havend`. The pairing code goes to `havend pair -` through a pipe, not as an argument.
- `havend` runs in place from the bundle, so there is one copy on disk and replacing the app is the update. The app installs the agent again when the agent's path or version differs.
- One Haven for all Slyy apps: an app carries it and opens it, the last app to go takes it along (`SharedHaven.swift`, [spec](docs/spec.md#install-discovery-updates)).
- Nothing stays resident. When an app asks for access, `havend` opens the app with `/usr/bin/open -b ai.slyy.haven`. While its window is visible the app asks `havend` for the state every 3 s.
- It must run from an Applications folder: a copy on the disk image or in Downloads would leave the agent pointing at nothing.

`SMAppService` cannot register the agent: launchd owns Haven's socket, whose path is different for each user, and a plist inside a signed bundle is the same for all. It is only used to see whether the user switched the agent off.

```sh
HAVEND_BIN=$PWD/target/debug/havend swift test --package-path macos    # logic; HAVEND_BIN adds the tests against havend
scripts/build-macos.sh
scripts/bundle-macos.sh target/aarch64-apple-darwin/release/havend macos/.build/arm64-apple-macosx/release/SlyyHaven dist
```

## Release

See [`docs/release.md`](docs/release.md): checklist, rollback and what the DART's certificate needs.

Slyyd must know the apps that may start an agent: `--agent-app mailr=team:W5FXZ96W6V/ai.slyy.mailr`. Otherwise `assist/run` answers `GRANT_DENIED` although the app has its grant in Haven.

## Release signing (macOS)

The `macos` CI job signs `havend` when the secrets below exist: Developer ID Application, identifier `ai.slyy.havend`, hardened runtime, secure timestamp, entitlements from `packaging/macos/havend.entitlements` (app group `<TeamID>.ai.slyy`, the socket's container). It then fails unless the signature's `TeamIdentifier` equals `APPLE_TEAM_ID` (the ID compiled into `havend`), the authority is Developer ID, the runtime flag and the group are present. A bare binary cannot be stapled; Gatekeeper checks its ticket online. Then the signed binary must serve and admit its own CLI (`footprint_check.py`). The app gets the same certificate (identifier `ai.slyy.haven`, no entitlements); app and disk image are notarized and stapled, and the app's ticket covers the `havend` in it. Artifacts: `slyy-haven-mac-apple-silicon` (disk image) and `havend-macos-arm64` (zip with `havend`). The signing keychain is deleted after the job (also on self-hosted runners). Nothing secret lives in the repo.

The build rejects an `HAVEN_TEAM_ID` that is not 10 × A-Z/0-9 (`paths.rs`): a wrong value (until 2026-12-05 it was `team_slyy`) compiles a daemon that refuses every peer and serves the wrong socket folder.

| Kind | Name | Value |
| --- | --- | --- |
| Variable | `APPLE_TEAM_ID` | `W5FXZ96W6V` (Team ID of the Developer ID certificate; also sets the app-group socket path) |
| Secret | `APPLE_CERT_P12_BASE64` | Developer ID Application certificate + key, `.p12`, base64 |
| Secret | `APPLE_CERT_PASSWORD` | password of that `.p12` |
| Secret | `APPLE_NOTARY_KEY_P8_BASE64` | App Store Connect API key `.p8`, base64 |
| Secret | `APPLE_NOTARY_KEY_ID` | that key's ID |
| Secret | `APPLE_NOTARY_ISSUER_ID` | issuer ID from App Store Connect |

```sh
base64 -i DeveloperID.p12 | gh secret set APPLE_CERT_P12_BASE64 -R mySlyy/slyy-haven
base64 -i AuthKey_XXXX.p8 | gh secret set APPLE_NOTARY_KEY_P8_BASE64 -R mySlyy/slyy-haven
gh variable set APPLE_TEAM_ID -R mySlyy/slyy-haven --body W5FXZ96W6V
```
