//! Puts Slyy Haven on this Mac, or updates it, for the Slyy app that carries
//! this program (docs/desktop_apps.md).
//!
//! It is an XPC service inside the app: sandboxed apps may not install
//! anything, and a service of their own runs outside their sandbox. The app can
//! only ask it to run. It takes no path, version or other input, so an app that
//! was taken over cannot make it install anything but the Haven next to it.
//!
//! Apps without a sandbox can run it as a program: `SlyyHavenInstaller install`.

mod agent;
mod install;
mod version;

#[cfg(target_os = "macos")]
#[path = "os/macos.rs"]
mod os;
/// Stand-ins for what only macOS has, so that tests run everywhere.
#[cfg(not(target_os = "macos"))]
#[path = "os/stand_in.rs"]
mod os;

use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => os::serve(run),
        ["install"] => {
            let state = run();
            println!("{}", state.name());
            ExitCode::from(u8::from(state == install::State::Failed))
        }
        _ => {
            eprintln!("usage: SlyyHavenInstaller install");
            ExitCode::from(2)
        }
    }
}

fn run() -> install::State {
    // Should macOS keep it waiting for ever, the app still gets an answer and the
    // next installer its turn. The end may come at any step (install.rs).
    unsafe { libc::alarm(os::limit()) };
    let done = install::Mac::this().and_then(|mac| mac.ensure());
    done.unwrap_or_else(|e| {
        os::log(&e);
        install::State::Failed
    })
}
