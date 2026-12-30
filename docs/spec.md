# Slyy Haven — functional spec

As of 2026-12-04. Moved from the claude.ai spec page (tab "spec"), which is no longer maintained.
Cross-repo decisions live in the hub ([mySlyy/.github](https://github.com/mySlyy/.github)): `docs/adr/`,
`docs/decisions_open.md`, `contracts/`. This file covers Haven only and points there.

Slyy Haven is one small local service on the user's devices: the only conduit from Slyy's user-facing
apps (Slyy Desktop, Mailr, Shot; mobile through HavenKit) to the user's DART, the disposable microVM where
exactly two processes run: Slyyd and upstream `pi` (hub ADR 0003, 0012). Apps talk to Haven over a local socket; Haven checks
who they are and what they may do, and forwards to Slyyd.

## Scope

Haven decides which local app may reach the user's DART, and for what. It calls no models, runs no agents
and fetches no data: Slyyd (and `pi`, which Slyyd drives) do that inside the DART.

Goals

- One conduit per device: apps reach their DART only through Haven, over one authenticated connection.
- Per-app consent: the user sees and controls which app may use which model classes and agent access.
- No provider keys, passwords or source credentials in Haven. Its only secret is its own RACP device token,
  kept in the OS keystore (hub ADR 0005, P2).
- Apps ask for a model class (fast, smart, vision, embed); Slyyd maps it to a model.
- Optional for each app: Mailr and Shot work without AI when Haven is not installed.
- The download is smaller than 250,000 bytes, and so is `havend` (CI fails above).

Non-goals

- Model calls, provider keys, class mapping, fallback chains, prompt caching: Slyyd (model gateway).
- Agent loop, memory, transcripts (`pi`, driven by Slyyd); data fetching, MCP servers, IMAP/SMTP, document extraction (Slyyd).
- Mail passwords and Google / Microsoft OAuth: Mailr keeps its own. MCP auth: Slyyd.
- OpenAI-compatible endpoint (dropped).
- Third-party apps in v1: only apps signed by the Slyy Team ID connect.
- Local model inference.

## Architecture

```
Slyy Desktop · Mailr · Shot · haven CLI
        │  haven.v1 (JSON-RPC 2.0, local socket 0600, peer identity from the OS)
        ▼
   Slyy Haven (havend): app identity · grants · Slyyd link · folder sync
        │  RACP v1 over WSS 443, /v1/racp/ws, subprotocol pi-racp.v1.jsonrpc,
        │  bearer pdt1. device token, WebPKI + SPKI pins (hub ADR 0005)
        ▼
   edge router (TLS/SNI passthrough, wakes a suspended DART)
        ▼
   user DART: Slyyd (Rust; RACP server, secrets, model gateway) → upstream pi (unmodified, own OS user)
        ▼
   model providers (keys in Slyyd) · data sources (as the user, through Slyyd's egress proxy)
```

Haven talks only to Slyyd, never to `pi` directly. The diagram shows the accepted architecture, with the edge
router in the path. The proposal in the next section leaves the route to a DART at an IP address open.

### Connection to the DART

Haven runs on the user's device and connects to one server, the user's own DART. There is no central Haven server
that users share. The pairing code contains the DART's address and the fingerprint of its public key (`spki`, and
`spki_next` for a planned key change). Codes without a fingerprint exist and are limited as described below.

| | Hostname | IP address |
| --- | --- | --- |
| Status | Accepted, hub ADR 0005 | **Proposed**, hub ADR 0018; implemented in this branch for evaluation |
| Address in the code | The DART's own hostname | The DART's own IPv4 address |
| What establishes trust | An authority that macOS trusts, plus the fingerprint if the code has one | The fingerprint, instead of an authority |
| What macOS checks | Trust chain, hostname, dates, purpose, algorithms | IP address, dates, purpose, algorithms, with the server's own certificate as the only anchor |
| Needed per DART | Hostname in DNS, certificate from a trusted authority | Key and certificate that the DART creates itself |
| Needed on the Mac | Nothing with a public authority | Nothing |

A code with an IP address but no fingerprint is treated like a hostname: macOS has to trust the certificate. In
every case a failed check ends the connection before a token is sent, and there is no way to override it.

**Why the proposal recommends IP addresses.** It assumes that every DART has a stable IP address of its own. A
hostname then only adds a DNS name and a public certificate to manage for each DART. Public certificates for an
IP address do not cover every DART: they last about six days and need a public address that the authority can
reach. The pairing code already identifies the DART by its key.

**Trade-offs**

- No authority can revoke the key. A stolen key has to be replaced, and devices need new pairing codes.
- The code has to reach the user through a trusted channel. A false code can point to a false server, and an IP
  address is harder to recognise than a name. The app shows the address before it connects.
- A new IP address needs a new pairing code.
- IPv6 addresses are not covered.

**Compatibility**

- The formats of the pairing code, RACP and haven.v1 do not change. Hostname pairings work as before.
- A Haven without this change refuses a certificate that a DART issued itself, even if the fingerprint matches.
- A code without a fingerprint, such as today's desktop QR, cannot pair with such a certificate.
- Provisioning: each DART has to create its key itself, issue the certificate for its address, renew it with the
  same key, and put address and fingerprint into the code. Not built yet; see [release.md](release.md#what-the-dart-needs).
- Edge routing: the router finds a DART by the hostname in the TLS handshake (SNI). A connection to an
  IP address carries no hostname, so a DART needs its own address, or its own port on a shared one. How a
  suspended DART is woken without a hostname is also open.

## Clients

| Client | Uses Haven for | Notes |
| --- | --- | --- |
| Slyy Desktop (gateway build) | Agent sessions and runs in the DART (`pi` via Slyyd) through Haven (hub ADR 0003); write confirms | |
| Slyy-Mailr | `assist/*` (haven.v1.1, hub ADR 0008) with read-only app tools; `chat/stream` for one-shot calls | Holds its own mail credentials |
| Slyy-Shot | `chat/stream` class vision (once RACP has image parts, hub spec 001) | |
| haven CLI | Consent decisions, grants, pairing, status, install (macOS) | Same binary as the daemon, so it counts as Haven itself |
| Slyy Haven app (macOS) | Setup, pairing, consent, connection state, uninstall | Runs the CLI in its bundle and never opens the socket. Runs only while its window is open; no tray (hub ADR 0009) |
| Mobile apps | HavenKit inside each app (P3 open) | iOS allows no shared daemon |

## Functional requirements

| ID | Requirement | Status |
| --- | --- | --- |
| I1 | Identify every caller from the OS: same uid; audit token → code signature against the Slyy Team ID. Release builds with a Team ID admit only verified Slyy apps | Done |
| G1 | First request creates a consent request; `havend` opens the Slyy Haven app, where the user decides (or with the CLI, `haven grants approve|deny`); `GRANT_DENIED` with `retry_after` for 24 h after a denial | Done |
| G2 | Grants per app (classes, agent); revoke takes effect on the next call; `grants.json` 0600 | Done |
| G3 | Org policy can only narrow grants | Later |
| H1 | "Haven itself" (decide, revoke, config): macOS release → verified signature `ai.slyy.havend`; elsewhere the daemon's own executable (same-user boundary accepted, P24) | Done |
| L1 | Pair with Slyyd by QR / code (`ppt1.` → `connection/pair` → `pdt1.` in the OS keystore), roles controller + approver, never the terminal scope (hub ADR 0005, 0007) | Phase 3 |
| L2 | RACP link: one I/O thread, write queue, `connection/initialize`, 25 s ping, reconnect with backoff, close 4401 → `repair_needed` | Phase 3 |
| L3 | Trust: WebPKI + SPKI pin (`spki` or `spki_next`); mismatch on both → refuse, `repair_needed`, never WebPKI only. Proposed (hub ADR 0018): for a code with an IP address and a pin, the pin replaces the public authority; all other checks stay | Phase 3 |
| M1 | `chat/stream` → RACP `completion/stream` (classes fast, smart; vision / embed error until RACP has them), idempotent, `app` = caller's app key | Phase 3 |
| M2 | `chat/cancel` → `completion/cancel`; an app's streams are cancelled when it disconnects | Phase 3 |
| A1 | haven.v1.1 `assist/*` + `app_tools/call` mapped to RACP sessions/turns (hub ADR 0008) | Runs, cancel and app tools done; `assist/confirm` waits for slyyd W1-W3 |
| F1 | One-way folder sync desktop → DART, files over 25 MB skipped, per-folder grant period (P11, P12, P23 open) | Later |
| U1 | Usage per app, class and day (metered in Slyyd per app key, P8) | Later |
| D1 | `haven doctor`: socket, state, grants, link state, Slyyd reachability; never a secret | Done (link state: phase 3) |

## Client API

haven.v1 is authored in the hub (`contracts/haven/v1`), vendored here as `contracts/haven.v1.schema.json`
and generated into `crates/haven-core/src/proto.rs` (never edit by hand). The method table, error codes and
notifications are in the README. A client asks for `haven.v1` or `haven.v1.N`; another major fails with
`PROTOCOL_MISMATCH`. The first call must be `haven/initialize`.

## Key flows

**First use (Shot):** Shot connects to the socket in the shared app-group container and calls
`haven/initialize` → Haven reads Shot's identity from the socket peer → `grants/request {classes:["vision"]}`
→ `pending` + `request_id` → the user sees it in `haven grants list` (and the log), leading with the
verified app key → `haven grants approve <id>` → `grants/decided` to Shot.

**Pairing:** the owner's desktop (or org policy) shows a QR `{"slyy":1,"url","token","exp","spki","spki_next"}`
→ `haven pair -` → Haven connects to the DART, checks the pin, calls `connection/pair` with the `ppt1.`
token → stores the `pdt1.` token in the OS keystore and the URL + pins in `config.json`.

**One-shot model call (Mailr summarises):** `chat/stream {class: fast, messages}` → grant check →
`completion/stream` with a new idempotency key → `completion/delta` → `chat/delta` to Mailr.

**App assistant (Mailr, haven.v1.1):** `assist/run` → RACP `session/create` + `turn/start` with Mailr's
read-only tools → `app_tools/call` round trips (30 s timeout) → proposals → the user confirms in Mailr →
`assist/confirm` → `approval/respond`.

## Install, discovery, updates

- macOS: a signed, notarized `Slyy Haven.app` in a disk image, with `havend` (daemon + CLI) inside; `havend install`, run by the app, makes it a per-user launch agent
  (`~/Library/LaunchAgents/ai.slyy.havend.plist`, macOS 13+; launchd owns the socket); see `docs/install_macos.md`.
- One Haven for all Slyy apps (P15). Every app may carry a signed `Slyy Haven.app` in `Contents/Helpers` and open it. That copy puts
  itself into Applications, unless one of the same or a newer version with the same signer is there; a damaged or foreign one is
  replaced. It never downgrades. `launchd` starts `SlyyHaven --watch` (`ai.slyy.haven.watch`) at login and when an Applications folder
  changes. If no app with an identifier `ai.slyy.*` is left there, and none of the known ones elsewhere, for five minutes, Haven
  uninstalls itself: pairing, permissions, settings, key and app. A Haven that never saw a Slyy app stays.
- Socket: `~/Library/Group Containers/<TeamID>.ai.slyy/haven.sock` (app group shared by all Slyy apps, P14).
- State: `~/Library/Application Support/Slyy Haven`: `grants.json`,
  `config.json`; 0700 / 0600, atomic writes; no secrets. The device token is in the Keychain only.
- `audit.jsonl` in the same folder (0600): one line per pairing, consent decision and relayed or refused app
  tool, with app and agent, never content (hub spec 002, rule 10). It stays on this computer until P10 is decided.
- Not installed: apps hide AI features. Too old / too new: `PROTOCOL_MISMATCH`; apps never downgrade Haven.
- Self-update from a signed feed: not built; feed format and signing key not decided.

## Security and privacy

- Caller identity from the OS, never from request fields; the app name is display-only and stripped of
  control and format characters.
- Socket 0600 under umask 0177; state 0700 / 0600; consent decisions only from Haven itself (H1).
- One secret: the RACP device token, OS keystore only (Haven-only access on macOS). Revocation closes the
  link with 4401 (hub ADR 0005); DPoP binding to a Secure Enclave / TPM key in v1.x.
- Logs record method, app and errors, never prompts or content.
- Parsers on trust boundaries (JSON, JSON-RPC framing, HTTP head, grants file; WebSocket in phase 3) are
  fuzzed in CI.

## Non-functional targets

| Measure | Target |
| --- | --- |
| Download | < 250,000 bytes (245,654 on 2026-12-29) |
| Installed | `Slyy Haven.app` with `havend` in it: 629,599 bytes on 2026-12-29; CI fails above 665,600. 250,000 is not reached with a window ([README](../README.md#size)) |
| `havend` binary | < 250,000 bytes signed (248,880 on 2026-12-29) |
| Memory idle / in use / per stream | < 2 MB idle and in use on a Mac (CI gates both; decision 2026-12-05; signature check in a child process) / ≤ 1 MB per stream |
| Added latency to first token | ≤ 5 ms over Slyyd's own |
| Concurrent streams | ≥ 64 (Slyyd allows 4 open completion streams per device, spec 001) |
| Platforms | macOS 13+ (Apple silicon first) only for v1 (hub ADR 0011); mobile via HavenKit (P3). Linux and Windows not planned |
| UI languages | English, German (formal "Sie") |

## Open decisions for Haven

The register is the hub's `docs/decisions_open.md`. Haven-relevant ones as of 2026-12-05: P3 (HavenKit on
mobile), P8 (usage metering), P10 (audit of grant decisions to the AUD VM), P11 / P12 / P23 (folder sync),
P13 (Network.framework instead of SecureTransport), P15 (which app installs Haven first), P16 (third-party
apps), P20 (version skew), P21 (filtering client data). P22 (tray
scope) closed by hub ADR 0009: no tray. P17 (Linux UI) and P18 (Windows identity) closed by hub ADR 0011: not pursued. Self-update feed format is not in the register yet.

## Decision log (Haven-local)

| Date | Decision |
| --- | --- |
| 2026-11-27 | Installed size cap 1 MB per architecture, soft; stable Rust only |
| 2026-11-27 | Haven is a conduit only; data fetching and document extraction happen in Slyyd |
| 2026-11-28 | Mailr holds its own mail credentials; Slyyd holds MCP auth and provider keys |
| 2026-11-28 | Model calls go through Slyyd only; OpenAI-compatible endpoint dropped |
| 2026-11-28 | Users control Haven through a tray app; the CLI remains for development and CI (superseded 2026-12-05) |
| 2026-11-28 | One-way folder sync, files over 25 MB skipped, per-folder grant period |
| 2026-11-30 | Hub ADR 0005: pairing, `pdt1.` token in the OS keystore (supersedes "no keystore"), SPKI pins, one Team ID |
| 2026-12-03 | Hub ADR 0008: app assistants run in the DART (on `pi` via Slyyd, amended by ADR 0012); haven.v1.1 `assist/*`, `app_tools/call` |
| 2026-12-04 | P24: same-user boundary accepted on Linux for consent decisions (development builds only since hub ADR 0011) |
| 2026-12-28 | Proposed: a window app for setup, pairing and consent that runs only while it is open and carries `havend`. Keeps the reasons of hub ADR 0009 (no resident UI); needs the amendment to that ADR |
| 2026-12-29 | Download and `havend` below 250,000 bytes each. For this the shipped `havend` compiles the standard library along, with a pinned stable compiler. Supersedes 2026-11-27, 1 MB and "stable Rust only" |
| 2026-12-28 | Proposed, not decided: a DART at an IP address is trusted by the fingerprint in the pairing code (hub ADR 0018, would amend 0005). Recommended as the standard; hostnames stay supported |
| 2026-12-05 | Tray app removed (saves ~8.6 MB RAM, ~185 KB disk); macOS ships `havend` alone, signed + notarized, self-installing launch agent; consent via CLI. Supersedes 2026-11-28 "tray app" |
| 2026-12-05 | `havend` memory < 2 MB idle and in use (CI gates); peer signature check runs in a short-lived child process |
| 2026-12-05 | Hub ADR 0011: macOS only. Linux TLS, libsecret keystore, Linux peer identity and paths, systemd unit deleted; CI builds `havend` on macOS only, ubuntu keeps haven-core gates and fuzzing; contracts re-vendored at hub `8c74030` |
