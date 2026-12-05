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

/// Only the peer's uid (CLI checking that the daemon is this user's): no
/// signature check, so no child process.
#[cfg(target_os = "macos")]
pub fn identify_uid(s: &UnixStream) -> std::io::Result<u32> {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    if unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(uid)
}

#[cfg(target_os = "linux")]
pub fn identify_uid(s: &UnixStream) -> std::io::Result<u32> {
    identify(s).map(|p| p.uid)
}

#[cfg(any(target_os = "macos", test))]
type Identity = (Option<String>, Option<String>, bool);

/// Signature check of a peer in a child process: `havend verify-peer <token hex>`.
///
/// After one Developer ID check (Security framework, certificate-chain
/// evaluation) the daemon kept ~2 MB of dirty heap for good; in a child that
/// memory leaves with the child, and havend stays under its 2 MB budget in
/// use. Cost: one process (~10-30 ms) per connecting app.
///
/// Fails closed: spawn error, 5 s timeout or unexpected output = unverified,
/// which a Team ID build refuses. The child is our own binary (path resolved
/// at start); it inherits no descriptors but its stdout pipe
/// (POSIX_SPAWN_CLOEXEC_DEFAULT) and no environment.
#[cfg(target_os = "macos")]
fn isolated_identity(token: &[u8; 32]) -> Option<Identity> {
    use std::ffi::CString;
    use std::time::{Duration, Instant};
    let exe = CString::new(own_exe()?.as_os_str().as_encoded_bytes()).ok()?;
    let arg = CString::new(hex(token)).ok()?;
    let argv = [
        exe.as_ptr() as *mut libc::c_char,
        c"verify-peer".as_ptr() as *mut libc::c_char,
        arg.as_ptr() as *mut libc::c_char,
        std::ptr::null_mut(),
    ];
    let envp: [*mut libc::c_char; 1] = [std::ptr::null_mut()];
    let mut out = Vec::new();
    unsafe {
        let mut p = [0 as libc::c_int; 2];
        if libc::pipe(p.as_mut_ptr()) != 0 {
            return None;
        }
        let (r, w) = (p[0], p[1]);
        let mut fa: libc::posix_spawn_file_actions_t = std::mem::zeroed();
        let mut attr: libc::posix_spawnattr_t = std::mem::zeroed();
        libc::posix_spawn_file_actions_init(&mut fa);
        libc::posix_spawn_file_actions_adddup2(&mut fa, w, 1);
        libc::posix_spawn_file_actions_addopen(
            &mut fa,
            2,
            c"/dev/null".as_ptr(),
            libc::O_WRONLY,
            0,
        );
        libc::posix_spawnattr_init(&mut attr);
        libc::posix_spawnattr_setflags(
            &mut attr,
            libc::POSIX_SPAWN_CLOEXEC_DEFAULT as libc::c_short,
        );
        let mut pid: libc::pid_t = 0;
        let rc = libc::posix_spawn(
            &mut pid,
            exe.as_ptr(),
            &fa,
            &attr,
            argv.as_ptr(),
            envp.as_ptr(),
        );
        libc::posix_spawn_file_actions_destroy(&mut fa);
        libc::posix_spawnattr_destroy(&mut attr);
        libc::close(w);
        if rc != 0 {
            libc::close(r);
            return None;
        }
        // Read until EOF, at most 4 KB, within 5 s.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut buf = [0u8; 512];
        let mut timed_out = false;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                timed_out = true;
                break;
            }
            let mut pfd = libc::pollfd {
                fd: r,
                events: libc::POLLIN,
                revents: 0,
            };
            let n = libc::poll(&mut pfd, 1, left.as_millis().min(5000) as libc::c_int);
            if n < 0 && *libc::__error() == libc::EINTR {
                continue;
            }
            if n <= 0 {
                timed_out = n == 0;
                break;
            }
            let got = libc::read(r, buf.as_mut_ptr() as *mut libc::c_void, buf.len());
            if got <= 0 || out.len() > 4096 {
                break;
            }
            out.extend_from_slice(&buf[..got as usize]);
        }
        libc::close(r);
        if timed_out {
            libc::kill(pid, libc::SIGKILL);
        }
        let mut status = 0;
        while libc::waitpid(pid, &mut status, 0) < 0 && *libc::__error() == libc::EINTR {}
        if timed_out || !(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0) {
            return None;
        }
    }
    parse_identity(std::str::from_utf8(&out).ok()?)
}

#[cfg(any(target_os = "macos", test))]
fn hex(b: &[u8]) -> String {
    // By hand: format!("{:02x}") and from_str_radix cost ~KBs of the size budget.
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for &x in b {
        s.push(D[(x >> 4) as usize] as char);
        s.push(D[(x & 15) as usize] as char);
    }
    s
}

#[cfg(any(target_os = "macos", test))]
fn unhex(s: &str) -> Option<Vec<u8>> {
    let nib = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let b = s.as_bytes();
    if !b.len().is_multiple_of(2) {
        return None;
    }
    b.chunks(2)
        .map(|p| Some(nib(p[0])? << 4 | nib(p[1])?))
        .collect()
}

#[cfg(any(target_os = "macos", test))]
/// Child output: `ok <0|1> <team hex or -> <identifier hex or ->`. Hex because
/// the identifier is chosen by the peer and must not be able to add fields.
fn format_identity(id: &Identity) -> String {
    let f = |v: &Option<String>| v.as_deref().map_or("-".to_string(), |s| hex(s.as_bytes()));
    let v = if id.2 { "1" } else { "0" };
    ["ok ", v, " ", &f(&id.0), " ", &f(&id.1), "\n"].concat()
}

#[cfg(any(target_os = "macos", test))]
fn parse_identity(line: &str) -> Option<Identity> {
    let mut it = line.trim_end_matches('\n').split(' ');
    let (ok, v, t, b) = (it.next()?, it.next()?, it.next()?, it.next()?);
    if ok != "ok" || it.next().is_some() {
        return None;
    }
    let f = |s: &str| -> Option<Option<String>> {
        if s == "-" {
            Some(None)
        } else {
            String::from_utf8(unhex(s)?).ok().map(Some)
        }
    };
    let verified = match v {
        "1" => true,
        "0" => false,
        _ => return None,
    };
    Some((f(t)?, f(b)?, verified))
}

/// `havend verify-peer <token hex>`: the child side of isolated_identity.
/// Prints the identity of the process behind the audit token; exit 1 when
/// it cannot be read (gone, unsigned beyond repair).
#[cfg(target_os = "macos")]
pub fn verify_peer_cmd(token_hex: &str) -> Result<(), String> {
    let t: [u8; 32] = unhex(token_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or("token must be 64 hex characters")?;
    let id = mac::signing_identity(&t).ok_or("no code signature for that token")?;
    print!("{}", format_identity(&id));
    Ok(())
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
    let sig = mac::audit_token(fd).and_then(|t| isolated_identity(&t));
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
    fn identity_wire_format_round_trips_and_resists_injection() {
        let id = (
            Some("W5FXZ96W6V".to_string()),
            Some("ai.slyy.mailr".to_string()),
            true,
        );
        assert_eq!(parse_identity(&format_identity(&id)), Some(id));
        let none = (None, Some("a b 1 x".to_string()), false);
        assert_eq!(parse_identity(&format_identity(&none)), Some(none));
        // Anything off-format is rejected (fails closed).
        for bad in [
            "",
            "ok 1",
            "ok 2 - -",
            "ok 1 - - extra",
            "err 1 - -",
            "ok 1 zz -",
        ] {
            assert_eq!(parse_identity(bad), None, "{bad}");
        }
        assert_eq!(unhex(&hex(&[0, 255, 16])), Some(vec![0, 255, 16]));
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
