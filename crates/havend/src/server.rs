//! Socket server: blocking I/O, one thread per connection (plan: no async runtime).
//!
//! Haven is a conduit: model calls and agent runs go to Slyyd (phase 3).
//! This layer owns the local part: who the caller is, and what it may do.

use crate::peer::{self, Peer};
use crate::state::{self, Shared, Slyyd};
use haven_core::grants::{Ask, Decision, CLASSES};
use haven_core::json::Value;
use haven_core::rpc::{self, code, Request, RpcError};
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Per-connection thread stack. Connections hold little state; keep threads cheap.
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

/// v1: on macOS release builds with a Team ID, only verified Slyy apps connect.
fn admitted(p: &Peer) -> bool {
    if cfg!(target_os = "macos") && !cfg!(debug_assertions) && !crate::paths::TEAM_ID_UNSET {
        return p.signature_verified;
    }
    true
}

pub fn serve(listener: UnixListener, st: Shared) -> std::io::Result<()> {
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
            Ok(p) if p.uid == me && admitted(&p) => p,
            Ok(p) => {
                eprintln!(
                    "havend: refused peer uid {} pid {:?} ({})",
                    p.uid,
                    p.pid,
                    p.app_key()
                );
                continue;
            }
            Err(e) => {
                eprintln!("havend: peer identity: {e}");
                continue;
            }
        };
        let st = st.clone();
        let spawned = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || {
                if let Err(e) = handle(stream, peer, st) {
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

struct Session {
    name: Option<String>,
    app: String,
    haven: bool,
    w: Writer,
}

fn send(w: &Writer, msg: &str) -> std::io::Result<()> {
    rpc::write_message(&mut *w.lock().unwrap(), msg)
}

fn handle(stream: UnixStream, peer: Peer, st: Shared) -> std::io::Result<()> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut s = Session {
        name: None,
        app: peer.app_key(),
        haven: peer.is_haven(),
        w: Arc::new(Mutex::new(BufWriter::new(stream))),
    };
    let mut buf = Vec::new();
    while let Some(line) = rpc::read_message(&mut r, &mut buf)? {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match rpc::parse_request(&line) {
            Err((id, e)) => Some(rpc::error(id, e)),
            Ok(req) => {
                let id = req.id.clone();
                let out = dispatch(&mut s, &peer, &st, req);
                id.map(|id| match out {
                    Ok(v) => rpc::result(id, v),
                    Err(e) => rpc::error(id, e),
                })
            }
        };
        if let Some(msg) = reply {
            send(&s.w, &msg)?;
        }
    }
    Ok(())
}

fn bad(msg: &'static str) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, msg)
}

fn io_err(e: std::io::Error) -> RpcError {
    RpcError::new(code::INTERNAL, format!("state write failed: {e}"))
}

fn haven_only(s: &Session) -> Result<(), RpcError> {
    if s.haven {
        Ok(())
    } else {
        Err(RpcError::new(
            code::FORBIDDEN,
            "only Haven's own settings may do this",
        ))
    }
}

fn dispatch(s: &mut Session, peer: &Peer, st: &Shared, req: Request) -> Result<Value, RpcError> {
    if req.method == "haven/initialize" {
        return initialize(s, peer, st, &req.params);
    }
    let Some(name) = s.name.clone() else {
        return Err(RpcError::new(
            code::NOT_INITIALIZED,
            "call haven/initialize first",
        ));
    };
    let p = &req.params;
    match req.method.as_str() {
        "models/list" => Ok(models_list(s, st)),
        "grants/request" => grants_request(s, &name, st, p),
        "grants/list" => Ok(grants_list(s, st)),
        "grants/decide" => {
            haven_only(s)?;
            let id = p
                .get("request_id")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("request_id required"))?;
            let allow = p
                .get("allow")
                .and_then(Value::as_bool)
                .ok_or_else(|| bad("allow required"))?;
            let found = st.lock().unwrap().decide(id, allow).map_err(io_err)?;
            if !found {
                return Err(bad("unknown request_id"));
            }
            Ok(Value::obj([("decided", Value::Bool(true))]))
        }
        "grants/revoke" => {
            haven_only(s)?;
            let app = p
                .get("app")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("app required"))?;
            let mut g = st.lock().unwrap();
            let revoked = g.grants.revoke(app);
            g.save_grants().map_err(io_err)?;
            Ok(Value::obj([("revoked", Value::Bool(revoked))]))
        }
        "config/get" => {
            haven_only(s)?;
            let g = st.lock().unwrap();
            let v = g
                .slyyd
                .as_ref()
                .map(|x| Value::str(format!("{}:{}", x.host, x.port)))
                .unwrap_or(Value::Null);
            Ok(Value::obj([("slyyd", v)]))
        }
        "config/set" => {
            haven_only(s)?;
            let v = match p.get("slyyd") {
                Some(Value::Null) => None,
                Some(Value::Str(x)) => {
                    Some(Slyyd::parse(x).ok_or_else(|| bad("slyyd must be host:port"))?)
                }
                _ => return Err(bad("slyyd must be \"host:port\" or null")),
            };
            st.lock().unwrap().set_slyyd(v).map_err(io_err)?;
            Ok(Value::obj([("saved", Value::Bool(true))]))
        }
        "chat/stream" => {
            let class = p.get("class").and_then(Value::as_str).unwrap_or("smart");
            if !CLASSES.contains(&class) {
                return Err(bad("unknown class"));
            }
            let g = st.lock().unwrap();
            if !g.grants.allows_class(&s.app, class) {
                return Err(RpcError::new(
                    code::GRANT_DENIED,
                    format!("no grant for class {class}"),
                )
                .with_data(Value::obj([("hint", Value::str("call grants/request"))])));
            }
            Err(slyyd_unavailable(g.slyyd.is_some()))
        }
        _ => Err(RpcError::new(
            code::METHOD_NOT_FOUND,
            format!("unknown method {}", req.method),
        )),
    }
}

/// Phase 3 forwards to Slyyd; until then calls stop here with a clear reason.
fn slyyd_unavailable(configured: bool) -> RpcError {
    let msg = if configured {
        "Slyyd conduit not available yet in this Haven build"
    } else {
        "Slyyd is not configured in Haven settings"
    };
    RpcError::new(code::SLYYD_UNAVAILABLE, msg)
}

fn initialize(s: &mut Session, peer: &Peer, st: &Shared, p: &Value) -> Result<Value, RpcError> {
    let requested = p
        .get("protocol")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("protocol required"))?;
    if !rpc::protocol_compatible(requested) {
        return Err(
            RpcError::new(code::PROTOCOL_MISMATCH, "unsupported protocol")
                .with_data(Value::obj([("required", Value::str(rpc::PROTOCOL))])),
        );
    }
    // The self-declared name is display-only (consent sheet); identity is the peer.
    let name: String = p
        .get("app")
        .and_then(|a| a.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("unknown app")
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    s.name = Some(name);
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
                ("app", Value::str(s.app.clone())),
                ("signature_verified", Value::Bool(peer.signature_verified)),
            ]),
        ),
        (
            "capabilities",
            Value::Arr(vec![Value::str("grants"), Value::str("models")]),
        ),
        ("grants", own_grant(s, st)),
    ]))
}

fn own_grant(s: &Session, st: &Shared) -> Value {
    let g = st.lock().unwrap();
    match g.grants.get(&s.app) {
        Some(a) => Value::obj([
            (
                "classes",
                Value::Arr(a.classes.iter().map(|c| Value::str(c.clone())).collect()),
            ),
            ("agent", Value::Bool(a.agent)),
        ]),
        None => Value::obj([
            ("classes", Value::Arr(Vec::new())),
            ("agent", Value::Bool(false)),
        ]),
    }
}

fn grants_request(s: &Session, name: &str, st: &Shared, p: &Value) -> Result<Value, RpcError> {
    let ask = Ask::from_params(p).map_err(bad)?;
    let mut g = st.lock().unwrap();
    match g.grants.decide(&s.app, &ask, state::now()) {
        Decision::Granted => Ok(Value::obj([("status", Value::str("granted"))])),
        Decision::Denied => Err(RpcError::new(
            code::GRANT_DENIED,
            "denied recently; ask again later",
        )),
        Decision::Ask => {
            let w = s.w.clone();
            let id_cell: Arc<Mutex<String>> = Arc::default();
            let id_for_notify = id_cell.clone();
            let id = g.add_pending(
                &s.app,
                name,
                ask.clone(),
                Box::new(move |allowed| {
                    let params = Value::obj([
                        (
                            "request_id",
                            Value::str(id_for_notify.lock().unwrap().clone()),
                        ),
                        ("allowed", Value::Bool(allowed)),
                    ]);
                    // The app may be gone; that's fine, the grant is stored.
                    let _ = send(&w, &rpc::notification("grants/decided", params));
                }),
            );
            *id_cell.lock().unwrap() = id.clone();
            // TODO(phase 2, macOS): show the AppKit consent sheet here.
            eprintln!(
                "havend: consent needed: {name} ({}) asks {}; request {id}",
                s.app,
                ask.to_value().to_json()
            );
            Ok(Value::obj([
                ("status", Value::str("pending")),
                ("request_id", Value::str(id)),
            ]))
        }
    }
}

fn grants_list(s: &Session, st: &Shared) -> Value {
    if !s.haven {
        return Value::obj([
            ("app", Value::str(s.app.clone())),
            ("grants", own_grant(s, st)),
        ]);
    }
    let g = st.lock().unwrap();
    let apps = g
        .grants
        .apps
        .iter()
        .map(|(k, a)| {
            Value::obj([
                ("app", Value::str(k.clone())),
                ("name", Value::str(a.name.clone())),
                (
                    "classes",
                    Value::Arr(a.classes.iter().map(|c| Value::str(c.clone())).collect()),
                ),
                ("agent", Value::Bool(a.agent)),
                ("denied_at", Value::Num(a.denied_at as f64)),
            ])
        })
        .collect();
    let mut pending: Vec<_> = g.pending.iter().collect();
    pending.sort_by(|a, b| a.0.cmp(b.0));
    let pending = pending
        .into_iter()
        .map(|(id, p)| {
            Value::obj([
                ("request_id", Value::str(id.clone())),
                ("app", Value::str(p.app.clone())),
                ("name", Value::str(p.name.clone())),
                ("ask", p.ask.to_value()),
            ])
        })
        .collect();
    Value::obj([("apps", Value::Arr(apps)), ("pending", Value::Arr(pending))])
}

/// Classes and whether this app may use them. Concrete models come from Slyyd.
fn models_list(s: &Session, st: &Shared) -> Value {
    let g = st.lock().unwrap();
    let classes = CLASSES
        .iter()
        .map(|c| {
            Value::obj([
                ("class", Value::str(*c)),
                ("granted", Value::Bool(g.grants.allows_class(&s.app, c))),
            ])
        })
        .collect();
    Value::obj([
        ("classes", Value::Arr(classes)),
        ("slyyd_configured", Value::Bool(g.slyyd.is_some())),
    ])
}
