//! Haven's authenticated RACP link to Slyyd (hub ADR 0005, spec 001).
//!
//! One I/O thread owns the WebSocket: it connects (TLS, SPKI pin check before
//! any token is sent, upgrade with the `pdt1.` bearer), initializes, pings
//! every 25 s, reconnects with capped, jittered backoff, and is the only thread
//! that reads or writes the socket. App threads queue RACP messages and wake it
//! through a pipe; replies and `chat/delta` notifications go back to the app
//! connection that started the stream, written after the link lock is
//! released.

use crate::audit::Audit;
use crate::keystore;
use crate::net::{self, Conn};
use crate::runs::{Run, Step};
use crate::state::{Paired, Shared, Writer};
use crate::tls::IsPaired;
use haven_core::assist;
use haven_core::crypto::hex;
use haven_core::json::{self, Value};
use haven_core::link::{self as hl, Endpoint, PinCheck};
use haven_core::proto::{self, error_code as code, LinkStatusState as LS};
use haven_core::racp::{self, method as rm};
use haven_core::rpc::{self, RpcError};
use haven_core::ws::{self, Msg};
use std::cell::Cell;
use std::io::{self, BufWriter, Read, Write};
use std::net::IpAddr;
use std::os::unix::io::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// Bounds a single blocking read (a TLS record cut in half) and every
/// synchronous call (`connection/initialize`, `connection/pair`).
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(25);
const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
/// Largest RACP message Haven accepts from Slyyd.
const MAX_MESSAGE: usize = 4 * 1024 * 1024;
/// Used until `connection/initialize` reports `limits.maxFrameBytes`.
const DEFAULT_MAX_FRAME: usize = 1024 * 1024;

pub(crate) type WeakWriter = Weak<Mutex<BufWriter<UnixStream>>>;

/// Waits between attempts to connect: 1 s, doubled up to 30 s. Half of each
/// wait is random, so that Havens which lost their Slyyd together (an edge
/// router restart) do not come back together.
struct Backoff(Duration);

impl Default for Backoff {
    fn default() -> Backoff {
        Backoff(MIN_BACKOFF)
    }
}

impl Backoff {
    /// The wait after a link that was up for `up` (zero: it never was). One
    /// that was up for longer than the wait to come starts over; one that
    /// breaks sooner does not, or a failing Slyyd would get no rest.
    fn after(&mut self, up: Duration, random: u32) -> Duration {
        if up > self.0 {
            self.0 = MIN_BACKOFF;
        }
        let half = self.0 / 2;
        self.0 = (self.0 * 2).min(MAX_BACKOFF);
        half + half.mul_f64(f64::from(random) / f64::from(u32::MAX))
    }
}

/// Why a connection ended or could not start.
pub enum Fail {
    /// The server key matches neither recorded pin.
    Pin,
    /// The upgrade got this HTTP status (401: token refused).
    Refused(u16),
    /// The server closed the WebSocket with this code.
    Closed(Option<u16>),
    Io(String),
    Remote(racp::RemoteError),
    /// Pairing changed; reconnect at once.
    Changed,
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        Fail::Io(e.to_string())
    }
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fail::Pin => write!(f, "server key matches neither SPKI pin"),
            Fail::Refused(s) => write!(f, "upgrade refused with HTTP {s}"),
            Fail::Closed(c) => write!(f, "closed by Slyyd (code {})", c.unwrap_or(0)),
            Fail::Io(m) => f.write_str(m),
            Fail::Remote(e) => write!(f, "{}: {}", e.code, e.message),
            Fail::Changed => f.write_str("pairing changed"),
        }
    }
}

/// One RACP-WS connection. Only the thread that opened it uses it.
pub struct Ws {
    conn: Conn,
    dec: ws::Decoder,
    rng: std::fs::File,
}

impl Ws {
    /// TCP + TLS, pin check, then the upgrade. The token is sent only after
    /// the server key passed the pin check.
    pub fn open(ep: &Endpoint, token: &str, p: &Paired) -> Result<Ws, Fail> {
        let other_key = Cell::new(false);
        let is_paired = |spki: &[u8]| {
            let pins = hl::check_pins(spki, p.spki.as_ref(), p.spki_next.as_ref());
            other_key.set(pins != PinCheck::Match);
            !other_key.get()
        };
        // Public authorities vouch for names. For an IP address the pin takes
        // their place; without a pin the system decides, as for a name.
        let by_key = p.spki.is_some() && ep.url.host.parse::<IpAddr>().is_ok();
        let by_key = by_key.then_some(&is_paired as IsPaired);
        let conn = net::connect(&ep.url.host, ep.url.port, ep.tls, CALL_TIMEOUT, by_key);
        if other_key.get() {
            return Err(Fail::Pin);
        }
        let mut conn = conn?;
        // The certificate (host, dates, trust) was checked in the handshake;
        // the pin comes on top of it. At an IP address it was checked there
        // too; once more here, so that no way past the handshake skips it.
        // Plain ws:// exists only for loopback.
        match &conn {
            Conn::Tls(t) if p.spki.is_some() && !is_paired(&t.peer_spki()?) => {
                return Err(Fail::Pin);
            }
            _ => {}
        }
        let mut rng = std::fs::File::open("/dev/urandom")?;
        let mut nonce = [0u8; 16];
        rng.read_exact(&mut nonce)?;
        let key = ws::client_key(&nonce);
        ws::write_upgrade(&mut conn, &ep.url, &key, hl::SUBPROTOCOL, token)?;
        let head = net::read_head(&mut conn)?;
        match ws::check_upgrade(&head, &key, hl::SUBPROTOCOL) {
            Ok(()) => Ok(Ws {
                conn,
                dec: ws::Decoder::new(MAX_MESSAGE),
                rng,
            }),
            Err(ws::UpgradeError::Status(s)) => Err(Fail::Refused(s)),
            Err(ws::UpgradeError::Bad(m)) => Err(Fail::Io(m.into())),
        }
    }

    fn send(&mut self, op: u8, payload: &[u8]) -> io::Result<()> {
        let mut mask = [0u8; 4];
        self.rng.read_exact(&mut mask)?;
        self.conn.write_all(&ws::encode(op, payload, mask))
    }

    pub fn text(&mut self, s: &str) -> io::Result<()> {
        self.send(ws::OP_TEXT, s.as_bytes())
    }

    pub fn close(&mut self, code: u16, reason: &str) {
        let _ = self.send(ws::OP_CLOSE, &ws::close_payload(code, reason));
    }

    /// One socket read into the decoder; `Ok(false)` if nothing arrived.
    fn fill(&mut self) -> Result<bool, Fail> {
        let mut buf = [0u8; 16 * 1024];
        match self.conn.read(&mut buf) {
            Ok(0) => Err(Fail::Io("Slyyd closed the connection".into())),
            Ok(n) => {
                self.dec.push(&buf[..n]);
                Ok(true)
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(false)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Next whole text message already received. Pings are answered and a
    /// close is echoed here.
    fn take(&mut self) -> Result<Option<String>, Fail> {
        loop {
            match self.dec.next_msg() {
                Ok(None) => return Ok(None),
                Ok(Some(Msg::Text(t))) => return Ok(Some(t)),
                Ok(Some(Msg::Ping(p))) => self.send(ws::OP_PONG, &p)?,
                Ok(Some(Msg::Pong)) => {}
                Ok(Some(Msg::Close(c, _))) => {
                    self.close(ws::CLOSE_NORMAL, "");
                    return Err(Fail::Closed(c));
                }
                Err(e) => {
                    self.close(e.close, e.msg);
                    return Err(Fail::Io(e.msg.into()));
                }
            }
        }
    }

    /// A request answered before anything else happens on this connection.
    fn call(&mut self, id: u64, method: &str, params: Value) -> Result<Value, Fail> {
        self.text(&rpc::request(id as i64, method, params))?;
        let deadline = Instant::now() + CALL_TIMEOUT;
        loop {
            while let Some(t) = self.take()? {
                let Ok(v) = json::parse(&t) else { continue };
                if v.get("id").and_then(Value::as_f64) != Some(id as f64) {
                    continue;
                }
                if let Some(e) = v.get("error") {
                    return Err(Fail::Remote(hl::remote_error(e)));
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
            if Instant::now() > deadline {
                return Err(Fail::Io(format!("{method}: no answer from Slyyd")));
            }
            self.fill()?;
        }
    }

    /// `connection/initialize`, then `notifications/initialized`.
    fn initialize(&mut self) -> Result<Value, Fail> {
        let params = Value::obj([
            ("protocolVersion", Value::str(hl::RACP_VERSION)),
            (
                "client",
                Value::obj([
                    ("name", Value::str("slyy-haven")),
                    ("version", Value::str(env!("CARGO_PKG_VERSION"))),
                ]),
            ),
            ("bindings", Value::Arr(vec![Value::str("RACP-WS")])),
            (
                "capabilities",
                Value::obj([("toolRelay", Value::Bool(true))]),
            ),
            ("maxReceiveBytes", Value::Num(MAX_MESSAGE as f64)),
        ]);
        let r = self.call(0, rm::CONNECTION_INITIALIZE, params)?;
        let note = racp::notification::NOTIFICATIONS_INITIALIZED;
        self.text(&rpc::notification(note, Value::Obj(Vec::new())))?;
        Ok(r)
    }
}

pub(crate) fn unavailable(msg: impl Into<String>) -> RpcError {
    configured(RpcError::new(code::SLYYD_UNAVAILABLE, msg), true)
}

pub fn configured(e: RpcError, configured: bool) -> RpcError {
    let d = proto::ErrorData {
        required: None,
        hint: None,
        retry_after: None,
        configured: Some(configured),
    };
    e.with_data(d.to_json())
}

pub(crate) fn answer_error(e: proto::Error) -> RpcError {
    let r = RpcError::new(e.code, e.message);
    match e.data {
        Some(d) => r.with_data(d.to_json()),
        None => r,
    }
}

/// Exchange a pairing code for a device token on a throwaway connection
/// (pins checked first). Returns what to store: pairing (state) and token
/// (keystore). The pairing connection is always closed.
pub fn pair(c: &hl::PairingCode, salt: &str) -> Result<(Paired, String), RpcError> {
    let rejected = |m: String| RpcError::new(code::PAIRING_REJECTED, m);
    let ep = Endpoint::parse(&c.url).ok_or_else(|| rejected("bad pairing URL".into()))?;
    let mut p = Paired {
        url: c.url.clone(),
        spki: c.spki,
        spki_next: c.spki_next,
        device_id: String::new(),
    };
    let fail = |f: Fail| match f {
        Fail::Pin => rejected("Slyyd's key matches neither pin in the pairing code".into()),
        Fail::Refused(s) => rejected(format!("Slyyd refused the pairing code (HTTP {s})")),
        Fail::Remote(e) => rejected(format!("{}: {}", e.code, e.message)),
        f => unavailable(format!("cannot reach Slyyd: {f}")),
    };
    let mut ws = Ws::open(&ep, &c.token, &p).map_err(fail)?;
    let r = ws.initialize().and_then(|_| {
        let params = Value::obj([
            ("context", hl::context(&format!("{salt}-pair"))),
            ("deviceLabel", Value::str("Slyy Haven")),
        ]);
        ws.call(1, rm::CONNECTION_PAIR, params)
    });
    ws.close(ws::CLOSE_NORMAL, "paired");
    // PairResult { deviceId, deviceToken, roles }: controller (or owner,
    // which includes it) is what completion/* needs.
    let r = r.map_err(fail)?;
    let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (id, token) = (s("deviceId"), s("deviceToken"));
    let roles = r.get("roles").and_then(Value::as_arr).unwrap_or(&[]);
    let controller = roles
        .iter()
        .any(|x| matches!(x.as_str(), Some("controller" | "owner")));
    if id.is_empty() || !token.starts_with(hl::DEVICE_PREFIX) || !controller {
        return Err(rejected(
            "Slyyd did not grant a controller device token".into(),
        ));
    }
    p.device_id = id;
    Ok((p, token))
}

/// Endings that stop retrying until Haven is paired again: a key that
/// matches neither pin (never fall back to WebPKI alone), and a revoked or
/// refused device token (close 4401, HTTP 401 on the upgrade).
fn final_state(f: &Fail) -> Option<LS> {
    match f {
        Fail::Pin => Some(LS::RepairNeeded),
        Fail::Refused(401) | Fail::Closed(Some(hl::CLOSE_REVOKED)) => Some(LS::Revoked),
        _ => None,
    }
}

pub(crate) enum Kind {
    /// `completion/stream` for the app stream `hid`, answering request `id`.
    Start(String, Value),
    /// `completion/cancel`; answer the app if it asked.
    Cancel(Option<(WeakWriter, Value)>),
    /// A step of the app run with this key (runs.rs).
    Run(u64, Step),
    /// `turn/cancel`; answer the app if it asked.
    CancelRun(Option<(WeakWriter, Value)>),
    Ping,
}

struct Stream {
    /// Haven's stream id, given to the app.
    hid: String,
    /// Slyyd's stream id, once `completion/stream` answered.
    racp: Option<String>,
    conn: u64,
    w: WeakWriter,
    /// Cancel as soon as Slyyd names the stream.
    cancel: bool,
}

pub(crate) struct Inner {
    pub state: LS,
    racp: Option<String>,
    pub max_frame: usize,
    /// This Slyyd serves sessions with relayed tools.
    pub serves_runs: bool,
    /// Bumped by pair/unpair: the I/O thread reconnects.
    gen: u64,
    /// An app asked for something while the link was down: try again soon.
    pub wanted: bool,
    /// When the link last came up; taken when it goes down.
    up: Option<Instant>,
    pub queue: Vec<String>,
    pub next_id: u64,
    pending: Vec<(u64, Instant, Kind)>,
    streams: Vec<Stream>,
    next_stream: u64,
    pub runs: Vec<Run>,
    pub audit: Arc<Audit>,
}

pub struct Link {
    pub(crate) st: Shared,
    pub(crate) inner: Mutex<Inner>,
    /// Self-pipe: [read, write]. A byte wakes the I/O thread.
    wake: [RawFd; 2],
    /// Initialized apps, for `link/changed`, and the status they know.
    peers: Mutex<Vec<WeakWriter>>,
    told: Mutex<String>,
    /// Random per process; request ids and idempotency keys are salt + counter.
    pub salt: String,
}

pub(crate) type Out = Vec<(Writer, String)>;

pub(crate) fn deliver(out: Out) {
    for (w, msg) in out {
        // The app may be gone; its streams are cancelled when its thread ends.
        let _ = rpc::write_message(&mut *w.lock().unwrap(), &msg);
    }
}

/// Answer `assist/cancel`. The run's end comes as its own event.
fn cancelled(
    reply: Option<(WeakWriter, Value)>,
    res: Result<(), racp::RemoteError>,
    out: &mut Out,
) {
    let Some((w, id)) = reply else { return };
    if let Some(w) = w.upgrade() {
        let msg = match res {
            Ok(()) => rpc::result(id, Value::Obj(Vec::new())),
            Err(e) => rpc::error(id, answer_error(assist::run_error(&e))),
        };
        out.push((w, msg));
    }
}

impl Inner {
    /// Queue a request; `params.context` gets a key unique to this request.
    pub fn enqueue(
        &mut self,
        salt: &str,
        method: &str,
        mut params: Vec<(String, Value)>,
        deadline: Instant,
        k: Kind,
    ) {
        self.next_id += 1;
        let id = self.next_id;
        let ctx = hl::context(&format!("{salt}-{id}"));
        params.insert(0, ("context".into(), ctx));
        self.queue
            .push(rpc::request(id as i64, method, Value::Obj(params)));
        self.pending.push((id, deadline, k));
    }

    fn cancel(&mut self, salt: &str, sid: &str, reply: Option<(WeakWriter, Value)>) {
        let params = vec![("streamId".into(), Value::str(sid))];
        let deadline = Instant::now() + CALL_TIMEOUT;
        self.enqueue(
            salt,
            rm::COMPLETION_CANCEL,
            params,
            deadline,
            Kind::Cancel(reply),
        );
    }

    fn stream(&self, hid: &str) -> Option<usize> {
        self.streams.iter().position(|s| s.hid == hid)
    }

    /// `completion/stream` answered: tell the app its stream id.
    fn started(
        &mut self,
        salt: &str,
        hid: &str,
        id: Value,
        res: Result<&Value, racp::RemoteError>,
        out: &mut Out,
    ) {
        let Some(i) = self.stream(hid) else { return };
        let w = self.streams[i].w.upgrade();
        let sid = res.map(|r| {
            r.get("streamId")
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        let reply = match sid {
            Ok(Some(sid)) => {
                self.streams[i].racp = Some(sid.clone());
                if self.streams[i].cancel {
                    self.cancel(salt, &sid, None);
                    if w.is_none() {
                        self.streams.remove(i);
                    }
                }
                rpc::result(
                    id,
                    proto::ChatStreamResult {
                        stream_id: hid.to_string(),
                    }
                    .to_json(),
                )
            }
            Ok(None) => {
                self.streams.remove(i);
                let e = RpcError::new(code::PROVIDER_ERROR, "Slyyd sent no streamId");
                rpc::error(id, e)
            }
            Err(e) => {
                self.streams.remove(i);
                rpc::error(id, answer_error(hl::haven_error(&e)))
            }
        };
        if let Some(w) = w {
            out.push((w, reply));
        }
    }

    fn delta(&mut self, p: &Value, out: &mut Out) {
        let sid = p.get("streamId").and_then(Value::as_str);
        let Some(i) = self
            .streams
            .iter()
            .position(|s| s.racp.is_some() && s.racp.as_deref() == sid)
        else {
            return;
        };
        let (hid, w) = (self.streams[i].hid.clone(), self.streams[i].w.upgrade());
        if p.get("finish").is_some() {
            self.streams.remove(i);
        }
        if let Some(w) = w {
            let note = rpc::notification(proto::notification::CHAT_DELTA, hl::chat_delta(&hid, p));
            out.push((w, note));
        }
    }
}

impl Link {
    pub fn new(st: Shared) -> io::Result<Arc<Link>> {
        let mut fds = [0 as libc::c_int; 2];
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        for fd in fds {
            unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) };
        }
        let mut salt = [0u8; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut salt)?;
        let audit = st.lock().unwrap().audit.clone();
        let link = Link {
            st,
            inner: Mutex::new(Inner {
                state: LS::Unpaired,
                racp: None,
                max_frame: DEFAULT_MAX_FRAME,
                gen: 0,
                wanted: false,
                up: None,
                queue: Vec::new(),
                next_id: 0,
                pending: Vec::new(),
                streams: Vec::new(),
                next_stream: 0,
                serves_runs: false,
                runs: Vec::new(),
                audit,
            }),
            wake: fds,
            peers: Mutex::default(),
            told: Mutex::default(),
            salt: hex(&salt),
        };
        // The state at the start is not a change.
        let now = link.status().to_json().to_json();
        *link.told.lock().unwrap() = now;
        Ok(Arc::new(link))
    }

    pub fn spawn(self: &Arc<Self>) -> io::Result<()> {
        let l = self.clone();
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(move || l.run())
            .map(|_| ())
    }

    pub(crate) fn wake(&self) {
        unsafe { libc::write(self.wake[1], [1u8].as_ptr().cast(), 1) };
    }

    /// Pairing changed: drop the current connection and start over.
    pub fn kick(&self) {
        self.inner.lock().unwrap().gen += 1;
        self.wake();
    }

    /// `link/status`: never contains the token.
    pub fn status(&self) -> proto::LinkStatus {
        let (state, racp) = {
            let g = self.inner.lock().unwrap();
            (g.state.clone(), g.racp.clone())
        };
        let p = self.st.lock().unwrap().paired.clone();
        match p {
            None => proto::LinkStatus {
                state: LS::Unpaired,
                url: None,
                device_id: None,
                spki_pinned: None,
                racp: None,
            },
            Some(p) => proto::LinkStatus {
                state: if state == LS::Unpaired {
                    LS::Paired
                } else {
                    state
                },
                url: Some(p.url),
                device_id: Some(p.device_id),
                spki_pinned: Some(p.spki.is_some()),
                racp,
            },
        }
    }

    /// Start a `completion/stream` for an app. `Ok` means the reply is
    /// deferred: the I/O thread answers request `id` on `w`.
    pub fn start(
        &self,
        conn: u64,
        w: &Writer,
        id: Value,
        app: &str,
        p: proto::ChatStreamParams,
        class: &str,
    ) -> Result<(), RpcError> {
        let mut g = self.inner.lock().unwrap();
        if g.state != LS::Connected {
            return Err(self.not_now(g));
        }
        let params = hl::completion_stream(p, class, app);
        g.next_stream += 1;
        let hid = format!("s{}", g.next_stream);
        let deadline = Instant::now() + CALL_TIMEOUT;
        g.enqueue(
            &self.salt,
            rm::COMPLETION_STREAM,
            params,
            deadline,
            Kind::Start(hid.clone(), id),
        );
        // Bigger than Slyyd takes: refuse here instead of losing the link.
        let size = g.queue.last().map_or(0, String::len);
        if size > g.max_frame {
            g.queue.pop();
            g.pending.pop();
            let max = g.max_frame;
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!("request too large for Slyyd ({size} > {max} bytes)"),
            ));
        }
        g.streams.push(Stream {
            hid,
            racp: None,
            conn,
            w: Arc::downgrade(w),
            cancel: false,
        });
        drop(g);
        self.wake();
        Ok(())
    }

    /// `chat/cancel`: `Some(result)` to answer now, `None` when the I/O
    /// thread answers after Slyyd did.
    pub fn cancel(&self, conn: u64, w: &Writer, id: Option<Value>, hid: &str) -> Option<Value> {
        let done = |b| Some(Value::obj([("cancelled", Value::Bool(b))]));
        let mut g = self.inner.lock().unwrap();
        let Some(i) = g.stream(hid).filter(|i| g.streams[*i].conn == conn) else {
            return done(false);
        };
        let Some(sid) = g.streams[i].racp.clone() else {
            g.streams[i].cancel = true;
            return done(true);
        };
        g.cancel(&self.salt, &sid, id.map(|id| (Arc::downgrade(w), id)));
        drop(g);
        self.wake();
        None
    }

    /// An app connection closed: cancel its open streams and runs.
    pub fn app_gone(&self, conn: u64) {
        self.runs_gone(conn);
        let mut g = self.inner.lock().unwrap();
        let mut sids = Vec::new();
        g.streams.retain_mut(|s| {
            if s.conn != conn {
                return true;
            }
            s.cancel = true;
            match s.racp.take() {
                Some(sid) => {
                    sids.push(sid);
                    false
                }
                None => true, // cancelled once Slyyd names it
            }
        });
        if sids.is_empty() {
            return;
        }
        if g.state == LS::Connected {
            for sid in sids {
                g.cancel(&self.salt, &sid, None);
            }
        }
        drop(g);
        self.wake();
    }

    /// The link is down, which an app that needs it shortens.
    pub(crate) fn not_now(&self, mut g: MutexGuard<'_, Inner>) -> RpcError {
        g.wanted = true;
        let state = g.state.as_str().to_string();
        drop(g);
        self.wake();
        unavailable(format!("Slyyd link is {state}"))
    }

    fn set_state(&self, s: LS) {
        self.inner.lock().unwrap().state = s;
        self.announce();
    }

    /// An app initialized: from now on it gets `link/changed`.
    pub fn add_peer(&self, w: &Writer) {
        let w = Arc::downgrade(w);
        let mut peers = self.peers.lock().unwrap();
        peers.retain(|p| p.strong_count() > 0 && !p.ptr_eq(&w));
        peers.push(w);
    }

    /// Send `link/changed` to every initialized app if `link/status` now
    /// says something new. Only the I/O thread calls this.
    fn announce(&self) {
        let now = self.status().to_json();
        let text = now.to_json();
        {
            let mut told = self.told.lock().unwrap();
            if *told == text {
                return;
            }
            *told = text;
        }
        let note = rpc::notification(proto::notification::LINK_CHANGED, now);
        let peers = self.peers.lock().unwrap().clone();
        for p in peers {
            let sent = p
                .upgrade()
                .is_some_and(|w| rpc::write_message(&mut *w.lock().unwrap(), &note).is_ok());
            // Closed, or does not read: it must not hold the link up again.
            if !sent {
                self.peers.lock().unwrap().retain(|q| !q.ptr_eq(&p));
            }
        }
    }

    /// Wait for a wake byte or the socket, at most `timeout`. True if the
    /// socket is readable.
    fn wait(&self, sock: Option<RawFd>, timeout: Option<Duration>) -> bool {
        let mut fds = [
            libc::pollfd {
                fd: self.wake[0],
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: sock.unwrap_or(-1),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let ms = timeout.map_or(-1, |t| t.as_millis().min(i32::MAX as u128) as i32);
        let n = if sock.is_some() { 2 } else { 1 };
        unsafe { libc::poll(fds.as_mut_ptr(), n, ms) };
        if fds[0].revents != 0 {
            let mut b = [0u8; 64];
            while unsafe { libc::read(self.wake[0], b.as_mut_ptr().cast(), b.len()) } > 0 {}
        }
        fds[1].revents != 0
    }

    /// Wait before the next attempt. A new pairing ends the wait at once, an
    /// app that needs the link does after a second.
    fn pause(&self, gen: u64, wait: Duration) {
        let start = Instant::now();
        loop {
            let limit = {
                let g = self.inner.lock().unwrap();
                match g.gen == gen {
                    false => return,
                    true if g.wanted => wait.min(MIN_BACKOFF),
                    true => wait,
                }
            };
            let left = limit.saturating_sub(start.elapsed());
            if left.is_zero() {
                return;
            }
            self.wait(None, Some(left));
        }
    }

    fn run(&self) {
        let mut backoff = Backoff::default();
        // The pairing generation at which a revoked token or pin mismatch
        // stopped retrying: only a new pairing starts again.
        let mut blocked = None;
        loop {
            let gen = self.inner.lock().unwrap().gen;
            let paired = self.st.lock().unwrap().paired.clone();
            let Some(p) = paired else {
                self.set_state(LS::Unpaired);
                self.wait(None, None);
                continue;
            };
            if blocked == Some(gen) {
                self.wait(None, None);
                continue;
            }
            self.set_state(LS::Connecting);
            self.inner.lock().unwrap().wanted = false;
            let f = self.session(&p, gen);
            let up = self.inner.lock().unwrap().up.take();
            eprintln!("havend: Slyyd link: {f}");
            match final_state(&f) {
                Some(state) => {
                    self.fail_all(state);
                    blocked = Some(gen);
                }
                None => {
                    self.fail_all(LS::Connecting);
                    if !matches!(f, Fail::Changed) {
                        let mut r = [0; 4];
                        let _ = std::fs::File::open("/dev/urandom")
                            .and_then(|mut f| f.read_exact(&mut r));
                        let up = up.map_or(Duration::ZERO, |t| t.elapsed());
                        self.pause(gen, backoff.after(up, u32::from_ne_bytes(r)));
                    }
                }
            }
        }
    }

    /// Connection lost or closed: fail what was waiting on it (RACP: never
    /// re-send an in-flight request) and end open streams with an error.
    fn fail_all(&self, state: LS) {
        let mut out = Vec::new();
        let gone = || proto::Error {
            code: code::SLYYD_UNAVAILABLE,
            message: "connection to Slyyd lost".into(),
            data: None,
        };
        {
            let mut g = self.inner.lock().unwrap();
            g.state = state;
            g.racp = None;
            g.queue.clear();
            for (_, _, k) in std::mem::take(&mut g.pending) {
                match k {
                    Kind::Start(hid, id) => {
                        if let Some(w) = g.stream(&hid).and_then(|i| g.streams[i].w.upgrade()) {
                            out.push((w, rpc::error(id, answer_error(gone()))));
                        }
                    }
                    Kind::Cancel(Some((w, id))) => {
                        if let Some(w) = w.upgrade() {
                            let r = Value::obj([("cancelled", Value::Bool(false))]);
                            out.push((w, rpc::result(id, r)));
                        }
                    }
                    Kind::CancelRun(Some((w, id))) => {
                        if let Some(w) = w.upgrade() {
                            out.push((w, rpc::result(id, Value::Obj(Vec::new()))));
                        }
                    }
                    _ => {}
                }
            }
            g.fail_runs(&gone, &mut out);
            for s in std::mem::take(&mut g.streams) {
                if let (Some(_), Some(w)) = (s.racp, s.w.upgrade()) {
                    let d = proto::ChatDeltaParams {
                        stream_id: s.hid,
                        text: None,
                        finish: Some(proto::ChatDeltaParamsFinish::Error),
                        error: Some(gone()),
                    };
                    let note = rpc::notification(proto::notification::CHAT_DELTA, d.to_json());
                    out.push((w, note));
                }
            }
        }
        deliver(out);
        self.announce();
    }

    fn session(&self, p: &Paired, gen: u64) -> Fail {
        let token = match keystore::get(keystore::DEVICE_TOKEN) {
            Ok(Some(t)) => t,
            Ok(None) => return Fail::Io("no device token in the keystore; pair again".into()),
            Err(e) => return Fail::Io(format!("keystore: {e}")),
        };
        let Some(ep) = Endpoint::parse(&p.url) else {
            return Fail::Io("bad paired URL".into());
        };
        let mut ws = match Ws::open(&ep, &token, p) {
            Ok(w) => w,
            Err(f) => return f,
        };
        drop(token);
        let init = match ws.initialize() {
            Ok(v) => v,
            Err(f) => return f,
        };
        {
            let mut g = self.inner.lock().unwrap();
            if g.gen != gen {
                ws.close(ws::CLOSE_NORMAL, "pairing changed");
                return Fail::Changed;
            }
            g.state = LS::Connected;
            g.up = Some(Instant::now());
            g.serves_runs = assist::served(&init);
            g.racp = init
                .get("protocolVersion")
                .and_then(Value::as_str)
                .map(|v| format!("racp.v{v}"));
            g.max_frame = init
                .get("limits")
                .and_then(|l| l.get("maxFrameBytes"))
                .and_then(Value::as_f64)
                .map_or(DEFAULT_MAX_FRAME, |n| n as usize);
        }
        self.announce();
        eprintln!("havend: connected to Slyyd at {}", ep.url.host_header());
        let fd = ws.conn.socket().as_raw_fd();
        let mut next_ping = Instant::now() + PING_EVERY;
        loop {
            let now = Instant::now();
            let mut out = Vec::new();
            let (queue, timeout) = {
                let mut g = self.inner.lock().unwrap();
                if g.gen != gen {
                    drop(g);
                    ws.close(ws::CLOSE_NORMAL, "pairing changed");
                    return Fail::Changed;
                }
                // A ping's deadline is the next ping: one still pending now
                // was never answered.
                if now >= next_ping {
                    if g.pending.iter().any(|(_, _, k)| matches!(k, Kind::Ping)) {
                        return Fail::Io("Slyyd did not answer connection/ping".into());
                    }
                    let salt = &self.salt;
                    g.enqueue(
                        salt,
                        rm::CONNECTION_PING,
                        Vec::new(),
                        now + PING_EVERY,
                        Kind::Ping,
                    );
                    next_ping = now + PING_EVERY;
                }
                let mut i = 0;
                while i < g.pending.len() {
                    if g.pending[i].1 > now {
                        i += 1;
                        continue;
                    }
                    let (_, _, k) = g.pending.remove(i);
                    let e = racp::RemoteError {
                        code: racp::error_code::AGENT_UNAVAILABLE.into(),
                        message: "no answer".into(),
                        retriable: true,
                        trace_id: String::new(),
                        details: None,
                    };
                    match k {
                        Kind::Start(hid, id) => g.started(&self.salt, &hid, id, Err(e), &mut out),
                        Kind::Run(key, step) => {
                            g.run_unanswered(&self.salt, key, step, e, &mut out)
                        }
                        Kind::CancelRun(reply) => cancelled(reply, Err(e), &mut out),
                        Kind::Cancel(Some((w, id))) => {
                            if let Some(w) = w.upgrade() {
                                let r = Value::obj([("cancelled", Value::Bool(false))]);
                                out.push((w, rpc::result(id, r)));
                            }
                        }
                        _ => {}
                    }
                }
                let first = g.pending.iter().map(|p| p.1).min().unwrap_or(next_ping);
                let timeout = first.min(next_ping).saturating_duration_since(now);
                (std::mem::take(&mut g.queue), timeout)
            };
            deliver(out);
            for m in queue {
                if let Err(e) = ws.text(&m) {
                    return e.into();
                }
            }
            // TLS may hold decrypted bytes poll() cannot see.
            let readable = ws.conn.pending() > 0 || self.wait(Some(fd), Some(timeout));
            if !readable {
                continue;
            }
            if let Err(f) = ws.fill() {
                return f;
            }
            loop {
                match ws.take() {
                    Ok(Some(t)) => self.on_message(&t),
                    Ok(None) => break,
                    Err(f) => return f,
                }
            }
        }
    }

    fn on_message(&self, text: &str) {
        let Ok(v) = json::parse(text) else { return };
        let mut out = Vec::new();
        let null = Value::Null;
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(m) = v.get("method").and_then(Value::as_str) {
                if let Some(id) = v.get("id") {
                    if m == racp::server_request::TOOL_EXECUTE {
                        g.tool_execute(id.clone(), v.get("params").unwrap_or(&null), &mut out);
                        drop(g);
                        return deliver(out);
                    }
                    // Any other server request (approval/request, ...).
                    let data = racp::RemoteError {
                        code: racp::error_code::METHOD_NOT_FOUND.into(),
                        message: format!("Haven does not handle {m}"),
                        retriable: false,
                        trace_id: String::new(),
                        details: None,
                    };
                    let e = RpcError::new(code::METHOD_NOT_FOUND, "method not found");
                    g.queue
                        .push(rpc::error(id.clone(), e.with_data(data.to_json())));
                } else if m == racp::notification::COMPLETION_DELTA {
                    if let Some(p) = v.get("params") {
                        g.delta(p, &mut out);
                    }
                } else if m == racp::notification::SESSION_EVENT {
                    g.run_event(&self.salt, v.get("params").unwrap_or(&null), &mut out);
                }
            } else if let Some(id) = v.get("id").and_then(Value::as_f64) {
                let Some(i) = g.pending.iter().position(|p| p.0 as f64 == id) else {
                    return;
                };
                let (_, _, k) = g.pending.remove(i);
                let res = match v.get("error") {
                    Some(e) => Err(hl::remote_error(e)),
                    None => Ok(v.get("result").unwrap_or(&null)),
                };
                match k {
                    Kind::Ping => {}
                    Kind::Start(hid, id) => g.started(&self.salt, &hid, id, res, &mut out),
                    Kind::Cancel(Some((w, id))) => {
                        if let Some(w) = w.upgrade() {
                            let msg = match res {
                                Ok(r) => {
                                    let b = r.get("cancelled").and_then(Value::as_bool);
                                    rpc::result(
                                        id,
                                        Value::obj([("cancelled", Value::Bool(b == Some(true)))]),
                                    )
                                }
                                Err(e) => rpc::error(id, answer_error(hl::haven_error(&e))),
                            };
                            out.push((w, msg));
                        }
                    }
                    Kind::Cancel(None) => {}
                    Kind::Run(key, step) => g.run_step(&self.salt, key, step, res, &mut out),
                    Kind::CancelRun(reply) => cancelled(reply, res.map(|_| ()), &mut out),
                }
            }
        }
        // Anything queued here (a cancel after start) is sent on the I/O
        // thread's next turn, right after this.
        deliver(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;

    #[test]
    fn revoked_and_pin_mismatch_stop_retrying() {
        assert_eq!(final_state(&Fail::Pin), Some(LS::RepairNeeded));
        assert_eq!(final_state(&Fail::Closed(Some(4401))), Some(LS::Revoked));
        assert_eq!(final_state(&Fail::Refused(401)), Some(LS::Revoked));
        assert_eq!(final_state(&Fail::Closed(Some(1001))), None);
        assert_eq!(final_state(&Fail::Refused(503)), None);
        assert_eq!(final_state(&Fail::Io("reset".into())), None);
    }

    #[test]
    fn waits_double_up_to_a_limit_and_half_of_each_is_random() {
        let s = Duration::from_secs;
        let none = Duration::ZERO;
        let (mut low, mut high) = (Backoff::default(), Backoff::default());
        for full in [1, 2, 4, 8, 16, 30, 30] {
            assert_eq!(low.after(none, 0), s(full) / 2);
            let most = high.after(none, u32::MAX);
            assert!(most <= s(full) && most > s(full) - Duration::from_millis(1));
        }
        // Up for less than the last wait: a server that comes and goes.
        assert_eq!(low.after(s(29), 0), s(15));
        // Up for longer: start over.
        assert_eq!(low.after(s(31), 0), s(1) / 2);
        assert_eq!(low.after(none, 0), s(1));
    }

    #[test]
    fn an_app_that_does_not_read_holds_the_link_up_once() {
        let dir = std::env::temp_dir().join(format!("haven-link-deaf-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let st = Arc::new(Mutex::new(State::load(dir.clone()).unwrap()));
        let p = Paired {
            url: "wss://dart.example.com/v1/racp/ws".into(),
            spki: None,
            spki_next: None,
            device_id: "d1".into(),
        };
        st.lock().unwrap().set_paired(Some(p)).unwrap();
        let link = Link::new(st).unwrap();
        let (near, _far) = UnixStream::pair().unwrap();
        let limit = Duration::from_millis(300);
        near.set_write_timeout(Some(limit)).unwrap();
        let w: Writer = Arc::new(Mutex::new(BufWriter::new(near)));
        link.add_peer(&w);
        link.add_peer(&w);
        assert_eq!(link.peers.lock().unwrap().len(), 1, "told once");
        let mut slow = 0;
        for i in 0..5000 {
            let t = Instant::now();
            link.set_state(if i % 2 == 0 {
                LS::Connecting
            } else {
                LS::Connected
            });
            slow += u32::from(t.elapsed() > limit / 2);
        }
        assert_eq!(slow, 1);
        assert!(link.peers.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
