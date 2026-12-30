//! Haven's launch agent: what starts it at login and when an app needs it.

use std::path::{Path, PathBuf};

pub const LABEL: &str = "ai.slyy.havend";

/// The agent for one version of Haven, the same for all of them: launchd owns
/// the socket, starts Haven at login and on demand, and again after a crash.
/// AssociatedBundleIdentifiers shows it under the app's name in the system's
/// settings. HAVEN_VERSION makes it another file for each version.
/// MallocNanoZone=0 saves an idle Haven about 240 KB of memory.
pub fn plist(program: &Path, version: &str, socket: &Path, log: &Path) -> String {
    let text = |p: &Path| escape(&p.to_string_lossy());
    let (program, socket, log) = (text(program), text(socket), text(log));
    let version = escape(version);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AssociatedBundleIdentifiers</key>
	<string>ai.slyy.haven</string>
	<key>EnvironmentVariables</key>
	<dict>
		<key>HAVEN_VERSION</key>
		<string>{version}</string>
		<key>MallocNanoZone</key>
		<string>0</string>
	</dict>
	<key>KeepAlive</key>
	<dict>
		<key>Crashed</key>
		<true/>
	</dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{program}</string>
		<string>serve</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>Sockets</key>
	<dict>
		<key>Listeners</key>
		<dict>
			<key>SockPathMode</key>
			<integer>384</integer>
			<key>SockPathName</key>
			<string>{socket}</string>
		</dict>
	</dict>
	<key>StandardErrorPath</key>
	<string>{log}</string>
	<key>ThrottleInterval</key>
	<integer>10</integer>
</dict>
</plist>
"#
    )
}

/// The program an agent starts. Haven writes its agent as XML, always.
pub fn program(plist: &str) -> Option<PathBuf> {
    let arguments = plist.split_once("<key>ProgramArguments</key>")?.1;
    let first = arguments
        .split_once("<string>")?
        .1
        .split_once("</string>")?
        .0;
    let path = first
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    path.starts_with('/').then(|| path.into())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_read_back() {
        let to = Path::new("/Users/a&b <c>/Applications/Slyy Haven.app/Contents/MacOS/havend");
        let text = plist(to, "0.3.2", Path::new("/s"), Path::new("/l"));
        assert_eq!(program(&text).as_deref(), Some(to));
        for broken in [
            "",
            "<key>ProgramArguments</key>",
            "<key>ProgramArguments</key><string>havend</string>",
        ] {
            assert_eq!(program(broken), None);
        }
    }
}
