# Slyy Haven: build plan (download < 250 KB)

As of 2026-12-04. Moved from the claude.ai spec page (tab "Build plan"), which is no longer maintained.

Haven's download stays under 250 KB by using what the OS already ships (TLS, keystore,
native UI), a thread-based core with no async runtime, and by staying a conduit: Slyyd in the DART does
the model calls, agent runs and data fetching.

## Target

- The cap is on the download and on `havend`: below 250,000 bytes each since 2026-12-29 (before: 1 MB installed). The app on disk has a gate of its own ([README](../README.md#size)). macOS only (hub ADR 0011).
- Per-architecture builds, no universal binary. Apple silicon first.
- A pinned stable compiler. Since 2026-12-29 it compiles the standard library along (`-Zbuild-std`), which Cargo allows only with `RUSTC_BOOTSTRAP=1`.
- Runtime: idle ≤ 4 MB RSS, ≤ 1 MB per active stream, cold start ≤ 50 ms.

## Size budget (plan of 2026-12-04, before the standard library was compiled along)

| Component | KB | How |
| --- | --- | --- |
| Rust std + runtime base | 280 | measured stable floor (empty program); opt-level z, fat LTO, codegen-units 1, panic abort, strip |
| Socket server, JSON-RPC 2.0, peer identity | 40 | blocking I/O, thread per connection |
| JSON codec | 45 | own codec, no serde |
| HTTP/1.1 head + request writer, WebSocket | 45 | over OS TLS (Security.framework / SChannel / libssl via dlopen) |
| Grants, usage view | 45 | flat JSON files; no SQLite |
| Slyyd link (RACP client, pairing, SPKI pins, keystore) | 100 | |
| Generated haven.v1 / RACP types | ~30 | from the hub contracts |
| CLI | 20 | same binary |
| **Daemon** | **~640** | |
| ~~Tray app (Swift/AppKit; Win32 on Windows)~~ | ~~160~~ | removed 2026-12-05 (spec decision log) |
| Strings EN/DE, icon, plists | 40 | |
| **Installed** | **~840** | |

Measured: `havend` 248,880 B on macOS arm64, signed, on 2026-12-29; 458,144 B unsigned on 2026-12-05. Earlier Linux x86-64 build: 471,616 B on 2026-12-04, 281 KB of it the stable-Rust floor.

## Design choices that buy the size

| Area | Usual choice | Haven |
| --- | --- | --- |
| Async runtime | tokio + hyper (~1.5 MB) | blocking I/O, one thread per connection |
| TLS | rustls + ring (~1 MB) | OS TLS, ~30 KB glue |
| HTTP / WebSocket | reqwest, tungstenite | own HTTP/1.1 head + RFC 6455 client |
| Storage | bundled SQLite (~1.2 MB) | JSON files |
| JSON | serde + serde_json (~200 KB) | own codec, ~45 KB |
| UI | Electron / WebView (MBs) | none: CLI only (hub ADR 0009) |
| Data sources | connectors in the client | none: Slyyd |

Hand-written parsers sit on trust boundaries, so each has a fuzz target from day one.

## Phases

1. **Size spike — done.** Socket, JSON-RPC, OS TLS, CLI on stable Rust.
2. **Local broker — mostly done.** App identity, grants, consent, Haven-only config (PR #1, #3, #4). Launch agent done;
   tray removed (hub ADR 0009); window app for setup and consent (`macos/`). Usage view, self-update: not started.
3. **Slyyd link (B4).** Pairing, RACP client over WSS with SPKI pins, keystore, `chat/stream` →
   `completion/stream`. Unblocked by hub ADR 0005 and spec 001; needs a Slyyd with `completion/*` (B3) for
   end-to-end tests.
4. **App assistants (haven.v1.1, hub ADR 0008).** `assist/run`, `assist/cancel` and `app_tools/call`
   done (hub spec 002); `assist/confirm` waits for data-source writes in slyyd.
5. **Mailr and Shot through Haven; enterprise; HavenKit on mobile.** Linux and Windows are not planned (hub ADR 0011).

## Size guardrails in CI

- `scripts/size-check.sh` fails the build over `HAVEND_LIMIT`, `APP_LIMIT` or `DMG_LIMIT`, on the macOS job, the only one that builds them.
- cargo-deny bans tokio, hyper, reqwest, rustls, ring, openssl, tungstenite, native-tls, security-framework,
  serde_json, rusqlite, zbus, regex, chrono, encoding_rs, …
- Fuzz targets json, rpc, http, grants, ws (haven-core, on ubuntu): 30 s each on push / PR, 10 min nightly (pinned nightly).
- Not built yet: per-PR size delta comment, cargo-bloat report, memory / latency benches.

## Risks

| Risk | Fallback |
| --- | --- |
| Bugs in hand-written parsers | fuzzing, strict size limits, external review before release |
| SecureTransport deprecated, TLS 1.2 max (P13) | move to Network.framework before release |
| Budget creep | every new feature states its KB in the PR and must fit the gate |
