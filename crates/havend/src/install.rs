//! `haven install` / `haven uninstall` (macOS): run havend as a per-user
//! launch agent. The Slyy Haven app runs these for the user; the signed,
//! notarized `havend` also installs itself without the app.
//!
//! install:
//!   1. inside the app: run from there, and link
//!      ~/Library/Application Support/Slyy Haven/bin/havend to it. Without the
//!      app: copy this binary to that path (temp file + rename: a running
//!      daemon keeps its old inode)
//!   2. write ~/Library/LaunchAgents/ai.slyy.havend.plist pointing at that binary
//!   3. launchctl bootout (old) + bootstrap (new) in the user's GUI domain,
//!      then wait for the socket. launchd owns the socket (socket activation,
//!      see server::listener): it creates it in the app-group container,
//!      starts havend at login and again on demand after a crash
//!
//! Running it again updates the binary and restarts the agent.
//! uninstall: unload, remove the plist and the binary or link (the socket file
//! may stay). State (grants, pairing) and the Keychain device token stay;
//! `haven unpair` first drops the token.

use crate::paths::APP;
use crate::state::write_atomic;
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
/// macOS shows the agent under the app's name in Login Items and asks for
/// local network access in the app's name (AssociatedBundleIdentifiers).
/// Without malloc's zone for tiny blocks (MallocNanoZone) an idle havend takes
/// about 240 KB less memory; it allocates too little to gain from that zone.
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
	<key>AssociatedBundleIdentifiers</key>
	<string>{APP}</string>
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
	<key>EnvironmentVariables</key>
	<dict>
		<key>MallocNanoZone</key>
		<string>0</string>
	</dict>
</dict>
</plist>
"#
    )
}

fn launchctl(args: &[&str]) -> Result<(), String> {
    match crate::exec::wait(crate::exec::spawn(c"/bin/launchctl", args)?)? {
        0 => Ok(()),
        code => Err(format!("launchctl {} failed ({code})", args[0])),
    }
}

/// Unload the agent if it is loaded; not loaded is fine.
fn bootout() {
    let _ = launchctl(&["bootout", &format!("{}/{LABEL}", domain())]);
}

/// Write `data` to `path`, in a folder that may not exist yet.
fn write(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let dir = path.parent().ok_or("bad path")?;
    std::fs::create_dir_all(dir)
        .and_then(|()| write_atomic(path, data, mode))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Inside the app havend runs from where it is: one copy on disk, replaced
/// together with the app.
fn in_app(me: &Path) -> bool {
    me.ends_with("Contents/MacOS/havend")
}

/// Keep the CLI at its known path as a link to the app's havend. Replaces the
/// copy an install without the app left there.
fn link_cli(at: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(d) = at.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = at.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    std::os::unix::fs::symlink(to, &tmp)?;
    std::fs::rename(&tmp, at)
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
    let mut bin = bin_path(&home);
    if in_app(&me) {
        link_cli(&bin, &me).map_err(|e| format!("{}: {e}", bin.display()))?;
        bin = me;
    // Copy unless we already are the installed binary.
    } else if std::fs::canonicalize(&bin).ok().as_deref() != Some(me.as_path()) {
        let data = std::fs::read(&me).map_err(|e| format!("{}: {e}", me.display()))?;
        write(&bin, &data, 0o700)?;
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
    write(&pl, plist(&bin, &log, &sock).as_bytes(), 0o600)?;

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
        assert!(p.contains("<key>MallocNanoZone</key>\n\t\t<string>0</string>"));
        assert!(p.contains("<string>ai.slyy.havend</string>"));
        assert!(!p.contains("a&b"));
        assert!(p.contains("<key>AssociatedBundleIdentifiers</key>\n\t<string>ai.slyy.haven<"));
    }

    #[test]
    fn only_the_apps_havend_runs_in_place() {
        let app = "/Applications/Slyy Haven.app/Contents/MacOS/havend";
        assert!(in_app(Path::new(app)));
        assert!(!in_app(&bin_path(Path::new("/Users/a"))));
        assert!(!in_app(Path::new("/Users/a/Downloads/havend")));
    }

    #[test]
    fn the_cli_link_replaces_an_older_copy() {
        let dir = std::env::temp_dir().join(format!("haven-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (at, to) = (bin_path(&dir), dir.join("havend"));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "0.1.0").unwrap();
        std::fs::write(&to, "new").unwrap();
        for _ in 0..2 {
            link_cli(&at, &to).unwrap();
            assert_eq!(std::fs::read_link(&at).unwrap(), to);
        }
        // Going back to an install without the app replaces the link, not the app.
        write(&at, b"0.1.0", 0o700).unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "0.1.0");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
