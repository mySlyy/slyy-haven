//! Where the socket and Haven's state live.
//!
//! Socket — macOS: the shared Slyy app-group container, the one place
//! sandboxed apps (Mailr) can reach: ~/Library/Group Containers/<TeamID>.ai.slyy/haven.sock.
//! HAVEN_SOCKET overrides it.
//!
//! State (grants, config; no secrets): ~/Library/Application Support/Slyy Haven.
//! HAVEN_DATA_DIR overrides it.
//!
//! macOS only (hub ADR 0011).

use std::path::PathBuf;

/// Slyy Apple Team ID, set at build time. `None` in development builds,
/// which cannot verify signatures; an empty value (e.g. an unset CI variable)
/// counts as unset.
pub const TEAM_ID: Option<&str> = match option_env!("HAVEN_TEAM_ID") {
    Some(t) if !t.is_empty() => Some(valid_team_id(t)),
    _ => None,
};
pub const TEAM_ID_UNSET: bool = TEAM_ID.is_none();

/// Build fails unless the Team ID looks like Apple's: 10 of A-Z, 0-9. A
/// wrong value compiles a daemon that refuses every peer (the signature
/// requirement can never match) and serves the wrong app-group socket.
const fn valid_team_id(t: &str) -> &str {
    let b = t.as_bytes();
    assert!(
        b.len() == 10,
        "HAVEN_TEAM_ID must be the 10-character Apple Team ID"
    );
    let mut i = 0;
    while i < b.len() {
        assert!(
            b[i].is_ascii_uppercase() || b[i].is_ascii_digit(),
            "HAVEN_TEAM_ID must be A-Z / 0-9 (Apple Team ID)"
        );
        i += 1;
    }
    t
}

/// Bundle identifier of the Slyy Haven app. The app is not Haven itself
/// (peer::HAVEN_IDENTIFIERS): it acts through the CLI it carries.
pub const APP: &str = "ai.slyy.haven";

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HAVEN_SOCKET") {
        return PathBuf::from(p);
    }
    default_socket_path()
}

/// The socket a launch agent serves (no HAVEN_SOCKET in its environment).
pub fn default_socket() -> PathBuf {
    default_socket_path()
}

fn default_socket_path() -> PathBuf {
    home()
        .join("Library/Group Containers")
        .join(format!("{}.ai.slyy", TEAM_ID.unwrap_or("UNSETTEAM")))
        .join("haven.sock")
}

/// Create the socket's directory (0700).
pub fn ensure_socket_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    Ok(())
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HAVEN_DATA_DIR") {
        return PathBuf::from(p);
    }
    default_data_dir()
}

fn default_data_dir() -> PathBuf {
    home().join("Library/Application Support/Slyy Haven")
}
