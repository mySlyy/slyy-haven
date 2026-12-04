//! Minimal HTTP/1.1 client pieces: URL split, request writer, response head
//! parser. Used for the proxy CONNECT today and, in phase 3, for the
//! WebSocket upgrade of the RACP connection (no HTTP bodies are read).
//! Transport-agnostic: works over any `Write` / `BufRead` (TLS or plain).
//! Responses come from the network, so every size is capped.

use std::io::{self, BufRead, Write};

pub const MAX_HEAD: usize = 64 * 1024;

/// Host names Haven connects to: letters, digits, `.`, `-`, or an IPv6
/// literal in brackets; at most 253 bytes. Shared by URLs and the Slyyd setting.
pub fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-[]:".contains(&c))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// Path plus query, always starting with '/'.
    pub path: String,
}

impl Url {
    pub fn parse(s: &str) -> Option<Url> {
        let (https, rest) = if let Some(r) = s.strip_prefix("https://") {
            (true, r)
        } else {
            (false, s.strip_prefix("http://")?)
        };
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        if authority.is_empty() || authority.contains('@') {
            return None; // userinfo in URLs is never used by Haven
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => (h, p.parse().ok()?),
            _ => (authority, if https { 443 } else { 80 }),
        };
        if !valid_host(host) {
            return None;
        }
        Some(Url {
            https,
            host: host.to_ascii_lowercase(),
            port,
            path: path.to_string(),
        })
    }

    /// Host header value (port omitted when default).
    pub fn host_header(&self) -> String {
        let default = if self.https { 443 } else { 80 };
        if self.port == default {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn header_safe(s: &str) -> bool {
    !s.bytes().any(|c| c == b'\r' || c == b'\n' || c == 0)
}

/// Write a request. `headers` must not contain Host or Content-Length. Without
/// a `Connection` header the request asks for `Connection: close`; the
/// WebSocket upgrade passes its own (`Connection: Upgrade`).
pub fn write_request<W: Write>(
    w: &mut W,
    method: &str,
    url: &Url,
    headers: &[(&str, &str)],
    body: &[u8],
) -> io::Result<()> {
    let bad = |m| io::Error::new(io::ErrorKind::InvalidInput, m);
    if !header_safe(&url.path) || url.path.contains(' ') {
        return Err(bad("bad path"));
    }
    let mut head = format!(
        "{method} {} HTTP/1.1\r\nHost: {}\r\n",
        url.path,
        url.host_header()
    );
    let mut connection = false;
    for (k, v) in headers {
        if !header_safe(k) || !header_safe(v) || k.contains(':') {
            return Err(bad("bad header"));
        }
        connection |= k.eq_ignore_ascii_case("connection");
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    if !body.is_empty() || method == "POST" || method == "PUT" {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if !connection {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    w.write_all(head.as_bytes())?;
    w.write_all(body)?;
    w.flush()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub status: u16,
    /// Header names lower-cased.
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn read_line_capped<R: BufRead>(r: &mut R, out: &mut Vec<u8>, cap: usize) -> io::Result<usize> {
    let start = out.len();
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            return Ok(out.len() - start);
        }
        let (n, done) = match buf.iter().position(|&c| c == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        if out.len() - start + n > cap {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
        out.extend_from_slice(&buf[..n]);
        r.consume(n);
        if done {
            return Ok(out.len() - start);
        }
    }
}

/// Read status line and headers. Skips 1xx interim responses except 101.
pub fn read_head<R: BufRead>(r: &mut R) -> io::Result<Head> {
    let bad = |m| io::Error::new(io::ErrorKind::InvalidData, m);
    loop {
        let mut total = 0usize;
        let mut line = Vec::new();
        total += read_line_capped(r, &mut line, MAX_HEAD)?;
        let status_line = std::str::from_utf8(&line).map_err(|_| bad("bad status line"))?;
        let mut parts = status_line.trim_end().splitn(3, ' ');
        let version = parts.next().unwrap_or("");
        if !version.starts_with("HTTP/1.") {
            return Err(bad("not HTTP/1.x"));
        }
        let status: u16 = parts
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| bad("bad status"))?;
        let mut headers = Vec::new();
        loop {
            line.clear();
            let n = read_line_capped(r, &mut line, MAX_HEAD)?;
            total += n;
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "eof in headers",
                ));
            }
            if total > MAX_HEAD {
                return Err(bad("headers too large"));
            }
            let l = std::str::from_utf8(&line)
                .map_err(|_| bad("bad header"))?
                .trim_end_matches(['\r', '\n']);
            if l.is_empty() {
                break;
            }
            let (k, v) = l.split_once(':').ok_or_else(|| bad("bad header"))?;
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
        // Interim replies (100 Continue, 103 Early Hints) are skipped; 101
        // Switching Protocols is final: it answers the WebSocket upgrade.
        if (100..200).contains(&status) && status != 101 {
            continue;
        }
        return Ok(Head { status, headers });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn url() {
        let u = Url::parse("https://dart.example.com/v1/run?x=1").unwrap();
        assert_eq!(
            (u.https, u.host.as_str(), u.port, u.path.as_str()),
            (true, "dart.example.com", 443, "/v1/run?x=1")
        );
        let u = Url::parse("http://localhost:7443").unwrap();
        assert_eq!(
            (u.port, u.path.as_str(), u.host_header()),
            (7443, "/", "localhost:7443".to_string())
        );
        assert!(Url::parse("ftp://x").is_none());
        assert!(Url::parse("https://user@host/").is_none());
        assert!(Url::parse("https://ho st/").is_none());
    }

    #[test]
    fn request_rejects_injection() {
        let u = Url::parse("https://h/p").unwrap();
        let mut out = Vec::new();
        assert!(write_request(&mut out, "GET", &u, &[("x", "a\r\nInjected: 1")], b"").is_err());
        out.clear();
        write_request(&mut out, "POST", &u, &[("x-request-id", "k")], b"{}").unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with(
            "POST /p HTTP/1.1\r\nHost: h\r\nx-request-id: k\r\nContent-Length: 2\r\n"
        ));
        assert!(s.ends_with("\r\n\r\n{}"));
    }

    #[test]
    fn upgrade_keeps_callers_connection_header() {
        let u = Url::parse("https://dart.example.com/racp").unwrap();
        let mut out = Vec::new();
        write_request(
            &mut out,
            "GET",
            &u,
            &[("Connection", "Upgrade"), ("Upgrade", "websocket")],
            b"",
        )
        .unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("Connection: Upgrade\r\n"));
        assert!(!s.contains("Connection: close"));
        assert!(s.ends_with("\r\n\r\n"));
    }

    #[test]
    fn head_parsing_and_caps() {
        let raw = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nX-A: b\r\n\r\nframes";
        let mut r = BufReader::new(Cursor::new(raw.to_vec()));
        let head = read_head(&mut r).unwrap();
        assert_eq!(head.status, 101);
        assert_eq!(head.header("x-a"), Some("b"));
        assert_eq!(head.header("upgrade"), Some("websocket"));

        let big = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert!(read_head(&mut BufReader::new(Cursor::new(big.into_bytes()))).is_err());
        assert!(read_head(&mut BufReader::new(Cursor::new(
            b"SSH-2.0\r\n\r\n".to_vec()
        )))
        .is_err());
    }

    #[test]
    fn hosts() {
        assert!(valid_host("dart.example.com"));
        assert!(valid_host("[::1]"));
        assert!(!valid_host(""));
        assert!(!valid_host("bad host"));
        assert!(!valid_host(&"a".repeat(254)));
    }
}
