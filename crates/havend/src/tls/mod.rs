//! OS-provided TLS (Security.framework). No TLS code is compiled into havend.

mod macos;
pub use macos::Tls;
