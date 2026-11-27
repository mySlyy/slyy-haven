//! End-to-end: start havend on a temp socket, talk JSON-RPC to it.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Daemon(Child, std::path::PathBuf);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_file(&self.1);
    }
}

fn start(name: &str) -> (Daemon, UnixStream) {
    let sock = std::env::temp_dir().join(format!("haven-test-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock);
    let child = Command::new(env!("CARGO_BIN_EXE_havend"))
        .env("HAVEN_SOCKET", &sock)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let d = Daemon(child, sock.clone());
    let t = Instant::now();
    loop {
        if let Ok(s) = UnixStream::connect(&sock) {
            return (d, s);
        }
        assert!(t.elapsed() < Duration::from_secs(5), "daemon did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn call(s: &mut UnixStream, r: &mut BufReader<UnixStream>, msg: &str) -> String {
    s.write_all(msg.as_bytes()).unwrap();
    s.write_all(b"\n").unwrap();
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    line
}

#[test]
fn initialize_then_models() {
    let (d, mut s) = start("init");
    let mut r = BufReader::new(s.try_clone().unwrap());

    let early = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":1,"method":"models/list"}"#,
    );
    assert!(early.contains("-32002"), "{early}");

    let bad = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":2,"method":"haven/initialize","params":{"protocol":"haven.v2"}}"#,
    );
    assert!(bad.contains("-32001") && bad.contains("haven.v1"), "{bad}");

    let ok = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":3,"method":"haven/initialize","params":{"protocol":"haven.v1","app":{"name":"test"}}}"#,
    );
    assert!(
        ok.contains(r#""result""#) && ok.contains(r#""protocol":"haven.v1""#),
        "{ok}"
    );

    let models = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":4,"method":"models/list"}"#,
    );
    assert!(models.contains(r#""class":"smart""#), "{models}");

    let unknown = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":5,"method":"nope"}"#,
    );
    assert!(unknown.contains("-32601"), "{unknown}");

    let garbage = call(&mut s, &mut r, "{not json");
    assert!(garbage.contains("-32700"), "{garbage}");

    let meta = std::fs::metadata(&d.1).unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
}

#[test]
fn cli_status() {
    let (d, _s) = start("cli");
    let out = Command::new(env!("CARGO_BIN_EXE_havend"))
        .arg("status")
        .env("HAVEN_SOCKET", &d.1)
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains(r#""class":"smart""#));
}

#[test]
fn chat_stream_reply_then_terminal_delta() {
    // No key configured (and no keyring in CI): the stream must still reply
    // first, then end with exactly one error delta.
    let (_d, mut s) = start("chat");
    let mut r = BufReader::new(s.try_clone().unwrap());
    call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":1,"method":"haven/initialize","params":{"protocol":"haven.v1"}}"#,
    );
    let bad = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":2,"method":"chat/stream","params":{"class":"embed","messages":[]}}"#,
    );
    assert!(bad.contains("-32602"), "{bad}");
    let ok = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":3,"method":"chat/stream","params":{"class":"fast","messages":[{"role":"user","content":"hi"}]}}"#,
    );
    assert!(
        ok.contains(r#""id":3"#)
            && ok.contains(r#""stream_id":"s1""#)
            && ok.contains("claude-haiku-5-5"),
        "{ok}"
    );
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert!(
        line.contains(r#""method":"chat/delta""#) && line.contains(r#""type":"error""#),
        "{line}"
    );
    let cancel = call(
        &mut s,
        &mut r,
        r#"{"jsonrpc":"2.0","id":4,"method":"chat/cancel","params":{"stream_id":"s1"}}"#,
    );
    assert!(cancel.contains(r#""cancelled":false"#), "{cancel}");
}
