//! Haven's one secret, its RACP device token (`pdt1.`), lives only in the OS
//! keystore (hub ADR 0005, P2): macOS Keychain, Linux Secret Service
//! (libsecret, loaded at run time). Never in files, env or logs.
//!
//! Item: service "ai.slyy.haven", account "device-token".

use std::io;

pub const SERVICE: &str = "ai.slyy.haven";
pub const DEVICE_TOKEN: &str = "device-token";

/// Debug builds only: `HAVEN_TEST_KEYSTORE_DIR` keeps items as files in that
/// directory, so tests run without a keyring. Never compiled into release.
#[cfg(debug_assertions)]
fn test_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HAVEN_TEST_KEYSTORE_DIR").map(std::path::PathBuf::from)
}

pub fn get(account: &str) -> io::Result<Option<String>> {
    #[cfg(debug_assertions)]
    if let Some(d) = test_dir() {
        return match std::fs::read_to_string(d.join(account)) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
    }
    imp::get(account)
}

pub fn set(account: &str, secret: &str) -> io::Result<()> {
    #[cfg(debug_assertions)]
    if let Some(d) = test_dir() {
        return std::fs::write(d.join(account), secret);
    }
    imp::set(account, secret)
}

pub fn delete(account: &str) -> io::Result<()> {
    #[cfg(debug_assertions)]
    if let Some(d) = test_dir() {
        return match std::fs::remove_file(d.join(account)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    imp::delete(account)
}

/// Where the token is kept, for `haven doctor` (never the value).
pub fn backend() -> &'static str {
    imp::BACKEND
}

#[cfg(target_os = "macos")]
mod imp {
    use super::SERVICE;
    use std::ffi::c_void;
    use std::io;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type OSStatus = i32;
    const UTF8: u32 = 0x0800_0100;
    const ERR_NOT_FOUND: OSStatus = -25300;
    const ERR_DUPLICATE: OSStatus = -25299;
    pub const BACKEND: &str = "macOS Keychain";

    #[repr(C)]
    struct Callbacks([u8; 0]);

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: Callbacks;
        static kCFTypeDictionaryValueCallBacks: Callbacks;
        static kCFBooleanTrue: CFTypeRef;
        fn CFStringCreateWithBytes(
            a: *const c_void,
            b: *const u8,
            n: isize,
            enc: u32,
            ext: u8,
        ) -> CFStringRef;
        fn CFDataCreate(a: *const c_void, b: *const u8, n: isize) -> CFTypeRef;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
        fn CFDataGetLength(d: CFTypeRef) -> isize;
        fn CFDictionaryCreate(
            a: *const c_void,
            k: *const CFTypeRef,
            v: *const CFTypeRef,
            n: isize,
            kc: *const Callbacks,
            vc: *const Callbacks,
        ) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecClass: CFStringRef;
        static kSecClassGenericPassword: CFStringRef;
        static kSecAttrService: CFStringRef;
        static kSecAttrAccount: CFStringRef;
        static kSecReturnData: CFStringRef;
        static kSecMatchLimit: CFStringRef;
        static kSecMatchLimitOne: CFStringRef;
        static kSecValueData: CFStringRef;
        fn SecItemCopyMatching(q: CFTypeRef, out: *mut CFTypeRef) -> OSStatus;
        fn SecItemAdd(attrs: CFTypeRef, out: *mut CFTypeRef) -> OSStatus;
        fn SecItemUpdate(q: CFTypeRef, attrs: CFTypeRef) -> OSStatus;
        fn SecItemDelete(q: CFTypeRef) -> OSStatus;
    }

    /// Owns one CF object.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }

    fn cfstr(s: &str) -> Cf {
        Cf(unsafe {
            CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0)
        })
    }

    fn dict(pairs: &[(CFTypeRef, CFTypeRef)]) -> Cf {
        let k: Vec<_> = pairs.iter().map(|p| p.0).collect();
        let v: Vec<_> = pairs.iter().map(|p| p.1).collect();
        Cf(unsafe {
            CFDictionaryCreate(
                std::ptr::null(),
                k.as_ptr(),
                v.as_ptr(),
                k.len() as isize,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            )
        })
    }

    fn err(op: &str, st: OSStatus) -> io::Error {
        io::Error::other(format!("Keychain {op} failed (OSStatus {st})"))
    }

    pub fn get(account: &str) -> io::Result<Option<String>> {
        let (svc, acc) = (cfstr(SERVICE), cfstr(account));
        unsafe {
            let q = dict(&[
                (kSecClass, kSecClassGenericPassword),
                (kSecAttrService, svc.0),
                (kSecAttrAccount, acc.0),
                (kSecReturnData, kCFBooleanTrue),
                (kSecMatchLimit, kSecMatchLimitOne),
            ]);
            let mut out: CFTypeRef = std::ptr::null();
            match SecItemCopyMatching(q.0, &mut out) {
                0 => {
                    let d = Cf(out);
                    let bytes = std::slice::from_raw_parts(
                        CFDataGetBytePtr(d.0),
                        CFDataGetLength(d.0) as usize,
                    );
                    String::from_utf8(bytes.to_vec())
                        .map(Some)
                        .map_err(|_| io::Error::other("Keychain item is not UTF-8"))
                }
                ERR_NOT_FOUND => Ok(None),
                st => Err(err("read", st)),
            }
        }
    }

    pub fn set(account: &str, secret: &str) -> io::Result<()> {
        let (svc, acc) = (cfstr(SERVICE), cfstr(account));
        unsafe {
            let data = Cf(CFDataCreate(
                std::ptr::null(),
                secret.as_ptr(),
                secret.len() as isize,
            ));
            let add = dict(&[
                (kSecClass, kSecClassGenericPassword),
                (kSecAttrService, svc.0),
                (kSecAttrAccount, acc.0),
                (kSecValueData, data.0),
            ]);
            match SecItemAdd(add.0, std::ptr::null_mut()) {
                0 => Ok(()),
                ERR_DUPLICATE => {
                    let q = dict(&[
                        (kSecClass, kSecClassGenericPassword),
                        (kSecAttrService, svc.0),
                        (kSecAttrAccount, acc.0),
                    ]);
                    let upd = dict(&[(kSecValueData, data.0)]);
                    match SecItemUpdate(q.0, upd.0) {
                        0 => Ok(()),
                        st => Err(err("update", st)),
                    }
                }
                st => Err(err("add", st)),
            }
        }
    }

    pub fn delete(account: &str) -> io::Result<()> {
        let (svc, acc) = (cfstr(SERVICE), cfstr(account));
        unsafe {
            let q = dict(&[
                (kSecClass, kSecClassGenericPassword),
                (kSecAttrService, svc.0),
                (kSecAttrAccount, acc.0),
            ]);
            match SecItemDelete(q.0) {
                0 | ERR_NOT_FOUND => Ok(()),
                st => Err(err("delete", st)),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::SERVICE;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::io;
    use std::sync::OnceLock;

    pub const BACKEND: &str = "Secret Service (libsecret)";
    type P = *mut c_void;

    #[repr(C)]
    struct Attr {
        name: *const c_char,
        ty: c_int,
    }
    #[repr(C)]
    struct Schema {
        name: *const c_char,
        flags: c_int,
        attributes: [Attr; 32],
        reserved: c_int,
        reserved_p: [P; 7],
    }
    unsafe impl Sync for Schema {}
    unsafe impl Send for Schema {}

    #[repr(C)]
    struct GError {
        domain: u32,
        code: c_int,
        message: *const c_char,
    }

    type Lookup = unsafe extern "C" fn(*const Schema, P, *mut *mut GError, ...) -> *mut c_char;
    type Store = unsafe extern "C" fn(
        *const Schema,
        *const c_char,
        *const c_char,
        *const c_char,
        P,
        *mut *mut GError,
        ...
    ) -> c_int;
    type Clear = unsafe extern "C" fn(*const Schema, P, *mut *mut GError, ...) -> c_int;

    struct Lib {
        lookup: Lookup,
        store: Store,
        clear: Clear,
        free: unsafe extern "C" fn(*mut c_char),
        error_free: unsafe extern "C" fn(*mut GError),
        schema: Schema,
    }
    unsafe impl Sync for Lib {}
    unsafe impl Send for Lib {}

    fn lib() -> io::Result<&'static Lib> {
        static L: OnceLock<Result<Lib, String>> = OnceLock::new();
        L.get_or_init(|| unsafe {
            let h = libc::dlopen(
                c"libsecret-1.so.0".as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            if h.is_null() {
                return Err("libsecret-1.so.0 not found".into());
            }
            let sym = |n: &CStr| {
                let p = libc::dlsym(h, n.as_ptr());
                if p.is_null() {
                    Err(format!("libsecret lacks {n:?}"))
                } else {
                    Ok(p)
                }
            };
            let mut attributes: [Attr; 32] = std::mem::zeroed();
            attributes[0] = Attr {
                name: c"service".as_ptr(),
                ty: 0,
            };
            attributes[1] = Attr {
                name: c"account".as_ptr(),
                ty: 0,
            };
            Ok(Lib {
                lookup: std::mem::transmute::<P, Lookup>(sym(c"secret_password_lookup_sync")?),
                store: std::mem::transmute::<P, Store>(sym(c"secret_password_store_sync")?),
                clear: std::mem::transmute::<P, Clear>(sym(c"secret_password_clear_sync")?),
                free: std::mem::transmute::<P, unsafe extern "C" fn(*mut c_char)>(sym(
                    c"secret_password_free",
                )?),
                error_free: std::mem::transmute::<P, unsafe extern "C" fn(*mut GError)>(sym(
                    c"g_error_free",
                )?),
                schema: Schema {
                    name: c"ai.slyy.haven.Secret".as_ptr(),
                    flags: 0,
                    attributes,
                    reserved: 0,
                    reserved_p: [std::ptr::null_mut(); 7],
                },
            })
        })
        .as_ref()
        .map_err(|e| io::Error::other(e.clone()))
    }

    fn take_err(l: &Lib, e: *mut GError) -> io::Error {
        unsafe {
            let msg = if e.is_null() || (*e).message.is_null() {
                "Secret Service error".to_string()
            } else {
                CStr::from_ptr((*e).message).to_string_lossy().into_owned()
            };
            if !e.is_null() {
                (l.error_free)(e);
            }
            io::Error::other(msg)
        }
    }

    fn cs(s: &str) -> io::Result<CString> {
        CString::new(s).map_err(|_| io::Error::other("NUL in keystore field"))
    }

    pub fn get(account: &str) -> io::Result<Option<String>> {
        let l = lib()?;
        let (svc, acc) = (cs(SERVICE)?, cs(account)?);
        let mut e: *mut GError = std::ptr::null_mut();
        unsafe {
            let p = (l.lookup)(
                &l.schema,
                std::ptr::null_mut(),
                &mut e,
                c"service".as_ptr(),
                svc.as_ptr(),
                c"account".as_ptr(),
                acc.as_ptr(),
                std::ptr::null::<c_char>(),
            );
            if !e.is_null() {
                return Err(take_err(l, e));
            }
            if p.is_null() {
                return Ok(None);
            }
            let v = CStr::from_ptr(p).to_string_lossy().into_owned();
            (l.free)(p);
            Ok(Some(v))
        }
    }

    pub fn set(account: &str, secret: &str) -> io::Result<()> {
        let l = lib()?;
        let (svc, acc, sec) = (cs(SERVICE)?, cs(account)?, cs(secret)?);
        let label = cs(&format!("Slyy Haven: {account}"))?;
        let mut e: *mut GError = std::ptr::null_mut();
        unsafe {
            let ok = (l.store)(
                &l.schema,
                c"default".as_ptr(),
                label.as_ptr(),
                sec.as_ptr(),
                std::ptr::null_mut(),
                &mut e,
                c"service".as_ptr(),
                svc.as_ptr(),
                c"account".as_ptr(),
                acc.as_ptr(),
                std::ptr::null::<c_char>(),
            );
            if ok == 0 {
                return Err(take_err(l, e));
            }
        }
        Ok(())
    }

    pub fn delete(account: &str) -> io::Result<()> {
        let l = lib()?;
        let (svc, acc) = (cs(SERVICE)?, cs(account)?);
        let mut e: *mut GError = std::ptr::null_mut();
        unsafe {
            (l.clear)(
                &l.schema,
                std::ptr::null_mut(),
                &mut e,
                c"service".as_ptr(),
                svc.as_ptr(),
                c"account".as_ptr(),
                acc.as_ptr(),
                std::ptr::null::<c_char>(),
            );
            if !e.is_null() {
                return Err(take_err(l, e));
            }
        }
        Ok(())
    }
}
