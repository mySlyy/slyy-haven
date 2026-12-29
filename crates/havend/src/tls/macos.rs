//! TLS via Security.framework (SecureTransport): system trust store and
//! hostname check, no bundled TLS code. For a server that is known by its key
//! its own certificate takes the place of the trust store.
//!
//! SecureTransport is deprecated (TLS 1.2 max) but present on macOS 13-15.
//! Plan: move to Network.framework (nw_connection) before release; the
//! `Tls` interface stays the same.

use super::IsPaired;
use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::net::TcpStream;

type OSStatus = i32;
type SSLContextRef = *mut c_void;
type SSLConnectionRef = *const c_void;
type ReadFn = unsafe extern "C" fn(SSLConnectionRef, *mut c_void, *mut usize) -> OSStatus;
type WriteFn = unsafe extern "C" fn(SSLConnectionRef, *const c_void, *mut usize) -> OSStatus;

const K_SSL_CLIENT_SIDE: u32 = 1;
const K_SSL_STREAM_TYPE: u32 = 0;
const K_TLS_PROTOCOL_12: i32 = 8;
const NO_ERR: OSStatus = 0;
const ERR_SSL_WOULD_BLOCK: OSStatus = -9803;
const ERR_SSL_CLOSED_GRACEFUL: OSStatus = -9805;
const ERR_SSL_CLOSED_ABORT: OSStatus = -9806;
const ERR_SSL_CLOSED_NO_NOTIFY: OSStatus = -9816;
const ERR_SSL_CERT_INVALID: OSStatus = -9807;
const ERR_SSL_SERVER_AUTH_COMPLETED: OSStatus = -9841;
const IO_ERR: OSStatus = -36;
const K_SSL_BREAK_ON_SERVER_AUTH: u32 = 0;
const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SSLCreateContext(alloc: *const c_void, side: u32, ty: u32) -> SSLContextRef;
    fn SSLSetIOFuncs(ctx: SSLContextRef, r: ReadFn, w: WriteFn) -> OSStatus;
    fn SSLSetConnection(ctx: SSLContextRef, conn: SSLConnectionRef) -> OSStatus;
    fn SSLSetPeerDomainName(ctx: SSLContextRef, name: *const u8, len: usize) -> OSStatus;
    fn SSLSetProtocolVersionMin(ctx: SSLContextRef, v: i32) -> OSStatus;
    fn SSLSetSessionOption(ctx: SSLContextRef, option: u32, value: u8) -> OSStatus;
    fn SSLHandshake(ctx: SSLContextRef) -> OSStatus;
    fn SSLRead(ctx: SSLContextRef, data: *mut c_void, len: usize, done: *mut usize) -> OSStatus;
    fn SSLWrite(ctx: SSLContextRef, data: *const c_void, len: usize, done: *mut usize) -> OSStatus;
    fn SSLClose(ctx: SSLContextRef) -> OSStatus;
    fn SSLGetBufferedReadSize(ctx: SSLContextRef, size: *mut usize) -> OSStatus;
    fn SSLCopyPeerTrust(ctx: SSLContextRef, trust: *mut *const c_void) -> OSStatus;
    fn SecTrustGetCertificateAtIndex(trust: *const c_void, ix: isize) -> *const c_void;
    fn SecCertificateCopyKey(cert: *const c_void) -> *const c_void;
    fn SecKeyCopyExternalRepresentation(
        key: *const c_void,
        err: *mut *const c_void,
    ) -> *const c_void;
    fn SecPolicyCreateSSL(server: u8, host: *const c_void) -> *const c_void;
    fn SecTrustSetPolicies(trust: *const c_void, policies: *const c_void) -> OSStatus;
    fn SecTrustSetAnchorCertificates(trust: *const c_void, certs: *const c_void) -> OSStatus;
    fn SecTrustSetAnchorCertificatesOnly(trust: *const c_void, only: u8) -> OSStatus;
    fn SecTrustEvaluateWithError(trust: *const c_void, err: *mut *const c_void) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
    fn CFDataGetLength(d: *const c_void) -> isize;
    fn CFArrayCreate(
        alloc: *const c_void,
        values: *const *const c_void,
        count: isize,
        callbacks: *const c_void,
    ) -> *const c_void;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: u8,
    ) -> *const c_void;
    static kCFTypeArrayCallBacks: c_void;
}

/// Owns one CF object (released on drop; null is allowed).
struct Cf(*const c_void);
impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

unsafe extern "C" fn io_read(
    conn: SSLConnectionRef,
    data: *mut c_void,
    len: *mut usize,
) -> OSStatus {
    let sock = &mut *(conn as *mut TcpStream);
    let buf = std::slice::from_raw_parts_mut(data as *mut u8, *len);
    let mut got = 0;
    while got < buf.len() {
        match sock.read(&mut buf[got..]) {
            Ok(0) => {
                *len = got;
                return ERR_SSL_CLOSED_NO_NOTIFY;
            }
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                *len = got;
                return IO_ERR;
            }
        }
    }
    NO_ERR
}

unsafe extern "C" fn io_write(
    conn: SSLConnectionRef,
    data: *const c_void,
    len: *mut usize,
) -> OSStatus {
    let sock = &mut *(conn as *mut TcpStream);
    let buf = std::slice::from_raw_parts(data as *const u8, *len);
    match sock.write_all(buf) {
        Ok(()) => NO_ERR,
        Err(_) => {
            *len = 0;
            IO_ERR
        }
    }
}

pub struct Tls {
    ctx: SSLContextRef,
    // Boxed so the pointer handed to SecureTransport stays valid.
    sock: Box<TcpStream>,
}

unsafe impl Send for Tls {}

impl Tls {
    /// The system decides whether to trust the server, or, for a server at an
    /// IP address, `by_key` does by its key. The handshake then stops
    /// before it is finished, and goes on only if the key is known and the
    /// certificate is good for `host` with itself as the only anchor.
    pub fn connect(sock: TcpStream, host: &str, by_key: Option<IsPaired>) -> io::Result<Tls> {
        unsafe {
            let ctx = SSLCreateContext(std::ptr::null(), K_SSL_CLIENT_SIDE, K_SSL_STREAM_TYPE);
            if ctx.is_null() {
                return Err(io::Error::other("SSLCreateContext failed"));
            }
            let mut t = Tls {
                ctx,
                sock: Box::new(sock),
            };
            let conn = &mut *t.sock as *mut TcpStream as SSLConnectionRef;
            if SSLSetIOFuncs(ctx, io_read, io_write) != NO_ERR
                || SSLSetConnection(ctx, conn) != NO_ERR
                || SSLSetProtocolVersionMin(ctx, K_TLS_PROTOCOL_12) != NO_ERR
                // The peer name is also sent to the server, where an address
                // does not belong (RFC 6066).
                || match by_key {
                    Some(_) => SSLSetSessionOption(ctx, K_SSL_BREAK_ON_SERVER_AUTH, 1),
                    None => SSLSetPeerDomainName(ctx, host.as_ptr(), host.len()),
                } != NO_ERR
            {
                return Err(io::Error::other("TLS setup failed"));
            }
            let mut trusted = by_key.is_none();
            loop {
                let e = match SSLHandshake(ctx) {
                    NO_ERR if trusted => return Ok(t),
                    ERR_SSL_WOULD_BLOCK => continue,
                    ERR_SSL_SERVER_AUTH_COMPLETED if !trusted => {
                        let spki = t.peer_spki()?;
                        trusted =
                            by_key.is_some_and(|is_paired| is_paired(&spki)) && t.is_good_for(host);
                        if trusted {
                            continue;
                        }
                        ERR_SSL_CERT_INVALID
                    }
                    // Finished without stopping for the check.
                    NO_ERR => ERR_SSL_CERT_INVALID,
                    e => e,
                };
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionRefused,
                    format!("TLS handshake with {host} failed (OSStatus {e})"),
                ));
            }
        }
    }

    /// The system's full check of a server certificate (host, dates, purpose,
    /// algorithms), with the certificate itself as the only anchor. It says
    /// nothing about who the server is: check the key first.
    unsafe fn is_good_for(&self, host: &str) -> bool {
        let mut trust = std::ptr::null();
        if SSLCopyPeerTrust(self.ctx, &mut trust) != NO_ERR || trust.is_null() {
            return false;
        }
        let trust = Cf(trust);
        let cert = SecTrustGetCertificateAtIndex(trust.0, 0); // not owned
        let host = Cf(CFStringCreateWithBytes(
            std::ptr::null(),
            host.as_ptr(),
            host.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        ));
        // A policy without a host would not check it.
        if cert.is_null() || host.0.is_null() {
            return false;
        }
        let policy = Cf(SecPolicyCreateSSL(1, host.0));
        let anchors = Cf(CFArrayCreate(
            std::ptr::null(),
            &cert,
            1,
            &raw const kCFTypeArrayCallBacks,
        ));
        !policy.0.is_null()
            && !anchors.0.is_null()
            && SecTrustSetPolicies(trust.0, policy.0) == NO_ERR
            && SecTrustSetAnchorCertificates(trust.0, anchors.0) == NO_ERR
            && SecTrustSetAnchorCertificatesOnly(trust.0, 1) == NO_ERR
            && SecTrustEvaluateWithError(trust.0, std::ptr::null_mut())
    }

    /// DER SubjectPublicKeyInfo of the server's leaf certificate. Security
    /// exports the bare key (EC point or PKCS#1), so the SPKI is rebuilt.
    pub fn peer_spki(&self) -> io::Result<Vec<u8>> {
        let fail = |m: &str| io::Error::other(format!("peer key: {m}"));
        unsafe {
            let mut trust = std::ptr::null();
            if SSLCopyPeerTrust(self.ctx, &mut trust) != NO_ERR || trust.is_null() {
                return Err(fail("no peer trust"));
            }
            let trust = Cf(trust);
            let cert = SecTrustGetCertificateAtIndex(trust.0, 0); // not owned
            if cert.is_null() {
                return Err(fail("no leaf certificate"));
            }
            let key = Cf(SecCertificateCopyKey(cert));
            if key.0.is_null() {
                return Err(fail("unsupported key"));
            }
            let data = Cf(SecKeyCopyExternalRepresentation(
                key.0,
                std::ptr::null_mut(),
            ));
            if data.0.is_null() {
                return Err(fail("key not exportable"));
            }
            let raw = std::slice::from_raw_parts(
                CFDataGetBytePtr(data.0),
                CFDataGetLength(data.0) as usize,
            );
            haven_core::link::spki_from_raw(raw).ok_or_else(|| fail("unsupported key type"))
        }
    }

    /// Decrypted bytes buffered inside SecureTransport (not visible to poll()).
    pub fn pending(&self) -> usize {
        let mut n = 0usize;
        unsafe { SSLGetBufferedReadSize(self.ctx, &mut n) };
        n
    }

    pub fn socket(&self) -> &TcpStream {
        &self.sock
    }
}

impl Read for Tls {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            let mut done = 0usize;
            let st = unsafe {
                SSLRead(
                    self.ctx,
                    buf.as_mut_ptr() as *mut c_void,
                    buf.len(),
                    &mut done,
                )
            };
            if done > 0 {
                return Ok(done);
            }
            match st {
                ERR_SSL_WOULD_BLOCK => continue,
                NO_ERR | ERR_SSL_CLOSED_GRACEFUL | ERR_SSL_CLOSED_NO_NOTIFY => return Ok(0),
                ERR_SSL_CLOSED_ABORT => {
                    return Err(io::Error::from(io::ErrorKind::ConnectionAborted))
                }
                e => return Err(io::Error::other(format!("TLS read error {e}"))),
            }
        }
    }
}

impl Write for Tls {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut done = 0usize;
        let st = unsafe {
            SSLWrite(
                self.ctx,
                buf.as_ptr() as *const c_void,
                buf.len(),
                &mut done,
            )
        };
        match st {
            NO_ERR => Ok(done),
            ERR_SSL_WOULD_BLOCK if done > 0 => Ok(done),
            e => Err(io::Error::other(format!("TLS write error {e}"))),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        unsafe {
            SSLClose(self.ctx);
            CFRelease(self.ctx as *const c_void);
        }
    }
}
