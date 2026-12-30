//! Slyy Haven's daemon for one DART per user, reached at its IP address
//! (proposal: hub ADR 0019). It serves haven.v1.1 to this user's Slyy apps on
//! a local socket and keeps one authenticated RACP link to the DART.
//!
//! One thread and one `poll`: apps, the link and helper pipes are state
//! machines in `Haven`. The program is `no_std`: it needs from Rust's library
//! only what allocates, and takes files, sockets, TLS and hashes from macOS.
//!
//! ```text
//! havend serve                  the launch agent
//! havend socket                 its path, after making the folder
//! havend call <method>          one haven.v1 request, params on standard input
//! havend verify-peer <token>    signature check of one app, in its own process
//! ```
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), no_main)]
// A boxed value is moved and stored as one pointer, in less code.
#![allow(clippy::vec_box, clippy::box_collection, clippy::borrowed_box)]

extern crate alloc;
#[cfg(debug_assertions)]
extern crate std;

mod code;
mod conn;
mod json;
mod keychain;
mod link;
mod os;
mod peer;
mod runs;
mod server;
mod state;
mod sys;
mod text;

#[cfg(test)]
#[path = "../tests/common/code.rs"]
mod maker;

mod prelude {
    pub use crate::json::{fill, V};
    pub use crate::sys::{cat, int, log};
    pub use crate::text::{Own, Text};
    pub use alloc::boxed::Box;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}

#[cfg(not(debug_assertions))]
mod bare {
    use core::alloc::{GlobalAlloc, Layout};

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! {
        unsafe { libc::abort() }
    }

    struct Malloc;

    /// Nothing here is aligned to more than malloc's 16 bytes.
    unsafe impl GlobalAlloc for Malloc {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            libc::malloc(l.size()).cast()
        }
        unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
            libc::free(p.cast())
        }
        unsafe fn realloc(&self, p: *mut u8, _: Layout, n: usize) -> *mut u8 {
            libc::realloc(p.cast(), n).cast()
        }
    }

    #[global_allocator]
    static HEAP: Malloc = Malloc;
}

/// # Safety
/// Called once by the C runtime with a valid argument vector.
#[cfg_attr(not(test), no_mangle)]
#[cfg_attr(test, allow(dead_code))]
unsafe extern "C" fn main(argc: i32, argv: *const *const libc::c_char) -> i32 {
    libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    let arg = |i| (i < argc).then(|| sys::text(*argv.offset(i as isize)));
    match (arg(1).as_deref(), arg(2)) {
        (Some("serve"), None) => server::serve(),
        (Some("socket"), None) => server::show_socket(),
        (Some("call"), Some(method)) => server::call(&method),
        (Some("verify-peer"), Some(token)) => peer::verify(&token),
        _ => {
            sys::log(&["usage: havend serve | socket | call <method>"]);
            2
        }
    }
}
