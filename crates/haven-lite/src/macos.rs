//! macOS: SecureTransport, CommonCrypto, Keychain, launchd and code signatures.
//! No certificate is evaluated here. The DART is known by its public key,
//! which the handshake proves it holds (`conn::Trust`).

use super::Shake;
use crate::prelude::*;
use crate::sys::{self, Fd};
use core::ffi::{c_char, c_int, c_void};
use core::ptr::null;

type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFBooleanTrue: Ref;
    fn CFRelease(cf: Ref);
    fn CFDataCreate(alloc: Ref, bytes: *const u8, len: isize) -> Ref;
    fn CFDataGetBytePtr(d: Ref) -> *const u8;
    fn CFDataGetLength(d: Ref) -> isize;
    fn CFDictionaryCreate(
        alloc: Ref,
        keys: *const Ref,
        values: *const Ref,
        len: isize,
        key_calls: *const c_void,
        value_calls: *const c_void,
    ) -> Ref;
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFStringCreateWithBytes(a: Ref, b: *const u8, n: isize, enc: u32, ext: u8) -> Ref;
    fn CFStringGetCString(s: Ref, buf: *mut c_char, size: isize, enc: u32) -> u8;
}

type ReadFn = unsafe extern "C" fn(Ref, *mut u8, *mut usize) -> i32;
type WriteFn = unsafe extern "C" fn(Ref, *const u8, *mut usize) -> i32;

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecClass: Ref;
    static kSecClassGenericPassword: Ref;
    static kSecAttrService: Ref;
    static kSecAttrAccount: Ref;
    static kSecReturnData: Ref;
    static kSecValueData: Ref;
    static kSecGuestAttributeAudit: Ref;
    static kSecCodeInfoIdentifier: Ref;
    fn SecItemCopyMatching(query: Ref, out: *mut Ref) -> i32;
    fn SecItemAdd(attrs: Ref, out: *mut Ref) -> i32;
    fn SecItemUpdate(query: Ref, attrs: Ref) -> i32;
    fn SecItemDelete(query: Ref) -> i32;

    fn SSLCreateContext(alloc: Ref, side: u32, kind: u32) -> Ref;
    fn SSLSetIOFuncs(ctx: Ref, r: ReadFn, w: WriteFn) -> i32;
    fn SSLSetConnection(ctx: Ref, conn: Ref) -> i32;
    fn SSLSetProtocolVersionMin(ctx: Ref, v: i32) -> i32;
    fn SSLSetSessionOption(ctx: Ref, option: i32, value: u8) -> i32;
    fn SSLHandshake(ctx: Ref) -> i32;
    fn SSLRead(ctx: Ref, data: *mut u8, len: usize, done: *mut usize) -> i32;
    fn SSLWrite(ctx: Ref, data: *const u8, len: usize, done: *mut usize) -> i32;
    fn SSLCopyPeerTrust(ctx: Ref, trust: *mut Ref) -> i32;
    fn SecTrustGetCertificateAtIndex(trust: Ref, i: isize) -> Ref;
    fn SecCertificateCopyKey(cert: Ref) -> Ref;
    fn SecKeyCopyExternalRepresentation(key: Ref, err: *mut Ref) -> Ref;

    fn SecCodeCopyGuestWithAttributes(host: Ref, attrs: Ref, flags: u32, out: *mut Ref) -> i32;
    fn SecCodeCopySigningInformation(code: Ref, flags: u32, out: *mut Ref) -> i32;
    fn SecRequirementCreateWithString(text: Ref, flags: u32, out: *mut Ref) -> i32;
    fn SecCodeCheckValidity(code: Ref, flags: u32, req: Ref) -> i32;
}

extern "C" {
    fn CC_SHA1(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
    fn CC_SHA256(data: *const u8, len: u32, out: *mut u8) -> *mut u8;
    fn CCHmac(alg: u32, key: *const u8, klen: usize, data: *const u8, len: usize, out: *mut u8);
    fn launch_activate_socket(name: *const c_char, fds: *mut *mut c_int, n: *mut usize) -> c_int;
}

/// Owns one CoreFoundation object; null is allowed.
struct Cf(Ref);

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

const UTF8: u32 = 0x0800_0100;

fn cf_string(s: &str) -> Cf {
    Cf(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, UTF8, 0) })
}

fn cf_data(b: &[u8]) -> Cf {
    Cf(unsafe { CFDataCreate(null(), b.as_ptr(), b.len() as isize) })
}

fn cf_dict(keys: &[Ref], values: &[Ref]) -> Cf {
    let n = keys.len().min(values.len()) as isize;
    let calls = &raw const kCFTypeDictionaryKeyCallBacks;
    let value_calls = &raw const kCFTypeDictionaryValueCallBacks;
    Cf(unsafe {
        CFDictionaryCreate(
            null(),
            keys.as_ptr(),
            values.as_ptr(),
            n,
            calls,
            value_calls,
        )
    })
}

/// The bytes of a CFData, which must outlive them.
fn cf_bytes(d: &Cf) -> &[u8] {
    match d.0.is_null() {
        true => &[],
        false => unsafe {
            core::slice::from_raw_parts(CFDataGetBytePtr(d.0), CFDataGetLength(d.0) as usize)
        },
    }
}

pub fn sha1(b: &[u8]) -> [u8; 20] {
    let mut out = [0; 20];
    unsafe { CC_SHA1(b.as_ptr(), b.len() as u32, out.as_mut_ptr()) };
    out
}

pub fn sha256(b: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    unsafe { CC_SHA256(b.as_ptr(), b.len() as u32, out.as_mut_ptr()) };
    out
}

/// HMAC-SHA256.
pub fn hmac(key: &[u8], b: &[u8]) -> [u8; 32] {
    const SHA256: u32 = 2;
    let mut out = [0; 32];
    let (k, d) = (key.as_ptr(), b.as_ptr());
    unsafe { CCHmac(SHA256, k, key.len(), d, b.len(), out.as_mut_ptr()) };
    out
}

pub fn random(b: &mut [u8]) {
    unsafe { libc::arc4random_buf(b.as_mut_ptr().cast(), b.len()) }
}

/// The socket launchd listens on for Haven, if launchd started it.
pub fn launchd_socket() -> Option<Fd> {
    let (mut fds, mut n) = (core::ptr::null_mut(), 0);
    unsafe {
        if launch_activate_socket(c"Listeners".as_ptr(), &mut fds, &mut n) != 0 || n == 0 {
            return None;
        }
        let fd = *fds;
        libc::free(fds.cast());
        Some(Fd(fd))
    }
}

// ---- TLS ----

const WOULD_BLOCK: i32 = -9803;
const CLOSED: i32 = -9806;
const SERVER_AUTH: i32 = -9841;

/// A TLS 1.2 client on a non-blocking socket. What it has to send collects in
/// `out`; the caller writes it.
pub struct Tls {
    ctx: Cf,
    io: Box<Wire>,
}

struct Wire {
    fd: c_int,
    out: Vec<u8>,
}

unsafe extern "C" fn wire_read(conn: Ref, data: *mut u8, len: *mut usize) -> i32 {
    let buf = core::slice::from_raw_parts_mut(data, *len);
    let mut got = 0;
    let end = loop {
        if got == buf.len() {
            break 0;
        }
        match sys::read((*(conn as *const Wire)).fd, &mut buf[got..]) {
            sys::Io::Some(n) => got += n,
            sys::Io::Wait => break WOULD_BLOCK,
            sys::Io::End => break CLOSED,
        }
    };
    *len = got;
    end
}

unsafe extern "C" fn wire_write(conn: Ref, data: *const u8, len: *mut usize) -> i32 {
    let bytes = core::slice::from_raw_parts(data, *len);
    (*(conn as *mut Wire)).out.extend_from_slice(bytes);
    0
}

impl Tls {
    pub fn new(fd: c_int) -> Option<Tls> {
        const CLIENT: u32 = 1;
        const STREAM: u32 = 0;
        const TLS_12: i32 = 8;
        const BREAK_ON_SERVER_AUTH: i32 = 0;
        let mut io = Box::new(Wire {
            fd,
            out: Vec::new(),
        });
        let conn = &raw mut *io as Ref;
        unsafe {
            let ctx = Cf(SSLCreateContext(null(), CLIENT, STREAM));
            let ok = !ctx.0.is_null()
                && SSLSetIOFuncs(ctx.0, wire_read, wire_write) == 0
                && SSLSetConnection(ctx.0, conn) == 0
                && SSLSetProtocolVersionMin(ctx.0, TLS_12) == 0
                && SSLSetSessionOption(ctx.0, BREAK_ON_SERVER_AUTH, 1) == 0;
            ok.then_some(Tls { ctx, io })
        }
    }

    pub fn shake(&mut self) -> Shake {
        match unsafe { SSLHandshake(self.ctx.0) } {
            0 => Shake::Done,
            WOULD_BLOCK => Shake::More,
            SERVER_AUTH => Shake::Key,
            _ => Shake::Failed,
        }
    }

    /// The server's public key as an EC point; `None` if it is no P-256 key.
    pub fn key(&self) -> Option<[u8; 65]> {
        unsafe {
            let mut trust = null();
            SSLCopyPeerTrust(self.ctx.0, &mut trust);
            let trust = Cf(trust);
            if trust.0.is_null() {
                return None;
            }
            // Not owned. Index 0 is what the server sent, without an evaluation;
            // SecTrustCopyCertificateChain would evaluate first and could wait
            // for the network.
            let cert = SecTrustGetCertificateAtIndex(trust.0, 0);
            if cert.is_null() {
                return None;
            }
            let key = Cf(SecCertificateCopyKey(cert));
            if key.0.is_null() {
                return None;
            }
            let raw = Cf(SecKeyCopyExternalRepresentation(
                key.0,
                core::ptr::null_mut(),
            ));
            cf_bytes(&raw)
                .try_into()
                .ok()
                .filter(|k: &[u8; 65]| k[0] == 4)
        }
    }

    pub fn read(&mut self, buf: &mut [u8]) -> sys::Io {
        let mut n = 0;
        let e = unsafe { SSLRead(self.ctx.0, buf.as_mut_ptr(), buf.len(), &mut n) };
        match e {
            _ if n > 0 => sys::Io::Some(n),
            WOULD_BLOCK => sys::Io::Wait,
            _ => sys::Io::End,
        }
    }

    /// A failure shows at the next read.
    pub fn write(&mut self, b: &[u8]) {
        let mut n = 0;
        unsafe { SSLWrite(self.ctx.0, b.as_ptr(), b.len(), &mut n) };
    }

    pub fn out(&mut self) -> &mut Vec<u8> {
        &mut self.io.out
    }
}

// ---- Keychain ----

/// The device token's item, as Haven 0.3 stored it.
fn item(more: &[(Ref, Ref)]) -> Cf {
    let (service, account) = (cf_string("ai.slyy.haven"), cf_string("device-token"));
    let (mut keys, mut values) = unsafe {
        (
            vec![kSecClass, kSecAttrService, kSecAttrAccount],
            vec![kSecClassGenericPassword, service.0, account.0],
        )
    };
    for (k, v) in more {
        keys.push(*k);
        values.push(*v);
    }
    cf_dict(&keys, &values)
}

pub fn token_get() -> Option<Vec<u8>> {
    let mut out = null();
    let found =
        unsafe { SecItemCopyMatching(item(&[(kSecReturnData, kCFBooleanTrue)]).0, &mut out) };
    let data = Cf(out);
    (found == 0).then(|| cf_bytes(&data).to_vec())
}

pub fn token_set(token: &[u8]) -> bool {
    const DUPLICATE: i32 = -25299;
    let data = cf_data(token);
    unsafe {
        match SecItemAdd(item(&[(kSecValueData, data.0)]).0, core::ptr::null_mut()) {
            DUPLICATE => SecItemUpdate(item(&[]).0, cf_dict(&[kSecValueData], &[data.0]).0) == 0,
            e => e == 0,
        }
    }
}

pub fn token_delete() -> bool {
    const NOT_FOUND: i32 = -25300;
    matches!(unsafe { SecItemDelete(item(&[]).0) }, 0 | NOT_FOUND)
}

// ---- Who is calling ----

fn peer_option(fd: c_int, option: c_int, out: &mut [u8]) -> bool {
    let mut len = out.len() as libc::socklen_t;
    let p = out.as_mut_ptr().cast();
    let rc = unsafe { libc::getsockopt(fd, libc::SOL_LOCAL, option, p, &mut len) };
    rc == 0 && len as usize == out.len()
}

/// The audit token of the process at the other end.
pub fn peer_token(fd: c_int) -> Option<[u8; 32]> {
    const LOCAL_PEERTOKEN: c_int = 6;
    let mut t = [0; 32];
    peer_option(fd, LOCAL_PEERTOKEN, &mut t).then_some(t)
}

/// The program at the other end, for development builds.
pub fn peer_path(fd: c_int) -> Text {
    let mut pid = [0; 4];
    if !peer_option(fd, libc::LOCAL_PEERPID, &mut pid) {
        return Text::new();
    }
    path_of(i32::from_ne_bytes(pid))
}

pub fn path_of(pid: libc::pid_t) -> Text {
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    crate::sys::utf8(&buf[..n.max(0) as usize])
}

pub fn peer_uid(fd: c_int) -> Option<u32> {
    let (mut uid, mut gid) = (0, 0);
    (unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } == 0).then_some(uid)
}

/// The code identifier of the process with this audit token, if its signature
/// is valid and Apple issued it to `team`; otherwise macOS's code for why not.
pub fn verified_identifier(token: &[u8; 32], team: &str) -> Result<Text, i32> {
    const SIGNING_INFORMATION: u32 = 2;
    let need = cat(&[
        "anchor apple generic and certificate leaf[subject.OU] = \"",
        team,
        "\"",
    ]);
    let done = |rc| if rc == 0 { Ok(()) } else { Err(rc) };
    unsafe {
        let mut out = null();
        let attrs = cf_dict(&[kSecGuestAttributeAudit], &[cf_data(token).0]);
        done(SecCodeCopyGuestWithAttributes(null(), attrs.0, 0, &mut out))?;
        let code = Cf(out);
        done(SecRequirementCreateWithString(
            cf_string(&need).0,
            0,
            &mut out,
        ))?;
        let need = Cf(out);
        done(SecCodeCheckValidity(code.0, 0, need.0))?;
        done(SecCodeCopySigningInformation(
            code.0,
            SIGNING_INFORMATION,
            &mut out,
        ))?;
        let info = Cf(out);
        let id = CFDictionaryGetValue(info.0, kSecCodeInfoIdentifier); // not owned
        let mut buf = [0 as c_char; 256];
        let ok = !id.is_null()
            && CFStringGetCString(id, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
        ok.then(|| sys::text(buf.as_ptr())).ok_or(0)
    }
}
