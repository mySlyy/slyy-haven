//! `havend` runs the daemon; the same binary called `haven` (or `havend <cmd>`)
//! is the CLI. One binary keeps the install small.

mod keystore;
mod net;
mod paths;
mod peer;
mod provider;
mod server;
mod tls;

use haven_core::json::{self, Value};
use haven_core::rpc;
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::ExitCode;

const USAGE: &str = "usage: haven status | version | socket | doctor
       haven key set <provider>      (reads the key from stdin)
       haven key delete <provider>
       haven chat [--class fast|smart|vision] <prompt>
       havend [serve]";

const PROVIDERS: &[&str] = &["anthropic"];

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
        (_, ["key", "set", p]) => key_set(p),
        (_, ["key", "delete", p]) => {
            known(p).and_then(|p| keystore::delete(p).map_err(|e| e.to_string()))
        }
        (_, ["chat", "--class", class, prompt @ ..]) if !prompt.is_empty() => {
            chat(class, &prompt.join(" "))
        }
        (_, ["chat", prompt @ ..]) if !prompt.is_empty() => chat("smart", &prompt.join(" ")),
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
    match server::serve(listener) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("havend: {e}");
            ExitCode::FAILURE
        }
    }
}

fn known(p: &str) -> Result<&str, String> {
    PROVIDERS
        .iter()
        .find(|x| **x == p)
        .copied()
        .ok_or_else(|| format!("unknown provider {p}"))
}

fn key_set(p: &str) -> Result<(), String> {
    let p = known(p)?;
    let mut key = String::new();
    std::io::stdin()
        .take(4096)
        .read_to_string(&mut key)
        .map_err(|e| e.to_string())?;
    let key = key.trim();
    if key.is_empty() || key.bytes().any(|c| c.is_ascii_control() || c == b' ') {
        return Err("expected one key on stdin".into());
    }
    keystore::set(p, key).map_err(|e| e.to_string())?;
    eprintln!("stored {p} key in {}", keystore::backend());
    Ok(())
}

fn doctor() -> Result<(), String> {
    println!("havend {} ({})", env!("CARGO_PKG_VERSION"), rpc::PROTOCOL);
    println!("socket: {}", paths::socket_path().display());
    println!("keystore: {}", keystore::backend());
    for p in PROVIDERS {
        let state = match keystore::get(p) {
            Ok(Some(_)) => "set".to_string(),
            Ok(None) => "not set".to_string(),
            Err(e) => format!("error: {e}"),
        };
        println!("key {p}: {state}");
    }
    Ok(())
}

struct Client {
    r: BufReader<UnixStream>,
    w: BufWriter<UnixStream>,
    buf: Vec<u8>,
}

impl Client {
    fn connect() -> Result<Client, String> {
        let path = paths::socket_path();
        let s = UnixStream::connect(&path)
            .map_err(|e| format!("not running ({}: {e})", path.display()))?;
        let r = BufReader::new(s.try_clone().map_err(|e| e.to_string())?);
        let mut c = Client {
            r,
            w: BufWriter::new(s),
            buf: Vec::new(),
        };
        let params = Value::obj([
            ("protocol", Value::str(rpc::PROTOCOL)),
            ("app", Value::obj([("name", Value::str("haven-cli"))])),
        ]);
        c.call(1, "haven/initialize", params)?;
        Ok(c)
    }
    fn next(&mut self) -> Result<Value, String> {
        let line = rpc::read_message(&mut self.r, &mut self.buf)
            .map_err(|e| e.to_string())?
            .ok_or("daemon closed the connection")?;
        json::parse(&line).map_err(|e| format!("bad reply: {}", e.msg))
    }
    fn call(&mut self, id: i64, method: &str, params: Value) -> Result<Value, String> {
        rpc::write_message(&mut self.w, &rpc::request(id, method, params))
            .map_err(|e| e.to_string())?;
        loop {
            let v = self.next()?;
            if v.get("id").and_then(Value::as_f64) != Some(id as f64) {
                continue;
            }
            if let Some(e) = v.get("error") {
                return Err(e.to_json());
            }
            return Ok(v.get("result").cloned().unwrap_or(Value::Null));
        }
    }
}

fn status() -> Result<(), String> {
    let mut c = Client::connect()?;
    let models = c.call(2, "models/list", Value::Obj(Vec::new()))?;
    println!("running; {}", models.to_json());
    Ok(())
}

fn chat(class: &str, prompt: &str) -> Result<(), String> {
    let mut c = Client::connect()?;
    let params = Value::obj([
        ("class", Value::str(class)),
        (
            "messages",
            Value::Arr(vec![Value::obj([
                ("role", Value::str("user")),
                ("content", Value::str(prompt)),
            ])]),
        ),
    ]);
    let r = c.call(2, "chat/stream", params)?;
    let sid = r
        .get("stream_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut out = std::io::stdout().lock();
    loop {
        let v = c.next()?;
        let Some(p) = v.get("params") else { continue };
        if p.get("stream_id").and_then(Value::as_str) != Some(sid.as_str()) {
            continue;
        }
        let d = p.get("delta").cloned().unwrap_or(Value::Null);
        match d.get("type").and_then(Value::as_str) {
            Some("text") => {
                let _ = write!(
                    out,
                    "{}",
                    d.get("text").and_then(Value::as_str).unwrap_or("")
                );
                let _ = out.flush();
            }
            Some("done") => {
                let _ = writeln!(out);
                eprintln!("[{}]", d.to_json());
                return Ok(());
            }
            Some("error") => return Err(d.to_json()),
            _ => {}
        }
    }
}
