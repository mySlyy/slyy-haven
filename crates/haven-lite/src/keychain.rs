//! Haven's one secret, the device token (`pdt1.`), stays in the Keychain:
//! never in a file, the environment or a log.
//!
//! macOS may hold a Keychain call until the user unlocks it. Each call
//! therefore runs on a thread of its own and answers through a pipe, so that
//! Haven goes on serving its apps.

use crate::prelude::*;
use crate::sys::{self, Fd};
use core::ffi::c_void;

pub enum Job {
    Read,
    Store(Text),
    Delete,
}

/// Start `job`. The pipe gives `1` and, for `Read`, the token; or ends empty.
pub fn start(job: Job) -> Option<Fd> {
    let (r, w) = sys::pipe()?;
    sys::nonblocking(r.0);
    let task = Box::into_raw(Box::new((job, w)));
    unsafe {
        let mut thread = core::mem::zeroed();
        if libc::pthread_create(&mut thread, core::ptr::null(), run, task.cast()) != 0 {
            drop(Box::from_raw(task));
            return None;
        }
        libc::pthread_detach(thread);
    }
    Some(r)
}

extern "C" fn run(task: *mut c_void) -> *mut c_void {
    let (job, w) = *unsafe { Box::from_raw(task as *mut (Job, Fd)) };
    let done = match job {
        Job::Read => store::get(),
        Job::Store(t) => store::set(t.as_bytes()).then(Vec::new),
        Job::Delete => store::delete().then(Vec::new),
    };
    if let Some(token) = done {
        let _ = sys::write_all(w.0, b"1") && sys::write_all(w.0, &token);
    }
    core::ptr::null_mut()
}

#[cfg(not(debug_assertions))]
mod store {
    pub use crate::os::{token_delete as delete, token_get as get, token_set as set};
}

/// Debug builds keep the token in a file if `HAVEN_TEST_KEYSTORE_DIR` is set,
/// so that tests touch no Keychain.
#[cfg(debug_assertions)]
mod store {
    use crate::{os, sys};
    use std::string::String;
    use std::vec::Vec;

    fn file() -> Option<String> {
        sys::env(c"HAVEN_TEST_KEYSTORE_DIR").map(|d| std::format!("{}/device-token", &*d))
    }

    pub fn get() -> Option<Vec<u8>> {
        file().map_or_else(os::token_get, |f| std::fs::read(f).ok())
    }

    pub fn set(t: &[u8]) -> bool {
        file().map_or_else(|| os::token_set(t), |f| std::fs::write(f, t).is_ok())
    }

    pub fn delete() -> bool {
        file().map_or_else(os::token_delete, |f| {
            std::fs::remove_file(&f).is_ok() || !std::path::Path::new(&f).exists()
        })
    }
}
