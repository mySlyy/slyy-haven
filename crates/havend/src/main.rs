//! `havend` runs the daemon; the same binary called `haven` (or `havend <cmd>`)
//! is the CLI, and on macOS its own installer (`install.rs`). One binary keeps
//! the install small. The Slyy Haven app (`macos/`) carries it and is its user
//! interface; it runs only while its window is open and does everything through
//! this CLI.
//!
//! Haven's only secret is its own RACP device token, kept in the OS
//! keystore (hub ADR 0005, P2): no provider keys, no passwords.
//!
//! macOS only (hub ADR 0011): Linux and Windows backends were removed.

#[cfg(not(target_os = "macos"))]
compile_error!("havend is macOS only (hub ADR 0011); haven-core stays portable");

mod audit;
mod exec;
mod install;
mod keystore;
mod link;
mod net;
mod paths;
mod peer;
mod runs;
mod server;
mod state;
mod tls;

use haven_core::json::{self, Value};
use haven_core::rpc;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

const USAGE: &str = "usage: haven status [--json] | version | socket | doctor
       haven install | uninstall                (per-user launch agent)
       haven grants [list]
       haven grants approve|deny <request_id>
       haven grants revoke <app>
       haven config slyyd <host:port>|none
       haven pair -                             (code from standard input)
       haven pair '<pairing code>' [wss://<host>/v1/racp/ws]
       haven unpair
       havend [serve]";

/// Longest pairing code read from standard input; real ones have ~400 bytes.
const MAX_CODE: usize = 8192;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let is_cli = args.first().and_then(|a| a.rsplit('/').next()) == Some("haven");
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let r = match (is_cli, rest.as_slice()) {
        (false, []) | (_, ["serve"]) => return serve(),
        (_, ["status"]) => status(),
        (_, ["status", "--json"]) => status_json(),
        (_, ["version"]) => {
            println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
            Ok(())
        }
        (_, ["socket"]) => {
            println!("{}", paths::socket_path().display());
            Ok(())
        }
        (_, ["doctor"]) => doctor(),
        // Internal: the daemon's isolated signature check (peer.rs).
        (_, ["verify-peer", token]) => peer::verify_peer_cmd(token),
        (_, ["install"]) => install::install(),
        (_, ["uninstall"]) => install::uninstall(),
        (_, ["grants"]) | (_, ["grants", "list"]) => admin("grants/list", Value::Obj(Vec::new())),
        (_, ["grants", verb @ ("approve" | "deny"), id]) => admin(
            "grants/decide",
            Value::obj([
                ("request_id", Value::str(*id)),
                ("allow", Value::Bool(*verb == "approve")),
            ]),
        ),
        (_, ["grants", "revoke", app]) => {
            admin("grants/revoke", Value::obj([("app", Value::str(*app))]))
        }
        (_, ["config", "slyyd", "none"]) => {
            admin("config/set", Value::obj([("slyyd", Value::Null)]))
        }
        (_, ["config", "slyyd", hp]) => {
            admin("config/set", Value::obj([("slyyd", Value::str(*hp))]))
        }
        (_, ["pair", "-"]) => {
            read_code().and_then(|c| admin("link/pair", Value::obj([("code", Value::str(c))])))
        }
        (_, ["pair", code, url @ ..]) if url.len() < 2 => {
            eprintln!(
                "haven: a code given like this stays in the shell history; use: haven pair -"
            );
            let mut p = vec![("code".to_string(), Value::str(*code))];
            p.extend(url.first().map(|u| ("url".to_string(), Value::str(*u))));
            admin("link/pair", Value::Obj(p))
        }
        (_, ["unpair"]) => admin("link/unpair", Value::Obj(Vec::new())),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("haven: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> ExitCode {
    peer::init();
    let st = match state::State::load(paths::data_dir()) {
        Ok(s) => Arc::new(Mutex::new(s)),
        Err(e) => {
            eprintln!(
                "havend: cannot load state from {}: {e}",
                paths::data_dir().display()
            );
            return ExitCode::FAILURE;
        }
    };
    let path = paths::socket_path();
    let listener = match server::listener(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("havend: cannot bind {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    eprintln!(
        "havend {} listening on {}",
        env!("CARGO_PKG_VERSION"),
        path.display()
    );
    let link = match link::Link::new(st.clone()).and_then(|l| l.spawn().map(|()| l)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("havend: cannot start the Slyyd link: {e}");
            return ExitCode::FAILURE;
        }
    };
    match server::serve(listener, st, link) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("havend: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Client {
    r: BufReader<UnixStream>,
    w: BufWriter<UnixStream>,
    buf: Vec<u8>,
    next: i64,
    /// The running daemon's version; an update may have replaced the binary.
    version: String,
}

impl Client {
    fn connect() -> Result<Client, String> {
        let path = paths::socket_path();
        let s = UnixStream::connect(&path)
            .map_err(|e| format!("not running ({}: {e})", path.display()))?;
        // Only talk to a daemon of this user: a socket another user created
        // first must not receive our approvals or config. uid 0 is launchd,
        // which listens on the macOS agent's socket (socket activation) and
        // reports as the peer; root can act as any user anyway.
        let uid = peer::identify_uid(&s).map_err(|e| e.to_string())?;
        if uid != peer::own_uid() && uid != 0 {
            return Err(format!(
                "{} belongs to another user (uid {})",
                path.display(),
                uid
            ));
        }
        let r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let mut c = Client {
            r,
            w: BufWriter::new(s),
            buf: Vec::new(),
            next: 0,
            version: String::new(),
        };
        let params = Value::obj([
            ("protocol", Value::str(rpc::PROTOCOL)),
            ("app", Value::obj([("name", Value::str("Haven CLI"))])),
        ]);
        let r = c.call("haven/initialize", params)?;
        let v = r.get("server").and_then(|s| s.get("version"));
        c.version = v.and_then(Value::as_str).unwrap_or("").to_string();
        Ok(c)
    }
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        rpc::write_message(&mut self.w, &rpc::request(id, method, params))
            .map_err(|e| e.to_string())?;
        loop {
            let line = rpc::read_message(&mut self.r, &mut self.buf)
                .map_err(|e| e.to_string())?
                .ok_or("daemon closed the connection")?;
            let v = json::parse(&line).map_err(|e| format!("bad reply: {}", e.msg))?;
            if v.get("id").and_then(Value::as_f64) != Some(id as f64) {
                continue; // notification
            }
            if let Some(e) = v.get("error") {
                let msg = e.get("message").and_then(Value::as_str).unwrap_or("error");
                return Err(msg.to_string());
            }
            return Ok(v.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

fn admin(method: &str, params: Value) -> Result<(), String> {
    let v = Client::connect()?.call(method, params)?;
    println!("{}", v.to_json());
    Ok(())
}

fn status() -> Result<(), String> {
    let v = Client::connect()?.call("models/list", Value::Obj(Vec::new()))?;
    println!("running; {}", v.to_json());
    Ok(())
}

/// Everything Haven's app shows, from one connection.
fn status_json() -> Result<(), String> {
    let mut c = Client::connect()?;
    let link = c.call("link/status", Value::Obj(Vec::new()))?;
    let grants = c.call("grants/list", Value::Obj(Vec::new()))?;
    let version = Value::str(&c.version);
    let all = [("version", version), ("link", link), ("grants", grants)];
    println!("{}", Value::obj(all).to_json());
    Ok(())
}

/// A pairing code from standard input: arguments show up in `ps`.
/// read(2) instead of std::io::stdin, which costs ~3 KB of the size budget.
fn read_code() -> Result<String, String> {
    let mut buf = vec![0u8; MAX_CODE];
    let mut len = 0;
    loop {
        let to = &mut buf[len..];
        let n = unsafe { libc::read(0, to.as_mut_ptr().cast(), to.len()) };
        if n <= 0 {
            break;
        }
        len += n as usize;
    }
    buf.truncate(len);
    String::from_utf8(buf).map_err(|_| "not a pairing code".into())
}

fn doctor() -> Result<(), String> {
    println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
    println!("socket: {}", paths::socket_path().display());
    println!(
        "state: {} (grants, config; no secrets)",
        paths::data_dir().display()
    );
    let st = state::State::load(paths::data_dir()).map_err(|e| e.to_string())?;
    println!("apps with grants: {}", st.grants.apps.len());
    // Whether a token exists, never its value.
    let token = match keystore::get(keystore::DEVICE_TOKEN) {
        Ok(Some(_)) => "present",
        Ok(None) => "none",
        Err(_) => "keystore not readable",
    };
    println!("device token: {token} ({})", keystore::backend());
    match &st.paired {
        None => println!("pairing: unpaired (haven pair -)"),
        Some(p) => println!(
            "pairing: {} device {} spki {}",
            p.url,
            p.device_id,
            if p.spki.is_some() {
                "pinned"
            } else {
                "not pinned (WebPKI only)"
            }
        ),
    }
    if let Some(s) = &st.slyyd {
        let note = if st.paired.is_some() {
            " (unused: pairing wins)"
        } else {
            ""
        };
        println!("slyyd override: {s}{note}");
    }
    // Live link state from the running daemon.
    match Client::connect().and_then(|mut c| c.call("link/status", Value::Obj(Vec::new()))) {
        Ok(v) => {
            let state = v.get("state").and_then(Value::as_str).unwrap_or("unknown");
            println!("link: {state}");
        }
        Err(e) => println!("link: daemon {e}"),
    }
    Ok(())
}
