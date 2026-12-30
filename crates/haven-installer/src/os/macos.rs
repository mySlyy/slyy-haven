//! What only macOS can answer: signatures, login items, Launch Services, XPC.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::OnceLock;

use crate::install::State;

pub const LAUNCHCTL: &str = "/bin/launchctl";
pub const TAR: &str = "/usr/bin/tar";

type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: Ref);
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFGetTypeID(cf: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFStringCreateWithBytes(a: Ref, b: *const u8, n: isize, encoding: u32, external: u8) -> Ref;
    fn CFStringGetCString(s: Ref, buf: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFURLCreateFromFileSystemRepresentation(a: Ref, b: *const u8, n: isize, folder: u8) -> Ref;
}

#[link(name = "Security", kind = "framework")]
extern "C" {
    static kSecCodeInfoPList: Ref;
    fn SecStaticCodeCreateWithPath(path: Ref, flags: u32, out: *mut Ref) -> i32;
    fn SecStaticCodeCheckValidity(code: Ref, flags: u32, requirement: Ref) -> i32;
    fn SecRequirementCreateWithString(text: Ref, flags: u32, out: *mut Ref) -> i32;
    fn SecCodeCopySigningInformation(code: Ref, flags: u32, out: *mut Ref) -> i32;
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn LSRegisterURL(url: Ref, update: u8) -> i32;
}

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Ref;
    fn sel_registerName(name: *const c_char) -> Ref;
    fn objc_msgSend();
}

extern "C" {
    fn openlog(name: *const c_char, options: c_int, facility: c_int);
    fn syslog(priority: c_int, format: *const c_char, ...);

    static _NSConcreteGlobalBlock: c_void;
    static _xpc_type_dictionary: c_void;
    fn xpc_main(handler: extern "C" fn(Ref)) -> !;
    fn xpc_get_type(o: Ref) -> Ref;
    fn xpc_connection_set_event_handler(connection: Ref, handler: &'static Block);
    fn xpc_connection_resume(connection: Ref);
    fn xpc_connection_send_message(connection: Ref, message: Ref);
    fn xpc_connection_send_barrier(connection: Ref, then: &'static Block);
    fn xpc_dictionary_create_reply(message: Ref) -> Ref;
    fn xpc_dictionary_get_remote_connection(message: Ref) -> Ref;
    fn xpc_dictionary_set_string(d: Ref, key: *const c_char, value: *const c_char);
}

/// Owns one CoreFoundation object; null is allowed.
struct Cf(Ref);

impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

const UTF8: u32 = 0x0800_0100;

fn cf_string(s: &str) -> Cf {
    Cf(unsafe { CFStringCreateWithBytes(null(), s.as_ptr(), s.len() as isize, UTF8, 0) })
}

fn cf_url(path: &Path, folder: bool) -> Cf {
    let b = path.as_os_str().as_bytes();
    Cf(unsafe {
        CFURLCreateFromFileSystemRepresentation(null(), b.as_ptr(), b.len() as isize, folder.into())
    })
}

/// Seconds. Two versions that do not start take 40.
pub fn limit() -> u32 {
    120
}

/// Slyy's Apple Team ID, set at build time; `havend` checks its form.
pub fn team() -> Option<&'static str> {
    option_env!("HAVEN_TEAM_ID").filter(|t| !t.is_empty())
}

pub fn applications() -> PathBuf {
    "/Applications".into()
}

/// From the user database: the environment may name another folder.
pub fn home() -> Option<PathBuf> {
    unsafe {
        let user = libc::getpwuid(libc::getuid());
        let home = (!user.is_null()).then(|| CStr::from_ptr((*user).pw_dir))?;
        Some(std::ffi::OsStr::from_bytes(home.to_bytes()).into())
    }
}

/// To the system's log and to the terminal, if there is one:
/// log show --predicate 'process == "SlyyHavenInstaller"'
pub fn log(text: &str) {
    const NOTICE: c_int = 5;
    const USER: c_int = 1 << 3;
    const ALSO_TO_STDERR: c_int = 0x20;
    let text = CString::new(text.replace('\0', "")).unwrap_or_default();
    unsafe {
        openlog(c"SlyyHavenInstaller".as_ptr(), ALSO_TO_STDERR, USER);
        syslog(NOTICE, c"%s".as_ptr(), text.as_ptr());
    }
}

/// The version of the Haven app at this place, if everything in it is as Slyy
/// signed it with its Developer ID.
pub fn signed_version(app: &Path) -> Option<String> {
    const ALL_ARCHITECTURES: u32 = 1;
    const NESTED_CODE: u32 = 1 << 3;
    const STRICT: u32 = 1 << 4;
    // Developer ID: the two marks of Apple's certificates for it.
    let slyy = format!(
        "identifier \"ai.slyy.haven\" and anchor apple generic \
         and certificate 1[field.1.2.840.113635.100.6.2.6] and certificate leaf[field.1.2.840.113635.100.6.1.13] \
         and certificate leaf[subject.OU] = \"{}\"",
        team()?
    );
    unsafe {
        let mut out = null();
        if SecStaticCodeCreateWithPath(cf_url(app, true).0, 0, &mut out) != 0 {
            return None;
        }
        let code = Cf(out);
        if SecRequirementCreateWithString(cf_string(&slyy).0, 0, &mut out) != 0 {
            return None;
        }
        let slyy = Cf(out);
        if SecStaticCodeCheckValidity(code.0, ALL_ARCHITECTURES | NESTED_CODE | STRICT, slyy.0) != 0
            || SecCodeCopySigningInformation(code.0, 0, &mut out) != 0
        {
            return None;
        }
        let info = Cf(out);
        // Values of a dictionary are not owned.
        let plist = CFDictionaryGetValue(info.0, kSecCodeInfoPList);
        if plist.is_null() {
            return None;
        }
        let version = CFDictionaryGetValue(plist, cf_string("CFBundleShortVersionString").0);
        let mut buf = [0 as c_char; 64];
        let ok = !version.is_null()
            && CFGetTypeID(version) == CFStringGetTypeID()
            && CFStringGetCString(version, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
        ok.then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

/// The Haven that came with this app, in the bundle of this program.
pub fn packed() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let contents = me.ancestors().nth(2).ok_or("not in a bundle")?;
    Ok(contents.join("Resources/Slyy Haven.tar.xz"))
}

/// Exchanges two folders in one step.
pub fn swap(a: &Path, b: &Path) -> io::Result<()> {
    let (a, b) = (
        CString::new(a.as_os_str().as_bytes())?,
        CString::new(b.as_os_str().as_bytes())?,
    );
    match unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// `havend` opens its window by name; the system finds a new app only after a
/// while by itself.
pub fn register(app: &Path) {
    unsafe { LSRegisterURL(cf_url(app, true).0, 1) };
}

/// The user has switched this launch agent off in System Settings.
pub fn turned_off(agent: &Path) -> bool {
    const REQUIRES_APPROVAL: isize = 2;
    let url = cf_url(agent, false);
    unsafe {
        // +[SMAppService statusForLegacyURL:]
        let send: extern "C" fn(Ref, Ref, Ref) -> isize =
            std::mem::transmute(objc_msgSend as *const c_void);
        let service = objc_getClass(c"SMAppService".as_ptr());
        !service.is_null()
            && send(
                service,
                sel_registerName(c"statusForLegacyURL:".as_ptr()),
                url.0,
            ) == REQUIRES_APPROVAL
    }
}

// ---- XPC ----

/// A block that captures nothing, as the compiler lays it out for C
/// (https://clang.llvm.org/docs/Block-ABI-Apple.html).
#[repr(C)]
struct Block {
    isa: &'static c_void,
    flags: c_int,
    reserved: c_int,
    invoke: extern "C" fn(&'static Block, Ref),
    descriptor: &'static [usize; 2],
}

unsafe impl Sync for Block {}

const fn block(invoke: extern "C" fn(&'static Block, Ref)) -> Block {
    const GLOBAL: c_int = 1 << 28;
    const SIZE: usize = std::mem::size_of::<Block>();
    Block {
        isa: unsafe { &_NSConcreteGlobalBlock },
        flags: GLOBAL,
        reserved: 0,
        invoke,
        descriptor: &[0, SIZE],
    }
}

static ON_EVENT: Block = block(event);
static ON_SENT: Block = block(sent);
static WORK: OnceLock<fn() -> State> = OnceLock::new();

/// Runs `work` for each message of the app and answers `{state}`. What the
/// message says does not matter. Only the app this service is in can reach it.
pub fn serve(work: fn() -> State) -> ! {
    let _ = WORK.set(work);
    unsafe { xpc_main(connected) }
}

extern "C" fn connected(connection: Ref) {
    unsafe {
        xpc_connection_set_event_handler(connection, &ON_EVENT);
        xpc_connection_resume(connection);
    }
}

extern "C" fn event(_: &'static Block, message: Ref) {
    unsafe {
        if xpc_get_type(message) != &raw const _xpc_type_dictionary {
            return; // the app has closed the connection
        }
        let reply = xpc_dictionary_create_reply(message);
        let connection = xpc_dictionary_get_remote_connection(message);
        let (Some(work), false) = (WORK.get(), reply.is_null()) else {
            return;
        };
        let state = CString::new(work().name()).unwrap_or_default();
        xpc_dictionary_set_string(reply, c"state".as_ptr(), state.as_ptr());
        xpc_connection_send_message(connection, reply);
        xpc_connection_send_barrier(connection, &ON_SENT);
    }
}

/// The answer is on its way: nothing of this stays in memory.
extern "C" fn sent(_: &'static Block, _: Ref) {
    std::process::exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_system_says() {
        assert!(home().is_some_and(|h| h.is_dir()));
        assert!(!unsafe { objc_getClass(c"SMAppService".as_ptr()) }.is_null());
        assert!(!turned_off(Path::new("/nothing/here.plist")));
        let apples = Path::new("/System/Applications/Calculator.app");
        assert!(apples.exists());
        assert_eq!(signed_version(apples), None);
    }

    #[test]
    fn folders_are_exchanged() {
        let folder = std::env::temp_dir().join(format!("swap-{}", std::process::id()));
        let (a, b) = (folder.join("a"), folder.join("b"));
        std::fs::create_dir_all(a.join("was a")).unwrap();
        std::fs::create_dir_all(b.join("was b")).unwrap();
        swap(&a, &b).unwrap();
        assert!(a.join("was b").exists() && b.join("was a").exists());
        assert!(swap(&a, &folder.join("c")).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
