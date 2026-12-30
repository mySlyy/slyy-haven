//! Who is calling, from the system and never from what a request says.
//!
//! A release build admits only processes whose code signature Apple issued to
//! Slyy's team; the app key is `team:<TEAM>/<identifier>`. A build without a
//! Team ID is for development: its keys are `exe:<path>`.

use crate::code::{hex, unhex};
use crate::prelude::*;
use crate::sys::{self, Fd, Io};
use crate::{os, server};

/// Slyy's Apple Team ID, set at build time; empty counts as unset.
pub const TEAM: Option<&str> = match option_env!("HAVEN_TEAM_ID") {
    Some(t) if !t.is_empty() => Some(checked(t)),
    _ => None,
};

/// A wrong value would build a daemon that refuses every app.
const fn checked(t: &str) -> &str {
    let b = t.as_bytes();
    assert!(b.len() == 10, "HAVEN_TEAM_ID must have 10 characters");
    let mut i = 0;
    while i < b.len() {
        assert!(
            b[i].is_ascii_uppercase() || b[i].is_ascii_digit(),
            "HAVEN_TEAM_ID must be A-Z and 0-9"
        );
        i += 1;
    }
    t
}

/// The identifier Haven's own program is signed with. Only `havend call`,
/// which Haven's window runs, may decide grants and pair.
const HAVEN: &str = "ai.slyy.havend";
/// For a signature check, in milliseconds.
const CHECK_MS: u64 = 5000;

/// A known caller.
pub struct Peer {
    pub app: Text,
    pub haven: bool,
}

/// A signature check that is running, in a process of its own: the Security
/// framework keeps about 2 MB after the first one, which ends with it.
pub struct Check {
    pub out: Fd,
    pid: libc::pid_t,
    said: Vec<u8>,
    pub deadline: u64,
}

pub enum Who {
    Known(Peer),
    Checking(Check),
    Refused,
}

/// Look at a new connection. `me` is this program's path, asked for once at
/// start: an update may replace the file.
pub fn identify(fd: &Fd, me: &str) -> Who {
    if os::peer_uid(fd.0) != Some(unsafe { libc::getuid() }) {
        return Who::Refused;
    }
    if TEAM.is_none() {
        let path = os::peer_path(fd.0);
        return Who::Known(Peer {
            haven: !path.is_empty() && path == me,
            app: cat(&["exe:", &path]),
        });
    }
    let start = || {
        let token = hex(&os::peer_token(fd.0)?);
        let (out, w) = sys::pipe()?;
        sys::nonblocking(out.0);
        let pid = sys::spawn(&[me, "verify-peer", &token], Some(&w))?;
        Some(Check {
            out,
            pid,
            said: Vec::new(),
            deadline: sys::now() + CHECK_MS,
        })
    };
    start().map_or(Who::Refused, Who::Checking)
}

impl Check {
    /// `None` while it runs. Whatever is not a clear yes is a no.
    pub fn result(&mut self) -> Option<Option<Peer>> {
        let mut b = [0; 256];
        loop {
            match sys::read(self.out.0, &mut b) {
                Io::Some(n) if self.said.len() < 512 => self.said.extend_from_slice(&b[..n]),
                Io::Wait if sys::now() < self.deadline => return None,
                Io::End => break,
                _ => {
                    unsafe { libc::kill(self.pid, libc::SIGKILL) };
                    break;
                }
            }
        }
        let ok = sys::ended(self.pid, true) == Some(true);
        self.pid = 0;
        let id = core::str::from_utf8(&self.said).unwrap_or_default();
        let plain = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_');
        let plain = !id.is_empty() && id.bytes().all(plain);
        if !ok && plain {
            log(&["signature check: ", id]);
        }
        let ok = ok && plain;
        Some(ok.then(|| Peer {
            haven: id == HAVEN,
            app: cat(&["team:", TEAM.unwrap_or_default(), "/", id]),
        }))
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        if self.pid > 0 {
            unsafe { libc::kill(self.pid, libc::SIGKILL) };
            sys::ended(self.pid, true);
        }
    }
}

/// `havend verify-peer <audit token>`: print the identifier of that process
/// if its signature is Slyy's. If not, print macOS's code for why, and fail.
pub fn verify(token: &str) -> i32 {
    let (Some(token), Some(team)) = (unhex(token), TEAM) else {
        return server::FAILED;
    };
    let id = os::verified_identifier(&token, team);
    let ok = id.is_ok();
    let said = id.unwrap_or_else(|why| sys::int(why.into()));
    match sys::write_all(1, said.as_bytes()) && ok {
        true => 0,
        false => server::FAILED,
    }
}
