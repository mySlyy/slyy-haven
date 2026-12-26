//! End-to-end: start havend on a temp socket and state dir, talk JSON-RPC to it.
//! The test binary plays a third-party app; `havend <cmd>` plays Haven's own CLI.

use haven_core::{json, rpc};
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Start havend on `sock` with state in `data`, and wait until it answers.
fn spawn_daemon(sock: &std::path::Path, data: &std::path::Path) -> Child {
    let child = Command::new(env!("CARGO_BIN_EXE_havend"))
        .env("HAVEN_SOCKET", sock)
        .env("HAVEN_DATA_DIR", data)
        // Debug-build fake keystore: no keyring is touched by tests.
        .env("HAVEN_TEST_KEYSTORE_DIR", data)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let t = Instant::now();
    while UnixStream::connect(sock).is_err() {
        assert!(t.elapsed() < Duration::from_secs(5), "daemon did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    child
}

struct Daemon {
    child: Child,
    sock: PathBuf,
    data: PathBuf,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.sock);
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

impl Daemon {
    fn start(name: &str) -> Daemon {
        let base = std::env::temp_dir().join(format!("haven-test-{}-{name}", std::process::id()));
        let sock = base.with_extension("sock");
        let data = base.with_extension("d");
        let _ = std::fs::remove_file(&sock);
        let _ = std::fs::remove_dir_all(&data);
        let child = spawn_daemon(&sock, &data);
        Daemon { child, sock, data }
    }

    /// Stop the daemon and start a new one on the same socket and state.
    fn restart(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.sock);
        self.child = spawn_daemon(&self.sock, &self.data);
    }

    fn cli(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_havend"))
            .args(args)
            .env("HAVEN_SOCKET", &self.sock)
            .env("HAVEN_DATA_DIR", &self.data)
            .env("HAVEN_TEST_KEYSTORE_DIR", &self.data)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    }

    fn app(&self) -> App {
        let s = UnixStream::connect(&self.sock).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        App {
            r: BufReader::new(s.try_clone().unwrap()),
            s,
            id: 0,
        }
    }
}

struct App {
    s: UnixStream,
    r: BufReader<UnixStream>,
    id: u32,
}

impl App {
    /// Next message from the daemon, framed by the same reader havend uses.
    fn line(&mut self) -> String {
        let mut buf = Vec::new();
        rpc::read_message(&mut self.r, &mut buf)
            .unwrap()
            .unwrap_or_default()
    }
    /// Send a request built with havend's own helpers; `params` is JSON text.
    fn call(&mut self, method: &str, params: &str) -> String {
        self.id += 1;
        let params = json::parse(params).expect("test params are JSON");
        let msg = rpc::request(self.id as i64, method, params);
        rpc::write_message(&mut self.s, &msg).unwrap();
        self.line()
    }
    fn init(&mut self) -> String {
        self.call(
            "haven/initialize",
            r#"{"protocol":"haven.v1","app":{"name":"Test App"}}"#,
        )
    }
}

#[test]
fn handshake_errors_and_permissions() {
    let d = Daemon::start("hs");
    let mut a = d.app();
    assert!(
        a.call("models/list", "{}").contains("-32002"),
        "must initialize first"
    );
    assert!(a
        .call("haven/initialize", r#"{"protocol":"haven.v2"}"#)
        .contains("-32001"));
    let init = a.init();
    assert!(
        init.contains(r#""protocol":"haven.v1""#) && init.contains(r#""app":"exe:"#),
        "{init}"
    );
    assert!(a.call("nope", "{}").contains("-32601"));
    // Hub spec 003: a method not served yet answers -32601, so consumers show
    // "not available yet". Writes (assist/confirm) wait for slyyd W1-W3.
    assert!(a.call("assist/confirm", "{}").contains("-32601"));
    // An app run needs the user's consent, then a pairing.
    assert!(a.call("assist/run", "{}").contains("-32602"));
    let run = r#"{"agent":"mailr","prompt":"Hi"}"#;
    assert!(a.call("assist/run", run).contains("-32003"));
    // A third-party app may not decide grants or change config.
    assert!(a
        .call("grants/decide", r#"{"request_id":"r1","allow":true}"#)
        .contains("-32004"));
    assert!(a
        .call("config/set", r#"{"slyyd":"vm:1"}"#)
        .contains("-32004"));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&d.sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn consent_flow() {
    let d = Daemon::start("consent");
    let mut a = d.app();
    a.init();
    let denied = a.call(
        "chat/stream",
        r#"{"class":"fast","messages":[{"role":"user","content":"hi"}]}"#,
    );
    assert!(
        denied.contains("-32003") && denied.contains("grants/request"),
        "{denied}"
    );

    let pending = a.call("grants/request", r#"{"classes":["fast"]}"#);
    assert!(
        pending.contains(r#""status":"pending""#) && pending.contains(r#""request_id":"r1""#),
        "{pending}"
    );

    let (ok, list) = d.cli(&["grants", "list"]);
    assert!(
        ok && list.contains("Test App") && list.contains(r#""request_id":"r1""#),
        "{list}"
    );
    let (ok, out) = d.cli(&["grants", "approve", "r1"]);
    assert!(ok, "{out}");
    let note = a.line();
    assert!(
        note.contains("grants/decided") && note.contains(r#""allowed":true"#),
        "{note}"
    );

    // Granted now; the call stops because Haven is not paired with Slyyd.
    let chat = a.call(
        "chat/stream",
        r#"{"class":"fast","messages":[{"role":"user","content":"hi"}]}"#,
    );
    assert!(
        chat.contains("-32007")
            && chat.contains("not paired")
            && chat.contains(r#""configured":false"#),
        "{chat}"
    );
    assert!(a
        .call("grants/request", r#"{"classes":["fast"]}"#)
        .contains(r#""status":"granted""#));
    assert!(a
        .call("models/list", "{}")
        .contains(r#"{"class":"fast","granted":true}"#));

    // Denial: no new prompt during the cooldown.
    a.call("grants/request", r#"{"classes":["smart"]}"#);
    let (ok, _) = d.cli(&["grants", "deny", "r2"]);
    assert!(ok);
    assert!(a.line().contains(r#""allowed":false"#));
    let again = a.call("grants/request", r#"{"classes":["smart"]}"#);
    assert!(
        again.contains("-32003") && again.contains(r#""retry_after":"#),
        "{again}"
    );

    // Config: the developer override counts as configured, but without a
    // pairing there is no device token to connect with.
    let (ok, _) = d.cli(&["config", "slyyd", "slyyd.example.invalid:7443"]);
    assert!(ok);
    let chat = a.call(
        "chat/stream",
        r#"{"class":"fast","messages":[{"role":"user","content":"hi"}]}"#,
    );
    assert!(
        chat.contains("-32007") && chat.contains(r#""configured":true"#),
        "{chat}"
    );

    // Revoke takes effect on the next call.
    let key = list
        .split(r#""app":""#)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    let (ok, _) = d.cli(&["grants", "revoke", &key]);
    assert!(ok);
    assert!(a
        .call(
            "chat/stream",
            r#"{"class":"fast","messages":[{"role":"user","content":"hi"}]}"#
        )
        .contains("-32003"));
}

/// B1: params are checked against the generated contract types (I-20).
#[test]
fn contract_shapes_and_cancel() {
    let d = Daemon::start("contract");
    let mut a = d.app();
    a.init();
    let empty = a.call("chat/stream", r#"{"class":"fast","messages":[]}"#);
    assert!(
        empty.contains("-32602") && empty.contains("ChatStreamParams.messages"),
        "{empty}"
    );
    let no_role = a.call("chat/stream", r#"{"messages":[{"content":"hi"}]}"#);
    assert!(
        no_role.contains("-32602") && no_role.contains("ChatStreamParams.messages[0].role"),
        "{no_role}"
    );
    let class = a.call(
        "chat/stream",
        r#"{"class":"huge","messages":[{"role":"user","content":"hi"}]}"#,
    );
    assert!(
        class.contains("-32602") && class.contains("unknown class"),
        "{class}"
    );
    // No stream was started on this connection: unknown ids are not cancelled.
    assert!(a
        .call("chat/cancel", r#"{"stream_id":"s1"}"#)
        .contains(r#""cancelled":false"#));
    assert!(a.call("chat/cancel", "{}").contains("-32602"));
}

#[test]
fn grants_survive_restart() {
    let d = Daemon::start("restart");
    let mut a = d.app();
    a.init();
    a.call("grants/request", r#"{"classes":["vision"]}"#);
    assert!(d.cli(&["grants", "approve", "r1"]).0);
    drop(a);
    let mut d = d;
    d.restart();
    let mut a = d.app();
    assert!(a.init().contains(r#""classes":["vision"]"#));
    let (ok, doc) = d.cli(&["doctor"]);
    assert!(
        ok && doc.contains("apps with grants: 1") && doc.contains("no secrets"),
        "{doc}"
    );
}

/// CRIE E1: an app that stops reading its replies must not freeze Haven.
/// Before the fix, deciding its request held the state lock while blocked on
/// that app's socket, and every other call (even `status`) hung.
#[test]
fn stalled_app_does_not_freeze_haven() {
    let d = Daemon::start("stall");
    let mut a = d.app();
    a.init();
    assert!(a
        .call("grants/request", r#"{"classes":["fast"]}"#)
        .contains(r#""request_id":"r1""#));
    // Flood requests without reading replies until the socket buffers are full.
    let msg = b"{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"grants/request\",\"params\":{\"classes\":[\"fast\"]}}\n";
    a.s.set_write_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let mut sent = 0;
    while sent < 20_000 && a.s.write_all(msg).is_ok() {
        sent += 1;
    }
    let sock = d.sock.clone();
    let data = d.data.clone();
    let approve = std::thread::spawn(move || {
        Command::new(env!("CARGO_BIN_EXE_havend"))
            .args(["grants", "approve", "r1"])
            .env("HAVEN_SOCKET", &sock)
            .env("HAVEN_DATA_DIR", &data)
            .output()
            .unwrap()
    });
    std::thread::sleep(Duration::from_millis(300));
    // `status` must answer while the app is stalled; a hang fails after 2 s.
    let (tx, rx) = std::sync::mpsc::channel();
    let sock = d.sock.clone();
    let data = d.data.clone();
    std::thread::spawn(move || {
        let out = Command::new(env!("CARGO_BIN_EXE_havend"))
            .arg("status")
            .env("HAVEN_SOCKET", &sock)
            .env("HAVEN_DATA_DIR", &data)
            .output()
            .unwrap();
        let _ = tx.send(out.status.success());
    });
    let ok = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("status hung while an app was stalled");
    assert!(ok);
    assert!(approve.join().unwrap().status.success());
    drop(a);
}

/// CRIE E2: an app that disconnects with an open consent request must not keep
/// its connection (file descriptor) alive in the daemon.
#[test]
fn closed_apps_do_not_leak_connections() {
    let d = Daemon::start("leak");
    // Open descriptors of the daemon: lsof field output, one `f<n>` line per
    // numeric fd (cwd, txt and mapped files are not counted).
    let fds = || {
        let out = Command::new("lsof")
            .args(["-n", "-P", "-F", "f", "-p"])
            .arg(d.child.id().to_string())
            .output()
            .expect("lsof");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| {
                l.strip_prefix('f')
                    .is_some_and(|n| n.bytes().all(|c| c.is_ascii_digit()))
            })
            .count()
    };
    // Warm up: one full connection so lazily opened files are counted.
    let (ok, _) = d.cli(&["status"]);
    assert!(ok);
    let before = fds();
    assert!(before > 0, "lsof saw no descriptors");
    for _ in 0..50 {
        let mut a = d.app();
        a.init();
        a.call("grants/request", r#"{"classes":["vision"]}"#);
    }
    let t = Instant::now();
    while fds() > before + 2 && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        fds() <= before + 2,
        "{} fds after 50 closed apps, {before} before",
        fds()
    );
    let (_, list) = d.cli(&["grants", "list"]);
    assert_eq!(list.matches(r#""request_id":"#).count(), 1, "{list}");
}
