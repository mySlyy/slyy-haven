//! Caller identity from the OS, never from request fields.
//!
//! Phase 1 checks that the peer runs as the same user. The macOS code-signature
//! check (audit token -> SecCode -> Slyy Team ID) lands with the
//! Security.framework bindings and is reported as `signature_verified: false`
//! until then.

use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;

#[derive(Debug, Clone)]
pub struct Peer {
    pub uid: u32,
    pub pid: Option<i32>,
    pub signature_verified: bool,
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
    Ok(Peer {
        uid: cred.uid,
        pid: Some(cred.pid),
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
    let pid = if rc == 0 { Some(pid) } else { None };
    Ok(Peer {
        uid,
        pid,
        signature_verified: false,
    })
}

pub fn own_uid() -> u32 {
    unsafe { libc::getuid() }
}
