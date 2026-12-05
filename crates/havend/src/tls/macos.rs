//! TLS via Security.framework (SecureTransport): system trust store and
//! hostname check, no bundled TLS code.
//!
//! SecureTransport is deprecated (TLS 1.2 max) but present on macOS 13-15.
//! Plan: move to Network.framework (nw_connection) before release; the
//! `Tls` interface stays the same.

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
const IO_ERR: OSStatus = -36;

#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SSLCreateContext(alloc: *const c_void, side: u32, ty: u32) -> SSLContextRef;
    fn SSLSetIOFuncs(ctx: SSLContextRef, r: ReadFn, w: WriteFn) -> OSStatus;
    fn SSLSetConnection(ctx: SSLContextRef, conn: SSLConnectionRef) -> OSStatus;
    fn SSLSetPeerDomainName(ctx: SSLContextRef, name: *const u8, len: usize) -> OSStatus;
    fn SSLSetProtocolVersionMin(ctx: SSLContextRef, v: i32) -> OSStatus;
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
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
    fn CFDataGetLength(d: *const c_void) -> isize;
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
    pub fn connect(sock: TcpStream, host: &str) -> io::Result<Tls> {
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
                || SSLSetPeerDomainName(ctx, host.as_ptr(), host.len()) != NO_ERR
                || SSLSetProtocolVersionMin(ctx, K_TLS_PROTOCOL_12) != NO_ERR
            {
                return Err(io::Error::other("TLS setup failed"));
            }
            loop {
                match SSLHandshake(ctx) {
                    NO_ERR => return Ok(t),
                    ERR_SSL_WOULD_BLOCK => continue,
                    e => {
                        return Err(io::Error::new(
                            io::ErrorKind::ConnectionRefused,
                            format!("TLS handshake with {host} failed (OSStatus {e})"),
                        ))
                    }
                }
            }
        }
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
