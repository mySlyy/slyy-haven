//! End-to-end: havend's RACP link against a mock Slyyd gateway (plain
//! ws:// on 127.0.0.1, which the loopback rule allows). The mock checks the
//! bearer and subprotocol, answers connection/initialize, connection/pair,
//! connection/ping, completion/stream (deltas + finish) and
//! completion/cancel, and closes with 4401 on request.

use haven_core::{json, rpc, ws};
use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAIRING: &str = "ppt1.abcdefghijklmnop";
const DEVICE: &str = "pdt1.device-token-for-tests_0123456789";

type Log = Arc<Mutex<Vec<String>>>;

struct Mock {
    port: u16,
    log: Log,
}

impl Mock {
    fn start() -> Mock {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let log: Log = Arc::default();
        let log2 = log.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let log = log2.clone();
                std::thread::spawn(move || serve(s, log));
            }
        });
        Mock { port, log }
    }

    fn url(&self) -> String {
        format!("ws://127.0.0.1:{}/v1/racp/ws", self.port)
    }

    fn code(&self) -> String {
        format!(
            r#"{{"slyy":1,"url":"{}","token":"{PAIRING}","exp":"2099-01-01T00:00:00.000Z"}}"#,
            self.url()
        )
    }

    fn logged(&self, needle: &str) -> bool {
        self.log.lock().unwrap().iter().any(|l| l.contains(needle))
    }

    fn wait_for(&self, needle: &str) {
        let t = Instant::now();
        while !self.logged(needle) {
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "mock never saw {needle}: {:?}",
                self.log.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// One unmasked server frame.
fn frame(op: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | op];
    if payload.len() < 126 {
        f.push(payload.len() as u8);
    } else {
        f.push(126);
        f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    }
    f.extend_from_slice(payload);
    f
}

/// One masked client frame: (opcode, payload). Clients must mask.
fn read_frame(s: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).ok()?;
    assert!(h[1] & 0x80 != 0, "client frames must be masked");
    let len = match h[1] & 0x7f {
        126 => {
            let mut b = [0u8; 2];
            s.read_exact(&mut b).ok()?;
            u16::from_be_bytes(b) as usize
        }
        127 => {
            let mut b = [0u8; 8];
            s.read_exact(&mut b).ok()?;
            u64::from_be_bytes(b) as usize
        }
        n => n as usize,
    };
    let mut mask = [0u8; 4];
    s.read_exact(&mut mask).ok()?;
    let mut p = vec![0u8; len];
    s.read_exact(&mut p).ok()?;
    for (i, b) in p.iter_mut().enumerate() {
        *b ^= mask[i & 3];
    }
    Some((h[0] & 0x0f, p))
}

fn send(s: &mut TcpStream, msg: &str) {
    let _ = s.write_all(&frame(ws::OP_TEXT, msg.as_bytes()));
}

fn serve(mut s: TcpStream, log: Log) {
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).unwrap_or(0) == 0 {
            return;
        }
        head.push(b[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let header = |name: &str| {
        head.lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case(name).then(|| v.trim().to_string())
            })
            .unwrap_or_default()
    };
    assert!(head.starts_with("GET /v1/racp/ws HTTP/1.1\r\n"), "{head}");
    assert!(
        !head.lines().next().unwrap().contains("token"),
        "token in URL"
    );
    let auth = header("authorization");
    let kind = match auth.strip_prefix("Bearer ") {
        Some(PAIRING) => "pairing",
        Some(DEVICE) => "device",
        _ => "",
    };
    if kind.is_empty() || header("sec-websocket-protocol") != "pi-racp.v1.jsonrpc" {
        log.lock().unwrap().push("refused".into());
        let _ = s.write_all(b"HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\n");
        return;
    }
    log.lock().unwrap().push(format!("upgrade {kind}"));
    let accept = ws::accept_key(&header("sec-websocket-key"));
    let _ = write!(
        s,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: pi-racp.v1.jsonrpc\r\n\r\n"
    );
    // A server-side WebSocket ping right away: Haven must answer it.
    let _ = s.write_all(&frame(ws::OP_PING, b"hb"));
    while let Some((op, p)) = read_frame(&mut s) {
        match op {
            ws::OP_PONG => {
                log.lock().unwrap().push("pong".into());
                continue;
            }
            ws::OP_CLOSE => return,
            ws::OP_TEXT => {}
            _ => panic!("unexpected opcode {op}"),
        }
        let text = String::from_utf8(p).unwrap();
        let v = json::parse(&text).unwrap();
        let method = v
            .get("method")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        log.lock().unwrap().push(format!("{method} {text}"));
        let Some(id) = v.get("id").cloned() else {
            continue;
        };
        let p = v.get("params").cloned().unwrap_or(json::Value::Null);
        let reply = |s: &mut TcpStream, r: &str| {
            send(s, &rpc::result(id.clone(), json::parse(r).unwrap()));
        };
        match (kind, method.as_str()) {
            (_, "connection/initialize") => reply(
                &mut s,
                r#"{"protocolVersion":"1.0","server":{"name":"mock","version":"0"},"connectionId":"c1","principal":{"subject":"d1","roles":["controller","approver"]},"limits":{"maxFrameBytes":1048576}}"#,
            ),
            ("pairing", "connection/pair") => reply(
                &mut s,
                &format!(
                    r#"{{"deviceId":"dev-1","deviceToken":"{DEVICE}","roles":["controller","approver"]}}"#
                ),
            ),
            ("device", "connection/ping") => reply(&mut s, r#"{"ok":true}"#),
            ("device", "completion/stream") => {
                let content = p.get("messages").and_then(|m| m.as_arr()).unwrap()[0]
                    .get("content")
                    .and_then(|c| c.as_str())
                    .unwrap()
                    .to_string();
                match content.as_str() {
                    "hello" => {
                        reply(&mut s, r#"{"streamId":"rs-hello"}"#);
                        for d in [
                            r#"{"streamId":"rs-hello","text":"Hel"}"#,
                            r#"{"streamId":"rs-hello","text":"lo"}"#,
                            r#"{"streamId":"rs-hello","finish":"stop"}"#,
                        ] {
                            let n = rpc::notification("completion/delta", json::parse(d).unwrap());
                            send(&mut s, &n);
                        }
                    }
                    "hold" => {
                        let sid = format!("rs-hold-{}", text.len());
                        reply(&mut s, &format!(r#"{{"streamId":"{sid}"}}"#));
                        let d = format!(r#"{{"streamId":"{sid}","text":"..."}}"#);
                        send(
                            &mut s,
                            &rpc::notification("completion/delta", json::parse(&d).unwrap()),
                        );
                    }
                    "busy" => {
                        let e = r#"{"jsonrpc":"2.0","id":ID,"error":{"code":-32000,"message":"4 open streams","data":{"code":"RATE_LIMITED","message":"4 open streams","retriable":true,"traceId":"t"}}}"#;
                        send(&mut s, &e.replace("ID", &id.to_json()));
                    }
                    "revoke" => {
                        let _ = s.write_all(&frame(
                            ws::OP_CLOSE,
                            &ws::close_payload(4401, "device revoked"),
                        ));
                        return;
                    }
                    _ => panic!("unexpected content {content}"),
                }
            }
            ("device", "completion/cancel") => {
                let sid = p
                    .get("streamId")
                    .and_then(|x| x.as_str())
                    .unwrap()
                    .to_string();
                reply(&mut s, r#"{"cancelled":true}"#);
                let d = format!(r#"{{"streamId":"{sid}","finish":"cancelled"}}"#);
                send(
                    &mut s,
                    &rpc::notification("completion/delta", json::parse(&d).unwrap()),
                );
            }
            _ => panic!("unexpected {kind} call {method}"),
        }
    }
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
        let base = std::env::temp_dir().join(format!("haven-link-{}-{name}", std::process::id()));
        let sock = base.with_extension("sock");
        let data = base.with_extension("d");
        let _ = std::fs::remove_file(&sock);
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("ks")).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_havend"))
            .env("HAVEN_SOCKET", &sock)
            .env("HAVEN_DATA_DIR", &data)
            .env("HAVEN_TEST_KEYSTORE_DIR", data.join("ks"))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let t = Instant::now();
        while UnixStream::connect(&sock).is_err() {
            assert!(t.elapsed() < Duration::from_secs(5), "daemon did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        Daemon { child, sock, data }
    }

    fn cli(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_havend"))
            .args(args)
            .env("HAVEN_SOCKET", &self.sock)
            .env("HAVEN_DATA_DIR", &self.data)
            .env("HAVEN_TEST_KEYSTORE_DIR", self.data.join("ks"))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    }

    fn token(&self) -> Option<String> {
        std::fs::read_to_string(self.data.join("ks/device-token")).ok()
    }

    fn app(&self) -> App {
        let s = UnixStream::connect(&self.sock).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut a = App {
            r: BufReader::new(s.try_clone().unwrap()),
            s,
            id: 0,
        };
        a.call(
            "haven/initialize",
            r#"{"protocol":"haven.v1","app":{"name":"Link Test"}}"#,
        );
        a
    }

    /// Pair with the mock and wait until the link is up.
    fn pair(&self, m: &Mock) {
        let (ok, out) = self.cli(&["pair", &m.code()]);
        assert!(ok, "{out}");
        assert!(
            !out.contains(DEVICE),
            "pairing output must not show the token"
        );
        self.wait_state("connected");
    }

    fn wait_state(&self, state: &str) {
        let mut a = self.app();
        let t = Instant::now();
        loop {
            let s = a.call("link/status", "{}");
            if s.contains(&format!(r#""state":"{state}""#)) {
                return;
            }
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "link never {state}: {s}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// An app granted the fast class (grants are per app, so the second
    /// connection of this test binary is granted at once).
    fn granted_app(&self) -> App {
        let mut a = self.app();
        let r = a.call("grants/request", r#"{"classes":["fast","vision"]}"#);
        if r.contains(r#""status":"granted""#) {
            return a;
        }
        let id = r
            .split(r#""request_id":""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap()
            .to_string();
        assert!(self.cli(&["grants", "approve", &id]).0);
        assert!(a.line().contains("grants/decided"));
        a
    }
}

struct App {
    s: UnixStream,
    r: BufReader<UnixStream>,
    id: u32,
}

impl App {
    fn line(&mut self) -> String {
        let mut buf = Vec::new();
        rpc::read_message(&mut self.r, &mut buf)
            .unwrap()
            .unwrap_or_default()
    }
    fn send(&mut self, method: &str, params: &str) {
        self.id += 1;
        let msg = rpc::request(self.id as i64, method, json::parse(params).unwrap());
        rpc::write_message(&mut self.s, &msg).unwrap();
    }
    fn call(&mut self, method: &str, params: &str) -> String {
        self.send(method, params);
        self.line()
    }
    fn chat(&mut self, content: &str) -> String {
        self.call(
            "chat/stream",
            &format!(r#"{{"class":"fast","max_tokens":64,"messages":[{{"role":"user","content":"{content}"}}]}}"#),
        )
    }
}

#[test]
fn pair_stream_cancel_and_disconnect() {
    let m = Mock::start();
    let d = Daemon::start("stream");
    d.pair(&m);
    assert_eq!(d.token().as_deref(), Some(DEVICE), "token in the keystore");
    let config = std::fs::read_to_string(d.data.join("config.json")).unwrap();
    assert!(
        config.contains(&m.url()) && config.contains("dev-1"),
        "{config}"
    );
    assert!(
        !config.contains("pdt1.") && !config.contains("ppt1."),
        "{config}"
    );
    m.wait_for("pong");
    assert!(m.logged("upgrade pairing") && m.logged("upgrade device"));

    let (ok, doc) = d.cli(&["doctor"]);
    assert!(
        ok && doc.contains("device token: present") && doc.contains("link: connected"),
        "{doc}"
    );
    assert!(!doc.contains(DEVICE), "{doc}");

    let mut a = d.granted_app();
    let status = a.call("link/status", "{}");
    assert!(
        status.contains(r#""device_id":"dev-1""#) && status.contains(r#""spki_pinned":false"#),
        "{status}"
    );
    assert!(!status.contains("pdt1."), "{status}");
    assert!(a
        .call("models/list", "{}")
        .contains(r#""slyyd_configured":true"#));

    // Stream: result first, then deltas in order, ending in finish.
    let r = a.chat("hello");
    assert!(r.contains(r#""stream_id":"s1""#), "{r}");
    let d1 = a.line();
    assert!(
        d1.contains("chat/delta")
            && d1.contains(r#""text":"Hel""#)
            && d1.contains(r#""stream_id":"s1""#),
        "{d1}"
    );
    assert!(a.line().contains(r#""text":"lo""#));
    assert!(a.line().contains(r#""finish":"stop""#));
    // haven.v1 snake_case became RACP camelCase; app key and idempotency key set.
    let sent = m
        .log
        .lock()
        .unwrap()
        .iter()
        .find(|l| l.starts_with("completion/stream"))
        .cloned()
        .unwrap();
    assert!(
        sent.contains(r#""maxTokens":64"#) && sent.contains(r#""idempotencyKey":""#),
        "{sent}"
    );
    assert!(
        sent.contains(r#""app":"exe:"#) && sent.contains(r#""class":"fast""#),
        "{sent}"
    );

    // Cancel: forwarded as completion/cancel; the app gets cancelled:true and
    // the closing delta.
    let r = a.chat("hold");
    assert!(r.contains(r#""stream_id":"s2""#), "{r}");
    assert!(a.line().contains(r#""text":"...""#));
    let c = a.call("chat/cancel", r#"{"stream_id":"s2"}"#);
    assert!(c.contains(r#""cancelled":true"#), "{c}");
    assert!(a.line().contains(r#""finish":"cancelled""#));
    m.wait_for("completion/cancel");
    // A finished stream, or another app's, cannot be cancelled.
    assert!(a
        .call("chat/cancel", r#"{"stream_id":"s2"}"#)
        .contains(r#""cancelled":false"#));

    // RACP errors map to haven.v1 codes, the RACP code in data.hint.
    let busy = a.chat("busy");
    assert!(
        busy.contains("-32006") && busy.contains("RATE_LIMITED (retriable)"),
        "{busy}"
    );
    // vision is granted but not in RACP v1 yet.
    let v = a.call(
        "chat/stream",
        r#"{"class":"vision","messages":[{"role":"user","content":"x"}]}"#,
    );
    assert!(
        v.contains("-32006") && v.contains("CAPABILITY_UNAVAILABLE"),
        "{v}"
    );

    // An app that disconnects has its open streams cancelled at Slyyd.
    let mut b = d.granted_app();
    let r = b.chat("hold");
    assert!(r.contains("stream_id"), "{r}");
    let sid = format!("rs-hold-{}", {
        let log = m.log.lock().unwrap();
        log.iter()
            .rev()
            .find(|l| l.starts_with("completion/stream"))
            .unwrap()
            .len()
            - "completion/stream ".len()
    });
    drop(b);
    m.wait_for(&format!(r#""streamId":"{sid}""#));
}

#[test]
fn revoked_device_and_unpair() {
    let m = Mock::start();
    let d = Daemon::start("revoke");
    d.pair(&m);
    let mut a = d.granted_app();
    // The mock closes with 4401 (device revoked): the pending call fails,
    // the link stops retrying.
    let r = a.chat("revoke");
    assert!(r.contains("-32007"), "{r}");
    d.wait_state("revoked");
    let again = a.chat("hello");
    assert!(
        again.contains("-32007") && again.contains("revoked"),
        "{again}"
    );
    std::thread::sleep(Duration::from_millis(300));
    let upgrades = m
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|l| *l == "upgrade device")
        .count();
    assert_eq!(upgrades, 1, "no reconnect after 4401");

    let (ok, out) = d.cli(&["unpair"]);
    assert!(ok && out.contains(r#""unpaired":true"#), "{out}");
    assert!(d.token().is_none(), "token deleted");
    d.wait_state("unpaired");
    let r = a.chat("hello");
    assert!(
        r.contains("-32007") && r.contains(r#""configured":false"#),
        "{r}"
    );
}

#[test]
fn pairing_refusals() {
    let m = Mock::start();
    let d = Daemon::start("refuse");
    let expired = m.code().replace("2099-01-01", "2001-01-01");
    let (ok, out) = d.cli(&["pair", &expired]);
    assert!(!ok && out.contains("expired"), "{out}");
    let bad = m.code().replace(PAIRING, "ppt1.wrongwrongwrongwrong");
    let (ok, out) = d.cli(&["pair", &bad]);
    assert!(!ok && out.contains("refused"), "{out}");
    assert!(m.logged("refused"));
    // Only Haven's own CLI/settings may pair.
    let mut a = d.app();
    let r = a.call(
        "link/pair",
        &format!(r#"{{"code":{}}}"#, json::Value::str(m.code()).to_json()),
    );
    assert!(r.contains("-32004"), "{r}");
    assert!(d.token().is_none());
    // A non-loopback ws:// URL is refused before any connection.
    let (ok, out) = d.cli(&["pair", PAIRING, "ws://dart.example.com/v1/racp/ws"]);
    assert!(!ok && out.contains("wss://"), "{out}");
}

/// SPKI pins against a real TLS server (system OpenSSL on both ends): a pin
/// for the server key, or for `spki_next`, gets past TLS to the upgrade
/// (`openssl s_server -www` answers HTTP 200); a wrong pin is refused before
/// the upgrade. Skipped when the `openssl` tool is missing.
#[cfg(target_os = "linux")]
#[test]
fn spki_pins_against_tls_server() {
    use haven_core::crypto;
    let sh = |cmd: &str, dir: &std::path::Path| {
        Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .current_dir(dir)
            .output()
    };
    let dir = std::env::temp_dir().join(format!("haven-tls-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let made = sh("openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -keyout key.pem -out cert.pem -days 2 -subj /CN=localhost -addext subjectAltName=DNS:localhost", &dir);
    if !made.map(|o| o.status.success()).unwrap_or(false) {
        eprintln!("openssl not available; skipped");
        return;
    }
    let der = sh(
        "openssl x509 -in cert.pem -pubkey -noout | openssl pkey -pubin -outform DER",
        &dir,
    )
    .unwrap()
    .stdout;
    let pin = crypto::b64(&crypto::sha256(&der));
    let bad = crypto::b64(&[0u8; 32]);
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    struct Kill(Child);
    impl Drop for Kill {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _server = Kill(
        Command::new("openssl")
            .args(["s_server", "-quiet", "-www", "-accept"])
            .arg(format!("127.0.0.1:{port}"))
            .args(["-cert", "cert.pem", "-key", "key.pem"])
            .current_dir(&dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let t = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "s_server did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let base = std::env::temp_dir().join(format!("haven-link-{}-tls", std::process::id()));
    let (sock, data) = (base.with_extension("sock"), base.with_extension("d"));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("ks")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_havend"))
        .env("HAVEN_SOCKET", &sock)
        .env("HAVEN_DATA_DIR", &data)
        .env("HAVEN_TEST_KEYSTORE_DIR", data.join("ks"))
        .env("SSL_CERT_FILE", dir.join("cert.pem"))
        .env_remove("HTTPS_PROXY")
        .env_remove("https_proxy")
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    while UnixStream::connect(&sock).is_err() {
        assert!(
            t.elapsed() < Duration::from_secs(10),
            "daemon did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let d = Daemon { child, sock, data };
    let code = |spki: &str, next: &str| {
        format!(
            r#"{{"slyy":1,"url":"wss://localhost:{port}/v1/racp/ws","token":"{PAIRING}","exp":"2099-01-01T00:00:00Z","spki":"{spki}","spki_next":"{next}"}}"#
        )
    };
    let (ok, out) = d.cli(&["pair", &code(&pin, &bad)]);
    assert!(
        !ok && out.contains("HTTP 200"),
        "pinned key passes TLS: {out}"
    );
    let (ok, out) = d.cli(&["pair", &code(&bad, &pin)]);
    assert!(!ok && out.contains("HTTP 200"), "spki_next accepted: {out}");
    let (ok, out) = d.cli(&["pair", &code(&bad, &bad)]);
    assert!(!ok && out.contains("neither pin"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
