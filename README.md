# Slyy Haven

One small local service that owns model selection, API keys and data-source
connections for every Slyy app (Desktop, Mailr, Shot). Apps talk to it over a
local socket (`haven.v1`, JSON-RPC 2.0) and never see a key or a password.

Spec and build plan: the "Slyy Haven — functional spec" doc, tab "Build plan (< 1 MB)".

## Status: phase 1 (size spike)

| Done | Not yet |
| --- | --- |
| JSON codec, JSON-RPC 2.0 framing (no dependencies) | HTTPS client over OS TLS, Anthropic streaming |
| `havend` socket server, thread per connection, socket mode 0600 | Keychain read |
| Peer uid check (Linux `SO_PEERCRED`, macOS `getpeereid` + `LOCAL_PEERPID`) | Code-signature check (Slyy Team ID) — `signature_verified` is `false` |
| `haven/initialize` (protocol check), `models/list` (classes only) | IMAP FETCH + MIME parse |
| `haven status` CLI (same binary) | launchd agent, AppKit UI |
| CI: Linux + macOS build, tests, size gate, fuzzing, banned crates, signing step | |

## Build

```sh
cargo test --workspace
cargo build --release              # target/release/havend
HAVEN_SOCKET=/tmp/h.sock target/release/havend &
HAVEN_SOCKET=/tmp/h.sock target/release/havend status
```

Stable Rust only. The release profile (`opt-level="z"`, fat LTO, `panic="abort"`, strip)
is part of the size budget; do not change it without a size note.

## Size

| Build | havend | Note |
| --- | --- | --- |
| Linux x86-64, stable | 366 KB | 281 KB of it is the stable-Rust floor (empty hello-world) |
| macOS arm64 | measured in CI | |

The build plan assumed 120 KB for the Rust std base; stable Rust measures ~280 KB.
Expect the daemon total ~160 KB above plan unless phase 1 finds savings.

CI fails when `havend` exceeds its phase budget (`HAVEND_LIMIT_*` in `.github/workflows/ci.yml`).
Banned crates are listed in `deny.toml` (tokio, hyper, reqwest, rustls, serde_json, rusqlite, ...).

## Layout

- `crates/haven-core` — JSON, JSON-RPC; dependency-free, fuzzed
- `crates/havend` — daemon + CLI (`haven` = symlink or `havend <cmd>`)
- `fuzz/` — cargo-fuzz targets (`json`, `rpc`); nightly only for fuzzing
- `scripts/size-check.sh` — byte budget gate

## Release signing (macOS)

The `macos` CI job signs (hardened runtime) and notarizes `havend` when these are set
in the GitHub repo settings. Nothing secret lives in the repo.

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
