//! Minimal HTTP/1.1 client pieces: URL split, request writer, response head
//! parser and body readers (Content-Length, chunked, until-close).
//! Transport-agnostic: works over any `Read + Write` (TLS or plain).
//! Responses come from the network, so every size is capped.

use std::io::{self, BufRead, Read, Write};

pub const MAX_HEAD: usize = 64 * 1024;
const MAX_CHUNK_LINE: usize = 1024;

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
        if host.is_empty()
            || !host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-[]:".contains(&c))
        {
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

/// Write a request. `headers` must not contain Host, Content-Length or Connection.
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
    for (k, v) in headers {
        if !header_safe(k) || !header_safe(v) || k.contains(':') {
            return Err(bad("bad header"));
        }
        head.push_str(k);
        head.push_str(": ");
        head.push_str(v);
        head.push_str("\r\n");
    }
    if !body.is_empty() || method == "POST" || method == "PUT" {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("Connection: close\r\n\r\n");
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

/// Read status line and headers. Skips 1xx interim responses.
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
        if (100..200).contains(&status) {
            continue;
        }
        return Ok(Head { status, headers });
    }
}

/// Body reader chosen from the response head.
pub enum Body<R> {
    Length(R, u64),
    Chunked(R, ChunkState),
    Close(R),
}

pub struct ChunkState {
    remaining: u64,
    done: bool,
}

impl<R: BufRead> Body<R> {
    pub fn new(r: R, head: &Head) -> io::Result<Body<R>> {
        if head
            .header("transfer-encoding")
            .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
        {
            Ok(Body::Chunked(
                r,
                ChunkState {
                    remaining: 0,
                    done: false,
                },
            ))
        } else if let Some(l) = head.header("content-length") {
            let n = l
                .parse()
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad content-length"))?;
            Ok(Body::Length(r, n))
        } else {
            Ok(Body::Close(r))
        }
    }

    /// Read the whole body, failing past `cap` bytes.
    pub fn read_capped(&mut self, cap: usize) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let n = self.read(&mut buf)?;
            if n == 0 {
                return Ok(out);
            }
            if out.len() + n > cap {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "body too large"));
            }
            out.extend_from_slice(&buf[..n]);
        }
    }
}

impl<R: BufRead> Read for Body<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Body::Close(r) => r.read(out),
            Body::Length(r, left) => {
                if *left == 0 || out.is_empty() {
                    return Ok(0);
                }
                let want = (*left).min(out.len() as u64) as usize;
                let n = r.read(&mut out[..want])?;
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short body"));
                }
                *left -= n as u64;
                Ok(n)
            }
            Body::Chunked(r, st) => {
                if st.done || out.is_empty() {
                    return Ok(0);
                }
                if st.remaining == 0 {
                    let mut line = Vec::new();
                    if read_line_capped(r, &mut line, MAX_CHUNK_LINE)? == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "eof in chunk size",
                        ));
                    }
                    let s = std::str::from_utf8(&line).unwrap_or("");
                    let size = s.trim_end().split(';').next().unwrap_or("").trim();
                    let size = u64::from_str_radix(size, 16).map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidData, "bad chunk size")
                    })?;
                    if size == 0 {
                        // Trailers until empty line.
                        loop {
                            line.clear();
                            let n = read_line_capped(r, &mut line, MAX_HEAD)?;
                            if n == 0 || line == b"\r\n" || line == b"\n" {
                                break;
                            }
                        }
                        st.done = true;
                        return Ok(0);
                    }
                    st.remaining = size;
                }
                let want = st.remaining.min(out.len() as u64) as usize;
                let n = r.read(&mut out[..want])?;
                if n == 0 {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof in chunk"));
                }
                st.remaining -= n as u64;
                if st.remaining == 0 {
                    let mut crlf = Vec::new();
                    read_line_capped(r, &mut crlf, 2)?;
                    if crlf != b"\r\n" && crlf != b"\n" {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "missing chunk CRLF",
                        ));
                    }
                }
                Ok(n)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn url() {
        let u = Url::parse("https://api.anthropic.com/v1/messages?x=1").unwrap();
        assert_eq!(
            (u.https, u.host.as_str(), u.port, u.path.as_str()),
            (true, "api.anthropic.com", 443, "/v1/messages?x=1")
        );
        let u = Url::parse("http://localhost:11434").unwrap();
        assert_eq!(
            (u.port, u.path.as_str(), u.host_header()),
            (11434, "/", "localhost:11434".to_string())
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
        write_request(&mut out, "POST", &u, &[("x-api-key", "k")], b"{}").unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(
            s.starts_with("POST /p HTTP/1.1\r\nHost: h\r\nx-api-key: k\r\nContent-Length: 2\r\n")
        );
        assert!(s.ends_with("\r\n\r\n{}"));
    }

    #[test]
    fn chunked_body() {
        let raw = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX-A: b\r\n\r\n5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\nT: x\r\n\r\n";
        let mut r = BufReader::new(Cursor::new(raw.to_vec()));
        let head = read_head(&mut r).unwrap();
        assert_eq!(head.status, 200);
        assert_eq!(head.header("x-a"), Some("b"));
        let body = Body::new(r, &head).unwrap().read_capped(100).unwrap();
        assert_eq!(body, b"hello world");
    }

    #[test]
    fn length_body_and_caps() {
        let raw = b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 4\r\n\r\nnopeEXTRA";
        let mut r = BufReader::new(Cursor::new(raw.to_vec()));
        let head = read_head(&mut r).unwrap();
        assert_eq!(head.status, 401);
        assert_eq!(
            Body::new(r, &head).unwrap().read_capped(100).unwrap(),
            b"nope"
        );

        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n0123456789";
        let mut r = BufReader::new(Cursor::new(raw.to_vec()));
        let head = read_head(&mut r).unwrap();
        assert!(Body::new(r, &head).unwrap().read_capped(5).is_err());

        let big = format!("HTTP/1.1 200 OK\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert!(read_head(&mut BufReader::new(Cursor::new(big.into_bytes()))).is_err());
        let short = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc";
        let mut r = BufReader::new(Cursor::new(short.to_vec()));
        let head = read_head(&mut r).unwrap();
        assert!(Body::new(r, &head).unwrap().read_capped(100).is_err());
    }
}
