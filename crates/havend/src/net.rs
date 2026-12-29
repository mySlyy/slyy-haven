//! Outbound connections: TCP (+ optional HTTPS proxy via CONNECT) + OS TLS.

use crate::tls::{IsPaired, Tls};
use haven_core::http::{self, Url};
use std::io::{self, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub enum Conn {
    Tls(Box<Tls>),
    Plain(TcpStream),
}

impl Conn {
    /// Bytes already decrypted and buffered in the TLS layer: poll() on the
    /// socket does not see them.
    pub fn pending(&self) -> usize {
        match self {
            Conn::Tls(t) => t.pending(),
            Conn::Plain(_) => 0,
        }
    }

    pub fn socket(&self) -> &TcpStream {
        match self {
            Conn::Tls(t) => t.socket(),
            Conn::Plain(s) => s,
        }
    }
}

impl Read for Conn {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(t) => t.read(b),
            Conn::Plain(s) => s.read(b),
        }
    }
}

impl Write for Conn {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Conn::Tls(t) => t.write(b),
            Conn::Plain(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Conn::Tls(t) => t.flush(),
            Conn::Plain(s) => s.flush(),
        }
    }
}

/// Read a response head byte by byte, so nothing after it (TLS records,
/// WebSocket frames) is buffered away.
pub fn read_head<R: Read>(r: &mut R) -> io::Result<http::Head> {
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > http::MAX_HEAD || r.read(&mut b)? == 0 {
            return Err(io::Error::other("connection closed in response head"));
        }
        head.push(b[0]);
    }
    http::read_head(&mut BufReader::new(&head[..]))
}

fn tcp(host: &str, port: u16, read_timeout: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, format!("cannot resolve {host}"));
    for addr in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(s) => {
                s.set_read_timeout(Some(read_timeout))?;
                s.set_write_timeout(Some(CONNECT_TIMEOUT * 3))?;
                s.set_nodelay(true)?;
                return Ok(s);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// NO_PROXY: comma list of hosts, `.suffix`, `*.suffix`, or `*`.
fn no_proxy(host: &str) -> bool {
    let list = std::env::var("NO_PROXY")
        .or_else(|_| std::env::var("no_proxy"))
        .unwrap_or_default();
    list.split(',')
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .any(|e| {
            let e = e.trim_start_matches('*');
            e == "*" || e.is_empty() || host.eq_ignore_ascii_case(e.trim_start_matches('.')) || {
                let suffix = if e.starts_with('.') {
                    e.to_string()
                } else {
                    format!(".{e}")
                };
                host.to_ascii_lowercase()
                    .ends_with(&suffix.to_ascii_lowercase())
            }
        })
}

fn proxy_for(host: &str) -> Option<Url> {
    if no_proxy(host) {
        return None;
    }
    let p = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("https_proxy"))
        .ok()?;
    let p = Url::parse(&p)?;
    (!p.https).then_some(p) // CONNECT over a plain-HTTP proxy only
}

/// Connect to `host:port`: TLS (through an HTTPS proxy when one applies), or
/// plain TCP to loopback only. `read_timeout` bounds the TLS handshake and
/// every later read: short for checks, long for the Slyyd connection. `by_key`
/// is for `Tls::connect`.
pub fn connect(
    host: &str,
    port: u16,
    tls: bool,
    read_timeout: Duration,
    by_key: Option<IsPaired>,
) -> io::Result<Conn> {
    if !tls {
        // Plain TCP only for loopback (local development of Slyyd).
        if !matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "plain HTTP only allowed to localhost",
            ));
        }
        return Ok(Conn::Plain(tcp(host, port, read_timeout)?));
    }
    let sock = match proxy_for(host) {
        None => tcp(host, port, read_timeout)?,
        Some(p) => {
            let mut s = tcp(&p.host, p.port, read_timeout)?;
            let target = format!("{host}:{port}");
            write!(s, "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n")?;
            let h = read_head(&mut s)?;
            if h.status != 200 {
                return Err(io::Error::other(format!(
                    "proxy refused CONNECT: {}",
                    h.status
                )));
            }
            s
        }
    };
    Ok(Conn::Tls(Box::new(Tls::connect(sock, host, by_key)?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_proxy_matching() {
        std::env::set_var(
            "NO_PROXY",
            "localhost, .internal,*.svc.local,api.example.com",
        );
        assert!(no_proxy("localhost"));
        assert!(no_proxy("a.internal"));
        assert!(no_proxy("x.svc.local"));
        assert!(no_proxy("api.example.com"));
        assert!(no_proxy("sub.api.example.com"));
        assert!(!no_proxy("example.com"));
        assert!(!no_proxy("notinternal"));
    }
}
