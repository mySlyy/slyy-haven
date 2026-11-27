//! Socket server: blocking I/O, one thread per connection (plan: no async runtime).

use crate::peer::{self, Peer};
use haven_core::json::Value;
use haven_core::rpc::{self, code, Request, RpcError};
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

/// Per-connection thread stack. Streams hold little state; keep threads cheap.
const STACK: usize = 256 * 1024;

pub fn bind(path: &Path) -> std::io::Result<UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if path.exists() {
        // A live daemon answers; a stale socket file does not.
        if UnixStream::connect(path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                "havend already running",
            ));
        }
        std::fs::remove_file(path)?;
    }
    // Restrictive umask while binding so the socket is never world-accessible.
    let old = unsafe { libc::umask(0o177) };
    let l = UnixListener::bind(path);
    unsafe { libc::umask(old) };
    let l = l?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(l)
}

pub fn serve(listener: UnixListener) -> std::io::Result<()> {
    let me = peer::own_uid();
    for conn in listener.incoming() {
        let stream = match conn {
            Ok(s) => s,
            Err(e) => {
                eprintln!("havend: accept: {e}");
                continue;
            }
        };
        let peer = match peer::identify(&stream) {
            Ok(p) if p.uid == me => p,
            Ok(p) => {
                eprintln!("havend: refused peer uid {}", p.uid);
                continue;
            }
            Err(e) => {
                eprintln!("havend: peer identity: {e}");
                continue;
            }
        };
        let spawned = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || {
                if let Err(e) = handle(stream, peer) {
                    eprintln!("havend: connection: {e}");
                }
            });
        if let Err(e) = spawned {
            eprintln!("havend: spawn: {e}");
        }
    }
    Ok(())
}

#[derive(Default)]
struct Session {
    app: Option<String>,
}

fn handle(stream: UnixStream, peer: Peer) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut w = BufWriter::new(stream);
    let mut buf = Vec::new();
    let mut session = Session::default();
    while let Some(line) = rpc::read_message(&mut r, &mut buf)? {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match rpc::parse_request(&line) {
            Err((id, e)) => Some(rpc::error(id, e)),
            Ok(req) => {
                let id = req.id.clone();
                let out = dispatch(&mut session, &peer, req);
                id.map(|id| match out {
                    Ok(v) => rpc::result(id, v),
                    Err(e) => rpc::error(id, e),
                })
            }
        };
        if let Some(msg) = reply {
            rpc::write_message(&mut w, &msg)?;
        }
    }
    Ok(())
}

fn dispatch(s: &mut Session, peer: &Peer, req: Request) -> Result<Value, RpcError> {
    if req.method == "haven/initialize" {
        return initialize(s, peer, &req.params);
    }
    if s.app.is_none() {
        return Err(RpcError::new(
            code::NOT_INITIALIZED,
            "call haven/initialize first",
        ));
    }
    match req.method.as_str() {
        "models/list" => Ok(models_list()),
        _ => Err(RpcError::new(
            code::METHOD_NOT_FOUND,
            format!("unknown method {}", req.method),
        )),
    }
}

fn initialize(s: &mut Session, peer: &Peer, p: &Value) -> Result<Value, RpcError> {
    let requested = p
        .get("protocol")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::new(code::INVALID_PARAMS, "protocol required"))?;
    if !rpc::protocol_compatible(requested) {
        return Err(
            RpcError::new(code::PROTOCOL_MISMATCH, "unsupported protocol")
                .with_data(Value::obj([("required", Value::str(rpc::PROTOCOL))])),
        );
    }
    // The app's self-declared name is display-only; identity comes from `peer`.
    let name = p
        .get("app")
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    s.app = Some(name.to_string());
    Ok(Value::obj([
        ("protocol", Value::str(rpc::PROTOCOL)),
        (
            "server",
            Value::obj([
                ("name", Value::str("havend")),
                ("version", Value::str(env!("CARGO_PKG_VERSION"))),
            ]),
        ),
        (
            "peer",
            Value::obj([
                (
                    "pid",
                    peer.pid
                        .map(|p| Value::Num(p as f64))
                        .unwrap_or(Value::Null),
                ),
                ("signature_verified", Value::Bool(peer.signature_verified)),
            ]),
        ),
        ("capabilities", Value::Arr(vec![Value::str("models")])),
        ("grants", Value::Arr(Vec::new())),
    ]))
}

/// Phase 1: classes are known, no provider is configured yet.
fn models_list() -> Value {
    let class = |name: &str| Value::obj([("class", Value::str(name)), ("model", Value::Null)]);
    Value::obj([
        (
            "classes",
            Value::Arr(vec![
                class("fast"),
                class("smart"),
                class("vision"),
                class("embed"),
            ]),
        ),
        ("models", Value::Arr(Vec::new())),
    ])
}
