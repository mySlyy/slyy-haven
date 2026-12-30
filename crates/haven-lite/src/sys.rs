//! The few system calls Haven needs, and text without `core::fmt`.

use crate::prelude::*;
use core::ffi::{c_char, c_int, c_void, CStr};

/// A file descriptor, closed on drop.
pub struct Fd(pub c_int);

impl Drop for Fd {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

pub fn cat(parts: &[&str]) -> Text {
    let mut s = Text::new();
    for p in parts {
        s.push_str(p);
    }
    s
}

/// Text the system gave; empty if it is none.
pub fn utf8(b: &[u8]) -> Text {
    core::str::from_utf8(b).unwrap_or_default().own()
}

pub fn int(n: i64) -> Text {
    let mut buf = [0u8; 20];
    let (mut i, mut left) = (buf.len(), n.unsigned_abs());
    loop {
        i -= 1;
        buf[i] = b'0' + (left % 10) as u8;
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if n < 0 {
        i -= 1;
        buf[i] = b'-';
    }
    utf8(&buf[i..])
}

/// One line on standard error, which launchd keeps in Haven's log file.
/// Never a token, a pairing code or anything an app or the DART said.
pub fn log(parts: &[&str]) {
    let line = cat(&["havend: ", &cat(parts), "\n"]);
    write_all(2, line.as_bytes());
}

/// # Safety
/// `p` is null or a valid C string.
pub unsafe fn text(p: *const c_char) -> Text {
    match p.is_null() {
        true => Text::new(),
        false => utf8(CStr::from_ptr(p).to_bytes()),
    }
}

pub fn env(name: &CStr) -> Option<Text> {
    let v = unsafe { text(libc::getenv(name.as_ptr())) };
    (!v.is_empty()).then_some(v)
}

pub fn errno() -> c_int {
    #[cfg(target_os = "macos")]
    unsafe {
        *libc::__error()
    }
    #[cfg(not(target_os = "macos"))]
    unsafe {
        *libc::__errno_location()
    }
}

fn clock(id: libc::clockid_t) -> libc::timespec {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(id, &mut t) };
    t
}

/// Milliseconds that only go forward, for waits and deadlines.
pub fn now() -> u64 {
    // Stands still while the Mac sleeps, so a deadline does not pass then.
    #[cfg(target_os = "macos")]
    let t = clock(libc::CLOCK_UPTIME_RAW);
    #[cfg(not(target_os = "macos"))]
    let t = clock(libc::CLOCK_MONOTONIC);
    t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000
}

/// Seconds since 1970.
pub fn unix() -> i64 {
    clock(libc::CLOCK_REALTIME).tv_sec
}

/// Whether a descriptor would only block now.
fn again() -> bool {
    matches!(errno(), libc::EAGAIN | libc::EINTR)
}

/// What a read or write on a non-blocking descriptor came to.
pub enum Io {
    Some(usize),
    /// Nothing now.
    Wait,
    /// Closed or failed.
    End,
}

pub fn read(fd: c_int, buf: &mut [u8]) -> Io {
    match unsafe { libc::read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) } {
        n if n > 0 => Io::Some(n as usize),
        n if n < 0 && again() => Io::Wait,
        _ => Io::End,
    }
}

/// Write what the descriptor takes now and drop it from `buf`.
pub fn drain(fd: c_int, buf: &mut Vec<u8>) -> Io {
    match unsafe { libc::write(fd, buf.as_ptr() as *const c_void, buf.len()) } {
        n if n >= 0 => {
            buf.drain(..n as usize);
            // A long answer must not keep its memory for good.
            if buf.is_empty() && buf.capacity() > 4096 {
                *buf = Vec::new();
            }
            Io::Some(n as usize)
        }
        _ if again() => Io::Wait,
        _ => Io::End,
    }
}

/// Write everything to a blocking descriptor.
pub fn write_all(fd: c_int, mut b: &[u8]) -> bool {
    while !b.is_empty() {
        let n = unsafe { libc::write(fd, b.as_ptr() as *const c_void, b.len()) };
        if n > 0 {
            b = &b[n as usize..];
        } else if errno() != libc::EINTR {
            return false;
        }
    }
    true
}

/// Read a blocking descriptor to its end, at most `max` bytes.
pub fn read_all(fd: c_int, max: usize) -> Option<Vec<u8>> {
    let (mut out, mut buf) = (Vec::new(), [0u8; 4096]);
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        match n {
            0 => return Some(out),
            n if n > 0 && out.len() + n as usize <= max => {
                out.extend_from_slice(&buf[..n as usize])
            }
            n if n < 0 && errno() == libc::EINTR => {}
            _ => return None,
        }
    }
}

/// Never blocks, and is not passed on to a program Haven starts.
pub fn nonblocking(fd: c_int) {
    unsafe {
        libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK);
        libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
    }
}

pub fn pipe() -> Option<(Fd, Fd)> {
    let mut p = [0; 2];
    if unsafe { libc::pipe(p.as_mut_ptr()) } != 0 {
        return None;
    }
    for fd in p {
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    Some((Fd(p[0]), Fd(p[1])))
}

pub fn open(path: &str, flags: c_int) -> Option<Fd> {
    let fd = unsafe { libc::open(path.own().as_c().as_ptr(), flags | libc::O_CLOEXEC, 0o600) };
    (fd >= 0).then(|| Fd(fd))
}

/// The whole file; `Ok(None)` if there is none.
pub fn read_file(path: &str) -> Result<Option<Vec<u8>>, ()> {
    match open(path, libc::O_RDONLY) {
        Some(fd) => read_all(fd.0, 16 << 20).map(Some).ok_or(()),
        None if errno() == libc::ENOENT => Ok(None),
        None => Err(()),
    }
}

/// Replace a file in one step: temporary file, sync, rename. Mode 0600.
pub fn write_file(path: &str, data: &str) -> bool {
    let tmp = cat(&[path, ".tmp"]);
    let Some(fd) = open(&tmp, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC) else {
        return false;
    };
    write_all(fd.0, data.as_bytes())
        && unsafe {
            libc::fsync(fd.0) == 0
                && libc::rename(tmp.as_c().as_ptr(), path.own().as_c().as_ptr()) == 0
        }
}

/// Create a folder and those above it, for this user only.
pub fn make_dir(path: &str) {
    let ends = path.char_indices().filter(|(i, c)| *c == '/' && *i > 0);
    for end in ends.map(|(i, _)| i).chain([path.len()]) {
        unsafe { libc::mkdir(path[..end].own().as_c().as_ptr(), 0o700) };
    }
}

/// Start a program with nothing of Haven's: no environment, no descriptors,
/// output to `out` or nowhere.
pub fn spawn(args: &[&str], out: Option<&Fd>) -> Option<libc::pid_t> {
    let held: Vec<Text> = args.iter().map(|a| a.own()).collect();
    let c = |a: &Text| a.as_c().as_ptr() as *mut c_char;
    let mut argv: Vec<*mut c_char> = held.iter().map(c).collect();
    argv.push(core::ptr::null_mut());
    let envp = [core::ptr::null_mut::<c_char>()];
    let mut pid = 0;
    let ok = unsafe {
        let mut fa: libc::posix_spawn_file_actions_t = core::mem::zeroed();
        libc::posix_spawn_file_actions_init(&mut fa);
        for fd in 0..3 {
            match out {
                Some(o) if fd == 1 => libc::posix_spawn_file_actions_adddup2(&mut fa, o.0, 1),
                _ => libc::posix_spawn_file_actions_addopen(
                    &mut fa,
                    fd,
                    c"/dev/null".as_ptr(),
                    libc::O_RDWR,
                    0,
                ),
            };
        }
        // Every descriptor of Haven's is close-on-exec, also without this.
        let mut attr: libc::posix_spawnattr_t = core::mem::zeroed();
        libc::posix_spawnattr_init(&mut attr);
        #[cfg(target_os = "macos")]
        libc::posix_spawnattr_setflags(&mut attr, libc::POSIX_SPAWN_CLOEXEC_DEFAULT as _);
        let rc = libc::posix_spawn(&mut pid, argv[0], &fa, &attr, argv.as_ptr(), envp.as_ptr());
        libc::posix_spawn_file_actions_destroy(&mut fa);
        libc::posix_spawnattr_destroy(&mut attr);
        rc == 0
    };
    ok.then_some(pid)
}

/// A finished program: whether it ended well. `None` while it runs.
pub fn ended(pid: libc::pid_t, wait: bool) -> Option<bool> {
    let mut status = 0;
    let flags = if wait { 0 } else { libc::WNOHANG };
    match unsafe { libc::waitpid(pid, &mut status, flags) } {
        0 => None,
        n => Some(n == pid && libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0),
    }
}
