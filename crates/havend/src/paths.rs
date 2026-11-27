//! Where the socket lives.
//!
//! macOS: the shared Slyy app-group container, the one place sandboxed apps
//! (Mailr) can reach: ~/Library/Group Containers/<TeamID>.ai.slyy/haven.sock.
//! The Team ID is set at build time via HAVEN_TEAM_ID.
//! Linux: $XDG_RUNTIME_DIR/slyy-haven.sock.
//! HAVEN_SOCKET overrides both (tests, development).

use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub const TEAM_ID: &str = match option_env!("HAVEN_TEAM_ID") {
    Some(t) => t,
    None => "UNSETTEAM",
};

pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("HAVEN_SOCKET") {
        return PathBuf::from(p);
    }
    default_socket_path()
}

#[cfg(target_os = "macos")]
fn default_socket_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    home.join("Library/Group Containers")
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
