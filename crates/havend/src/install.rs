//! `haven install` / `haven uninstall` (macOS): run havend as a per-user
//! launch agent. No app bundle: the signed, notarized `havend` installs itself.
//!
//! install:
//!   1. copy this binary to ~/Library/Application Support/Slyy Haven/bin/havend
//!      (temp file + rename: a running daemon keeps its old inode)
//!   2. write ~/Library/LaunchAgents/ai.slyy.havend.plist pointing at that copy
//!   3. launchctl bootout (old) + bootstrap (new) in the user's GUI domain,
//!      then wait for the socket. launchd owns the socket (socket activation,
//!      see server::listener): it creates it in the app-group container,
//!      starts havend at login and again on demand after a crash
//!
//! Running it again updates the binary and restarts the agent.
//! uninstall: unload, remove the plist and the binary (the socket file may stay). State (grants, pairing)
//! and the Keychain device token stay; `haven unpair` first drops the token.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const LABEL: &str = "ai.slyy.havend";

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())
}

/// Installed binary; fixed, independent of HAVEN_DATA_DIR.
fn bin_path(home: &Path) -> PathBuf {
    home.join("Library/Application Support/Slyy Haven/bin/havend")
}

fn plist_path(home: &Path) -> PathBuf {
    home.join("Library/LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

fn log_path(home: &Path) -> PathBuf {
    home.join("Library/Logs/Slyy Haven/havend.log")
}

fn domain() -> String {
    format!("gui/{}", crate::peer::own_uid())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Launch agent: start at login, restart only after a crash (a clean exit,
/// e.g. "already running", must not loop), stderr to a log file. launchd
/// owns the socket (`Sockets`, mode 0600 = 384); see server::listener.
pub fn plist(bin: &Path, log: &Path, sock: &Path) -> String {
    let bin = xml_escape(&bin.to_string_lossy());
    let log = xml_escape(&log.to_string_lossy());
    let sock = xml_escape(&sock.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{bin}</string>
		<string>serve</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<dict>
		<key>Crashed</key>
		<true/>
	</dict>
	<key>ThrottleInterval</key>
	<integer>10</integer>
	<key>Sockets</key>
	<dict>
		<key>Listeners</key>
		<dict>
			<key>SockPathName</key>
			<string>{sock}</string>
			<key>SockPathMode</key>
			<integer>384</integer>
		</dict>
	</dict>
	<key>StandardErrorPath</key>
	<string>{log}</string>
</dict>
</plist>
"#
    )
}

/// Run /bin/launchctl with `args`, output discarded (its retries are noise);
/// Ok when it exits 0. posix_spawn instead of std::process::Command: havend
/// spawns nothing else, and Command costs ~30 KB of the size budget.
fn launchctl(args: &[&str]) -> Result<(), String> {
    use std::ffi::CString;
    let argv_c = std::iter::once("launchctl")
        .chain(args.iter().copied())
        .map(CString::new)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "launchctl: argument contains NUL".to_string())?;
    let mut argv: Vec<*mut libc::c_char> = argv_c.iter().map(|c| c.as_ptr() as *mut _).collect();
    argv.push(std::ptr::null_mut());
    // launchctl needs no environment.
    let envp: [*mut libc::c_char; 1] = [std::ptr::null_mut()];
    unsafe {
        let mut fa: libc::posix_spawn_file_actions_t = std::mem::zeroed();
        libc::posix_spawn_file_actions_init(&mut fa);
        for fd in [1, 2] {
            libc::posix_spawn_file_actions_addopen(
                &mut fa,
                fd,
                c"/dev/null".as_ptr(),
                libc::O_WRONLY,
                0,
            );
        }
        let mut pid: libc::pid_t = 0;
        let rc = libc::posix_spawn(
            &mut pid,
            c"/bin/launchctl".as_ptr(),
            &fa,
            std::ptr::null(),
            argv.as_ptr(),
            envp.as_ptr(),
        );
        libc::posix_spawn_file_actions_destroy(&mut fa);
        if rc != 0 {
            return Err(format!("launchctl: spawn failed ({rc})"));
        }
        let mut status = 0;
        while libc::waitpid(pid, &mut status, 0) < 0 {
            if *libc::__error() != libc::EINTR {
                return Err("launchctl: wait failed".into());
            }
        }
        if libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0 {
            Ok(())
        } else {
            Err(format!("launchctl {} failed (status {status})", args[0]))
        }
    }
}

/// Unload the agent if it is loaded; not loaded is fine.
fn bootout() {
    let _ = launchctl(&["bootout", &format!("{}/{LABEL}", domain())]);
}

/// Write `data` to `path` (mode 0600 or 0700) via a temp file and rename.
fn write_atomic(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = path.parent().ok_or("bad path")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn install() -> Result<(), String> {
    // Debug builds admit unsigned apps and take a file keystore: never as a service.
    if cfg!(debug_assertions) {
        return Err("this is a debug build; install a release build".into());
    }
    if crate::paths::TEAM_ID_UNSET {
        eprintln!("haven: warning: development build without a Team ID: every app of this user can connect");
    }
    if std::env::var_os("HAVEN_SOCKET").is_some() {
        eprintln!(
            "haven: note: HAVEN_SOCKET is set in this shell; the agent uses the default socket"
        );
    }
    let home = home()?;
    let me = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map_err(|e| format!("own path: {e}"))?;
    let bin = bin_path(&home);
    // Copy unless we already are the installed binary.
    if std::fs::canonicalize(&bin).ok().as_deref() != Some(me.as_path()) {
        let data = std::fs::read(&me).map_err(|e| format!("{}: {e}", me.display()))?;
        write_atomic(&bin, &data, 0o700)?;
    }
    let log = log_path(&home);
    if let Some(d) = log.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    // The socket folder must exist for launchd; created from this (user's)
    // process, the app-group container is not yet guarded against us.
    let sock = crate::paths::default_socket();
    if let Some(d) = sock.parent() {
        crate::paths::ensure_socket_dir(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let pl = plist_path(&home);
    write_atomic(&pl, plist(&bin, &log, &sock).as_bytes(), 0o600)?;

    bootout();
    // bootout returns before the old process is gone: retry briefly.
    let pl_s = pl.to_string_lossy().to_string();
    let t = Instant::now();
    loop {
        match launchctl(&["bootstrap", &domain(), &pl_s]) {
            Ok(()) => break,
            Err(e) if t.elapsed() > Duration::from_secs(5) => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    let t = Instant::now();
    while std::os::unix::net::UnixStream::connect(&sock).is_err() {
        // First start can wait on macOS creating the app-group container.
        if t.elapsed() > Duration::from_secs(15) {
            return Err(format!(
                "agent loaded but {} does not answer; see {}",
                sock.display(),
                log.display()
            ));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("installed {}", bin.display());
    println!("agent     {} ({})", pl.display(), LABEL);
    println!("socket    {}", sock.display());
    println!("log       {}", log.display());
    Ok(())
}

pub fn uninstall() -> Result<(), String> {
    let home = home()?;
    bootout();
    for p in [plist_path(&home), bin_path(&home)] {
        match std::fs::remove_file(&p) {
            Ok(()) => println!("removed {}", p.display()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    // launchd leaves its socket file behind; macOS may refuse to let us
    // delete it from the app-group container. Harmless: the next install
    // replaces it.
    let _ = std::fs::remove_file(crate::paths::default_socket());
    // The bin directory is ours; state next to it stays.
    let _ = std::fs::remove_dir(bin_path(&home).parent().unwrap_or(&home));
    println!(
        "kept state in {} and the Keychain device token (run `haven unpair` first to drop it)",
        crate::paths::data_dir().display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_points_at_the_installed_binary() {
        let home = Path::new("/Users/a&b");
        let sock = Path::new("/Users/a&b/Library/Group Containers/T.ai.slyy/haven.sock");
        let p = plist(&bin_path(home), &log_path(home), sock);
        assert!(p.contains(
            "<string>/Users/a&amp;b/Library/Application Support/Slyy Haven/bin/havend</string>"
        ));
        assert!(p.contains("<string>serve</string>"));
        assert!(p.contains(
            "<string>/Users/a&amp;b/Library/Group Containers/T.ai.slyy/haven.sock</string>"
        ));
        assert!(p.contains("<integer>384</integer>"));
        assert!(p.contains("<string>ai.slyy.havend</string>"));
        assert!(!p.contains("a&b"));
    }
}
