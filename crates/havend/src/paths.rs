//! Where the socket and Haven's state live.
//!
//! Socket — macOS: the shared Slyy app-group container, the one place
//! sandboxed apps (Mailr) can reach: ~/Library/Group Containers/<TeamID>.ai.slyy/haven.sock.
//! Linux: $XDG_RUNTIME_DIR/slyy-haven.sock. HAVEN_SOCKET overrides both.
//!
//! State (grants, config; no secrets) — macOS: ~/Library/Application Support/Slyy Haven;
//! Linux: $XDG_DATA_HOME/slyy-haven or ~/.local/share/slyy-haven. HAVEN_DATA_DIR overrides.

use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub const TEAM_ID: &str = match option_env!("HAVEN_TEAM_ID") {
    Some(t) if !t.is_empty() => t,
    _ => "UNSETTEAM",
};

/// Development builds without a Team ID cannot verify signatures.
/// An empty value (e.g. an unset CI variable) counts as unset.
pub const TEAM_ID_UNSET: bool = match option_env!("HAVEN_TEAM_ID") {
    Some(t) => t.is_empty(),
    None => true,
};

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

#[cfg(target_os = "macos")]
fn default_socket_path() -> PathBuf {
    home()
        .join("Library/Group Containers")
        .join(format!("{TEAM_ID}.ai.slyy"))
        .join("haven.sock")
}

#[cfg(not(target_os = "macos"))]
fn default_socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(d) => PathBuf::from(d).join("slyy-haven.sock"),
        None => PathBuf::from(format!("/tmp/slyy-haven-{}.sock", crate::peer::own_uid())),
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HAVEN_DATA_DIR") {
        return PathBuf::from(p);
    }
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Slyy Haven")
    } else {
        match std::env::var_os("XDG_DATA_HOME") {
            Some(d) => PathBuf::from(d).join("slyy-haven"),
            None => home().join(".local/share/slyy-haven"),
        }
    }
}
