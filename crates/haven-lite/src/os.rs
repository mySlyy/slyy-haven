//! What differs by system: TLS, hashes, the key store, and who is calling.
//! Haven runs on macOS only (hub ADR 0011). The other half is for running the
//! tests on Linux and is not in a release build.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;

#[cfg(all(not(target_os = "macos"), debug_assertions))]
#[path = "../tests/linux/mod.rs"]
mod imp;

pub use imp::*;

/// Where a TLS handshake stands.
pub enum Shake {
    Done,
    /// More has to come from the server.
    More,
    /// The server named its key: ask for `Tls::key`, then go on or give up.
    Key,
    Failed,
}

/// The stream to the DART. A release build knows TLS only.
#[cfg(not(debug_assertions))]
impl Tls {
    pub fn open(fd: core::ffi::c_int, _: bool) -> Option<Tls> {
        Tls::new(fd)
    }

    pub fn is_plain(&self) -> bool {
        false
    }
}

/// Debug builds also reach a test DART on this computer without TLS.
#[cfg(debug_assertions)]
pub use debug::Tls;

#[cfg(debug_assertions)]
mod debug {
    use super::{imp, Shake};
    use crate::prelude::*;
    use crate::sys::{self, Io};

    pub enum Tls {
        Tls(imp::Tls),
        Plain(i32, Vec<u8>, bool),
    }

    impl Tls {
        pub fn open(fd: i32, tls: bool) -> Option<Tls> {
            match tls {
                true => imp::Tls::new(fd).map(Tls::Tls),
                false => Some(Tls::Plain(fd, Vec::new(), false)),
            }
        }

        pub fn is_plain(&self) -> bool {
            matches!(self, Tls::Plain(..))
        }

        pub fn shake(&mut self) -> Shake {
            match self {
                Tls::Tls(t) => t.shake(),
                Tls::Plain(.., done) => match core::mem::replace(done, true) {
                    false => Shake::Key,
                    true => Shake::Done,
                },
            }
        }

        pub fn key(&self) -> Option<[u8; 65]> {
            match self {
                Tls::Tls(t) => t.key(),
                Tls::Plain(..) => Some([0; 65]),
            }
        }

        pub fn read(&mut self, b: &mut [u8]) -> Io {
            match self {
                Tls::Tls(t) => t.read(b),
                Tls::Plain(fd, ..) => sys::read(*fd, b),
            }
        }

        pub fn write(&mut self, b: &[u8]) {
            match self {
                Tls::Tls(t) => t.write(b),
                Tls::Plain(_, out, _) => out.extend_from_slice(b),
            }
        }

        pub fn out(&mut self) -> &mut Vec<u8> {
            match self {
                Tls::Tls(t) => t.out(),
                Tls::Plain(_, out, _) => out,
            }
        }
    }
}
