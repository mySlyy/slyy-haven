# Slyy Haven

One small local service on the user's devices: the only conduit from Slyy apps
(Desktop, Mailr, Shot) to the user's DART, where Slyyd holds the keys, calls models,
runs agents and fetches data. Apps talk to Haven over a local socket (`haven.v1`,
JSON-RPC 2.0). Haven decides which app may do what, and stores no secrets.

Spec, build plan and reviews: [`docs/spec.md`](docs/spec.md), [`docs/build-plan.md`](docs/build-plan.md), [`docs/CRIE/`](docs/CRIE/). Cross-repo decisions: the hub ([mySlyy/.github](https://github.com/mySlyy/.github)) `docs/adr/` and `docs/decisions_open.md`.

## Architecture

Apps (Slyy Desktop, Mailr, Shot) talk only to Haven over the local socket. Haven talks only to
Slyyd, the Rust service on the user's Slyy VM. Slyyd holds provider keys, makes model calls, runs
agents (via the replaceable TypeScript Pi-Host behind it) and fetches data. Haven holds **no
secrets**: no keystore, no API keys, no passwords. Mailr keeps its own mail credentials; Slyyd its
own MCP auth.

## Status: phase 2 (local broker) in progress

| Done | Not yet |
| --- | --- |
| JSON codec, JSON-RPC 2.0, HTTP/1.1 head + request writer — dependency-free, fuzzed | Slyyd conduit (phase 3; API owned by the Slyyd team) |
| Socket server, thread per connection, socket mode 0600, same-uid check | Settings window (Slyyd endpoint via CLI for now), Windows tray |
| App identity: macOS audit token → code signature vs Slyy Team ID; Linux exe path | Usage view, self-update |
| Per-app grants (classes, agent access), consent requests, deny cooldown, revoke; persisted as JSON (0600) | Secure Enclave device key for Slyyd sign-in |
| `chat/stream` grant-checked, then `SLYYD_UNAVAILABLE` until the conduit exists; `chat/cancel` answers `cancelled:false` | |
| Wire types generated from the hub contract (`haven-core/src/proto.rs`, B1); CI checks pin and output | |
| OS TLS (SecureTransport / system OpenSSL), HTTPS proxy; `doctor` checks Slyyd reachability | |
| macOS tray app (AppKit menu bar): daemon state, consent alerts, revoke, doctor; launchd agent via `SMAppService`; systemd user unit on Linux | |

## haven.v1 methods

| Method | Who | Notes |
| --- | --- | --- |
| `haven/initialize` | any | protocol check; returns caller's app key and grants |
| `models/list` | any | classes and whether this app may use them |
| `grants/request` | any | `{classes?, agent?}` → `granted` / `pending` + `request_id`; `GRANT_DENIED` with `data.retry_after` during 24 h after a denial; result arrives as `grants/decided` notification |
| `grants/list` | any / Haven | own grant; Haven's own UI/CLI sees all apps and pending requests |
| `grants/decide`, `grants/revoke`, `config/get`, `config/set` | Haven only | macOS release: verified signature with a Haven identifier (`ai.slyy.havend`, `ai.slyy.haven`); elsewhere the daemon's own executable, which any process of the same user can start: an accepted boundary on Linux (decision P24, 2026-12-04) |
| `chat/stream` | granted apps | `class` defaults to `smart` when omitted; forwards to Slyyd in phase 3 (RACP `completion/stream`, hub spec 001) |
| `chat/cancel` | granted apps | `{stream_id}` → `{cancelled}`; always `false` until phase 3 |
| `assist/run`, `assist/cancel`, `assist/confirm`; `app_tools/call` (Haven → app) | granted apps (`agent`) | haven.v1.1 (hub ADR 0008): types generated, not served yet, so `-32601` and no `assist` capability until phase 3 |

Error codes: `-32001` PROTOCOL_MISMATCH, `-32002` NOT_INITIALIZED, `-32003` GRANT_DENIED,
`-32004` FORBIDDEN, `-32007` SLYYD_UNAVAILABLE (`data.configured`); `-32005` BUDGET_EXCEEDED and `-32006` PROVIDER_ERROR are reserved by the contract and not sent yet. Bad params: `-32602`, message names the field.

## Contract (B1)

The source of haven.v1 is the hub ([mySlyy/.github](https://github.com/mySlyy/.github) `contracts/haven/v1`).

- `contracts/haven.v1.schema.json`: vendored byte for byte; `contracts/hub_ref`: hub commit it came from.
- `crates/haven-core/src/proto.rs`: generated, never edited (`#[rustfmt::skip]`). Decode params and build results with it.
- Change: hub PR first, then copy the schema, set `hub_ref`, and regenerate:
  `python3 <hub>/scripts/gen_contracts.py gen --schema contracts/haven.v1.schema.json --lang rust-haven --out crates/haven-core/src/proto.rs --label contracts/haven/v1/haven.schema.json`
- CI (`Contract check`) fails if the schema does not hash to the hub pin or `proto.rs` differs from the generator output.

## Build

```sh
cargo test --workspace
cargo build --release              # target/release/havend
HAVEN_SOCKET=/tmp/h.sock target/release/havend &
HAVEN_SOCKET=/tmp/h.sock target/release/havend status
HAVEN_SOCKET=/tmp/h.sock target/release/havend grants list         # pending consent requests
HAVEN_SOCKET=/tmp/h.sock target/release/havend grants approve r1
HAVEN_SOCKET=/tmp/h.sock target/release/havend config slyyd vm.example.com:7443
```

Stable Rust only. The release profile (`opt-level="z"`, fat LTO, `panic="abort"`, strip)
is part of the size budget; do not change it without a size note.

## Size

| Build | havend | Note |
| --- | --- | --- |
| Linux x86-64, stable | 448 KB | 281 KB stable-Rust floor + ~167 KB Haven code (phase 2 branch) |
| macOS arm64 | measured in CI | |

The build plan assumed 120 KB for the Rust std base; stable Rust measures ~280 KB (`opt-level="z"`
is already the smallest; `"s"` is +10 KB). Haven's own code is ~167 KB (socket, JSON, HTTP,
TLS glue, identity, grants). Plan target: ~840 KB installed incl. the tray app (soft cap 1 MB); gate today 512 KB.

CI fails when `havend` exceeds its phase budget (`HAVEND_LIMIT_*` in `.github/workflows/ci.yml`).
Banned crates are listed in `deny.toml` (tokio, hyper, reqwest, rustls, serde_json, rusqlite, ...).

## Layout

- `crates/haven-core` — JSON, JSON-RPC, HTTP/1.1 head and request writer, grants, generated haven.v1 types (`proto`); dependency-free, fuzzed
- `contracts/` — vendored hub schema + `hub_ref`
- `crates/havend` — daemon + CLI (`haven` = symlink or `havend <cmd>`); peer identity, grants state, OS TLS
- `fuzz/` — cargo-fuzz targets (`json`, `rpc`, `http`, `grants`); nightly only for fuzzing
- `scripts/size-check.sh` — byte budget gate

## Release signing (macOS)

The `macos` CI job signs the app when these are set in the GitHub repo settings: `havend`
(identifier `ai.slyy.havend`), then the tray and `Slyy Haven.app` (`ai.slyy.haven`), all with
hardened runtime; it notarizes and staples the zipped app. Nothing secret lives in the repo.

| Kind | Name | Value |
| --- | --- | --- |
| Variable | `APPLE_TEAM_ID` | 10-character Team ID (also sets the app-group socket path) |
| Secret | `APPLE_CERT_P12_BASE64` | Developer ID Application certificate + key, `.p12`, base64 |
| Secret | `APPLE_CERT_PASSWORD` | password of that `.p12` |
| Secret | `APPLE_NOTARY_KEY_P8_BASE64` | App Store Connect API key `.p8`, base64 |
| Secret | `APPLE_NOTARY_KEY_ID` | that key's ID |
| Secret | `APPLE_NOTARY_ISSUER_ID` | issuer ID from App Store Connect |

```sh
base64 -i DeveloperID.p12 | gh secret set APPLE_CERT_P12_BASE64 -R mySlyy/slyy-haven
base64 -i AuthKey_XXXX.p8 | gh secret set APPLE_NOTARY_KEY_P8_BASE64 -R mySlyy/slyy-haven
gh variable set APPLE_TEAM_ID -R mySlyy/slyy-haven --body XXXXXXXXXX
```

## Tray app and service

Users control Haven from a small menu-bar app on macOS (`macos/HavenTray`, Swift + AppKit,
no SwiftUI, no packages; bundle id `ai.slyy.haven`, menu bar only). The CLI stays for
development and CI. Windows comes later.

```sh
scripts/bundle-macos.sh --target aarch64-apple-darwin     # or x86_64-apple-darwin
# -> target/aarch64-apple-darwin/bundle/Slyy Haven.app, prints the installed size
```

`Slyy Haven.app/Contents`:

| Path | What |
| --- | --- |
| `MacOS/HavenTray` | tray (menu: daemon state, pending requests, apps with access + Revoke, Doctor…, background service, Start at Login) |
| `MacOS/havend` | daemon + CLI |
| `Library/LaunchAgents/ai.slyy.havend.plist` | launch agent: `BundleProgram` `Contents/MacOS/havend serve`, `RunAtLoad`, `KeepAlive` |
| `Resources/{en,de}.lproj/Localizable.strings` | English, German (formal) |

**Approvals go through the CLI.** `grants/decide`, `grants/revoke` and `config/*` accept only Haven
itself (see methods table), so the tray never opens the socket: it runs the bundled
`havend status`, `havend grants list` (every 3 s, one child process at a time, 5 s timeout),
`havend grants approve|deny <id>`, `havend grants revoke <app>` and `havend doctor` off the
main thread. In development that is the daemon's own executable; in a signed release it is
`ai.slyy.havend`. A new pending request opens an alert that leads with the verified app key
(`team:ABCDE12345/ai.slyy.mailr`, or `exe:<path>` marked unverified); the app's own name is
labelled as its claim. Return does not allow; Esc denies. `HAVEN_BIN` points the tray at
another `havend` for development; `HavenTray --self-test` runs the CLI plumbing headless (CI).

**macOS (launchd).** The background service is off by default: the user turns it on in the
tray menu, which registers `SMAppService.agent(plistName: "ai.slyy.havend.plist")` (macOS 13+);
macOS may ask to allow it under System Settings → Login Items. The menu shows its state and turns it off again;
"Start at Login" uses `SMAppService.mainApp`. Quitting the tray leaves the daemon running.

**Linux (systemd user service).** No tray yet; use the CLI. No socket activation: `havend`
binds its socket itself.

```sh
install -Dm755 target/release/havend ~/.local/bin/havend
install -Dm644 packaging/linux/slyy-havend.service ~/.config/systemd/user/slyy-havend.service
systemctl --user daemon-reload && systemctl --user enable --now slyy-havend.service
```

CI (`macos` job) builds the bundle, fails above 1.1 MB installed (`BUNDLE_LIMIT_MACOS`, sum of
file bytes), runs the self-test against the bundled daemon, and uploads the zipped app. With the
signing secrets it signs `havend` (`ai.slyy.havend`), the tray (`ai.slyy.haven`) and the app with
hardened runtime, notarizes the zipped app and staples it.
