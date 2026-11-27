# Slyy Haven

One small local service that owns model selection, API keys and data-source
connections for every Slyy app (Desktop, Mailr, Shot). Apps talk to it over a
local socket (`haven.v1`, JSON-RPC 2.0) and never see a key or a password.
Haven is a conduit: data fetching (mail, calendar, files, documents) is done by Slyyd.

Spec and build plan: the "Slyy Haven — functional spec" doc, tab "Build plan (< 1 MB)".

## Status: phase 1 (size spike)

| Done | Not yet |
| --- | --- |
| JSON codec, JSON-RPC 2.0 framing, HTTP/1.1 (Content-Length, chunked), SSE — dependency-free, fuzzed | Slyyd conduit: forward `sources/list`, `tools/list`, `tools/call`, `resources/read` (Haven fetches no data itself) |
| `havend` socket server, thread per connection, socket mode 0600, same-uid check | Code-signature check (Slyy Team ID) — `signature_verified` is `false` |
| OS TLS: system OpenSSL via dlopen (Linux), SecureTransport (macOS) | Grants (G1/G2), usage metering (U1), fallback chain (M4) |
| HTTPS proxy via CONNECT, `NO_PROXY` | Network.framework TLS (SecureTransport is deprecated, TLS 1.2 max) |
| Keystore: macOS Keychain, Linux Secret Service (libsecret via dlopen) | launchd agent, AppKit UI |
| `chat/stream` + `chat/cancel`: Anthropic Messages API, streamed as `chat/delta` | Other providers (OpenAI-compatible, Google) |
| CLI: `status`, `doctor`, `key set/delete`, `chat` | |

Anthropic defaults: classes `smart`/`vision` → `claude-opus-5-5`, `fast` → `claude-haiku-5-5`;
API version `2026-10-21`; automatic prompt caching (`cache_control`) on; server-side refusal
fallbacks (`fallbacks: "default"`) on for models that support them; `max_tokens` 64000 when unset.

Verified live (Linux): TLS to `api.anthropic.com` via system OpenSSL, request, 401 mapped to an
`authentication_error` delta. A successful completion needs a real key: `haven key set anthropic`.

## Build

```sh
cargo test --workspace
cargo build --release              # target/release/havend
HAVEN_SOCKET=/tmp/h.sock target/release/havend &
HAVEN_SOCKET=/tmp/h.sock target/release/havend status
echo "$ANTHROPIC_KEY" | target/release/havend key set anthropic   # stored in Keychain / Secret Service
HAVEN_SOCKET=/tmp/h.sock target/release/havend chat "Say hi"
```

Stable Rust only. The release profile (`opt-level="z"`, fat LTO, `panic="abort"`, strip)
is part of the size budget; do not change it without a size note.

## Size

| Build | havend | Note |
| --- | --- | --- |
| Linux x86-64, stable | 457 KB | 281 KB stable-Rust floor + ~176 KB Haven code |
| macOS arm64 | measured in CI | |

The build plan assumed 120 KB for the Rust std base; stable Rust measures ~280 KB (`opt-level="z"`
is already the smallest; `"s"` is +10 KB). Haven's own code (~176 KB for socket, JSON, HTTP/SSE,
Anthropic adapter, TLS glue, keystore) is inside the plan's ~220 KB budget for those parts.
Phase-1 gate: 512 KB.

CI fails when `havend` exceeds its phase budget (`HAVEND_LIMIT_*` in `.github/workflows/ci.yml`).
Banned crates are listed in `deny.toml` (tokio, hyper, reqwest, rustls, serde_json, rusqlite, ...).

## Layout

- `crates/haven-core` — JSON, JSON-RPC, HTTP/1.1, SSE, Anthropic adapter; dependency-free, fuzzed
- `crates/havend` — daemon + CLI (`haven` = symlink or `havend <cmd>`); OS TLS, keystore, socket server
- `fuzz/` — cargo-fuzz targets (`json`, `rpc`, `http`, `sse`); nightly only for fuzzing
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
