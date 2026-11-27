//! Outbound connections: TCP (+ optional HTTPS proxy via CONNECT) + OS TLS.

use crate::tls::Tls;
use haven_core::http::{self, Url};
use std::io::{self, BufReader, Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Streams can pause while the model thinks; keep this generous.
const READ_TIMEOUT: Duration = Duration::from_secs(600);

pub enum Conn {
    Tls(Box<Tls>),
    Plain(TcpStream),
}

impl Conn {
    /// Unblocks a reader on another thread (used by chat/cancel).
    pub fn shutdown_handle(&self) -> io::Result<TcpStream> {
        match self {
            Conn::Tls(t) => t.tcp().try_clone(),
            Conn::Plain(s) => s.try_clone(),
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

pub fn shutdown(s: &TcpStream) {
    let _ = s.shutdown(Shutdown::Both);
}

fn tcp(host: &str, port: u16) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, format!("cannot resolve {host}"));
    for addr in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
            Ok(s) => {
                s.set_read_timeout(Some(READ_TIMEOUT))?;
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

fn proxy_for(url: &Url) -> Option<Url> {
    if !url.https || no_proxy(&url.host) {
        return None;
    }
    let p = std::env::var("HTTPS_PROXY")
        .or_else(|_| std::env::var("https_proxy"))
        .ok()?;
    let p = Url::parse(&p)?;
    (!p.https).then_some(p) // CONNECT over a plain-HTTP proxy only
}

pub fn connect(url: &Url) -> io::Result<Conn> {
    if !url.https {
        // Plain HTTP only for loopback (Ollama, LM Studio).
        if !matches!(url.host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "plain HTTP only allowed to localhost",
            ));
        }
        return Ok(Conn::Plain(tcp(&url.host, url.port)?));
    }
    let sock = match proxy_for(url) {
        None => tcp(&url.host, url.port)?,
        Some(p) => {
            let mut s = tcp(&p.host, p.port)?;
            let target = format!("{}:{}", url.host, url.port);
            write!(s, "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n")?;
            // Read the reply head byte by byte so no TLS bytes are buffered away.
            let mut head = Vec::new();
            let mut b = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if head.len() > http::MAX_HEAD || s.read(&mut b)? == 0 {
                    return Err(io::Error::other("proxy closed during CONNECT"));
                }
                head.push(b[0]);
            }
            let h = http::read_head(&mut BufReader::new(&head[..]))?;
            if h.status != 200 {
                return Err(io::Error::other(format!(
                    "proxy refused CONNECT: {}",
                    h.status
                )));
            }
            s
        }
    };
    Ok(Conn::Tls(Box::new(Tls::connect(sock, &url.host)?)))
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
