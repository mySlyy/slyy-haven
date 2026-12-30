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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PAIRING: &str = "ppt1.abcdefghijklmnop";
const DEVICE: &str = "pdt1.device-token-for-tests_0123456789";

type Log = Arc<Mutex<Vec<String>>>;

struct Mock {
    port: u16,
    log: Log,
    /// Connections that are open, and when each one was tried.
    live: Arc<Mutex<Vec<TcpStream>>>,
    tried: Arc<Mutex<Vec<Instant>>>,
    down: Arc<AtomicBool>,
}

impl Mock {
    fn start() -> Mock {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let log: Log = Arc::default();
        let m = Mock {
            port,
            log,
            live: Arc::default(),
            tried: Arc::default(),
            down: Arc::default(),
        };
        let (log, live, tried) = (m.log.clone(), m.live.clone(), m.tried.clone());
        let down = m.down.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                tried.lock().unwrap().push(Instant::now());
                if down.load(Ordering::SeqCst) {
                    continue; // closed at once
                }
                live.lock().unwrap().push(s.try_clone().unwrap());
                let log = log.clone();
                std::thread::spawn(move || serve(s, log));
            }
        });
        m
    }

    /// Slyyd goes away: open connections end, new ones are closed at once.
    fn stop(&self) {
        self.down.store(true, Ordering::SeqCst);
        for s in self.live.lock().unwrap().drain(..) {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }

    fn back(&self) {
        self.down.store(false, Ordering::SeqCst);
    }

    fn tries(&self) -> usize {
        self.tried.lock().unwrap().len()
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
        if method.is_empty() {
            // The answer to this mock's tool/execute: the turn goes on.
            finish_turn(&mut s);
            continue;
        }
        let p = v.get("params").cloned().unwrap_or(json::Value::Null);
        let reply = |s: &mut TcpStream, r: &str| {
            send(s, &rpc::result(id.clone(), json::parse(r).unwrap()));
        };
        match (kind, method.as_str()) {
            (_, "connection/initialize") => reply(
                &mut s,
                r#"{"protocolVersion":"1.0","server":{"name":"mock","version":"0"},"connectionId":"c1","principal":{"subject":"d1","roles":["controller","approver"]},"capabilities":{"serverRequests":true,"toolRelay":true},"limits":{"maxFrameBytes":1048576}}"#,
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
            ("device", "session/create") => match str_at(&p, "agent").as_str() {
                "mailr" => {
                    // A session per run, named after its idempotency key.
                    let key = str_at(p.get("context").unwrap(), "idempotencyKey");
                    reply(&mut s, &format!(r#"{{"session":{{"id":"ses-{key}"}}}}"#));
                }
                _ => remote_error(&mut s, &id, "FORBIDDEN"),
            },
            ("device", "tools/advertise") => reply(&mut s, r#"{"tools":["mailr__search_mail"]}"#),
            ("device", "turn/start") => {
                let ses = str_at(&p, "sessionId");
                let turn = ses.replace("ses-", "turn-");
                match str_at(p.get("input").unwrap(), "text").as_str() {
                    "busy" => remote_error(&mut s, &id, "RATE_LIMITED"),
                    prompt => {
                        reply(
                            &mut s,
                            &format!(r#"{{"accepted":true,"turn":{{"id":"{turn}"}}}}"#),
                        );
                        event(&mut s, &ses, "turn.started", r#"{"turn":{}}"#);
                        text_delta(&mut s, &ses, "m0", "Looking.");
                        let tool = match prompt {
                            "search" => "mailr__search_mail",
                            // A tool the app did not list in this run.
                            "sneak" => "mailr__delete_mail",
                            _ => continue,
                        };
                        let params = format!(
                            r#"{{"executionId":"ex","sessionId":"{ses}","turnId":"{turn}","toolCallId":"tc_1","toolName":"{tool}","args":{{"query":"Nordwerk"}}}}"#
                        );
                        send(
                            &mut s,
                            &format!(
                                r#"{{"jsonrpc":"2.0","id":"srv_1","method":"tool/execute","params":{params}}}"#
                            ),
                        );
                        SESSION.set(ses);
                    }
                }
            }
            ("device", "turn/cancel") => {
                let ses = str_at(&p, "turnId").replace("turn-", "ses-");
                event(&mut s, &ses, "turn.canceled", r#"{"turn":{}}"#);
                reply(&mut s, r#"{"turn":{"status":"canceled"}}"#);
            }
            _ => panic!("unexpected {kind} call {method}"),
        }
    }
}

// The session whose tool call is open. Per connection, so tests that run side
// by side do not share it.
#[rustfmt::skip]
thread_local!(static SESSION: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });

fn str_at(v: &json::Value, key: &str) -> String {
    let s = v.get(key).and_then(|x| x.as_str());
    s.unwrap_or_else(|| panic!("{key} missing")).to_string()
}

fn remote_error(s: &mut TcpStream, id: &json::Value, code: &str) {
    let e = r#"{"jsonrpc":"2.0","id":ID,"error":{"code":-32000,"message":"no","data":{"code":"CODE","message":"no","retriable":false,"traceId":"t"}}}"#;
    send(s, &e.replace("ID", &id.to_json()).replace("CODE", code));
}

fn event(s: &mut TcpStream, ses: &str, kind: &str, payload: &str) {
    let turn = ses.replace("ses-", "turn-");
    let e =
        format!(r#"{{"sessionId":"{ses}","turnId":"{turn}","kind":"{kind}","payload":{payload}}}"#);
    send(
        s,
        &rpc::notification("session/event", json::parse(&e).unwrap()),
    );
}

fn text_delta(s: &mut TcpStream, ses: &str, item: &str, text: &str) {
    let p =
        format!(r#"{{"itemType":"message","itemId":"{item}","event":{{"deltaText":"{text}"}}}}"#);
    event(s, ses, "item.delta", &p);
}

/// What follows the tool call: a step, text, a source, a draft and the end.
fn finish_turn(s: &mut TcpStream) {
    let ses = SESSION.with_borrow(String::clone);
    for item in [
        r#"{"content":{"toolName":"mailr__search_mail","isError":false}}"#,
        r#"{"content":{"toolName":"records__search","title":"records · Search","isError":false}}"#,
        r#"{"content":{"sources":[{"title":"Contract 2025","uri":"records://CON-1"}]}}"#,
        r#"{"content":{},"proposal":{"id":"prop_1","kind":"draft","body":"Dear Anna","to":["anna@example.com"]}}"#,
    ] {
        event(s, &ses, "item.completed", &format!(r#"{{"item":{item}}}"#));
    }
    text_delta(s, &ses, "m1", "Two mails.");
    event(s, &ses, "turn.completed", r#"{"turn":{}}"#);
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
        self.cli_with(args, "")
    }

    /// Run the CLI with `input` on its standard input.
    fn cli_with(&self, args: &[&str], input: &str) -> (bool, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_havend"))
            .args(args)
            .env("HAVEN_SOCKET", &self.sock)
            .env("HAVEN_DATA_DIR", &self.data)
            .env("HAVEN_TEST_KEYSTORE_DIR", self.data.join("ks"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // The commands that take no input may be gone already.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let out = child.wait_with_output().unwrap();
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
    /// The next line that is not `link/changed`: those come at any time.
    fn line(&mut self) -> String {
        loop {
            let l = self.any_line();
            if !l.contains(r#""method":"link/changed""#) {
                return l;
            }
        }
    }
    fn any_line(&mut self) -> String {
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
    // An argument is in the shell history and in `ps`; it still works.
    assert!(out.contains("haven pair -"), "{out}");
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

/// Haven's app hands the code over on standard input, where no other process
/// can read it, and shows the state from one `status --json`.
#[test]
fn pairing_from_stdin_and_status_as_json() {
    let m = Mock::start();
    let d = Daemon::start("stdin");
    let status = |what: &str| {
        let (ok, out) = d.cli(&["status", "--json"]);
        assert!(ok && !out.contains(DEVICE), "{what}: {out}");
        json::parse(&out).unwrap_or_else(|_| panic!("{what}: {out}"))
    };
    let at = |v: &json::Value, k: &str| {
        let link = v.get("link").and_then(|l| l.get(k));
        link.and_then(json::Value::as_str).map(String::from)
    };
    let v = status("unpaired");
    assert_eq!(
        v.get("version").and_then(json::Value::as_str),
        Some(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(at(&v, "state").as_deref(), Some("unpaired"));

    let (ok, out) = d.cli_with(&["pair", "-"], "not a code");
    assert!(!ok && out.contains("pairing code"), "{out}");
    let (ok, out) = d.cli_with(&["pair", "-"], &format!("{}\n", m.code()));
    assert!(!out.contains("shell history"), "{out}");
    assert!(
        ok && !out.contains(PAIRING) && !out.contains(DEVICE),
        "{out}"
    );
    d.wait_state("connected");

    d.app().call("grants/request", r#"{"agent":true}"#);
    let v = status("paired");
    assert_eq!(at(&v, "state").as_deref(), Some("connected"));
    assert_eq!(at(&v, "url"), Some(m.url()));
    let pending = v.get("grants").and_then(|g| g.get("pending"));
    assert_eq!(
        pending.and_then(json::Value::as_arr).map(<[_]>::len),
        Some(1)
    );
}

const SEARCH: &str =
    r#"{"name":"mailr__search_mail","description":"Search","input_schema":{"type":"object"}}"#;

/// The app key in this app's own `grants/list` answer.
fn app_key(list: &str) -> String {
    let v = json::parse(list).unwrap();
    let app = v.get("result").and_then(|r| r.get("app"));
    app.and_then(|a| a.as_str()).unwrap().to_string()
}

impl Daemon {
    /// An app that answers tools and has the agent grant.
    fn assistant(&self) -> App {
        let mut a = self.app();
        let init = a.call(
            "haven/initialize",
            r#"{"protocol":"haven.v1.1","app":{"name":"Link Test"},"capabilities":{"app_tools":true}}"#,
        );
        assert!(
            init.contains(r#""assist""#) && init.contains(r#""protocol":"haven.v1.1""#),
            "{init}"
        );
        let r = a.call("grants/request", r#"{"agent":true}"#);
        if r.contains("pending") {
            let id = r.split(r#""request_id":""#).nth(1).unwrap();
            let id = id.split('"').next().unwrap().to_string();
            assert!(self.cli(&["grants", "approve", &id]).0);
            assert!(a.line().contains("grants/decided"));
        }
        a
    }
}

impl App {
    fn assist(&mut self, prompt: &str) -> String {
        self.call(
            "assist/run",
            &format!(
                r#"{{"agent":"mailr","prompt":"{prompt}","context":{{"kind":"reading","text":"Hello","time_zone":"Europe/Vienna"}},"tools":[{SEARCH}]}}"#
            ),
        )
    }

    fn started(&mut self, prompt: &str) -> String {
        let r = self.assist(prompt);
        let id = r
            .split(r#""run_id":""#)
            .nth(1)
            .unwrap_or_else(|| panic!("{r}"));
        let id = id.split('"').next().unwrap().to_string();
        let text = self.line();
        assert!(
            text.contains(&id) && text.contains(r#""text":"Looking.""#),
            "{text}"
        );
        id
    }

    /// The app's own tool call: checks it and answers.
    fn answer(&mut self, run: &str, result: &str) {
        let id = self.asked(run);
        self.reply(&id, result);
    }

    /// The id of the tool call the app is asked to answer.
    fn asked(&mut self, run: &str) -> String {
        let call = self.line();
        assert!(
            call.contains("app_tools/call")
                && call.contains(run)
                && call.contains(r#""name":"mailr__search_mail""#)
                && call.contains(r#""arguments":{"query":"Nordwerk"}"#),
            "{call}"
        );
        json::parse(&call).unwrap().get("id").unwrap().to_json()
    }

    fn reply(&mut self, id: &str, result: &str) {
        let msg = format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{result}}}"#);
        rpc::write_message(&mut self.s, &msg).unwrap();
    }
}

#[test]
fn an_app_run_goes_to_slyyd_and_comes_back() {
    let m = Mock::start();
    let d = Daemon::start("assist");
    d.pair(&m);
    let mut a = d.assistant();
    let run = a.started("search");
    a.answer(&run, r#"{"content":[{"type":"text","text":"2 hits"}]}"#);
    for want in [
        r#""kind":"step","text":"records · Search""#,
        r#""kind":"source","title":"Contract 2025","uri":"records://CON-1""#,
        r#""kind":"proposal","proposal":{"type":"draft","body":"Dear Anna","to":["anna@example.com"]}"#,
        r#""kind":"text","text":"\n\nTwo mails.""#,
        r#""kind":"done""#,
    ] {
        let e = a.line();
        assert!(
            e.contains("assist/event") && e.contains(&run) && e.contains(want),
            "{want}: {e}"
        );
    }
    // What Slyyd was sent: the verified app key, RACP names, the tool answer.
    for want in [
        r#""agent":"mailr","app":"exe:"#,
        r#""ephemeral":true"#,
        r#""inputSchema":{"type":"object"}"#,
        r#""appContext":{"kind":"reading","text":"Hello","timeZone":"Europe/Vienna"}"#,
        r#"{"result":[{"type":"text","text":"2 hits"}],"isError":false}"#,
    ] {
        assert!(m.logged(want), "{want}: {:?}", m.log.lock().unwrap());
    }

    // A tool the app did not list never reaches it: Slyyd gets a failed tool.
    a.started("sneak");
    let next = a.line();
    assert!(
        next.contains(r#""kind":"step""#),
        "app was asked for a tool it did not list: {next}"
    );
    assert!(m.logged(r#""isError":true"#));
    while !a.line().contains(r#""kind":"done""#) {}

    let busy = a.assist("busy");
    assert!(
        busy.contains("-32006") && busy.contains("RATE_LIMITED"),
        "{busy}"
    );
    let other = a.call("assist/run", r#"{"agent":"writer","prompt":"Hi"}"#);
    assert!(other.contains("-32003"), "not this app's agent: {other}");
    let bad = a.call(
        "assist/run",
        &format!(
            r#"{{"agent":"mailr","prompt":"Hi","tools":[{}]}}"#,
            SEARCH.replace("mailr__", "crm__")
        ),
    );
    assert!(bad.contains("-32602"), "{bad}");
}

/// Spec 002, rule 10 and P10's local half: who was let in, what was offered
/// and what was relayed or refused, never what was said.
#[test]
fn pairing_consent_and_relayed_tools_are_audited_without_content() {
    let m = Mock::start();
    let d = Daemon::start("audit");
    d.pair(&m);
    let mut a = d.assistant();
    let run = a.started("search");
    a.answer(
        &run,
        r#"{"content":[{"type":"text","text":"a private hit"}]}"#,
    );
    while !a.line().contains(r#""kind":"done""#) {}
    a.started("sneak");
    while !a.line().contains(r#""kind":"done""#) {}
    let grants = std::fs::read_to_string(d.data.join("grants.json")).unwrap();
    let app = grants.split('"').find(|s| s.starts_with("exe:")).unwrap();
    let key = json::parse(&format!(r#""{app}""#)).unwrap();
    assert!(d.cli(&["grants", "revoke", key.as_str().unwrap()]).0);
    assert!(d.cli(&["unpair"]).0);

    let audit = std::fs::read_to_string(d.data.join("audit.jsonl")).unwrap();
    let mut events = audit.lines().map(|l| json::parse(l).unwrap());
    let app = format!(r#""app":"{app}""#);
    for want in [
        &[r#""event":"device.paired""#, r#""device":"#, r#""pinned":"#][..],
        &[r#""event":"grant.allowed""#, &app, r#""agent":true"#],
        &[
            r#""event":"tools.advertised""#,
            &app,
            r#""agent":"mailr""#,
            r#""tools":["mailr__search_mail"]"#,
        ],
        &[
            r#""event":"tool.relayed""#,
            &app,
            r#""agent":"mailr""#,
            r#""session":"ses-"#,
            r#""tool":"mailr__search_mail""#,
        ],
        &[r#""event":"tools.advertised""#],
        &[
            r#""event":"tool.refused""#,
            &app,
            r#""agent":"mailr""#,
            r#""tool":"mailr__delete_mail""#,
        ],
        &[r#""event":"grant.revoked""#, &app],
        &[r#""event":"device.unpaired""#],
    ] {
        let e = events.next().unwrap_or(json::Value::Null);
        assert!(e.get("at").is_some(), "{want:?} missing in {audit}");
        let e = e.to_json();
        assert!(want.iter().all(|w| e.contains(w)), "{want:?} is {e}");
    }
    assert!(events.next().is_none(), "{audit}");
    for secret in ["Nordwerk", "a private hit", "Hello", DEVICE] {
        assert!(!audit.contains(secret), "{secret} in {audit}");
    }
}

#[test]
fn a_run_ends_when_the_user_or_the_app_stops_it() {
    let m = Mock::start();
    let d = Daemon::start("assist-stop");
    d.pair(&m);
    let mut a = d.assistant();
    let run = a.started("hold");
    // Someone else's run cannot be cancelled, or be told from one that ended.
    let mut b = d.assistant();
    let ask = format!(r#"{{"run_id":"{run}"}}"#);
    assert!(b.call("assist/cancel", &ask).contains(r#""result":{}"#));
    assert!(!m.logged("turn/cancel"));
    a.send("assist/cancel", &ask);
    let e = a.line();
    assert!(
        e.contains(r#""kind":"error""#) && e.contains("CANCELED"),
        "{e}"
    );
    assert!(a.line().contains(r#""result":{}"#));

    // Hub spec 003, H3: closing the connection cancels its runs.
    let run = b.started("hold");
    drop(b);
    m.wait_for(&format!(r#""turnId":"{run}""#));

    // A revoked grant stops the run that is using it.
    let run = a.started("hold");
    let app = app_key(&a.call("grants/list", "{}"));
    assert!(d.cli(&["grants", "revoke", &app]).0);
    let e = a.line();
    assert!(e.contains(&run) && e.contains(r#""kind":"error""#), "{e}");
    let again = a.assist("hold");
    assert!(again.contains("-32003"), "{again}");
}

#[test]
fn a_stopped_run_takes_nothing_more_from_the_app() {
    const SECRET: &str = r#"{"content":[{"type":"text","text":"PRIVATE-MAIL"}]}"#;
    let m = Mock::start();
    let d = Daemon::start("assist-late");
    d.pair(&m);

    // Cancelled while the app is still reading its mail.
    let mut a = d.assistant();
    let run = a.started("search");
    let call = a.asked(&run);
    a.send("assist/cancel", &format!(r#"{{"run_id":"{run}"}}"#));
    m.wait_for("TOOL_FAILED");
    a.reply(&call, SECRET);
    while !a.line().contains(r#""result":{}"#) {}

    // Revoked: the app hears it at once, and its answer goes nowhere.
    let mut b = d.assistant();
    let run = b.started("search");
    let call = b.asked(&run);
    let app = app_key(&b.call("grants/list", "{}"));
    assert!(d.cli(&["grants", "revoke", &app]).0);
    let e = b.line();
    assert!(
        e.contains(&run) && e.contains(r#""kind":"error""#) && e.contains("-32003"),
        "{e}"
    );
    b.reply(&call, SECRET);
    // The mock's turn goes on and tells its story; the app hears none of it.
    let next = b.call("grants/list", "{}");
    assert!(next.contains(r#""result""#), "{next}");
    m.wait_for(&format!(r#""turnId":"{run}""#));
    assert!(!m.logged("PRIVATE-MAIL"), "{:?}", m.log.lock().unwrap());
}

#[test]
fn a_run_ends_with_an_error_when_the_link_is_lost() {
    let m = Mock::start();
    let d = Daemon::start("assist-lost");
    d.pair(&m);
    let mut a = d.assistant();
    a.started("hold");
    assert!(d.cli(&["unpair"]).0);
    let e = a.line();
    assert!(
        e.contains(r#""kind":"error""#) && e.contains("-32007"),
        "{e}"
    );
    d.wait_state("unpaired");
    let r = a.assist("hold");
    assert!(
        r.contains("-32007") && r.contains(r#""configured":false"#),
        "{r}"
    );
}

#[test]
fn apps_are_told_when_the_link_changes() {
    let m = Mock::start();
    let d = Daemon::start("changed");
    let (mut a, mut b) = (d.app(), d.app());
    assert!(
        a.call("link/status", "{}").contains("unpaired") && a.id == 2,
        "nothing changed yet"
    );
    d.pair(&m);
    let until = |app: &mut App, state: &str| {
        let mut seen = Vec::new();
        loop {
            let l = app.any_line();
            assert!(l.contains(r#""method":"link/changed""#), "{l}");
            assert!(!l.contains(DEVICE) && !l.contains(PAIRING), "{l}");
            seen.push(l.clone());
            if l.contains(&format!(r#""state":"{state}""#)) {
                return seen;
            }
        }
    };
    for app in [&mut a, &mut b] {
        let seen = until(app, "connected");
        assert!(seen.len() <= 2, "one line for each change: {seen:?}");
        assert!(
            seen.last().unwrap().contains(r#""racp":"racp.v"#),
            "{seen:?}"
        );
    }
    // Several failed attempts are one change.
    m.stop();
    let t = Instant::now();
    while m.tries() < 4 {
        assert!(t.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }
    m.back();
    assert_eq!(until(&mut a, "connected").len(), 2, "connecting, connected");
    assert!(d.cli(&["unpair"]).0);
    until(&mut a, "unpaired");
    // An app that comes later starts from link/status, not from old news.
    let mut c = d.app();
    assert!(c.call("link/status", "{}").contains("unpaired"));
}

/// A lost link comes back quickly, and an app that wants something does not
/// sit out a long wait.
#[test]
fn reconnecting_is_quick_after_a_good_link_and_when_an_app_asks() {
    let m = Mock::start();
    let d = Daemon::start("again");
    d.pair(&m);
    let mut a = d.granted_app();
    std::thread::sleep(Duration::from_millis(1100));
    m.stop();
    let lost = Instant::now();
    m.back();
    d.wait_state("connected");
    assert!(
        lost.elapsed() < Duration::from_millis(1500),
        "{:?}",
        lost.elapsed()
    );

    // Up for longer than the wait to come (2 s), so the waits start over.
    // Four attempts: the next wait is 4 to 8 s.
    std::thread::sleep(Duration::from_millis(2100));
    let from = m.tries();
    m.stop();
    let t = Instant::now();
    while m.tries() < from + 4 {
        assert!(t.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    let gaps: Vec<_> = {
        let t = m.tried.lock().unwrap();
        t[from..].windows(2).map(|w| w[1] - w[0]).collect()
    };
    assert!(gaps[2] > gaps[0], "waits grow: {gaps:?}");
    m.back();
    let asked = Instant::now();
    let r = a.chat("hello");
    assert!(r.contains("-32007"), "still says so at once: {r}");
    d.wait_state("connected");
    assert!(
        asked.elapsed() < Duration::from_millis(2500),
        "{:?}",
        asked.elapsed()
    );

    // An app that keeps asking does not make Haven hammer Slyyd.
    std::thread::sleep(Duration::from_millis(1100));
    m.stop();
    let from = m.tries();
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(4) {
        a.chat("hello");
        std::thread::sleep(Duration::from_millis(30));
    }
    let n = m.tries() - from;
    assert!((3..=6).contains(&n), "{n} attempts in 4 s");
}
