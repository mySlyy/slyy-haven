//! Socket server: blocking I/O, one thread per connection (plan: no async runtime).

use crate::keystore;
use crate::peer::{self, Peer};
use crate::provider::{self, Cancel};
use haven_core::anthropic;
use haven_core::json::Value;
use haven_core::rpc::{self, code, Request, RpcError};
use std::collections::HashMap;
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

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

type Writer = Arc<Mutex<BufWriter<UnixStream>>>;
type Streams = Arc<Mutex<HashMap<String, Arc<Cancel>>>>;

/// Most concurrent streams per connection (plan: >= 64 per daemon).
const MAX_STREAMS: usize = 16;

struct Session {
    app: Option<String>,
    w: Writer,
    streams: Streams,
    next_id: u64,
}

/// Work to start after the reply is written, so the reply precedes notifications.
type Job = Box<dyn FnOnce() + Send>;

fn send(w: &Writer, msg: &str) -> std::io::Result<()> {
    rpc::write_message(&mut *w.lock().unwrap(), msg)
}

fn handle(stream: UnixStream, peer: Peer) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut s = Session {
        app: None,
        w: Arc::new(Mutex::new(BufWriter::new(stream))),
        streams: Arc::default(),
        next_id: 0,
    };
    let mut buf = Vec::new();
    let result = (|| {
        while let Some(line) = rpc::read_message(&mut r, &mut buf)? {
            if line.trim().is_empty() {
                continue;
            }
            let (reply, job) = match rpc::parse_request(&line) {
                Err((id, e)) => (Some(rpc::error(id, e)), None),
                Ok(req) => {
                    let id = req.id.clone();
                    let (out, job) = match dispatch(&mut s, &peer, req) {
                        Ok((v, job)) => (Ok(v), job),
                        Err(e) => (Err(e), None),
                    };
                    let reply = id.map(|id| match out {
                        Ok(v) => rpc::result(id, v),
                        Err(e) => rpc::error(id, e),
                    });
                    (reply, job)
                }
            };
            if let Some(msg) = reply {
                send(&s.w, &msg)?;
            }
            if let Some(job) = job {
                let spawned = std::thread::Builder::new().stack_size(STACK).spawn(job);
                if let Err(e) = spawned {
                    eprintln!("havend: spawn stream: {e}");
                }
            }
        }
        Ok(())
    })();
    // Client went away: stop its streams so providers stop billing.
    for c in s.streams.lock().unwrap().values() {
        c.cancel();
    }
    result
}

fn dispatch(s: &mut Session, peer: &Peer, req: Request) -> Result<(Value, Option<Job>), RpcError> {
    if req.method == "haven/initialize" {
        return initialize(s, peer, &req.params).map(|v| (v, None));
    }
    if s.app.is_none() {
        return Err(RpcError::new(
            code::NOT_INITIALIZED,
            "call haven/initialize first",
        ));
    }
    match req.method.as_str() {
        "models/list" => Ok((models_list(), None)),
        "chat/stream" => chat_stream(s, req.params),
        "chat/cancel" => {
            let id = req
                .params
                .get("stream_id")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::new(code::INVALID_PARAMS, "stream_id required"))?;
            let found = s.streams.lock().unwrap().get(id).cloned();
            if let Some(c) = &found {
                c.cancel();
            }
            Ok((
                Value::obj([("cancelled", Value::Bool(found.is_some()))]),
                None,
            ))
        }
        _ => Err(RpcError::new(
            code::METHOD_NOT_FOUND,
            format!("unknown method {}", req.method),
        )),
    }
}

/// Start a completion. Replies `{stream_id, model}` at once; output follows as
/// `chat/delta` notifications ending with a `done` or `error` delta.
fn chat_stream(s: &mut Session, p: Value) -> Result<(Value, Option<Job>), RpcError> {
    // TODO(G1): check this app's grant for the class before calling out.
    let model = provider::resolve_model(&p).map_err(|e| RpcError::new(code::INVALID_PARAMS, e))?;
    if p.get("messages").and_then(Value::as_arr).is_none() {
        return Err(RpcError::new(
            code::INVALID_PARAMS,
            "messages must be an array",
        ));
    }
    if s.streams.lock().unwrap().len() >= MAX_STREAMS {
        return Err(RpcError::new(
            code::FORBIDDEN,
            "too many concurrent streams",
        ));
    }
    s.next_id += 1;
    let stream_id = format!("s{}", s.next_id);
    let cancel = Arc::new(Cancel::default());
    s.streams
        .lock()
        .unwrap()
        .insert(stream_id.clone(), cancel.clone());
    let reply = Value::obj([
        ("stream_id", Value::str(stream_id.clone())),
        ("model", Value::str(model.clone())),
    ]);
    let (w, streams) = (s.w.clone(), s.streams.clone());
    let job: Job = Box::new(move || {
        provider::stream_anthropic(&model, &p, cancel, |d| {
            let params = Value::obj([
                ("stream_id", Value::str(stream_id.clone())),
                ("delta", d.to_value()),
            ]);
            // A write error means the app left; the read loop cancels us.
            let _ = send(&w, &rpc::notification("chat/delta", params));
        });
        streams.lock().unwrap().remove(&stream_id);
    });
    Ok((reply, Some(job)))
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
        (
            "capabilities",
            Value::Arr(vec![Value::str("models"), Value::str("chat")]),
        ),
        ("grants", Value::Arr(Vec::new())),
    ]))
}

/// Classes and their current models (provider: Anthropic). Settings come in M2.
fn models_list() -> Value {
    let has_key = matches!(keystore::get("anthropic"), Ok(Some(_)));
    let class = |name: &str| {
        let m = anthropic::default_model(name)
            .map(Value::str)
            .unwrap_or(Value::Null);
        Value::obj([("class", Value::str(name)), ("model", m)])
    };
    let models = ["claude-opus-5-5", "claude-haiku-5-5"]
        .iter()
        .map(|m| {
            Value::obj([
                ("id", Value::str(*m)),
                ("provider", Value::str("anthropic")),
                ("available", Value::Bool(has_key)),
            ])
        })
        .collect();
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
        ("models", Value::Arr(models)),
    ])
}
