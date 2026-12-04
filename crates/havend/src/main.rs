//! `havend` runs the daemon; the same binary called `haven` (or `havend <cmd>`)
//! is the CLI. One binary keeps the install small.
//!
//! Haven holds no secrets: no keystore, no provider keys, no passwords.

mod net;
mod paths;
mod peer;
mod server;
mod state;
mod tls;

use haven_core::json::{self, Value};
use haven_core::rpc;
use std::io::{BufReader, BufWriter};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

const USAGE: &str = "usage: haven status | version | socket | doctor
       haven grants [list]
       haven grants approve|deny <request_id>
       haven grants revoke <app>
       haven config slyyd <host:port>|none
       havend [serve]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let is_cli = args.first().and_then(|a| a.rsplit('/').next()) == Some("haven");
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let r = match (is_cli, rest.as_slice()) {
        (false, []) | (_, ["serve"]) => return serve(),
        (_, ["status"]) => status(),
        (_, ["version"]) => {
            println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
            Ok(())
        }
        (_, ["socket"]) => {
            println!("{}", paths::socket_path().display());
            Ok(())
        }
        (_, ["doctor"]) => doctor(),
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
    let listener = match server::bind(&path) {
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
    match server::serve(listener, st) {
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
}

impl Client {
    fn connect() -> Result<Client, String> {
        let path = paths::socket_path();
        let s = UnixStream::connect(&path)
            .map_err(|e| format!("not running ({}: {e})", path.display()))?;
        // Only talk to a daemon of this user: a socket another user created
        // first must not receive our approvals or config.
        let server = peer::identify(&s).map_err(|e| e.to_string())?;
        if server.uid != peer::own_uid() {
            return Err(format!(
                "{} belongs to another user (uid {})",
                path.display(),
                server.uid
            ));
        }
        let r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let mut c = Client {
            r,
            w: BufWriter::new(s),
            buf: Vec::new(),
            next: 0,
        };
        let params = Value::obj([
            ("protocol", Value::str(rpc::PROTOCOL)),
            ("app", Value::obj([("name", Value::str("Haven CLI"))])),
        ]);
        c.call("haven/initialize", params)?;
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

fn doctor() -> Result<(), String> {
    println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
    println!("socket: {}", paths::socket_path().display());
    println!(
        "state: {} (grants, config; no secrets)",
        paths::data_dir().display()
    );
    let st = state::State::load(paths::data_dir()).map_err(|e| e.to_string())?;
    println!("apps with grants: {}", st.grants.apps.len());
    match &st.slyyd {
        None => println!("slyyd: not configured (haven config slyyd <host:port>)"),
        Some(s) => {
            // Short timeout: a silent endpoint must not hang doctor.
            match net::connect(&s.host, s.port, true, std::time::Duration::from_secs(10)) {
                Ok(_) => println!("slyyd: {s} reachable, TLS ok"),
                Err(e) => println!("slyyd: {s} not reachable: {e}"),
            }
        }
    }
    Ok(())
}
