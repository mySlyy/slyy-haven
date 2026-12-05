//! Caller identity from the OS, never from request fields.
//!
//! - Same-uid check on every platform.
//! - macOS: the peer's audit token -> SecCode -> code-signature check against
//!   the Slyy Team ID; the app key is "team:<TEAM>/<bundle id>".
//! - Linux: no code signatures; the app key is "exe:<path>".

use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct Peer {
    pub uid: u32,
    pub pid: Option<i32>,
    pub exe: Option<PathBuf>,
    /// Verified signing identity (macOS), if any.
    pub team: Option<String>,
    pub bundle: Option<String>,
    pub signature_verified: bool,
}

impl Peer {
    /// Stable key that grants are stored under.
    pub fn app_key(&self) -> String {
        match (&self.team, &self.bundle, self.signature_verified) {
            (Some(t), Some(b), true) => format!("team:{t}/{b}"),
            _ => match &self.exe {
                Some(p) => format!("exe:{}", p.display()),
                None => format!("pid-unknown:uid{}", self.uid),
            },
        }
    }

    /// True if the peer is Haven itself (the `haven` CLI): only Haven may
    /// decide grants or change config.
    ///
    /// macOS release builds with a Team ID trust only a verified signature with
    /// one of Haven's own code identifiers. Elsewhere (Linux, development
    /// builds) it is the same executable as the daemon, which any process of
    /// the same user can start: an accepted boundary (decision P24).
    pub fn is_haven(&self) -> bool {
        if cfg!(target_os = "macos") && !cfg!(debug_assertions) && !crate::paths::TEAM_ID_UNSET {
            return self.signature_verified
                && self
                    .bundle
                    .as_deref()
                    .is_some_and(|b| HAVEN_IDENTIFIERS.contains(&b));
        }
        match (own_exe(), &self.exe) {
            (Some(me), Some(them)) => me == them,
            _ => false,
        }
    }
}

/// Code-signing identifier of Haven's own binary (daemon and CLI). The tray
/// app (`ai.slyy.haven`) was removed on 2026-12-05 and no longer counts.
pub const HAVEN_IDENTIFIERS: &[&str] = &["ai.slyy.havend"];

/// Linux shows a replaced or deleted binary as "<path> (deleted)"; after an
/// update the running process still is that program, so drop the marker.
fn strip_deleted(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(s) => PathBuf::from(s),
        None => p,
    }
}

/// The daemon's own resolved path, worked out once at start (call `init`)
/// so that an update replacing the binary on disk changes nothing.
fn own_exe() -> Option<&'static PathBuf> {
    static OWN: OnceLock<Option<PathBuf>> = OnceLock::new();
    OWN.get_or_init(|| {
        std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .ok()
            .map(strip_deleted)
    })
    .as_ref()
}

/// Resolve the daemon's own identity before serving.
pub fn init() {
    let _ = own_exe();
}

pub fn own_uid() -> u32 {
    unsafe { libc::getuid() }
}

#[cfg(target_os = "linux")]
pub fn identify(s: &UnixStream) -> std::io::Result<Peer> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            s.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let exe = std::fs::read_link(format!("/proc/{}/exe", cred.pid))
        .ok()
        .map(strip_deleted);
    Ok(Peer {
        uid: cred.uid,
        pid: Some(cred.pid),
        exe,
        team: None,
        bundle: None,
        signature_verified: false,
    })
}

#[cfg(target_os = "macos")]
pub fn identify(s: &UnixStream) -> std::io::Result<Peer> {
    let fd = s.as_raw_fd();
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    if unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            &mut pid as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    let pid = (rc == 0).then_some(pid);
    let exe = pid.and_then(mac::exe_path);
    let sig = mac::audit_token(fd).and_then(|t| mac::signing_identity(&t));
    let (team, bundle, signature_verified) = match sig {
        Some((t, b, ok)) => (t, b, ok),
        None => (None, None, false),
    };
    Ok(Peer {
        uid,
        pid,
        exe,
        team,
        bundle,
        signature_verified,
    })
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void, CStr};
    use std::path::PathBuf;

    type CFTypeRef = *const c_void;
    type OSStatus = i32;
    const UTF8: u32 = 0x0800_0100;
    /// getsockopt(SOL_LOCAL, LOCAL_PEERTOKEN): the peer's audit_token_t.
    const LOCAL_PEERTOKEN: libc::c_int = 0x006;
    const K_SEC_CS_SIGNING_INFORMATION: u32 = 1 << 1;
    const K_SEC_CS_DEFAULT_FLAGS: u32 = 0;

    #[repr(C)]
    struct Callbacks([u8; 0]);

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: Callbacks;
        static kCFTypeDictionaryValueCallBacks: Callbacks;
        fn CFDataCreate(a: *const c_void, b: *const u8, n: isize) -> CFTypeRef;
        fn CFDictionaryCreate(
            a: *const c_void,
            k: *const CFTypeRef,
            v: *const CFTypeRef,
            n: isize,
            kc: *const Callbacks,
            vc: *const Callbacks,
        ) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, k: CFTypeRef) -> CFTypeRef;
        fn CFStringCreateWithBytes(
            a: *const c_void,
            b: *const u8,
            n: isize,
            enc: u32,
            ext: u8,
        ) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, size: isize, enc: u32) -> u8;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "Security", kind = "framework")]
    extern "C" {
        static kSecGuestAttributeAudit: CFTypeRef;
        static kSecCodeInfoTeamIdentifier: CFTypeRef;
        static kSecCodeInfoIdentifier: CFTypeRef;
        fn SecCodeCopyGuestWithAttributes(
            host: CFTypeRef,
            attrs: CFTypeRef,
            flags: u32,
            out: *mut CFTypeRef,
        ) -> OSStatus;
        fn SecCodeCopySigningInformation(
            code: CFTypeRef,
            flags: u32,
            out: *mut CFTypeRef,
        ) -> OSStatus;
        fn SecRequirementCreateWithString(
            text: CFTypeRef,
            flags: u32,
            out: *mut CFTypeRef,
        ) -> OSStatus;
        fn SecCodeCheckValidity(code: CFTypeRef, flags: u32, req: CFTypeRef) -> OSStatus;
    }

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

    fn to_string(s: CFTypeRef) -> Option<String> {
        if s.is_null() {
            return None;
        }
        let mut buf = [0 as c_char; 512];
        let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, UTF8) };
        (ok != 0).then(|| {
            unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_string_lossy()
                .into_owned()
        })
    }

    pub fn audit_token(fd: libc::c_int) -> Option<[u8; 32]> {
        let mut tok = [0u8; 32];
        let mut len = tok.len() as libc::socklen_t;
        let rc = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_LOCAL,
                LOCAL_PEERTOKEN,
                tok.as_mut_ptr() as *mut c_void,
                &mut len,
            )
        };
        (rc == 0 && len as usize == tok.len()).then_some(tok)
    }

    pub fn exe_path(pid: libc::pid_t) -> Option<PathBuf> {
        let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let n =
            unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr() as *mut c_void, buf.len() as u32) };
        if n <= 0 {
            return None;
        }
        buf.truncate(n as usize);
        String::from_utf8(buf).ok().map(PathBuf::from)
    }

    /// (team id, bundle id, verified against the Slyy Team ID requirement).
    pub fn signing_identity(token: &[u8; 32]) -> Option<(Option<String>, Option<String>, bool)> {
        unsafe {
            let data = Cf(CFDataCreate(
                std::ptr::null(),
                token.as_ptr(),
                token.len() as isize,
            ));
            let keys = [kSecGuestAttributeAudit];
            let vals = [data.0];
            let attrs = Cf(CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                vals.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            ));
            let mut code: CFTypeRef = std::ptr::null();
            if SecCodeCopyGuestWithAttributes(
                std::ptr::null(),
                attrs.0,
                K_SEC_CS_DEFAULT_FLAGS,
                &mut code,
            ) != 0
            {
                return None;
            }
            let code = Cf(code);
            let mut info: CFTypeRef = std::ptr::null();
            if SecCodeCopySigningInformation(code.0, K_SEC_CS_SIGNING_INFORMATION, &mut info) != 0 {
                return None;
            }
            let info = Cf(info);
            let team = to_string(CFDictionaryGetValue(info.0, kSecCodeInfoTeamIdentifier));
            let bundle = to_string(CFDictionaryGetValue(info.0, kSecCodeInfoIdentifier));
            let verified = if let Some(team_id) = crate::paths::TEAM_ID {
                let req_text = format!(
                    "anchor apple generic and certificate leaf[subject.OU] = \"{team_id}\""
                );
                let text = cfstr(&req_text);
                let mut req: CFTypeRef = std::ptr::null();
                SecRequirementCreateWithString(text.0, 0, &mut req) == 0 && {
                    let req = Cf(req);
                    SecCodeCheckValidity(code.0, K_SEC_CS_DEFAULT_FLAGS, req.0) == 0
                }
            } else {
                false
            };
            Some((team, bundle, verified))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_keys() {
        let mut p = Peer {
            uid: 501,
            pid: Some(1),
            exe: Some("/Applications/Slyy Mailr.app/Contents/MacOS/Slyy Mailr".into()),
            team: Some("ABCDE12345".into()),
            bundle: Some("ai.slyy.mailr".into()),
            signature_verified: true,
        };
        assert_eq!(p.app_key(), "team:ABCDE12345/ai.slyy.mailr");
        // An unverified signature never yields a team key.
        p.signature_verified = false;
        assert_eq!(
            p.app_key(),
            "exe:/Applications/Slyy Mailr.app/Contents/MacOS/Slyy Mailr"
        );
    }

    #[test]
    fn deleted_marker_is_dropped() {
        assert_eq!(
            strip_deleted("/usr/bin/havend (deleted)".into()),
            PathBuf::from("/usr/bin/havend")
        );
        assert_eq!(
            strip_deleted("/usr/bin/havend".into()),
            PathBuf::from("/usr/bin/havend")
        );
    }
}
