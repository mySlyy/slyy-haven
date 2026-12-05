//! Haven's one secret, its RACP device token (`pdt1.`), lives only in the OS
//! keystore (hub ADR 0005, P2): the macOS Keychain. Never in files, env or logs.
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
