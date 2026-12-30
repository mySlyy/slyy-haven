//! Pairing and the link over real TLS: the server is known by its public key
//! alone. A small Python program holds the certificates and answers as a DART;
//! on Linux the daemon's side is OpenSSL, on macOS SecureTransport.

mod common;

use common::{after, code, Daemon};
use haven_core::crypto::{b64, sha256};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const SECRET: [u8; 7] = [0x5a; 7];
const PAIRING: &str = "ppt1.5a5a5a5a5a5a5a";
const DEVICE: &str = "pdt1.device-token-over-tls";

/// Serves TLS with the key in `argv[1]`, on port `argv[2]` (0: any), at most
/// version `argv[3]`, and prints the port, then a line for each upgrade.
const SERVER: &str = r#"
import base64, hashlib, json, socket, ssl, sys, threading
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(sys.argv[1] + '.crt', sys.argv[1] + '.key')
ctx.maximum_version = getattr(ssl.TLSVersion, sys.argv[3])
if sys.argv[3] == 'TLSv1_1':
    ctx.minimum_version = ssl.TLSVersion.TLSv1; ctx.set_ciphers('ALL:@SECLEVEL=0')
l = socket.create_server(('127.0.0.1', int(sys.argv[2])))
def say(*a): print(*a, flush=True)
say(l.getsockname()[1])
def frame(o):
    b = json.dumps(o).encode()
    return bytes([0x81]) + (bytes([len(b)]) if len(b) < 126 else bytes([126]) + len(b).to_bytes(2, 'big')) + b
def serve(c):
    try: s = ctx.wrap_socket(c, server_side=True)
    except Exception: return say('handshake failed')
    f = s.makefile('rb'); h = {}
    if not f.readline(): return say('left after the handshake')
    for line in iter(f.readline, b'\r\n'):
        k, _, v = line.decode().partition(':'); h[k.lower()] = v.strip()
    who = {'Bearer PAIRING': 'pairing', 'Bearer DEVICE': 'device'}.get(h['authorization'])
    say('upgrade', who)
    if not who: return s.sendall(b'HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n')
    a = base64.b64encode(hashlib.sha1((h['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
    s.sendall(('HTTP/1.1 101 x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Protocol: pi-racp.v1.jsonrpc\r\nSec-WebSocket-Accept: ' + a + '\r\n\r\n').encode())
    while True:
        x = f.read(2)
        if len(x) < 2: return
        n = x[1] & 127
        if n > 125: n = int.from_bytes(f.read(2 if n == 126 else 8), 'big')
        m = f.read(4); m = json.loads(bytes(b ^ m[i % 4] for i, b in enumerate(f.read(n))) or b'{}') if x[0] == 0x81 else {}
        r = {'connection/initialize': {'protocolVersion': '1.0', 'capabilities': {}, 'limits': {'maxFrameBytes': 1 << 20}},
             'connection/pair': {'deviceId': 'dev-tls', 'deviceToken': 'DEVICE', 'roles': ['controller']},
             'completion/stream': {'streamId': 'big'}}.get(m.get('method'))
        if r: s.sendall(frame({'jsonrpc': '2.0', 'id': m['id'], 'result': r}))
        if m.get('method') == 'completion/stream':
            for i in range(300): s.sendall(frame({'jsonrpc': '2.0', 'method': 'completion/delta', 'params': {'streamId': 'big', 'text': 'x' * 9000}}))
            s.sendall(frame({'jsonrpc': '2.0', 'method': 'completion/delta', 'params': {'streamId': 'big', 'finish': 'stop'}}))
while True: threading.Thread(target=serve, args=(l.accept()[0],), daemon=True).start()
"#;

struct Dart {
    child: Child,
    port: u16,
    out: BufReader<std::process::ChildStdout>,
}

impl Drop for Dart {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Dart {
    fn start(key: &Path, port: u16, version: &str) -> Dart {
        let program = SERVER.replace("PAIRING", PAIRING).replace("DEVICE", DEVICE);
        let mut child = Command::new("python3")
            .args(["-c", &program])
            .arg(key)
            .args([&port.to_string(), version])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut d = Dart {
            out: BufReader::new(child.stdout.take().unwrap()),
            child,
            port: 0,
        };
        d.port = d.line().parse().unwrap();
        d
    }

    fn line(&mut self) -> String {
        let mut l = String::new();
        self.out.read_line(&mut l).unwrap();
        l.trim().to_string()
    }
}

fn openssl(args: &[&str]) -> Vec<u8> {
    let out = Command::new("openssl").args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

/// A key and a certificate for it, made as a DART makes its own; the second
/// value is the key's pin.
fn identity(d: &Daemon, name: &str, kind: &[&str]) -> (PathBuf, [u8; 32]) {
    let dir = d.data.join("tls");
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.join(name);
    let (key, crt) = (base.with_extension("key"), base.with_extension("crt"));
    let (key, crt) = (key.to_str().unwrap(), crt.to_str().unwrap());
    let mut args = vec![
        "req",
        "-x509",
        "-nodes",
        "-subj",
        "/CN=whatever",
        "-days",
        "1",
    ];
    args.extend(kind);
    args.extend(["-keyout", key, "-out", crt]);
    openssl(&args);
    let der = openssl(&["pkey", "-in", key, "-pubout", "-outform", "DER"]);
    (base, sha256(&der))
}

const P256: &[&str] = &["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"];

fn start(name: &str) -> Daemon {
    let mut d = Daemon::start(name);
    std::fs::create_dir_all(d.data.join("tls")).unwrap();
    d.restart(); // now without plain connections
    d
}

fn make(port: u16, pin: &[u8; 32]) -> String {
    code::make([127, 0, 0, 1], Some(port), SECRET, pin)
}

#[test]
fn pairs_and_reconnects_by_key() {
    let mut d = start("tls");
    let (key, pin) = identity(&d, "dart", P256);
    let mut dart = Dart::start(&key, 0, "TLSv1_3");
    let (ok, out) = d.pair(&make(dart.port, &pin));
    assert!(ok, "{out}");
    assert!(out.contains(r#""spki_pinned":true"#), "{out}");
    d.wait_state("connected");
    assert_eq!(
        (dart.line(), dart.line()),
        ("upgrade pairing".into(), "upgrade device".into())
    );
    let config = d.file("config.json");
    let url = format!("wss://127.0.0.1:{}/v1/racp/ws", dart.port);
    assert!(
        config.contains(&b64(&pin)) && config.contains(&url),
        "{config}"
    );
    assert!(
        !config.contains("pdt1.") && !config.contains("ppt1."),
        "{config}"
    );

    // 2.7 MB in many TLS records arrive whole and in order.
    let mut a = d.app();
    a.init();
    let r = a.call("grants/request", r#"{"classes":["fast"]}"#);
    d.decide(&after(&r, r#""request_id":""#), true);
    assert!(a.line().contains("grants/decided"));
    assert!(a.chat("x").contains("stream_id"));
    let mut n = 0;
    loop {
        let l = a.line();
        if l.contains(r#""finish":"stop""#) {
            break;
        }
        n += after(&l, r#""text":""#).len();
    }
    assert_eq!(n, 300 * 9000);

    // The same key under a new certificate is the same DART, also after a
    // restart of both sides.
    let port = dart.port;
    drop(dart);
    let k = key.with_extension("key");
    let c = key.with_extension("crt");
    let (k, c) = (k.to_str().unwrap(), c.to_str().unwrap());
    openssl(&[
        "req", "-x509", "-key", k, "-subj", "/CN=new", "-days", "2", "-out", c,
    ]);
    let _dart = Dart::start(&key, port, "TLSv1_2");
    d.wait_state("connected");
    d.restart();
    d.wait_state("connected");
}

/// Someone else answers at the DART's address: they get no token, neither
/// while pairing nor later, and Haven does not go on by itself.
#[test]
fn another_server_gets_nothing() {
    let d = start("impostor");
    let (key, pin) = identity(&d, "dart", P256);
    let (other, _) = identity(&d, "other", P256);
    let mut wrong = Dart::start(&other, 0, "TLSv1_3");
    let port = wrong.port;
    let (ok, out) = d.pair(&make(port, &pin));
    assert!(!ok && out.contains(r#""hint":"KEY""#), "{out}");
    let said = wrong.line();
    assert!(!said.contains("upgrade"), "{said}");
    assert!(d.token().is_none() && !d.file("config.json").contains("paired\":{"));
    drop(wrong);

    let dart = Dart::start(&key, port, "TLSv1_3");
    assert!(d.pair(&make(port, &pin)).0);
    d.wait_state("connected");
    let mut wrong = {
        drop(dart);
        Dart::start(&other, port, "TLSv1_3")
    };
    d.wait_state("repair_needed");
    let said = wrong.line();
    assert!(!said.contains("upgrade"), "{said}");
    // The way out is a new code from the right DART.
    drop(wrong);
    let _dart = Dart::start(&key, port, "TLSv1_3");
    assert!(d.pair(&make(port, &pin)).0);
    d.wait_state("connected");
}

/// Old TLS and other kinds of keys are refused, not worked around.
#[test]
fn weak_or_unknown_servers_are_refused() {
    let d = start("weak");
    let (key, pin) = identity(&d, "dart", P256);
    let old = Dart::start(&key, 0, "TLSv1_1");
    let (ok, out) = d.pair(&make(old.port, &pin));
    assert!(!ok && out.contains("UNREACHABLE"), "{out}");
    let (rsa, pin) = identity(&d, "rsa", &["-newkey", "rsa:2048"]);
    let dart = Dart::start(&rsa, 0, "TLSv1_3");
    let (ok, out) = d.pair(&make(dart.port, &pin));
    assert!(!ok && out.contains(r#""hint":"KEY""#), "{out}");
    // A server without TLS.
    let plain = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = plain.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::Write;
        let (mut s, _) = plain.accept().unwrap();
        s.write_all(b"HTTP/1.1 400 no\r\n\r\n").unwrap();
    });
    let (ok, out) = d.pair(&make(port, &pin));
    assert!(!ok && out.contains("UNREACHABLE"), "{out}");
}

/// The files of Haven 0.3 are used as they are, both ways. A pairing by name
/// cannot go on without DNS and asks for a new code instead of failing.
#[test]
fn files_of_the_version_before() {
    let mut d = start("files");
    let (key, pin) = identity(&d, "dart", P256);
    let dart = Dart::start(&key, 0, "TLSv1_3");
    let put = |d: &Daemon, url: &str, pin: &str| {
        let c = format!(
            r#"{{"version":1,"slyyd":null,"paired":{{"url":"{url}","spki":{pin},"spki_next":null,"device_id":"dev-tls"}}}}"#
        );
        std::fs::write(d.data.join("config.json"), &c).unwrap();
        std::fs::write(d.data.join("ks/device-token"), DEVICE).unwrap();
        c
    };
    let url = format!("wss://127.0.0.1:{}/v1/racp/ws", dart.port);
    let pinned = format!(r#""{}""#, b64(&pin));
    let config = put(&d, &url, &pinned);
    let grants = r#"{"version":1,"apps":{"team:X/ai.slyy.mailr":{"name":"Mailr","classes":["fast"],"agent":true,"denied_at":0}}}"#;
    std::fs::write(d.data.join("grants.json"), grants).unwrap();
    d.restart();
    d.wait_state("connected");
    assert!(d.cli("grants/list", "").1.contains("ai.slyy.mailr"));
    assert_eq!(d.file("config.json"), config);
    // What this version writes is what 0.3 wrote.
    d.revoke("team:X/ai.slyy.mailr");
    assert_eq!(d.file("grants.json"), r#"{"version":1,"apps":{}}"#);
    d.unpair();
    assert_eq!(
        d.file("config.json"),
        r#"{"version":1,"slyyd":null,"paired":null}"#
    );

    put(&d, "wss://dart.example.com/v1/racp/ws", &pinned);
    d.restart();
    d.wait_state("repair_needed");
    put(&d, &url, "null");
    d.restart();
    d.wait_state("repair_needed");
    // A damaged file is reported and not replaced.
    std::fs::write(d.data.join("config.json"), "{").unwrap();
    d.child.kill().unwrap();
    d.child.wait().unwrap();
    std::fs::remove_file(&d.sock).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_havend-lite"))
        .arg("serve")
        .env("HAVEN_SOCKET", &d.sock)
        .env("HAVEN_DATA_DIR", &d.data)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("config.json"));
    assert_eq!(d.file("config.json"), "{");
    d.child = Command::new("true").spawn().unwrap();
}
