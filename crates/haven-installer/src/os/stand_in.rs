//! Tests on any Unix: files, locks and exchanges are real; signatures and
//! launchd are stand-ins that scripts/installer_test.py provides.
//! Nothing of this is in the program for macOS.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::install::State;

pub const LAUNCHCTL: &str = "launchctl"; // the test's, from PATH
pub const TAR: &str = "tar";

fn test(name: &str) -> PathBuf {
    std::env::var_os("INSTALLER_TEST")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(name)
}

/// Ends here if the test wants to interrupt this step.
fn step(name: &str) {
    if std::env::var("INSTALLER_DIES").as_deref() == Ok(name) {
        unsafe { libc::raise(libc::SIGKILL) };
    }
}

pub fn limit() -> u32 {
    std::env::var("INSTALLER_LIMIT").map_or(120, |s| s.parse().unwrap())
}

pub fn team() -> Option<&'static str> {
    Some("TESTTEAM01")
}

pub fn applications() -> PathBuf {
    test("Applications")
}

pub fn home() -> Option<PathBuf> {
    Some(test("home"))
}

pub fn log(text: &str) {
    eprintln!("{text}");
}

/// The signature is a file with the version and the length of the program.
pub fn signed_version(app: &Path) -> Option<String> {
    if app.to_string_lossy().contains("/.Slyy Haven.") {
        step("after unpack");
    }
    let signature = std::fs::read_to_string(app.join("Contents/signature")).ok()?;
    let (version, length) = signature.trim().split_once(' ')?;
    let program = std::fs::metadata(app.join("Contents/MacOS/havend")).ok()?;
    (program.len().to_string() == length).then(|| version.into())
}

pub fn packed() -> Result<PathBuf, String> {
    step("before unpack");
    Ok(test("Slyy Haven.tar.xz"))
}

pub fn swap(a: &Path, b: &Path) -> io::Result<()> {
    step("before swap");
    let (a, b) = (
        CString::new(a.as_os_str().as_bytes())?,
        CString::new(b.as_os_str().as_bytes())?,
    );
    #[cfg(target_os = "linux")]
    let done = unsafe {
        let here = libc::AT_FDCWD;
        libc::syscall(
            libc::SYS_renameat2,
            here,
            a.as_ptr(),
            here,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    #[cfg(not(target_os = "linux"))]
    let done = -1;
    if done != 0 {
        return Err(io::Error::last_os_error());
    }
    step("after swap");
    Ok(())
}

pub fn register(_: &Path) {
    step("before start");
}

pub fn turned_off(_: &Path) -> bool {
    test("turned-off").exists()
}

pub fn serve(_: fn() -> State) -> ! {
    std::process::exit(2)
}
