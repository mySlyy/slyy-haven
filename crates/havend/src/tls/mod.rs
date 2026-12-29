//! OS-provided TLS (Security.framework). No TLS code is compiled into havend.

mod macos;
pub use macos::Tls;

/// Whether this is the key (SPKI) of the server that Haven is paired with.
pub type IsPaired<'a> = &'a dyn Fn(&[u8]) -> bool;
