//! Socket server: blocking I/O, one thread per connection (plan: no async runtime).
//!
//! Haven is a conduit: model calls and agent runs go to Slyyd over the RACP
//! link (`link.rs`). This layer owns the local part: who the caller is, and
//! what it may do. Grants are checked before anything reaches the link.

use crate::link::{self, Link};
use crate::peer::{self, Peer};
use crate::state::{self, Shared, Slyyd, Writer};
use haven_core::assist;
use haven_core::grants::{Ask, Decision, CLASSES, DENY_COOLDOWN_SECS};
use haven_core::json::Value;
use haven_core::link as hl;
use haven_core::proto::{self, method, notification, DecodeError, ModelClass};
use haven_core::rpc::{self, code, Request, RpcError};
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Per-connection thread stack. Connections hold little state; keep threads cheap.
const STACK: usize = 256 * 1024;
/// An app that stops reading its replies loses its connection instead of
/// blocking whoever writes to it.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// The listening socket: launchd's when started as the macOS launch agent
/// (socket activation), else bound here (CLI-started daemon, dev, CI).
///
/// Why launchd owns it on macOS: the socket lives in the app-group container
/// (~/Library/Group Containers/<TeamID>.ai.slyy). macOS guards writes there;
/// a launchd-started havend creating or unlinking the socket file blocked for
/// 3-18 s in `unlink` on the first try. launchd (a system process) creates it
/// at once, mode 0600 (`SockPathMode` in install.rs), and hands over the fd.
pub fn listener(path: &Path) -> std::io::Result<UnixListener> {
    // Ask launchd only when it started us (it sets XPC_SERVICE_NAME to the job
    // label): the call sets up launchd IPC, which a daemon started any other
    // way (CLI, dev, CI) should not pay for.
    if std::env::var_os("XPC_SERVICE_NAME").is_some_and(|v| v == crate::install::LABEL) {
        if let Some(l) = launchd_socket()? {
            return Ok(l);
        }
    }
    bind(path)
}

/// `launch_activate_socket("Listeners")`: Some when launchd manages our
/// socket, None when not started by launchd (ESRCH) or no such entry (ENOENT).
fn launchd_socket() -> std::io::Result<Option<UnixListener>> {
    use std::os::unix::io::FromRawFd;
    extern "C" {
        // libSystem (liblaunch), macOS 10.10+; not bound by the libc crate.
        fn launch_activate_socket(
            name: *const libc::c_char,
            fds: *mut *mut libc::c_int,
            cnt: *mut libc::size_t,
        ) -> libc::c_int;
    }
    let mut fds: *mut libc::c_int = std::ptr::null_mut();
    let mut cnt: libc::size_t = 0;
    let rc = unsafe { launch_activate_socket(c"Listeners".as_ptr(), &mut fds, &mut cnt) };
    if rc == libc::ESRCH || rc == libc::ENOENT {
        return Ok(None);
    }
    if rc != 0 {
        return Err(std::io::Error::from_raw_os_error(rc));
    }
    // One SockPathName -> one fd; close any extra, free the array (malloc'd by launchd).
    let fd = unsafe {
        let all = std::slice::from_raw_parts(fds, cnt);
        let first = all.first().copied();
        for &extra in all.iter().skip(1) {
            libc::close(extra);
        }
        libc::free(fds as *mut libc::c_void);
        first
    };
    match fd {
        Some(fd) => Ok(Some(unsafe { UnixListener::from_raw_fd(fd) })),
        None => Ok(None),
    }
}

pub fn bind(path: &Path) -> std::io::Result<UnixListener> {
    if let Some(dir) = path.parent() {
        crate::paths::ensure_socket_dir(dir)?;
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

/// v1: release builds with a Team ID admit only verified Slyy apps.
fn admitted(p: &Peer) -> bool {
    if !cfg!(debug_assertions) && !crate::paths::TEAM_ID_UNSET {
        return p.signature_verified;
    }
    true
}

pub fn serve(listener: UnixListener, st: Shared, link: Arc<Link>) -> std::io::Result<()> {
    for conn in listener.incoming() {
        let stream = match conn {
            Ok(s) => s,
            Err(e) => {
                // Out of file descriptors and similar: back off instead of spinning.
                eprintln!("havend: accept: {e}");
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        let st = st.clone();
        let link = link.clone();
        // Identify the caller on its own thread: a slow signature check must
        // not hold up other connections.
        let spawned = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn(move || {
                let peer = match peer::identify(&stream) {
                    Ok(p) if p.uid == peer::own_uid() && admitted(&p) => p,
                    Ok(p) => {
                        eprintln!(
                            "havend: refused peer uid {} pid {:?} ({})",
                            p.uid,
                            p.pid,
                            p.app_key()
                        );
                        return;
                    }
                    Err(e) => {
                        eprintln!("havend: peer identity: {e}");
                        return;
                    }
                };
                static CONN: AtomicU64 = AtomicU64::new(0);
                let conn = CONN.fetch_add(1, Ordering::Relaxed);
                let r = handle(stream, peer, &st, &link, conn);
                // Streams of a closed app are cancelled at Slyyd.
                link.app_gone(conn);
                if let Err(e) = r {
                    eprintln!("havend: connection: {e}");
                }
            });
        if let Err(e) = spawned {
            eprintln!("havend: spawn: {e}");
        }
    }
    Ok(())
}

struct Session {
    name: Option<String>,
    app: String,
    haven: bool,
    /// The app answers `app_tools/call` (hub spec 003, T1).
    app_tools: bool,
    w: Writer,
    conn: u64,
}

fn send(w: &Writer, msg: &str) -> std::io::Result<()> {
    rpc::write_message(&mut *w.lock().unwrap(), msg)
}

fn handle(
    stream: UnixStream,
    peer: Peer,
    st: &Shared,
    link: &Arc<Link>,
    conn: u64,
) -> std::io::Result<()> {
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let mut r = BufReader::new(stream.try_clone()?);
    let mut s = Session {
        name: None,
        app: peer.app_key(),
        haven: peer.is_haven(),
        app_tools: false,
        w: Arc::new(Mutex::new(BufWriter::new(stream))),
        conn,
    };
    let mut buf = Vec::new();
    while let Some(line) = rpc::read_message(&mut r, &mut buf)? {
        if line.trim().is_empty() {
            continue;
        }
        let msg = match rpc::parse_value(&line) {
            Ok(v) if rpc::is_response(&v) => {
                link.app_answer(conn, &v);
                continue;
            }
            Ok(v) => rpc::request_of(v),
            Err(e) => Err(e),
        };
        let reply = match msg {
            Err((id, e)) => Some(rpc::error(id, e)),
            Ok(req) => {
                let id = req.id.clone();
                let out = dispatch(&mut s, &peer, st, link, req);
                // Ok(None): the link answers once Slyyd did.
                id.and_then(|id| match out {
                    Ok(Some(v)) => Some(rpc::result(id, v)),
                    Ok(None) => None,
                    Err(e) => Some(rpc::error(id, e)),
                })
            }
        };
        if let Some(msg) = reply {
            send(&s.w, &msg)?;
        }
    }
    Ok(())
}

fn bad(msg: impl Into<String>) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, msg)
}

/// Contract shape check (B1): a decode failure names the field, e.g.
/// `ChatStreamParams.messages[0].role: required`.
fn params<T>(r: Result<T, DecodeError>) -> Result<T, RpcError> {
    r.map_err(|e| bad(e.to_string()))
}

fn io_err(e: std::io::Error) -> RpcError {
    RpcError::new(code::INTERNAL, format!("state write failed: {e}"))
}

/// `error.data` with only the given fields set (contract `ErrorData`).
fn data(hint: Option<&str>, retry_after: Option<u64>, configured: Option<bool>) -> Value {
    proto::ErrorData {
        required: None,
        hint: hint.map(str::to_string),
        retry_after: retry_after.map(|t| t as i64),
        configured,
    }
    .to_json()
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

fn dispatch(
    s: &mut Session,
    peer: &Peer,
    st: &Shared,
    link: &Arc<Link>,
    req: Request,
) -> Result<Option<Value>, RpcError> {
    if req.method == method::HAVEN_INITIALIZE {
        return initialize(s, peer, st, link, &req.params).map(Some);
    }
    if s.name.is_none() {
        return Err(RpcError::new(
            code::NOT_INITIALIZED,
            "call haven/initialize first",
        ));
    }
    let p = &req.params;
    match req.method.as_str() {
        method::CHAT_STREAM => {
            // A notification has no id to answer with a stream id: ignored.
            let Some(id) = req.id else { return Ok(None) };
            chat_stream(s, st, link, id, p).map(|()| None)
        }
        method::CHAT_CANCEL => {
            let p = params(proto::ChatCancelParams::from_json(p))?;
            Ok(link.cancel(s.conn, &s.w, req.id, &p.stream_id))
        }
        method::ASSIST_RUN => {
            // A notification has no id to answer with a run id: ignored.
            let Some(id) = req.id else { return Ok(None) };
            assist_run(s, st, link, id, p).map(|()| None)
        }
        method::ASSIST_CANCEL => {
            let p = params(proto::AssistRunRef::from_json(p))?;
            Ok(link.cancel_agent(s.conn, &s.w, req.id, &p.run_id))
        }
        method::LINK_STATUS => Ok(Some(link.status().to_json())),
        method::LINK_PAIR => {
            haven_only(s)?;
            link_pair(st, link, p).map(Some)
        }
        method::LINK_UNPAIR => {
            haven_only(s)?;
            link_unpair(st, link).map(Some)
        }
        method::GRANTS_REVOKE => {
            let r = dispatch_now(s, st, &req)?;
            if let Some(app) = p.get("app").and_then(Value::as_str) {
                link.grant_revoked(app);
            }
            Ok(Some(r))
        }
        _ => dispatch_now(s, st, &req).map(Some),
    }
}

fn dispatch_now(s: &mut Session, st: &Shared, req: &Request) -> Result<Value, RpcError> {
    let name = s.name.clone().unwrap_or_default();
    let p = &req.params;
    match req.method.as_str() {
        method::MODELS_LIST => Ok(models_list(s, st)),
        method::GRANTS_REQUEST => grants_request(s, &name, st, p),
        method::GRANTS_LIST => Ok(grants_list(s, st)),
        method::GRANTS_DECIDE => {
            haven_only(s)?;
            let p = params(proto::GrantsDecideParams::from_json(p))?;
            // The state lock is released at the end of this statement; waiting
            // apps are notified after that, so a slow app cannot stall Haven.
            let waiters = st
                .lock()
                .unwrap()
                .decide(&p.request_id, p.allow)
                .map_err(io_err)?
                .ok_or_else(|| bad("unknown request_id"))?;
            let note = rpc::notification(
                notification::GRANTS_DECIDED,
                proto::GrantsDecidedParams {
                    request_id: p.request_id,
                    allowed: p.allow,
                }
                .to_json(),
            );
            for w in waiters {
                // The app may be gone; that's fine, the grant is stored.
                let _ = send(&w, &note);
            }
            Ok(Value::obj([("decided", Value::Bool(true))]))
        }
        method::GRANTS_REVOKE => {
            haven_only(s)?;
            let p = params(proto::GrantsRevokeParams::from_json(p))?;
            let revoked = st.lock().unwrap().revoke(&p.app).map_err(io_err)?;
            Ok(Value::obj([("revoked", Value::Bool(revoked))]))
        }
        method::CONFIG_GET => {
            haven_only(s)?;
            // The endpoint in effect: a pairing wins over the override.
            let slyyd = st.lock().unwrap().endpoint();
            Ok(proto::ConfigGetResult { slyyd }.to_json())
        }
        method::CONFIG_SET => {
            haven_only(s)?;
            // Required but nullable: the generated decoder rejects an absent field (generator v2).
            let p = params(proto::ConfigSetParams::from_json(p))?;
            let v = match p.slyyd {
                None => None,
                Some(x) => Some(Slyyd::parse(&x).ok_or_else(|| bad("slyyd must be host:port"))?),
            };
            st.lock().unwrap().set_slyyd(v).map_err(io_err)?;
            Ok(Value::obj([("saved", Value::Bool(true))]))
        }
        _ => Err(RpcError::new(
            code::METHOD_NOT_FOUND,
            format!("unknown method {}", req.method),
        )),
    }
}

fn chat_stream(
    s: &Session,
    st: &Shared,
    link: &Link,
    id: Value,
    p: &Value,
) -> Result<(), RpcError> {
    let p = params(proto::ChatStreamParams::from_json(p))?;
    if p.messages.is_empty() {
        return Err(bad("ChatStreamParams.messages: at least one message"));
    }
    if p.messages
        .iter()
        .any(|m| matches!(m.role, proto::ChatMessageRole::Unknown(_)))
    {
        return Err(bad("ChatStreamParams.messages: unknown role"));
    }
    let class = p.class.clone().unwrap_or(ModelClass::Smart);
    if matches!(class, ModelClass::Unknown(_)) {
        return Err(bad("unknown class"));
    }
    let (paired, configured) = {
        let g = st.lock().unwrap();
        if !g.grants.allows_class(&s.app, class.as_str()) {
            return Err(RpcError::new(
                code::GRANT_DENIED,
                format!("no grant for class {}", class.as_str()),
            )
            .with_data(data(Some("call grants/request"), None, None)));
        }
        (g.paired.is_some(), g.endpoint().is_some())
    };
    // RACP v1 has fast and smart only (hub spec 001, step 5).
    let Some(rc) = hl::racp_class(&class) else {
        return Err(RpcError::new(
            code::PROVIDER_ERROR,
            format!("class {} is not offered by Slyyd yet", class.as_str()),
        )
        .with_data(data(Some("CAPABILITY_UNAVAILABLE"), None, None)));
    };
    if !paired {
        return Err(not_paired(configured));
    }
    link.start(s.conn, &s.w, id, &s.app, p, rc)
}

fn not_paired(configured: bool) -> RpcError {
    let msg = "Haven is not paired with Slyyd (haven pair <code>)";
    link::configured(RpcError::new(code::SLYYD_UNAVAILABLE, msg), configured)
}

/// `assist/run`: an agent run in the DART for this app (hub ADR 0008). Which
/// agents an app key may run is Slyyd's decision; that the app may use agents
/// at all is the user's, here.
fn assist_run(s: &Session, st: &Shared, link: &Link, id: Value, p: &Value) -> Result<(), RpcError> {
    let size = p.to_json().len();
    let p = params(proto::AssistRunParams::from_json(p))?;
    assist::check(&p, s.app_tools).map_err(bad)?;
    let (paired, configured) =
        {
            let g = st.lock().unwrap();
            if !g.grants.allows_agent(&s.app) {
                return Err(RpcError::new(code::GRANT_DENIED, "no grant for agents")
                    .with_data(data(Some("call grants/request"), None, None)));
            }
            (g.paired.is_some(), g.endpoint().is_some())
        };
    if !paired {
        return Err(not_paired(configured));
    }
    link.run_agent(s.conn, Arc::downgrade(&s.w), id, &s.app, p, size)
}

/// `link/pair`: exchange the code for a device token (no lock held while
/// talking to Slyyd), keep the token in the keystore and the rest in state.
fn link_pair(st: &Shared, link: &Link, p: &Value) -> Result<Value, RpcError> {
    let p = params(proto::LinkPairParams::from_json(p))?;
    let code = hl::parse_pairing(&p.code, p.url.as_deref(), state::now() as i64).map_err(bad)?;
    let (paired, token) = link::pair(&code, &link.salt)?;
    let ks = |e: std::io::Error| RpcError::new(code::INTERNAL, format!("keystore: {e}"));
    crate::keystore::set(crate::keystore::DEVICE_TOKEN, &token).map_err(ks)?;
    drop(token);
    if let Err(e) = st.lock().unwrap().set_paired(Some(paired)) {
        let _ = crate::keystore::delete(crate::keystore::DEVICE_TOKEN);
        return Err(io_err(e));
    }
    link.kick();
    Ok(link.status().to_json())
}

fn link_unpair(st: &Shared, link: &Link) -> Result<Value, RpcError> {
    let ks = |e: std::io::Error| RpcError::new(code::INTERNAL, format!("keystore: {e}"));
    crate::keystore::delete(crate::keystore::DEVICE_TOKEN).map_err(ks)?;
    let was = {
        let mut g = st.lock().unwrap();
        let was = g.paired.is_some();
        g.set_paired(None).map_err(io_err)?;
        was
    };
    link.kick();
    Ok(Value::obj([("unpaired", Value::Bool(was))]))
}

/// Unicode format characters (category Cf: bidi overrides, zero-width, tags).
/// They can make a consent sheet show a name other than the bytes say.
fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Display-only app name: no control or format characters, at most 64 chars.
fn display_name(raw: Option<&str>) -> String {
    let name: String = raw
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !is_format(*c))
        .take(64)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "unknown app".to_string()
    } else {
        name.to_string()
    }
}

fn initialize(
    s: &mut Session,
    peer: &Peer,
    st: &Shared,
    link: &Link,
    p: &Value,
) -> Result<Value, RpcError> {
    let p = params(proto::InitializeParams::from_json(p))?;
    if !rpc::protocol_compatible(&p.protocol) {
        return Err(
            RpcError::new(code::PROTOCOL_MISMATCH, "unsupported protocol").with_data(
                proto::ErrorData {
                    required: Some(rpc::PROTOCOL.to_string()),
                    hint: None,
                    retry_after: None,
                    configured: None,
                }
                .to_json(),
            ),
        );
    }
    // The self-declared name is display-only (consent sheet); identity is the peer.
    s.name = Some(display_name(p.app.as_ref().and_then(|a| a.name.as_deref())));
    s.app_tools = p.capabilities.and_then(|c| c.app_tools) == Some(true);
    link.add_peer(&s.w);
    let mut capabilities = vec!["grants", "models", "chat", "link"];
    // Only what the paired Slyyd serves now, so an app can hide the rest.
    if link.serves_runs() {
        capabilities.push("assist");
    }
    Ok(proto::InitializeResult {
        protocol: rpc::agreed(&p.protocol).to_string(),
        server: proto::InitializeResultServer {
            name: "havend".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        peer: proto::InitializeResultPeer {
            app: s.app.clone(),
            signature_verified: peer.signature_verified,
        },
        capabilities: capabilities.into_iter().map(String::from).collect(),
        grants: own_grant(s, st),
    }
    .to_json())
}

fn classes(cs: &[String]) -> Vec<ModelClass> {
    cs.iter().map(|c| ModelClass::parse(c)).collect()
}

fn own_grant(s: &Session, st: &Shared) -> proto::AppGrant {
    let g = st.lock().unwrap();
    match g.grants.get(&s.app) {
        Some(a) => proto::AppGrant {
            classes: classes(&a.classes),
            agent: a.agent,
        },
        None => proto::AppGrant {
            classes: Vec::new(),
            agent: false,
        },
    }
}

fn grants_request(s: &Session, name: &str, st: &Shared, p: &Value) -> Result<Value, RpcError> {
    let ask = Ask::from_params(p).map_err(bad)?;
    let mut g = st.lock().unwrap();
    match g.grants.decide(&s.app, &ask, state::now()) {
        Decision::Granted => Ok(proto::GrantsRequestResult {
            status: proto::GrantsRequestResultStatus::Granted,
            request_id: None,
        }
        .to_json()),
        Decision::Denied => {
            let denied_at = g.grants.get(&s.app).map_or(0, |a| a.denied_at);
            Err(
                RpcError::new(code::GRANT_DENIED, "denied recently; ask again later").with_data(
                    data(
                        Some("ask again after retry_after"),
                        Some(denied_at + DENY_COOLDOWN_SECS),
                        None,
                    ),
                ),
            )
        }
        Decision::Ask => {
            let id = g.add_pending(&s.app, name, ask.clone(), &s.w);
            // Haven's app asks the user; without it, `haven grants approve|deny <id>`.
            eprintln!(
                "havend: consent needed: {name} ({}) asks {}; request {id}",
                s.app,
                ask.to_value().to_json()
            );
            open_app();
            Ok(proto::GrantsRequestResult {
                status: proto::GrantsRequestResultStatus::Pending,
                request_id: Some(id),
            }
            .to_json())
        }
    }
}

/// Bring up Haven's app, which shows the waiting request; it runs only while
/// its window is open. Without the app `open` fails and the request waits for
/// the CLI. Debug builds and test instances (HAVEN_SOCKET) serve a socket the
/// app does not look at.
fn open_app() {
    static LAST: AtomicI32 = AtomicI32::new(0);
    if cfg!(debug_assertions) || std::env::var_os("HAVEN_SOCKET").is_some() {
        return;
    }
    // Not waited for here, so the app gets its answer at once. One `open` at a
    // time: while it runs, the window it brings up will show this request too.
    // The caller holds the state lock, so nobody else is in here.
    let last = LAST.load(Ordering::Relaxed);
    if last > 0 && unsafe { libc::waitpid(last, std::ptr::null_mut(), libc::WNOHANG) } == 0 {
        return;
    }
    let pid = crate::exec::spawn(c"/usr/bin/open", &["-b", crate::paths::APP]).unwrap_or(0);
    LAST.store(pid, Ordering::Relaxed);
}

fn grants_list(s: &Session, st: &Shared) -> Value {
    if !s.haven {
        return proto::GrantsListResultApp {
            app: s.app.clone(),
            grants: own_grant(s, st),
        }
        .to_json();
    }
    let g = st.lock().unwrap();
    let apps = g
        .grants
        .apps
        .iter()
        .map(|(k, a)| proto::GrantsListResultHavenAppsItem {
            app: k.clone(),
            name: a.name.clone(),
            classes: classes(&a.classes),
            agent: a.agent,
            denied_at: a.denied_at as i64,
        })
        .collect();
    // Kept in creation order: r2 before r10.
    let pending = g
        .pending
        .iter()
        .map(|(id, p)| proto::GrantsListResultHavenPendingItem {
            request_id: id.clone(),
            app: p.app.clone(),
            name: p.name.clone(),
            ask: p.ask.to_proto(),
        })
        .collect();
    proto::GrantsListResultHaven { apps, pending }.to_json()
}

/// Classes and whether this app may use them. Concrete models come from Slyyd.
fn models_list(s: &Session, st: &Shared) -> Value {
    let g = st.lock().unwrap();
    proto::ModelsListResult {
        classes: CLASSES
            .iter()
            .map(|c| proto::ModelsListResultClassesItem {
                class: ModelClass::parse(c),
                granted: g.grants.allows_class(&s.app, c),
            })
            .collect(),
        // Paired, or the developer override set.
        slyyd_configured: g.endpoint().is_some(),
    }
    .to_json()
}

#[cfg(test)]
mod tests {
    use super::display_name;

    #[test]
    fn app_name_drops_control_and_format_chars() {
        // U+202E (right-to-left override) and U+200B (zero width) could fake a name.
        assert_eq!(display_name(Some("Ma\u{202E}il\u{200B}r\n")), "Mailr");
        assert_eq!(display_name(Some("\u{2066}\u{2069}")), "unknown app");
        assert_eq!(display_name(None), "unknown app");
        assert_eq!(display_name(Some(&"x".repeat(100))).len(), 64);
    }
}
