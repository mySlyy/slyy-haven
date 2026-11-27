//! TLS via the system OpenSSL, loaded at run time (dlopen): adds no bytes for
//! TLS code and follows distro security updates. Trust store: OpenSSL's
//! default paths (honours SSL_CERT_FILE / SSL_CERT_DIR).

use std::ffi::{c_char, c_int, c_long, c_void, CStr, CString};
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::unix::io::AsRawFd;
use std::sync::OnceLock;

type P = *mut c_void;

struct Lib {
    tls_client_method: unsafe extern "C" fn() -> P,
    ctx_new: unsafe extern "C" fn(P) -> P,
    ctx_set_default_verify_paths: unsafe extern "C" fn(P) -> c_int,
    ctx_set_verify: unsafe extern "C" fn(P, c_int, P),
    ctx_ctrl: unsafe extern "C" fn(P, c_int, c_long, P) -> c_long,
    ssl_new: unsafe extern "C" fn(P) -> P,
    ssl_free: unsafe extern "C" fn(P),
    ssl_set_fd: unsafe extern "C" fn(P, c_int) -> c_int,
    ssl_ctrl: unsafe extern "C" fn(P, c_int, c_long, P) -> c_long,
    ssl_set1_host: unsafe extern "C" fn(P, *const c_char) -> c_int,
    ssl_connect: unsafe extern "C" fn(P) -> c_int,
    ssl_read: unsafe extern "C" fn(P, *mut c_void, c_int) -> c_int,
    ssl_write: unsafe extern "C" fn(P, *const c_void, c_int) -> c_int,
    ssl_get_error: unsafe extern "C" fn(P, c_int) -> c_int,
    ssl_shutdown: unsafe extern "C" fn(P) -> c_int,
    ssl_get_verify_result: unsafe extern "C" fn(P) -> c_long,
}

struct Ctx {
    lib: Lib,
    ctx: usize, // SSL_CTX*, shared and thread-safe after setup
}

const SSL_VERIFY_PEER: c_int = 1;
const SSL_CTRL_SET_MIN_PROTO_VERSION: c_int = 123;
const SSL_CTRL_SET_TLSEXT_HOSTNAME: c_int = 55;
const TLS1_2_VERSION: c_long = 0x0303;
const SSL_ERROR_ZERO_RETURN: c_int = 6;
const SSL_ERROR_SYSCALL: c_int = 5;

unsafe fn sym<T>(h: P, name: &CStr) -> Option<T> {
    let p = libc::dlsym(h, name.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(std::mem::transmute_copy(&p))
    }
}

fn load() -> Result<Ctx, String> {
    unsafe {
        let mut h: P = std::ptr::null_mut();
        for name in [c"libssl.so.3", c"libssl.so.1.1"] {
            h = libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if !h.is_null() {
                break;
            }
        }
        if h.is_null() {
            return Err("system OpenSSL (libssl.so.3 or .1.1) not found".into());
        }
        macro_rules! s {
            ($n:literal) => {
                sym(h, $n).ok_or_else(|| format!("libssl lacks {:?}", $n))?
            };
        }
        let lib = Lib {
            tls_client_method: s!(c"TLS_client_method"),
            ctx_new: s!(c"SSL_CTX_new"),
            ctx_set_default_verify_paths: s!(c"SSL_CTX_set_default_verify_paths"),
            ctx_set_verify: s!(c"SSL_CTX_set_verify"),
            ctx_ctrl: s!(c"SSL_CTX_ctrl"),
            ssl_new: s!(c"SSL_new"),
            ssl_free: s!(c"SSL_free"),
            ssl_set_fd: s!(c"SSL_set_fd"),
            ssl_ctrl: s!(c"SSL_ctrl"),
            ssl_set1_host: s!(c"SSL_set1_host"),
            ssl_connect: s!(c"SSL_connect"),
            ssl_read: s!(c"SSL_read"),
            ssl_write: s!(c"SSL_write"),
            ssl_get_error: s!(c"SSL_get_error"),
            ssl_shutdown: s!(c"SSL_shutdown"),
            ssl_get_verify_result: s!(c"SSL_get_verify_result"),
        };
        let ctx = (lib.ctx_new)((lib.tls_client_method)());
        if ctx.is_null() {
            return Err("SSL_CTX_new failed".into());
        }
        if (lib.ctx_set_default_verify_paths)(ctx) != 1 {
            return Err("cannot load system trust store".into());
        }
        (lib.ctx_set_verify)(ctx, SSL_VERIFY_PEER, std::ptr::null_mut());
        (lib.ctx_ctrl)(
            ctx,
            SSL_CTRL_SET_MIN_PROTO_VERSION,
            TLS1_2_VERSION,
            std::ptr::null_mut(),
        );
        Ok(Ctx {
            lib,
            ctx: ctx as usize,
        })
    }
}

fn ctx() -> io::Result<&'static Ctx> {
    static CTX: OnceLock<Result<Ctx, String>> = OnceLock::new();
    CTX.get_or_init(load)
        .as_ref()
        .map_err(|e| io::Error::other(e.clone()))
}

pub struct Tls {
    ssl: P,
    sock: TcpStream,
    c: &'static Ctx,
}

// The SSL object is only used from the owning thread.
unsafe impl Send for Tls {}

impl Tls {
    pub fn connect(sock: TcpStream, host: &str) -> io::Result<Tls> {
        let c = ctx()?;
        let l = &c.lib;
        let name = CString::new(host).map_err(|_| io::Error::other("bad host"))?;
        unsafe {
            let ssl = (l.ssl_new)(c.ctx as P);
            if ssl.is_null() {
                return Err(io::Error::other("SSL_new failed"));
            }
            let t = Tls { ssl, sock, c };
            if (l.ssl_set_fd)(ssl, t.sock.as_raw_fd()) != 1
                || (l.ssl_ctrl)(ssl, SSL_CTRL_SET_TLSEXT_HOSTNAME, 0, name.as_ptr() as P) != 1
                || (l.ssl_set1_host)(ssl, name.as_ptr()) != 1
            {
                return Err(io::Error::other("TLS setup failed"));
            }
            if (l.ssl_connect)(ssl) != 1 {
                let v = (l.ssl_get_verify_result)(ssl);
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionRefused,
                    format!("TLS handshake with {host} failed (verify result {v})"),
                ));
            }
            Ok(t)
        }
    }

    pub fn tcp(&self) -> &TcpStream {
        &self.sock
    }
}

impl Read for Tls {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let l = &self.c.lib;
        let n = buf.len().min(c_int::MAX as usize) as c_int;
        let r = unsafe { (l.ssl_read)(self.ssl, buf.as_mut_ptr() as *mut c_void, n) };
        if r > 0 {
            return Ok(r as usize);
        }
        match unsafe { (l.ssl_get_error)(self.ssl, r) } {
            SSL_ERROR_ZERO_RETURN => Ok(0),
            // Peer closed without close_notify: report EOF; HTTP framing
            // (Content-Length / chunked) detects truncated bodies.
            SSL_ERROR_SYSCALL if r == 0 => Ok(0),
            e => Err(io::Error::other(format!("TLS read error {e}"))),
        }
    }
}

impl Write for Tls {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let l = &self.c.lib;
        let n = buf.len().min(c_int::MAX as usize) as c_int;
        let r = unsafe { (l.ssl_write)(self.ssl, buf.as_ptr() as *const c_void, n) };
        if r > 0 {
            Ok(r as usize)
        } else {
            Err(io::Error::other(format!("TLS write error {}", unsafe {
                (l.ssl_get_error)(self.ssl, r)
            })))
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        unsafe {
            (self.c.lib.ssl_shutdown)(self.ssl);
            (self.c.lib.ssl_free)(self.ssl);
        }
    }
}
