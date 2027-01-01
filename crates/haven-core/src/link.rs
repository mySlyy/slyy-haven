//! Haven ↔ Slyyd link logic that needs no sockets (hub ADR 0005, spec 001):
//! pairing code parsing, endpoint rules, SPKI pins, and the haven.v1 ↔ RACP
//! mapping for `chat/*` ↔ `completion/*`.

use crate::crypto::{b64, b64_decode, sha256};
use crate::http::Url;
use crate::json::{self, Value};
use crate::proto::{self, error_code as code};
use crate::racp;

pub const WS_PATH: &str = "/v1/racp/ws";
pub const SUBPROTOCOL: &str = "pi-racp.v1.jsonrpc";
pub const PAIRING_PREFIX: &str = "ppt1.";
pub const DEVICE_PREFIX: &str = "pdt1.";
/// Start of a pairing code in one string (hub ADR 0016).
pub const SHORT_PREFIX: &str = "slyy_";
/// RACP protocol version Haven speaks (`connection/initialize`).
pub const RACP_VERSION: &str = "1.0";
/// WebSocket close code: the device token was revoked.
pub const CLOSE_REVOKED: u16 = 4401;

/// A RACP endpoint: `wss://<host>[:port]/v1/racp/ws`, or plain `ws://` to
/// loopback for development and tests (same rule as the desktop QR parser).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub tls: bool,
    pub url: Url,
}

fn loopback(host: &str) -> bool {
    host == "localhost" || host == "[::1]" || host.starts_with("127.")
}

impl Endpoint {
    pub fn parse(s: &str) -> Option<Endpoint> {
        let (tls, rest) = match (s.strip_prefix("wss://"), s.strip_prefix("ws://")) {
            (Some(r), _) => (true, r),
            (_, Some(r)) => (false, r),
            _ => return None,
        };
        let url = Url::parse(&format!("{}://{rest}", if tls { "https" } else { "http" }))?;
        (url.path == WS_PATH && (tls || loopback(&url.host))).then_some(Endpoint { tls, url })
    }
}

/// A pairing code: the QR payload, the short form of it, or a bare `ppt1.` token plus a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingCode {
    pub url: String,
    pub token: String,
    pub spki: Option<[u8; 32]>,
    pub spki_next: Option<[u8; 32]>,
}

fn token_ok(t: &str) -> bool {
    t.strip_prefix(PAIRING_PREFIX).is_some_and(|r| {
        (16..=128).contains(&r.len())
            && r.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    })
}

/// A pin: SHA-256 of a SubjectPublicKeyInfo, base64 (standard or URL-safe).
pub fn parse_pin(s: &str) -> Option<[u8; 32]> {
    b64_decode(s)?.try_into().ok()
}

/// CRC-32 as in zip and PNG.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// The short form after its prefix: base64url of version `1`, the number of
/// pins (1 or 2), the expiry in Unix seconds (4 bytes, big endian), the token's
/// 32 bytes, the pins, the host with `:port` unless it is 443, and a CRC-32 of
/// all that (4 bytes, big endian). The CRC tells an incomplete copy from a
/// complete one; a forged code is up to the pins and the user to notice.
fn parse_short(code: &str, now: i64) -> Result<PairingCode, String> {
    let bad = "pairing code is damaged or incomplete";
    let bytes = b64_decode(code).ok_or(bad)?;
    let (b, crc) = bytes.split_last_chunk::<4>().ok_or(bad)?;
    if crc32(b) != u32::from_be_bytes(*crc) {
        return Err(bad.into());
    }
    if b.first() != Some(&1) {
        return Err("unsupported pairing code version".into());
    }
    let part = |at: usize| b.get(at..at + 32)?.try_into().ok();
    let pins = b.get(1).filter(|n| matches!(n, 1 | 2)).ok_or(bad)?;
    let host = b.get(38 + 32 * usize::from(*pins)..).ok_or(bad)?;
    let host = std::str::from_utf8(host).map_err(|_| bad)?;
    let url = ["wss://", host, WS_PATH].concat();
    // Also refuses a host that is more than a name and a port.
    Endpoint::parse(&url).ok_or(bad)?;
    let exp = b[2..6].iter().fold(0, |t, b| t << 8 | i64::from(*b));
    if exp <= now {
        return Err(EXPIRED.into());
    }
    let mut token = PAIRING_PREFIX.to_string();
    token.extend(b64(&b[6..38]).bytes().filter_map(|c| match c {
        b'=' => None,
        b'+' => Some('-'),
        b'/' => Some('_'),
        c => Some(c as char),
    }));
    Ok(PairingCode {
        url,
        token,
        spki: part(38),
        spki_next: if *pins == 2 { part(70) } else { None },
    })
}

const EXPIRED: &str = "pairing code expired; ask for a new one";

/// Parse a pairing code at time `now` (Unix seconds): `slyy_…`, or
/// `{"slyy":1,"url","token","exp"[,"spki"[,"spki_next"]]}`, where unknown keys
/// are ignored.
pub fn parse_pairing(code: &str, url: Option<&str>, now: i64) -> Result<PairingCode, String> {
    let code = code.trim();
    let short = code.strip_prefix(SHORT_PREFIX);
    if short.is_none() && !code.starts_with('{') {
        let url = url.ok_or("a bare pairing code needs the Slyyd URL")?;
        Endpoint::parse(url).ok_or("URL must be wss://<host>/v1/racp/ws")?;
        if !token_ok(code) {
            return Err("not a pairing code".into());
        }
        return Ok(PairingCode {
            url: url.to_string(),
            token: code.to_string(),
            spki: None,
            spki_next: None,
        });
    }
    if url.is_some() {
        return Err("url only goes with a bare pairing code".into());
    }
    if let Some(short) = short {
        return parse_short(short, now);
    }
    let v = json::parse(code).map_err(|_| "pairing code is not JSON")?;
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    if v.get("slyy").and_then(Value::as_f64) != Some(1.0) {
        return Err("unsupported pairing code version".into());
    }
    let url = s("url").filter(|u| Endpoint::parse(u).is_some());
    let url = url.ok_or("pairing URL must be wss://<host>/v1/racp/ws")?;
    let token = s("token")
        .filter(|t| token_ok(t))
        .ok_or("not a pairing code")?;
    let exp = s("exp")
        .and_then(parse_time)
        .ok_or("pairing code has no valid exp")?;
    if exp <= now {
        return Err(EXPIRED.into());
    }
    let pin = |k: &str| match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(x) => x
            .as_str()
            .and_then(parse_pin)
            .map(Some)
            .ok_or(format!("{k} is not a base64 SHA-256 pin")),
    };
    let (spki, spki_next) = (pin("spki")?, pin("spki_next")?);
    if spki.is_none() && spki_next.is_some() {
        return Err("spki_next without spki".into());
    }
    Ok(PairingCode {
        url: url.to_string(),
        token: token.to_string(),
        spki,
        spki_next,
    })
}

/// RFC 3339 / ISO 8601 date-time (`2026-12-04T10:00:00.000Z`, or an
/// offset) to Unix seconds.
pub fn parse_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let t = s.get(r)?;
        t.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| t.parse().ok())?
    };
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    if b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut i = 19;
    if b[i] == b'.' {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    let off = match &s[i..] {
        "Z" | "z" => 0,
        o if o.len() == 6 && matches!(b[i], b'+' | b'-') && b[i + 3] == b':' => {
            let m = num(i + 1..i + 3)? * 60 + num(i + 4..i + 6)?;
            if o.starts_with('-') {
                -m
            } else {
                m
            }
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + sec - off * 60)
}

/// Pin verdict for the server's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinCheck {
    /// Matches `spki` or `spki_next`.
    Match,
    /// No pin was recorded at pairing: WebPKI only.
    Unpinned,
    /// Pins recorded, key matches neither: refuse, re-pair needed.
    Mismatch,
}

pub fn check_pins(spki_der: &[u8], spki: Option<&[u8; 32]>, next: Option<&[u8; 32]>) -> PinCheck {
    if spki.is_none() && next.is_none() {
        return PinCheck::Unpinned;
    }
    let h = sha256(spki_der);
    if spki == Some(&h) || next == Some(&h) {
        PinCheck::Match
    } else {
        PinCheck::Mismatch
    }
}

fn der_len(n: usize, out: &mut Vec<u8>) {
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let b = (n as u32).to_be_bytes();
        let skip = b.iter().take_while(|x| **x == 0).count();
        out.push(0x80 | (4 - skip) as u8);
        out.extend_from_slice(&b[skip..]);
    }
}

fn der(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    der_len(body.len(), &mut v);
    v.extend_from_slice(body);
    v
}

/// SubjectPublicKeyInfo DER from a raw public key as Security.framework
/// exports it: an uncompressed EC point (P-256, P-384) or a PKCS#1
/// RSAPublicKey. `None` for other key types.
pub fn spki_from_raw(raw: &[u8]) -> Option<Vec<u8>> {
    const EC: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    const P256: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const P384: &[u8] = &[0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22];
    const RSA: &[u8] = &[
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00,
    ];
    let alg = match (raw.first(), raw.len()) {
        (Some(4), 65) => [EC, P256].concat(),
        (Some(4), 97) => [EC, P384].concat(),
        (Some(0x30), _) => RSA.to_vec(),
        _ => return None,
    };
    let mut bits = vec![0u8];
    bits.extend_from_slice(raw);
    Some(der(0x30, &[der(0x30, &alg), der(0x03, &bits)].concat()))
}

/// haven.v1 class → RACP class: v1 has fast and smart only (spec 001 step 5).
pub fn racp_class(c: &proto::ModelClass) -> Option<&'static str> {
    match c {
        proto::ModelClass::Fast => Some("fast"),
        proto::ModelClass::Smart => Some("smart"),
        _ => None,
    }
}

/// `params.context` (RACP `RequestContext`): the key is unique per request
/// and serves as both request id and idempotency key.
pub fn context(key: &str) -> Value {
    Value::obj([
        ("requestId", Value::str(key)),
        ("idempotencyKey", Value::str(key)),
    ])
}

/// `chat/stream` params → `completion/stream` params without `context`
/// (snake_case → camelCase: `max_tokens` → `maxTokens`). The messages are
/// rebuilt from the checked fields, so nothing unknown is passed on.
pub fn completion_stream(
    p: proto::ChatStreamParams,
    class: &str,
    app: &str,
) -> Vec<(String, Value)> {
    let messages = p
        .messages
        .into_iter()
        .map(|m| {
            Value::obj([
                ("role", Value::str(m.role.as_str())),
                ("content", Value::Str(m.content)),
            ])
        })
        .collect();
    let mut v = vec![
        ("class".to_string(), Value::str(class)),
        ("messages".to_string(), Value::Arr(messages)),
    ];
    if let Some(n) = p.max_tokens {
        v.push(("maxTokens".to_string(), Value::Num(n as f64)));
    }
    v.push(("app".to_string(), Value::str(app)));
    v
}

/// A RACP `RemoteError` as a haven.v1 error: code, message, `data.hint`
/// naming the RACP code (and whether it is retriable).
pub fn haven_error(e: &racp::RemoteError) -> proto::Error {
    use racp::error_code as r;
    let c = match e.code.as_str() {
        r::INVALID_ARGUMENT | r::PAYLOAD_TOO_LARGE | r::IDEMPOTENCY_CONFLICT => {
            code::INVALID_PARAMS
        }
        r::UNAUTHORIZED
        | r::FORBIDDEN
        | r::METHOD_NOT_FOUND
        | r::PROTOCOL_MISMATCH
        | r::AGENT_UNAVAILABLE => code::SLYYD_UNAVAILABLE,
        // Slyyd is there but offers no model for the class (e.g. no --model-smart): not "unavailable", or apps tell
        // the user the DART cannot be reached. Same answer Haven gives itself for vision/embed (server.rs).
        r::CAPABILITY_UNAVAILABLE => code::PROVIDER_ERROR,
        // slyyd U2. Not in RACP's list of codes yet; any string is valid there.
        "BUDGET_EXCEEDED" => code::BUDGET_EXCEEDED,
        _ => code::PROVIDER_ERROR,
    };
    let hint = if e.retriable {
        format!("{} (retriable)", e.code)
    } else {
        e.code.clone()
    };
    proto::Error {
        code: c,
        message: format!("Slyyd: {}", e.message),
        data: Some(proto::ErrorData {
            required: None,
            hint: Some(hint),
            retry_after: None,
            configured: (c == code::SLYYD_UNAVAILABLE).then_some(true),
        }),
    }
}

/// A RACP `RemoteError`, from the object itself (`completion/delta`
/// `error`) or from a JSON-RPC error carrying it in `data`. Lenient: a
/// server that leaves fields out still yields a usable error.
pub fn remote_error(err: &Value) -> racp::RemoteError {
    let e = err
        .get("data")
        .filter(|d| d.get("code").and_then(Value::as_str).is_some())
        .unwrap_or(err);
    let s = |k: &str| e.get(k).and_then(Value::as_str);
    racp::RemoteError {
        code: s("code").unwrap_or(racp::error_code::INTERNAL).to_string(),
        message: s("message").unwrap_or("error").to_string(),
        retriable: e.get("retriable").and_then(Value::as_bool) == Some(true),
        trace_id: String::new(),
        details: None,
    }
}

/// `completion/delta` params → `chat/delta` params for the app's `stream_id`.
pub fn chat_delta(stream_id: &str, p: &Value) -> Value {
    let error = p.get("error").map(|e| haven_error(&remote_error(e)));
    // Contract: error only with finish=error.
    let finish = match error {
        Some(_) => Some(proto::ChatDeltaParamsFinish::Error),
        None => p
            .get("finish")
            .and_then(Value::as_str)
            .map(proto::ChatDeltaParamsFinish::parse),
    };
    proto::ChatDeltaParams {
        stream_id: stream_id.to_string(),
        text: p.get("text").and_then(Value::as_str).map(str::to_string),
        finish,
        error,
    }
    .to_json()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_time_with_other_characters_is_refused() {
        // The offset has the right length in bytes, but not one byte per character.
        for s in [
            "+\u{e9}\u{e9}0",
            "+0\u{e9}:0",
            "-\u{20ac}:0",
            "+00:\u{e9}",
            "+\u{1f600}0",
        ] {
            assert_eq!(parse_time(&format!("2026-12-04T10:00:00{s}")), None, "{s}");
        }
        // Found by the nightly fuzz runs.
        for s in [
            "5027-04-22t22:20:11+2:\u{20b}z",
            "6666-02-18T03:31:21.12-8\u{3bc}03",
            "1265-06-12T20:47:10.24+\u{2001}0\t",
            "3964-08-16 07:07:00.107396607391+6\u{43e}0>",
        ] {
            assert_eq!(parse_time(s), None, "{s}");
        }
    }

    #[test]
    fn endpoints() {
        assert!(
            Endpoint::parse("wss://anna.wapsol.slyy.ai/v1/racp/ws")
                .unwrap()
                .tls
        );
        let e = Endpoint::parse("wss://h:8443/v1/racp/ws").unwrap();
        assert_eq!((e.url.port, e.url.host_header()), (8443, "h:8443".into()));
        assert!(!Endpoint::parse("ws://127.0.0.1:9/v1/racp/ws").unwrap().tls);
        assert!(Endpoint::parse("ws://dart.example.com/v1/racp/ws").is_none());
        assert!(Endpoint::parse("wss://h/other").is_none());
        assert!(Endpoint::parse("wss://h/v1/racp/ws?token=x").is_none());
        assert!(Endpoint::parse("https://h/v1/racp/ws").is_none());
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-04T10:00:00.000Z"), Some(1_796_378_400));
        assert_eq!(parse_time("2026-12-04T11:00:00+01:00"), Some(1_796_378_400));
        assert_eq!(parse_time("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert!(parse_time("2026-13-04T10:00:00Z").is_none());
        assert!(parse_time("2026-12-04").is_none());
        assert!(parse_time("2026-12-04T10:00:00").is_none());
        assert!(parse_time("2026-12-04T10:00:00.Z").is_none());
    }

    #[test]
    fn pairing_codes() {
        let now = 1_796_378_000;
        let pin = crate::crypto::b64(&[7u8; 32]);
        let qr = format!(
            r#"{{"slyy":1,"url":"wss://dart.example.com/v1/racp/ws","token":"ppt1.abcdefghijklmnop","exp":"2026-12-04T10:00:00.000Z","spki":"{pin}","spki_next":null}}"#
        );
        let p = parse_pairing(&qr, None, now).unwrap();
        assert_eq!(p.token, "ppt1.abcdefghijklmnop");
        assert_eq!(p.spki, Some([7u8; 32]));
        assert_eq!(p.spki_next, None);
        assert!(parse_pairing(&qr, None, now + 1000)
            .unwrap_err()
            .contains("expired"));
        assert!(parse_pairing(&qr.replace("ppt1.", "pdt1."), None, now).is_err());
        assert!(parse_pairing(&qr.replace("\"slyy\":1", "\"slyy\":2"), None, now).is_err());
        assert!(parse_pairing(&qr.replace(&pin, "short"), None, now).is_err());
        assert!(parse_pairing(&qr.replace("wss://", "ws://"), None, now).is_err());
        // Today's desktop QR has no pins: accepted, WebPKI only.
        let plain = r#"{"slyy":1,"url":"wss://d/v1/racp/ws","token":"ppt1.abcdefghijklmnop","exp":"2026-12-04T10:00:00Z"}"#;
        assert_eq!(parse_pairing(plain, None, now).unwrap().spki, None);
        let bare = parse_pairing("ppt1.abcdefghijklmnop", Some("wss://d/v1/racp/ws"), now);
        assert_eq!(bare.unwrap().url, "wss://d/v1/racp/ws");
        assert!(parse_pairing("ppt1.abcdefghijklmnop", None, now).is_err());
    }

    /// Made with a separate encoder. slyyd's tests (`pairing_code.rs`) hold
    /// the first two as what it issues.
    const SHORT: &str = "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICc2x5eS5leGFtcGxlLmNvbX7brmM";
    const ONE_PIN: &str = "slyy_AQHypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAXNseXkuZXhhbXBsZS5jb21pgSBn";
    /// Another port, and a token with `-` and `_` in it.
    const PORT: &str = "slyy_AQLypSOA----____ABD7777___8AEPvvvv___wAQ----____ABABAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICZGFydC5leGFtcGxlLmNvbTo4NDQznU7iEQ";
    const VERSION_2: &str = "slyy_AgLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICc2x5eS5leGFtcGxlLmNvbShAalA";
    /// No host, a path, a user name, a query, a port that does not exist, a
    /// letter outside ASCII, a zero byte; no pin, three pins.
    const BAD: [&str; 9] = [
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICEyXpNw",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICYS5leGFtcGxlL3ghqzew",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICdXNlckBhLmV4YW1wbGU0ufe6",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICYS5leGFtcGxlP3hraSXh",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICYS5leGFtcGxlOjk5OTk53RiZuA",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICw6QuZXhhbXBsZS0sfiE",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICYQBi8HQXlQ",
        "slyy_AQDypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh9zbHl5LmV4YW1wbGUuY29teN95dw",
        "slyy_AQPypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQFzbHl5LmV4YW1wbGUuY29tqXgiww",
    ];

    #[test]
    fn short_pairing_codes() {
        let exp = 4_070_908_800;
        let p = parse_pairing(&format!(" {SHORT}\n"), None, exp - 1).unwrap();
        let token = "ppt1.AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
        assert_eq!(p.url, "wss://slyy.example.com/v1/racp/ws");
        assert_eq!(p.token, token);
        assert_eq!((p.spki, p.spki_next), (Some([1; 32]), Some([2; 32])));
        let p = parse_pairing(ONE_PIN, None, 0).unwrap();
        assert_eq!((p.spki, p.spki_next), (Some([1; 32]), None));
        let p = parse_pairing(PORT, None, 0).unwrap();
        assert_eq!(p.url, "wss://dart.example.com:8443/v1/racp/ws");
        assert_eq!(p.token, "ppt1.----____ABD7777___8AEPvvvv___wAQ----____ABA");

        let error = |code: &str, now| parse_pairing(code, None, now).unwrap_err();
        assert!(error(SHORT, exp).contains("pairing code expired"));
        assert!(error(VERSION_2, 0).contains("unsupported pairing code version"));
        assert!(parse_pairing(SHORT, Some("wss://d/v1/racp/ws"), 0).is_err());
        for code in BAD {
            assert!(error(code, 0).contains("pairing code"), "{code}");
        }
    }

    #[test]
    fn a_damaged_short_pairing_code_is_refused() {
        for n in 0..SHORT.len() {
            assert!(parse_pairing(&SHORT[..n], None, 0).is_err(), "{n}");
            let other = if SHORT.as_bytes()[n] == b'x' {
                "y"
            } else {
                "x"
            };
            let code = format!("{}{other}{}", &SHORT[..n], &SHORT[n + 1..]);
            assert!(parse_pairing(&code, None, 0).is_err(), "{code}");
        }
        assert!(parse_pairing(&format!("{SHORT}A"), None, 0).is_err());
        assert!(parse_pairing(&SHORT.replace('_', "-"), None, 0).is_err());
    }

    #[test]
    fn a_short_pairing_code_of_any_length_is_read_safely() {
        let mut body = b64_decode(&SHORT[SHORT_PREFIX.len()..]).unwrap();
        body.truncate(body.len() - 4);
        // Shorter than that there is no room for the pins and a host.
        for (pins, least) in [(0, usize::MAX), (1, 71), (2, 103), (255, usize::MAX)] {
            body[1] = pins;
            for n in 0..=body.len() {
                let mut b = body[..n].to_vec();
                b.extend(crc32(&b).to_be_bytes());
                let code = format!("{SHORT_PREFIX}{}", b64(&b));
                let ok = parse_pairing(&code, None, 0).is_ok();
                assert!(n >= least || !ok, "{pins} pins, {n} bytes");
            }
        }
    }

    // Keys made with `openssl ecparam` / `openssl genrsa`; the DER is
    // `openssl ... -pubout -outform DER`, the raw form what SecKey exports.
    const EC256: &str = "3059301306072a8648ce3d020106082a8648ce3d030107034200040c55d8fd1f154a9d669aab02f11b3c30e531d8ba81e01e3c2b1b9e0da4ac965469fa2589616445431bb0e6116510f6f8c99c45e5b557ef28b482abacab5eb799";
    const EC384: &str = "3076301006072a8648ce3d020106052b81040022036200045fe687945f808fa188536943de8342b26623b58c0009e1afbdf9f6aa6dee3d4c8e44b3fdf94cdaf6c874685606fe9203d1ef6d61f78557bf646f4723c8ad2c339e4124b1a2be135950cf8133b16a0c18fb9a5b41ddbb322fc14d59183bb41a4b";
    const RSA1024: &str = "30819f300d06092a864886f70d010101050003818d0030818902818100e0acdd94aaef3be716587ff1e6a0e618181b250d16a8fb68bd957c5997e7f89755ac97d9831b6aa4b1f6085057cff8d1b9f9d1092f16bbeff55105b94a5ff21729a5ffd36df84d28098b0af8f60733e37e19ceef6503c93e240f288369de7bc1baf51e4c4bc119a6c72ad36be77d04cdf773fa4179ac1bf7d6183684967fccd50203010001";

    #[test]
    fn spki_from_raw_keys() {
        for (spki, raw_at) in [(EC256, 26), (EC384, 23), (RSA1024, 22)] {
            let spki = unhex(spki);
            assert_eq!(spki_from_raw(&spki[raw_at..]).unwrap(), spki);
        }
        // 2048-bit RSA: long-form lengths (0x82) at every level.
        let mut pkcs1 = vec![0x30, 0x82, 0x01, 0x0a];
        pkcs1.resize(270, 0x11);
        let spki = spki_from_raw(&pkcs1).unwrap();
        // Prefix of a real 2048-bit key's SPKI (`openssl genrsa 2048`).
        assert_eq!(
            spki[..28],
            unhex("30820122300d06092a864886f70d01010105000382010f003082010a")[..]
        );
        assert_eq!(spki.len(), 294);
        assert!(spki_from_raw(&[4u8; 33]).is_none());
    }

    #[test]
    fn pins() {
        let der = unhex(EC256);
        let good = sha256(&der);
        let other = [1u8; 32];
        assert_eq!(check_pins(&der, None, None), PinCheck::Unpinned);
        assert_eq!(check_pins(&der, Some(&good), None), PinCheck::Match);
        assert_eq!(check_pins(&der, Some(&other), Some(&good)), PinCheck::Match);
        assert_eq!(check_pins(&der, Some(&other), None), PinCheck::Mismatch);
        assert_eq!(
            check_pins(&der, Some(&other), Some(&other)),
            PinCheck::Mismatch
        );
        assert_eq!(
            crate::crypto::hex(&good),
            "d9181cbeed0267ea6ab0e69b69e1637c24e73450c0949f9bf8246446e608f7aa"
        );
    }

    #[test]
    fn mapping() {
        let p = proto::ChatStreamParams::from_json(
            &json::parse(
                r#"{"class":"fast","messages":[{"role":"user","content":"hi"}],"max_tokens":5}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let class = racp_class(p.class.as_ref().unwrap()).unwrap();
        let v = Value::Obj(completion_stream(p, class, "exe:/app"));
        assert_eq!(
            v.to_json(),
            r#"{"class":"fast","messages":[{"role":"user","content":"hi"}],"maxTokens":5,"app":"exe:/app"}"#
        );
        assert_eq!(
            context("k1").to_json(),
            r#"{"requestId":"k1","idempotencyKey":"k1"}"#
        );
        assert!(racp_class(&proto::ModelClass::Vision).is_none());
        assert!(racp_class(&proto::ModelClass::Embed).is_none());

        let d = json::parse(r#"{"streamId":"x","finish":"error","error":{"code":"RATE_LIMITED","message":"4 open","retriable":true,"traceId":"t"}}"#).unwrap();
        let v = chat_delta("s1", &d).to_json();
        assert!(v.contains(r#""stream_id":"s1""#), "{v}");
        assert!(v.contains(r#""code":-32006"#), "{v}");
        assert!(v.contains("RATE_LIMITED (retriable)"), "{v}");
        let e = remote_error(&json::parse(r#"{"code":-32601,"message":"nope"}"#).unwrap());
        assert_eq!(e.code, "INTERNAL");
        let e = remote_error(
            &json::parse(r#"{"code":-32601,"message":"m","data":{"code":"METHOD_NOT_FOUND","message":"m","retriable":false,"traceId":"t"}}"#).unwrap(),
        );
        assert_eq!(haven_error(&e).code, code::SLYYD_UNAVAILABLE);
        // A DART without a model for the class: the link is fine, so no data.configured, and the hint names it.
        let e = remote_error(
            &json::parse(r#"{"code":-32000,"message":"class smart not offered","data":{"code":"CAPABILITY_UNAVAILABLE","message":"m","retriable":false,"traceId":"t"}}"#).unwrap(),
        );
        let v = haven_error(&e).to_json().to_json();
        assert!(
            v.contains(r#""code":-32006"#) && v.contains(r#""hint":"CAPABILITY_UNAVAILABLE""#),
            "{v}"
        );
        assert!(!v.contains("configured"), "{v}");
        // Slyyd's spec (U2) names the code; the app says "AI budget reached".
        let e = remote_error(
            &json::parse(r#"{"code":-32000,"message":"m","data":{"code":"BUDGET_EXCEEDED","message":"m","retriable":false,"traceId":"t"}}"#).unwrap(),
        );
        assert_eq!(haven_error(&e).code, code::BUDGET_EXCEEDED);
    }
}
