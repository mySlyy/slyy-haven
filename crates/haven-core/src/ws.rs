//! WebSocket client pieces (RFC 6455) for the RACP link: upgrade request and
//! check, masked client frames, and an incremental frame decoder with a
//! message size cap. Text frames only (RACP sends one JSON-RPC message per
//! text frame). Transport and randomness come from the caller, so this stays
//! dependency-free and testable without sockets.

use crate::crypto::{b64, sha1};
use crate::http::{self, Head, Url};
use std::io::{self, Write};

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub const OP_CONT: u8 = 0;
pub const OP_TEXT: u8 = 1;
pub const OP_BINARY: u8 = 2;
pub const OP_CLOSE: u8 = 8;
pub const OP_PING: u8 = 9;
pub const OP_PONG: u8 = 10;

/// Close codes Haven sends.
pub const CLOSE_NORMAL: u16 = 1000;
pub const CLOSE_PROTOCOL: u16 = 1002;
pub const CLOSE_UNSUPPORTED: u16 = 1003;
pub const CLOSE_BAD_DATA: u16 = 1007;
pub const CLOSE_TOO_BIG: u16 = 1009;

/// `Sec-WebSocket-Key` from 16 random bytes.
pub fn client_key(nonce: &[u8; 16]) -> String {
    b64(nonce)
}

/// The `Sec-WebSocket-Accept` a server must answer for `key`.
pub fn accept_key(key: &str) -> String {
    b64(&sha1(format!("{key}{GUID}").as_bytes()))
}

/// Write the upgrade request. The bearer goes in a header, never the URL.
pub fn write_upgrade<W: Write>(
    w: &mut W,
    url: &Url,
    key: &str,
    protocol: &str,
    bearer: &str,
) -> io::Result<()> {
    let auth = format!("Bearer {bearer}");
    http::write_request(
        w,
        "GET",
        url,
        &[
            ("Upgrade", "websocket"),
            ("Connection", "Upgrade"),
            ("Sec-WebSocket-Key", key),
            ("Sec-WebSocket-Version", "13"),
            ("Sec-WebSocket-Protocol", protocol),
            ("Authorization", &auth),
        ],
        b"",
    )
}

fn has_token(v: Option<&str>, token: &str) -> bool {
    v.is_some_and(|v| v.split(',').any(|p| p.trim().eq_ignore_ascii_case(token)))
}

/// Why an upgrade failed. `Status` carries a non-101 HTTP status (401: the
/// token was refused).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeError {
    Status(u16),
    Bad(&'static str),
}

pub fn check_upgrade(head: &Head, key: &str, protocol: &str) -> Result<(), UpgradeError> {
    use UpgradeError::Bad;
    if head.status != 101 {
        return Err(UpgradeError::Status(head.status));
    }
    if !has_token(head.header("upgrade"), "websocket")
        || !has_token(head.header("connection"), "upgrade")
    {
        return Err(Bad("not a WebSocket upgrade"));
    }
    if head.header("sec-websocket-accept") != Some(accept_key(key).as_str()) {
        return Err(Bad("wrong Sec-WebSocket-Accept"));
    }
    if head.header("sec-websocket-protocol") != Some(protocol) {
        return Err(Bad("server did not select the RACP subprotocol"));
    }
    // No extension was offered, so none may be used.
    if head.header("sec-websocket-extensions").is_some() {
        return Err(Bad("unexpected WebSocket extension"));
    }
    Ok(())
}

/// One complete client frame (FIN set), masked with `mask`.
pub fn encode(op: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let n = payload.len();
    let mut f = Vec::with_capacity(n + 14);
    f.push(0x80 | op);
    if n < 126 {
        f.push(0x80 | n as u8);
    } else if n <= 0xffff {
        f.push(0x80 | 126);
        f.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        f.push(0x80 | 127);
        f.extend_from_slice(&(n as u64).to_be_bytes());
    }
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i & 3]));
    f
}

/// A close frame payload: code + reason (reason cut to fit a control frame).
pub fn close_payload(code: u16, reason: &str) -> Vec<u8> {
    let mut p = code.to_be_bytes().to_vec();
    let mut r = reason;
    while r.len() > 123 {
        let mut end = 123;
        while !r.is_char_boundary(end) {
            end -= 1;
        }
        r = &r[..end];
    }
    p.extend_from_slice(r.as_bytes());
    p
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Text(String),
    Ping(Vec<u8>),
    Pong,
    /// Close code (none if the peer sent an empty close) and reason.
    Close(Option<u16>, String),
}

/// A protocol violation by the server; `close` is the code to close with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsError {
    pub close: u16,
    pub msg: &'static str,
}

fn fail<T>(close: u16, msg: &'static str) -> Result<T, WsError> {
    Err(WsError { close, msg })
}

/// Incremental server-frame decoder: feed bytes as they arrive, take whole
/// messages out. Fragments are reassembled; a message larger than `max`
/// bytes is an error before its payload is buffered.
pub struct Decoder {
    buf: Vec<u8>,
    msg: Vec<u8>,
    in_msg: bool,
    max: usize,
}

impl Decoder {
    pub fn new(max: usize) -> Decoder {
        Decoder {
            buf: Vec::new(),
            msg: Vec::new(),
            in_msg: false,
            max,
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn next_msg(&mut self) -> Result<Option<Msg>, WsError> {
        loop {
            let b = &self.buf;
            if b.len() < 2 {
                return Ok(None);
            }
            let (fin, op) = (b[0] & 0x80 != 0, b[0] & 0x0f);
            if b[0] & 0x70 != 0 {
                return fail(CLOSE_PROTOCOL, "reserved bits set");
            }
            if b[1] & 0x80 != 0 {
                return fail(CLOSE_PROTOCOL, "masked server frame");
            }
            let (len, hdr) = match b[1] & 0x7f {
                126 if b.len() >= 4 => (u16::from_be_bytes([b[2], b[3]]) as u64, 4),
                127 if b.len() >= 10 => {
                    let mut x = [0u8; 8];
                    x.copy_from_slice(&b[2..10]);
                    (u64::from_be_bytes(x), 10)
                }
                126 | 127 => return Ok(None),
                n => (n as u64, 2),
            };
            let control = op >= 8;
            if control && (!fin || len > 125) {
                return fail(CLOSE_PROTOCOL, "bad control frame");
            }
            if !control && len.saturating_add(self.msg.len() as u64) > self.max as u64 {
                return fail(CLOSE_TOO_BIG, "message too large");
            }
            let end = hdr + len as usize;
            if b.len() < end {
                return Ok(None);
            }
            let payload: Vec<u8> = self.buf[hdr..end].to_vec();
            self.buf.drain(..end);
            match op {
                OP_PING => return Ok(Some(Msg::Ping(payload))),
                OP_PONG => return Ok(Some(Msg::Pong)),
                OP_CLOSE => {
                    return match payload.len() {
                        0 => Ok(Some(Msg::Close(None, String::new()))),
                        1 => fail(CLOSE_PROTOCOL, "bad close frame"),
                        _ => {
                            let code = u16::from_be_bytes([payload[0], payload[1]]);
                            let reason = String::from_utf8_lossy(&payload[2..]).into_owned();
                            Ok(Some(Msg::Close(Some(code), reason)))
                        }
                    }
                }
                OP_BINARY => return fail(CLOSE_UNSUPPORTED, "binary frames are not accepted"),
                OP_TEXT if self.in_msg => {
                    return fail(CLOSE_PROTOCOL, "new message inside fragments")
                }
                OP_CONT if !self.in_msg => return fail(CLOSE_PROTOCOL, "stray continuation"),
                OP_TEXT | OP_CONT => {
                    self.msg.extend_from_slice(&payload);
                    self.in_msg = !fin;
                    if fin {
                        let m = std::mem::take(&mut self.msg);
                        return match String::from_utf8(m) {
                            Ok(s) => Ok(Some(Msg::Text(s))),
                            Err(_) => fail(CLOSE_BAD_DATA, "text frame is not UTF-8"),
                        };
                    }
                }
                _ => return fail(CLOSE_PROTOCOL, "unknown opcode"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn accept_key_rfc6455_example() {
        // RFC 6455 §1.3.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(client_key(b"the sample nonce"), "dGhlIHNhbXBsZSBub25jZQ==");
    }

    #[test]
    fn masking_rfc6455_example() {
        // RFC 6455 §5.7: masked "Hello" with mask 37 fa 21 3d.
        let f = encode(OP_TEXT, b"Hello", [0x37, 0xfa, 0x21, 0x3d]);
        assert_eq!(
            f,
            [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58]
        );
        let long = encode(OP_TEXT, &[0u8; 300], [0; 4]);
        assert_eq!(&long[..4], &[0x81, 0xfe, 0x01, 0x2c]);
        let huge = encode(OP_TEXT, &vec![0u8; 70_000], [0; 4]);
        assert_eq!(&huge[..10], &[0x81, 0xff, 0, 0, 0, 0, 0, 1, 0x11, 0x70]);
    }

    #[test]
    fn upgrade_request_and_check() {
        let url = Url::parse("https://dart.example.com/v1/racp/ws").unwrap();
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let mut out = Vec::new();
        write_upgrade(&mut out, &url, key, "pi-racp.v1.jsonrpc", "pdt1.abc").unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("GET /v1/racp/ws HTTP/1.1\r\nHost: dart.example.com\r\n"));
        assert!(s.contains("Authorization: Bearer pdt1.abc\r\n"));
        assert!(s.contains("Sec-WebSocket-Protocol: pi-racp.v1.jsonrpc\r\n"));
        assert!(!s.contains("Connection: close"));

        let reply = |extra: &str| {
            let raw = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n{extra}\r\n");
            http::read_head(&mut BufReader::new(Cursor::new(raw.into_bytes()))).unwrap()
        };
        let p = "pi-racp.v1.jsonrpc";
        assert_eq!(
            check_upgrade(
                &reply("Sec-WebSocket-Protocol: pi-racp.v1.jsonrpc\r\n"),
                key,
                p
            ),
            Ok(())
        );
        assert!(check_upgrade(&reply(""), key, p).is_err(), "no subprotocol");
        assert!(check_upgrade(
            &reply("Sec-WebSocket-Protocol: pi-racp.v1.jsonrpc\r\n"),
            "AAAAAAAAAAAAAAAAAAAAAA==",
            p
        )
        .is_err());
        let h = http::read_head(&mut BufReader::new(Cursor::new(
            b"HTTP/1.1 401 Unauthorized\r\n\r\n".to_vec(),
        )))
        .unwrap();
        assert_eq!(check_upgrade(&h, key, p), Err(UpgradeError::Status(401)));
    }

    fn frame(fin: bool, op: u8, payload: &[u8]) -> Vec<u8> {
        let mut f = vec![if fin { 0x80 } else { 0 } | op];
        if payload.len() < 126 {
            f.push(payload.len() as u8);
        } else {
            f.push(126);
            f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        f.extend_from_slice(payload);
        f
    }

    #[test]
    fn decoder_reassembles_and_interleaves_control() {
        let mut d = Decoder::new(1024);
        let mut bytes = frame(false, OP_TEXT, b"{\"a\":");
        bytes.extend(frame(true, OP_PING, b"p"));
        bytes.extend(frame(true, OP_CONT, b"1}"));
        bytes.extend(frame(
            true,
            OP_CLOSE,
            &close_payload(4401, "device revoked"),
        ));
        // Byte by byte: partial frames wait for more.
        let mut got = Vec::new();
        for b in bytes {
            d.push(&[b]);
            while let Some(m) = d.next_msg().unwrap() {
                got.push(m);
            }
        }
        assert_eq!(
            got,
            vec![
                Msg::Ping(b"p".to_vec()),
                Msg::Text("{\"a\":1}".into()),
                Msg::Close(Some(4401), "device revoked".into()),
            ]
        );
    }

    #[test]
    fn decoder_rejects_violations() {
        let err = |bytes: Vec<u8>| {
            let mut d = Decoder::new(16);
            d.push(&bytes);
            d.next_msg().unwrap_err().close
        };
        assert_eq!(err(frame(true, OP_TEXT, &[b'x'; 17])), CLOSE_TOO_BIG);
        let mut two = frame(false, OP_TEXT, &[b'x'; 10]);
        two.extend(frame(true, OP_CONT, &[b'x'; 10]));
        assert_eq!(err(two), CLOSE_TOO_BIG);
        assert_eq!(err(frame(true, OP_BINARY, b"x")), CLOSE_UNSUPPORTED);
        assert_eq!(err(frame(true, OP_CONT, b"x")), CLOSE_PROTOCOL);
        assert_eq!(err(frame(false, OP_PING, b"x")), CLOSE_PROTOCOL);
        assert_eq!(err(frame(true, OP_TEXT, &[0xff])), CLOSE_BAD_DATA);
        assert_eq!(err(vec![0x81, 0x81, 0, 0, 0, 0, b'x']), CLOSE_PROTOCOL);
        assert_eq!(err(vec![0xc1, 0x01, b'x']), CLOSE_PROTOCOL);
        // The size cap applies before the payload arrives.
        let mut d = Decoder::new(16);
        d.push(&[0x81, 127, 0, 0, 0, 1, 0, 0, 0, 0]);
        assert_eq!(d.next_msg().unwrap_err().close, CLOSE_TOO_BIG);
    }

    #[test]
    fn close_reason_is_cut_on_char_boundary() {
        let p = close_payload(1000, &"é".repeat(100));
        assert!(p.len() <= 125);
        assert!(std::str::from_utf8(&p[2..]).is_ok());
    }
}
