//! One WebSocket connection to a DART: TCP to an IP address, TLS, the check of
//! the DART's key, the upgrade, then text messages (RFC 6455, RACP-WS).
//!
//! The token goes out only after the key was accepted and the handshake proved
//! that the server holds it.

use crate::code::{b64, Code};
use crate::os::{self, Shake, Tls};
use crate::prelude::*;
use crate::sys::{self, Fd, Io};
use core::ffi::c_int;

const PATH: &str = "/v1/racp/ws";
const PROTOCOL: &str = "pi-racp.v1.jsonrpc";
/// For each step from the first packet to the answered upgrade.
const STEP_MS: u64 = 15_000;
/// Largest message Haven takes from the DART.
pub const MAX_MESSAGE: usize = 4 << 20;
const MAX_HEAD: usize = 16 << 10;

const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// Why a connection ended or never came up.
pub enum Fail {
    /// The server has another key than the one Haven knows.
    Key,
    /// The upgrade got this HTTP status (401: token refused).
    Refused(i64),
    /// The DART closed the connection with this code (4401: device revoked).
    Closed(u16),
    Io(&'static str),
}

/// What the server's key is compared with.
pub enum Trust {
    /// The pins of a pairing.
    Pins([u8; 32], Option<[u8; 32]>),
    /// The tag of a pairing code.
    Code(Code),
}

impl Trust {
    fn accepts(&self, spki: &[u8; 32]) -> bool {
        match self {
            Trust::Pins(now, next) => spki == now || Some(spki) == next.as_ref(),
            Trust::Code(c) => c.is_from(spki),
        }
    }
}

/// `wss://<ip>[:port]/v1/racp/ws`. No other address is a DART: names would
/// need DNS and someone to vouch for them.
struct Address {
    v6: bool,
    ip: [u8; 16],
    port: u16,
    tls: bool,
}

/// Without TLS only for a test DART: a release build opens no such address.
pub fn url_of(host: &str, tls: bool) -> Text {
    cat(&[if tls { "wss://" } else { "ws://" }, host, PATH])
}

/// Whether Haven can know the server at this URL by its key alone.
pub fn is_direct(url: &str, pinned: bool) -> bool {
    Address::parse(url).is_some_and(|a| pinned || !a.tls)
}

/// The `host[:port]` of a DART's URL.
pub fn host_of(url: &str) -> Option<&str> {
    let host = url.strip_suffix(PATH)?;
    #[cfg(debug_assertions)]
    if let Some(h) = host.strip_prefix("ws://").filter(|h| h.starts_with("127.")) {
        return Some(h);
    }
    host.strip_prefix("wss://")
}

extern "C" {
    // Not in the `libc` crate.
    fn inet_pton(kind: c_int, text: *const libc::c_char, to: *mut libc::c_void) -> c_int;
}

impl Address {
    fn parse(url: &str) -> Option<Address> {
        let host = host_of(url)?;
        // The last colon ends the address, except inside `[...]`.
        let end = host.bytes().rposition(|c| c == b':' || c == b']');
        let (ip, port) = match end.map(|i| (host.as_bytes()[i], i)) {
            Some((b':', i)) => (&host[..i], Some(&host[i + 1..])),
            _ => (host, None),
        };
        let v6 = ip.starts_with('[');
        let ip = match v6 {
            true => ip[1..].strip_suffix("]")?,
            false => ip,
        };
        let port = match port {
            None => 443,
            Some(p) => number(p.as_bytes()).filter(|p| *p != 0)?,
        };
        let mut a = Address {
            v6,
            ip: [0; 16],
            port,
            tls: url.starts_with("wss"),
        };
        let kind = if v6 { libc::AF_INET6 } else { libc::AF_INET };
        let out = a.ip.as_mut_ptr().cast();
        (unsafe { inet_pton(kind, ip.own().as_c().as_ptr(), out) } == 1).then_some(a)
    }

    /// Begin to connect.
    fn dial(&self) -> Option<Fd> {
        unsafe {
            let mut s6: libc::sockaddr_in6 = core::mem::zeroed();
            s6.sin6_family = libc::AF_INET6 as _;
            s6.sin6_port = self.port.to_be();
            s6.sin6_addr.s6_addr = self.ip;
            let mut s4: libc::sockaddr_in = core::mem::zeroed();
            s4.sin_family = libc::AF_INET as _;
            s4.sin_port = self.port.to_be();
            s4.sin_addr.s_addr = u32::from_ne_bytes(*self.ip.first_chunk()?);
            let (kind, to, len) = match self.v6 {
                true => (libc::AF_INET6, (&raw const s6).cast(), size_of_val(&s6)),
                false => (libc::AF_INET, (&raw const s4).cast(), size_of_val(&s4)),
            };
            let fd = libc::socket(kind, libc::SOCK_STREAM, 0);
            if fd < 0 {
                return None;
            }
            let fd = Fd(fd);
            sys::nonblocking(fd.0);
            let on = 1;
            let p = (&raw const on).cast();
            libc::setsockopt(fd.0, libc::IPPROTO_TCP, libc::TCP_NODELAY, p, 4);
            let rc = libc::connect(fd.0, to, len as libc::socklen_t);
            (rc == 0 || sys::errno() == libc::EINPROGRESS).then_some(fd)
        }
    }
}

#[derive(PartialEq)]
enum Step {
    Dial,
    Shake,
    Head,
    Open,
}

pub struct Conn {
    /// Dropped before the socket it uses.
    tls: Tls,
    fd: Fd,
    step: Step,
    deadline: u64,
    host: Text,
    trust: Trust,
    /// The server's key, once accepted.
    spki: Option<[u8; 32]>,
    token: Text,
    nonce: Text,
    /// Received and not used yet.
    buf: Vec<u8>,
    /// The message so far, if it comes in parts.
    part: Option<Vec<u8>>,
    /// The server sends nothing more; what is in `buf` still counts.
    ended: bool,
}

const LOST: Fail = Fail::Io("connection lost");

impl Conn {
    pub fn open(url: &str, token: Text, trust: Trust) -> Result<Box<Conn>, Fail> {
        let a = Address::parse(url).ok_or(Fail::Io("the address is not an IP address"))?;
        let fd = a.dial().ok_or(Fail::Io("no route to the server"))?;
        let tls = Tls::open(fd.0, a.tls).ok_or(Fail::Io("TLS is not available"))?;
        let mut nonce = [0; 16];
        os::random(&mut nonce);
        Ok(Box::new(Conn {
            tls,
            fd,
            step: Step::Dial,
            deadline: sys::now() + STEP_MS,
            host: host_of(url).unwrap_or_default().own(),
            trust,
            spki: None,
            token,
            nonce: b64(&nonce),
            buf: Vec::new(),
            part: None,
            ended: false,
        }))
    }

    pub fn is_open(&self) -> bool {
        self.step == Step::Open
    }

    /// What to wait for, and until when the current step may take.
    pub fn wants(&mut self) -> (c_int, i16, u64) {
        let write = self.step == Step::Dial || !self.tls.out().is_empty();
        let events = libc::POLLIN | if write { libc::POLLOUT } else { 0 };
        (self.fd.0, events, self.deadline())
    }

    /// When the step under way has taken too long.
    pub fn deadline(&self) -> u64 {
        match self.step {
            Step::Open => u64::MAX,
            _ => self.deadline,
        }
    }

    fn next(&mut self, step: Step) {
        self.step = step;
        self.deadline = sys::now() + STEP_MS;
    }

    /// Go on as far as the socket allows. Received messages wait in `take`;
    /// true if more may be there once they are taken.
    pub fn run(&mut self) -> Result<bool, Fail> {
        if self.step == Step::Dial {
            let (mut e, mut len) = (0, 4);
            let p = (&raw mut e).cast();
            unsafe { libc::getsockopt(self.fd.0, libc::SOL_SOCKET, libc::SO_ERROR, p, &mut len) };
            if e != 0 {
                return Err(Fail::Io("cannot connect"));
            }
            let mut pfd = libc::pollfd {
                fd: self.fd.0,
                events: libc::POLLOUT,
                revents: 0,
            };
            if unsafe { libc::poll(&mut pfd, 1, 0) } == 1 {
                self.next(Step::Shake);
            }
        }
        if self.step == Step::Shake && self.shake()? {
            self.next(Step::Head);
            self.upgrade();
        }
        let mut more = false;
        if matches!(self.step, Step::Head | Step::Open) {
            more = self.fill();
            if self.step == Step::Head {
                match self.head()? {
                    true => self.next(Step::Open),
                    false if self.ended => return Err(LOST),
                    false => {}
                }
            }
        }
        self.flush()?;
        match self.step != Step::Open && sys::now() > self.deadline {
            true => Err(Fail::Io("no answer")),
            false => Ok(more),
        }
    }

    fn flush(&mut self) -> Result<(), Fail> {
        let fd = self.fd.0;
        let out = self.tls.out();
        while !out.is_empty() {
            match sys::drain(fd, out) {
                Io::Some(_) => {}
                Io::Wait => break,
                // Its last words may still be unread.
                Io::End => {
                    out.clear();
                    self.ended = true;
                    break;
                }
            }
        }
        Ok(())
    }

    /// True once the handshake is complete with the right server.
    fn shake(&mut self) -> Result<bool, Fail> {
        loop {
            match self.tls.shake() {
                // The key was accepted before the handshake could end.
                Shake::Done if self.spki.is_some() => return Ok(true),
                Shake::Key if self.spki.is_none() => {
                    let key = self.tls.key().map(|k| spki(&k));
                    self.spki = key.filter(|k| self.tls.is_plain() || self.trust.accepts(k));
                    if self.spki.is_none() {
                        return Err(Fail::Key);
                    }
                }
                Shake::More => return Ok(false),
                _ => return Err(Fail::Io("the TLS handshake failed")),
            }
        }
    }

    /// The server's key, to be known by later; none without TLS.
    pub fn pin(&self) -> Option<[u8; 32]> {
        self.spki.filter(|_| !self.tls.is_plain())
    }

    fn upgrade(&mut self) {
        let head = cat(&[
            "GET ",
            PATH,
            " HTTP/1.1\r\nHost: ",
            &self.host,
            "\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ",
            &self.nonce,
            "\r\nSec-WebSocket-Protocol: ",
            PROTOCOL,
            "\r\nAuthorization: Bearer ",
            &self.token,
            "\r\n\r\n",
        ]);
        self.token = Text::new();
        self.tls.write(head.as_bytes());
    }

    /// Read what is there, but not without end: true if it stopped before.
    fn fill(&mut self) -> bool {
        let mut b = [0; 16 << 10];
        while self.buf.len() <= MAX_MESSAGE + 16 {
            match self.tls.read(&mut b) {
                Io::Some(n) => self.buf.extend_from_slice(&b[..n]),
                Io::Wait => return false,
                Io::End => {
                    self.ended = true;
                    return false;
                }
            }
        }
        true
    }

    /// Check the answer to the upgrade, once it is there.
    fn head(&mut self) -> Result<bool, Fail> {
        let Some(end) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") else {
            return match self.buf.len() > MAX_HEAD {
                true => Err(Fail::Io("not a Slyy server")),
                false => Ok(false),
            };
        };
        let rest = self.buf.split_off(end + 4);
        let head = core::mem::replace(&mut self.buf, rest);
        let mut lines = head.split(|c| *c == b'\n');
        let first = lines.next().unwrap_or_default();
        let status = first.strip_prefix(b"HTTP/1.1 ").and_then(|s| s.get(..3));
        match status.and_then(number) {
            Some(101) => {}
            Some(s) => return Err(Fail::Refused(i64::from(s))),
            None => return Err(Fail::Io("not a Slyy server")),
        }
        let nonce = cat(&[&self.nonce, "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"]);
        let accept = b64(&os::sha1(nonce.as_bytes()));
        let mut found = 0;
        for line in lines {
            let Some(colon) = line.iter().position(|c| *c == b':') else {
                continue;
            };
            let v = line[colon + 1..].trim_ascii();
            let is = |n: &str| line[..colon].eq_ignore_ascii_case(n.as_bytes());
            found |= match () {
                _ if is("upgrade") => u8::from(v.eq_ignore_ascii_case(b"websocket")),
                _ if is("connection") => {
                    let mut parts = v.split(|c| *c == b',');
                    let yes = parts.any(|p| p.trim_ascii().eq_ignore_ascii_case(b"upgrade"));
                    u8::from(yes) << 1
                }
                _ if is("sec-websocket-accept") => u8::from(v == accept.as_bytes()) << 2,
                _ if is("sec-websocket-protocol") => u8::from(v == PROTOCOL.as_bytes()) << 3,
                // None was offered.
                _ if is("sec-websocket-extensions") => 16,
                _ => 0,
            };
        }
        match found {
            15 => Ok(true),
            _ => Err(Fail::Io("not a Slyy server")),
        }
    }

    /// Send one frame, masked as a client must.
    fn frame(&mut self, op: u8, data: &[u8]) {
        let mut f = Vec::with_capacity(data.len() + 14);
        f.push(0x80 | op);
        let n = data.len();
        match n {
            0..=125 => f.push(0x80 | n as u8),
            126..=0xffff => {
                f.push(0x80 | 126);
                f.extend_from_slice(&(n as u16).to_be_bytes());
            }
            _ => {
                f.push(0x80 | 127);
                f.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        let mut mask = [0; 4];
        os::random(&mut mask);
        f.extend_from_slice(&mask);
        let start = f.len();
        f.extend_from_slice(data);
        for (i, b) in f[start..].iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
        self.tls.write(&f);
    }

    pub fn send(&mut self, text: &str) {
        self.frame(TEXT, text.as_bytes());
    }

    /// Say goodbye, as far as the socket takes it at once.
    pub fn close(mut self) {
        if self.is_open() {
            self.frame(CLOSE, &1000u16.to_be_bytes());
            let _ = self.flush();
        }
    }

    /// The next whole message, if it is there. Pings are answered here.
    pub fn take(&mut self) -> Result<Option<Vec<u8>>, Fail> {
        match self.unpack()? {
            None if self.ended => Err(LOST),
            m => Ok(m),
        }
    }

    fn unpack(&mut self) -> Result<Option<Vec<u8>>, Fail> {
        const BAD: Fail = Fail::Io("a broken message from the server");
        loop {
            let b = &self.buf;
            let (Some(&op), Some(&len)) = (b.first(), b.get(1)) else {
                return Ok(None);
            };
            // Reserved bits, or a masked frame from a server.
            if op & 0x70 != 0 || len & 0x80 != 0 {
                return Err(BAD);
            }
            let wide = match len {
                126 => 2,
                127 => 8,
                _ => 0,
            };
            let start = 2 + wide;
            if b.len() < start {
                return Ok(None);
            }
            let len = match wide {
                0 => u64::from(len),
                _ => b[2..start].iter().fold(0, |n, x| n << 8 | u64::from(*x)),
            };
            let (last, op) = (op & 0x80 != 0, op & 15);
            let before = self.part.as_ref().map_or(0, Vec::len);
            if len > (MAX_MESSAGE - before) as u64 || (op >= CLOSE && (len > 125 || !last)) {
                return Err(BAD);
            }
            let end = start + len as usize;
            if b.len() < end {
                return Ok(None);
            }
            let data = b[start..end].to_vec();
            self.buf.drain(..end);
            if self.buf.is_empty() {
                self.buf = Vec::new();
            }
            let whole = match (op, self.part.take()) {
                (PING, part) => {
                    self.part = part;
                    self.frame(PONG, &data);
                    continue;
                }
                (PONG, part) => {
                    self.part = part;
                    continue;
                }
                (CLOSE, _) => {
                    let code = data.first_chunk().map_or(1005, |c| u16::from_be_bytes(*c));
                    return Err(Fail::Closed(code));
                }
                (TEXT, None) => data,
                (0, Some(mut m)) => {
                    m.extend_from_slice(&data);
                    m
                }
                _ => return Err(BAD),
            };
            if last {
                return Ok(Some(whole));
            }
            self.part = Some(whole);
        }
    }
}

/// Digits only, up to 65535.
fn number(s: &[u8]) -> Option<u16> {
    let add = |n: u16, c: &u8| {
        let d = c.is_ascii_digit().then(|| u16::from(c - b'0'))?;
        n.checked_mul(10)?.checked_add(d)
    };
    s.iter().try_fold(0, add).filter(|_| !s.is_empty())
}

/// SHA-256 of the SubjectPublicKeyInfo of a P-256 key: what Haven pins.
fn spki(point: &[u8; 65]) -> [u8; 32] {
    /// SEQUENCE { SEQUENCE { ecPublicKey, prime256v1 }, BIT STRING ...
    const P256: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    os::sha256(&[&P256[..], point].concat())
}
