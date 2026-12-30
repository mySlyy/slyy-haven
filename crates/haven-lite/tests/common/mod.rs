//! Starts the daemon on a socket and state folder of its own, and talks to it:
//! the test binary plays a third-party app, `havend call` plays Haven's window.
#![allow(dead_code)]

pub mod code;

use haven_core::{json, rpc};
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub struct Daemon {
    pub child: Child,
    pub sock: PathBuf,
    pub data: PathBuf,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.sock);
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

pub fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let t = Instant::now();
    while !done() {
        assert!(t.elapsed() < Duration::from_secs(8), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What stands between `before` and the next quote.
pub fn after(text: &str, before: &str) -> String {
    let rest = text.split(before).nth(1);
    let rest = rest.unwrap_or_else(|| panic!("no {before} in {text}"));
    rest.split('"').next().unwrap().to_string()
}

impl Daemon {
    pub fn start(name: &str) -> Daemon {
        let base = std::env::temp_dir().join(format!("hl-{}-{name}", std::process::id()));
        let (sock, data) = (base.with_extension("sock"), base.with_extension("d"));
        let _ = std::fs::remove_file(&sock);
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("ks")).unwrap();
        let mut d = Daemon {
            child: Command::new("true").spawn().unwrap(),
            sock,
            data,
        };
        d.run();
        d
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_havend-lite"));
        c.args(args)
            .env("HAVEN_SOCKET", &self.sock)
            .env("HAVEN_DATA_DIR", &self.data)
            // Debug builds only: no Keychain, and ws:// to 127.0.0.1.
            .env("HAVEN_TEST_KEYSTORE_DIR", self.data.join("ks"));
        if !self.data.join("tls").exists() {
            c.env("HAVEN_TEST_PLAIN", "1");
        }
        c
    }

    pub fn run(&mut self) {
        let log = std::fs::File::create(self.data.join("log")).unwrap();
        let _ = self.child.wait();
        self.child = self.command(&["serve"]).stderr(log).spawn().unwrap();
        wait("daemon did not start", || {
            UnixStream::connect(&self.sock).is_ok()
        });
    }

    /// Stop the daemon and start a new one on the same socket and state.
    pub fn restart(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        std::fs::remove_file(&self.sock).unwrap();
        self.run();
    }

    /// `havend call`: whether it worked, and what it said.
    pub fn cli(&self, method: &str, params: &str) -> (bool, String) {
        let mut c = self.command(&["call", method]);
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(params.as_bytes()).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    }

    pub fn decide(&self, request: &str, allow: bool) {
        let p = format!(r#"{{"request_id":"{request}","allow":{allow}}}"#);
        let (ok, out) = self.cli("grants/decide", &p);
        assert!(ok, "{out}");
    }

    /// `app` is JSON text without the quotes, as it stands in an answer.
    pub fn revoke(&self, app: &str) {
        let (ok, out) = self.cli("grants/revoke", &format!(r#"{{"app":"{app}"}}"#));
        assert!(ok && out.contains(r#""revoked":true"#), "{out}");
    }

    pub fn pair(&self, code: &str) -> (bool, String) {
        self.cli("link/pair", &format!(r#"{{"code":"{code}"}}"#))
    }

    pub fn unpair(&self) {
        let (ok, out) = self.cli("link/unpair", "");
        assert!(ok && out.contains(r#""unpaired":true"#), "{out}");
    }

    pub fn token(&self) -> Option<String> {
        std::fs::read_to_string(self.data.join("ks/device-token")).ok()
    }

    pub fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.data.join(name)).unwrap_or_default()
    }

    pub fn wait_state(&self, state: &str) {
        let want = format!(r#""state":"{state}""#);
        let mut last = String::new();
        let t = Instant::now();
        while !last.contains(&want) {
            assert!(
                t.elapsed() < Duration::from_secs(8),
                "never {state}: {last}"
            );
            std::thread::sleep(Duration::from_millis(20));
            last = self.cli("link/status", "").1;
        }
    }

    pub fn app(&self) -> App {
        let s = UnixStream::connect(&self.sock).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        App {
            r: BufReader::new(s.try_clone().unwrap()),
            s,
            id: 0,
        }
    }
}

pub struct App {
    pub s: UnixStream,
    r: BufReader<UnixStream>,
    pub id: i64,
}

impl App {
    pub fn any_line(&mut self) -> String {
        let mut buf = Vec::new();
        let m = rpc::read_message(&mut self.r, &mut buf);
        m.unwrap().unwrap_or_default()
    }

    /// The next line that is not `link/changed`: those come at any time.
    pub fn line(&mut self) -> String {
        loop {
            let l = self.any_line();
            if !l.contains(r#""method":"link/changed""#) {
                return l;
            }
        }
    }

    pub fn send(&mut self, method: &str, params: &str) {
        self.id += 1;
        let msg = rpc::request(self.id, method, json::parse(params).unwrap());
        rpc::write_message(&mut self.s, &msg).unwrap();
    }

    pub fn raw(&mut self, line: &str) -> String {
        rpc::write_message(&mut self.s, line).unwrap();
        self.line()
    }

    pub fn call(&mut self, method: &str, params: &str) -> String {
        self.send(method, params);
        self.line()
    }

    pub fn init(&mut self) -> String {
        self.call(
            "haven/initialize",
            r#"{"protocol":"haven.v1","app":{"name":"Test App"}}"#,
        )
    }

    pub fn chat(&mut self, content: &str) -> String {
        let p = r#"{"class":"fast","max_tokens":64,"messages":[{"role":"user","content":"TEXT"}]}"#;
        self.call("chat/stream", &p.replace("TEXT", content))
    }
}
