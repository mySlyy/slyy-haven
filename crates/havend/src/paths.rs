//! Where the socket and Haven's state live.
//!
//! Socket — macOS: the shared Slyy app-group container, the one place
//! sandboxed apps (Mailr) can reach: ~/Library/Group Containers/<TeamID>.ai.slyy/haven.sock.
//! Linux: $XDG_RUNTIME_DIR/slyy-haven.sock, else /tmp/slyy-haven-<uid>/haven.sock
//! in a 0700 directory the daemon checks it owns. HAVEN_SOCKET overrides both.
//!
//! State (grants, config; no secrets) — macOS: ~/Library/Application Support/Slyy Haven;
//! Linux: $XDG_DATA_HOME/slyy-haven or ~/.local/share/slyy-haven. HAVEN_DATA_DIR overrides.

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
#[cfg(target_os = "macos")]
pub fn default_socket() -> PathBuf {
    default_socket_path()
}

#[cfg(target_os = "macos")]
fn default_socket_path() -> PathBuf {
    home()
        .join("Library/Group Containers")
        .join(format!("{}.ai.slyy", TEAM_ID.unwrap_or("UNSETTEAM")))
        .join("haven.sock")
}

#[cfg(not(target_os = "macos"))]
fn default_socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) => PathBuf::from(d).join("slyy-haven.sock"),
        None => fallback_dir().join("haven.sock"),
    }
}

/// Socket directory when there is no XDG runtime dir. Shared /tmp, so the
/// daemon creates it 0700 and refuses it if another user got there first.
#[cfg(not(target_os = "macos"))]
fn fallback_dir() -> PathBuf {
    PathBuf::from(format!("/tmp/slyy-haven-{}", crate::peer::own_uid()))
}

/// Create the socket's directory; a directory in shared /tmp must be ours
/// and private.
pub fn ensure_socket_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    #[cfg(not(target_os = "macos"))]
    if dir == fallback_dir() {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::symlink_metadata(dir)?;
        if !m.is_dir() || m.uid() != crate::peer::own_uid() || m.mode() & 0o077 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "{} is not a private directory owned by this user",
                    dir.display()
                ),
            ));
        }
    }
    Ok(())
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HAVEN_DATA_DIR") {
        return PathBuf::from(p);
    }
    default_data_dir()
}

#[cfg(target_os = "macos")]
fn default_data_dir() -> PathBuf {
    home().join("Library/Application Support/Slyy Haven")
}

#[cfg(not(target_os = "macos"))]
fn default_data_dir() -> PathBuf {
    match std::env::var_os("XDG_DATA_HOME") {
        Some(d) => PathBuf::from(d).join("slyy-haven"),
        None => home().join(".local/share/slyy-haven"),
    }
}
