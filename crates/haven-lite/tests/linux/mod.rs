//! Linux in place of `macos.rs`, for running the tests: OpenSSL for TLS and
//! hashes, no Keychain, no launchd and no code signatures. Not in a release.

use super::Shake;
use crate::sys::{self, Fd, Io};
use crate::text::Text;
use core::ffi::{c_char, c_int, c_long, c_void};
use core::ptr::{null, null_mut};
use std::vec::Vec;

type P = *mut c_void;

#[link(name = "ssl")]
extern "C" {
    fn TLS_client_method() -> P;
    fn SSL_CTX_new(method: P) -> P;
    fn SSL_CTX_free(ctx: P);
    fn SSL_CTX_ctrl(ctx: P, cmd: c_int, n: c_long, p: P) -> c_long;
    fn SSL_new(ctx: P) -> P;
    fn SSL_free(ssl: P);
    fn SSL_set_bio(ssl: P, read: P, write: P);
    fn SSL_connect(ssl: P) -> c_int;
    fn SSL_get_error(ssl: P, r: c_int) -> c_int;
    fn SSL_read(ssl: P, b: *mut u8, n: c_int) -> c_int;
    fn SSL_write(ssl: P, b: *const u8, n: c_int) -> c_int;
    fn SSL_get1_peer_certificate(ssl: P) -> P;
}

#[link(name = "crypto")]
extern "C" {
    fn BIO_s_mem() -> P;
    fn BIO_new(kind: P) -> P;
    fn BIO_read(b: P, d: *mut u8, n: c_int) -> c_int;
    fn BIO_write(b: P, d: *const u8, n: c_int) -> c_int;
    fn BIO_ctrl(b: P, cmd: c_int, n: c_long, p: P) -> c_long;
    fn X509_get0_pubkey(x: P) -> P;
    fn X509_free(x: P);
    fn EVP_PKEY_get1_encoded_public_key(k: P, out: *mut *mut u8) -> usize;
    fn CRYPTO_free(p: P, file: *const c_char, line: c_int);
    fn SHA1(d: *const u8, n: usize, out: *mut u8) -> *mut u8;
    fn SHA256(d: *const u8, n: usize, out: *mut u8) -> *mut u8;
    fn EVP_sha256() -> P;
    fn HMAC(md: P, k: P, kn: c_int, d: *const u8, n: usize, out: *mut u8, on: *mut u32) -> *mut u8;
}

pub fn sha1(b: &[u8]) -> [u8; 20] {
    let mut out = [0; 20];
    unsafe { SHA1(b.as_ptr(), b.len(), out.as_mut_ptr()) };
    out
}

pub fn sha256(b: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    unsafe { SHA256(b.as_ptr(), b.len(), out.as_mut_ptr()) };
    out
}

pub fn hmac(key: &[u8], b: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    let (k, n) = (key.as_ptr() as P, key.len() as c_int);
    unsafe {
        HMAC(
            EVP_sha256(),
            k,
            n,
            b.as_ptr(),
            b.len(),
            out.as_mut_ptr(),
            null_mut(),
        )
    };
    out
}

pub fn random(b: &mut [u8]) {
    let n = unsafe { libc::getrandom(b.as_mut_ptr().cast(), b.len(), 0) };
    assert_eq!(n, b.len() as isize);
}

pub fn launchd_socket() -> Option<Fd> {
    None
}

const WANT_READ: c_int = 2;

/// Like the one in `macos.rs`. The key comes up once the handshake is through,
/// not in its middle; the token goes out after both either way.
pub struct Tls {
    ctx: P,
    ssl: P,
    from: P,
    to: P,
    fd: c_int,
    out: Vec<u8>,
    ended: bool,
    asked: bool,
}

impl Tls {
    pub fn new(fd: c_int) -> Option<Tls> {
        const MIN_VERSION: c_int = 123;
        const TLS_12: c_long = 0x0303;
        const EOF_RETURN: c_int = 130;
        unsafe {
            let ctx = SSL_CTX_new(TLS_client_method());
            SSL_CTX_ctrl(ctx, MIN_VERSION, TLS_12, null_mut());
            let ssl = SSL_new(ctx);
            let (from, to) = (BIO_new(BIO_s_mem()), BIO_new(BIO_s_mem()));
            BIO_ctrl(from, EOF_RETURN, -1, null_mut());
            SSL_set_bio(ssl, from, to);
            Some(Tls {
                ctx,
                ssl,
                from,
                to,
                fd,
                out: Vec::new(),
                ended: false,
                asked: false,
            })
        }
    }

    /// Move what the network has to OpenSSL; true if there was something.
    fn feed(&mut self) -> bool {
        let mut b = [0; 16 << 10];
        match sys::read(self.fd, &mut b) {
            Io::Some(n) => unsafe { BIO_write(self.from, b.as_ptr(), n as c_int) > 0 },
            Io::Wait => false,
            Io::End => {
                self.ended = true;
                false
            }
        }
    }

    /// Move what OpenSSL has for the network to `out`.
    fn collect(&mut self) {
        let mut b = [0; 16 << 10];
        loop {
            let n = unsafe { BIO_read(self.to, b.as_mut_ptr(), b.len() as c_int) };
            if n <= 0 {
                return;
            }
            self.out.extend_from_slice(&b[..n as usize]);
        }
    }

    pub fn shake(&mut self) -> Shake {
        loop {
            let r = unsafe { SSL_connect(self.ssl) };
            self.collect();
            if r == 1 {
                return match core::mem::replace(&mut self.asked, true) {
                    false => Shake::Key,
                    true => Shake::Done,
                };
            }
            if unsafe { SSL_get_error(self.ssl, r) } != WANT_READ {
                return Shake::Failed;
            }
            if !self.feed() {
                return match self.ended {
                    true => Shake::Failed,
                    false => Shake::More,
                };
            }
        }
    }

    pub fn key(&self) -> Option<[u8; 65]> {
        unsafe {
            let cert = SSL_get1_peer_certificate(self.ssl);
            let mut p = null_mut();
            let n = EVP_PKEY_get1_encoded_public_key(X509_get0_pubkey(cert), &mut p);
            X509_free(cert);
            if p.is_null() {
                return None; // no key on a curve
            }
            let point = core::slice::from_raw_parts(p, n).try_into().ok();
            CRYPTO_free(p.cast(), null(), 0);
            point.filter(|k: &[u8; 65]| k[0] == 4)
        }
    }

    pub fn read(&mut self, buf: &mut [u8]) -> Io {
        loop {
            let r = unsafe { SSL_read(self.ssl, buf.as_mut_ptr(), buf.len() as c_int) };
            self.collect();
            if r > 0 {
                return Io::Some(r as usize);
            }
            if unsafe { SSL_get_error(self.ssl, r) } != WANT_READ {
                return Io::End;
            }
            if !self.feed() {
                return match self.ended {
                    true => Io::End,
                    false => Io::Wait,
                };
            }
        }
    }

    pub fn write(&mut self, b: &[u8]) {
        unsafe { SSL_write(self.ssl, b.as_ptr(), b.len() as c_int) };
        self.collect();
    }

    pub fn out(&mut self) -> &mut Vec<u8> {
        &mut self.out
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        unsafe {
            SSL_free(self.ssl);
            SSL_CTX_free(self.ctx);
        }
    }
}

pub fn token_get() -> Option<Vec<u8>> {
    None
}

pub fn token_set(_: &[u8]) -> bool {
    false
}

pub fn token_delete() -> bool {
    false
}

fn peer(fd: c_int) -> Option<libc::ucred> {
    unsafe {
        let mut c: libc::ucred = core::mem::zeroed();
        let mut len = size_of_val(&c) as u32;
        let p = (&raw mut c).cast();
        let rc = libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_PEERCRED, p, &mut len);
        (rc == 0).then_some(c)
    }
}

pub fn peer_uid(fd: c_int) -> Option<u32> {
    peer(fd).map(|c| c.uid)
}

/// For a build with a Team ID, which checks every caller in a process of its own.
pub fn peer_token(fd: c_int) -> Option<[u8; 32]> {
    let mut t = [0; 32];
    t[..4].copy_from_slice(&peer(fd)?.pid.to_ne_bytes());
    Some(t)
}

pub fn peer_path(fd: c_int) -> Text {
    peer(fd).map_or_else(Text::new, |c| path_of(c.pid))
}

pub fn path_of(pid: libc::pid_t) -> Text {
    let path = std::fs::read_link(std::format!("/proc/{pid}/exe"));
    let path = path.unwrap_or_default().into_os_string();
    sys::utf8(path.as_encoded_bytes())
}

/// Stands in for the signature: Haven's own program is Haven, others are refused.
pub fn verified_identifier(token: &[u8; 32], _: &str) -> Result<Text, i32> {
    let pid = i32::from_ne_bytes(token[..4].try_into().unwrap());
    match path_of(pid) == path_of(std::process::id() as i32) {
        true => Ok(crate::sys::utf8(b"ai.slyy.havend")),
        false => Err(-67050), // as macOS says for another signature
    }
}
