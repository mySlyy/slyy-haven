//! Haven's local interface, haven.v1.1, without a DART.

mod common;

use common::{after, wait, Daemon};
use std::io::Write;
use std::process::Command;
use std::time::{Duration, Instant};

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

    let (ok, list) = d.cli("grants/list", "");
    assert!(
        ok && list.contains("Test App") && list.contains(r#""request_id":"r1""#),
        "{list}"
    );
    d.decide("r1", true);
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
    d.decide("r2", false);
    assert!(a.line().contains(r#""allowed":false"#));
    let again = a.call("grants/request", r#"{"classes":["smart"]}"#);
    assert!(
        again.contains("-32003") && again.contains(r#""retry_after":"#),
        "{again}"
    );

    // Revoke takes effect on the next call.
    d.revoke(&after(&list, r#""app":""#));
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
    d.decide("r1", true);
    drop(a);
    let mut d = d;
    d.restart();
    let mut a = d.app();
    assert!(a.init().contains(r#""classes":["vision"]"#));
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
    // Deciding tells that app, and others get their answers meanwhile.
    let t = Instant::now();
    d.decide("r1", true);
    assert!(d.cli("link/status", "").0);
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    // Nobody waits for it for ever.
    wait("the stalled app is still connected", || {
        a.s.write_all(msg).is_err()
    });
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
        let pid = d.child.id().to_string();
        if let Ok(dir) = std::fs::read_dir(format!("/proc/{pid}/fd")) {
            return dir.count();
        }
        let out = Command::new("lsof")
            .args(["-n", "-P", "-F", "f", "-p"])
            .arg(pid)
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
    assert!(d.cli("link/status", "").0);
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
    let (_, list) = d.cli("grants/list", "");
    assert_eq!(list.matches(r#""request_id":"#).count(), 1, "{list}");
}

/// launchd makes the socket, but not the folder it is in.
#[test]
fn socket_command_makes_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let base = std::env::temp_dir().join(format!("hl-{}-folder", std::process::id()));
    let sock = base.join("in/haven.sock");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_havend-lite"))
        .arg("socket")
        .env("HAVEN_SOCKET", &sock)
        .output()
        .unwrap();
    assert!(out.status.success());
    let said = String::from_utf8(out.stdout).unwrap();
    assert_eq!(said, format!("{}\n", sock.display()));
    let mode = std::fs::metadata(base.join("in")).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o700, "only this user may look in");
    assert!(!sock.exists());
    std::fs::remove_dir_all(base).unwrap();
}
