//! The authenticated RACP link to the paired DART (hub ADR 0005), `chat/*`
//! over it, and pairing. Everything runs on the one thread: `link_tick` for
//! what is due by time, `link_ready` and `chore_ready` for what arrived.

use crate::code::Code;
use crate::conn::{self, Conn, Fail, Trust, MAX_MESSAGE};
use crate::json;
use crate::keychain::{self, Job};
use crate::os;
use crate::prelude::*;
use crate::runs::{Run, Step};
use crate::server::{code, not_written, Answer, Error, Haven};
use crate::state::Paired;
use crate::sys::{self, Fd, Io};
use core::ops::ControlFlow::{self, Break, Continue};

/// For every request to the DART.
pub const CALL_MS: u64 = 15_000;
const PING_MS: u64 = 25_000;
const MIN_WAIT_MS: u64 = 1000;
const MAX_WAIT_MS: u64 = 30_000;
/// Until the DART names its limit.
const MAX_FRAME: usize = 1 << 20;
/// The device token was revoked (RACP close code).
const REVOKED: u16 = 4401;

/// Who waits for an answer: connection and request id.
pub type Asker = Option<(u64, Text)>;

/// What an open request to the DART was for.
pub enum Kind {
    /// `completion/stream` for this stream; answers the request `id`.
    Start(i64, Text),
    /// `completion/cancel` or `turn/cancel`.
    Cancel(Asker),
    CancelRun(Asker),
    Run(i64, Step),
    Ping,
}

struct Stream {
    id: i64,
    /// The DART's name for it, once it answered.
    remote: Option<Text>,
    conn: u64,
    /// Cancel it as soon as it has a name.
    cancel: bool,
}

enum Stage {
    /// Waiting for `retry_at`, a pairing or a user.
    Down,
    /// Reading the device token.
    Token(Fd, Vec<u8>),
    /// Connecting, up to the answered `connection/initialize`.
    Hello(Box<Conn>, u64),
    Up(Box<Conn>),
}

/// Something slow that Haven's window asked for; one at a time.
enum Chore {
    Pair(Box<Conn>, Code, u64),
    /// Keeping the token of a new pairing.
    Store(Fd, Vec<u8>, Paired),
    Forget(Fd, Vec<u8>),
}

pub struct Link {
    stage: Stage,
    pub state: &'static str,
    racp: Text,
    pub max_frame: usize,
    /// The DART runs agents with an app's tools.
    pub serves_runs: bool,
    /// An app asked while the link was down: do not wait long.
    wanted: bool,
    /// Revoked or another key: only a new pairing helps.
    stopped: bool,
    up_at: Option<u64>,
    down_at: u64,
    retry_at: u64,
    wait: u64,
    ping_at: u64,
    next: i64,
    /// Random per process: request ids are salt and counter.
    salt: Text,
    pending: Vec<Box<(i64, u64, Kind)>>,
    streams: Vec<Box<Stream>>,
    pub runs: Vec<Box<Run>>,
    /// The last status the apps were told.
    told: Text,
    chore: Option<(u64, Text, Chore)>,
}

/// What the DART answered.
pub type Said = Result<V, Box<Remote>>;

/// An error the DART sent.
pub struct Remote {
    pub code: Text,
    pub msg: Text,
    pub retriable: bool,
}

impl Remote {
    /// From the error itself or a JSON-RPC error that carries it in `data`.
    /// Lenient: what is missing gets a default.
    pub fn from(e: &V) -> Box<Remote> {
        let e = match e.at("data").at("code") {
            V::Str(_) => e.at("data"),
            _ => e,
        };
        Box::new(Remote {
            code: e.at("code").str().unwrap_or("INTERNAL").own(),
            msg: e.at("message").str().unwrap_or("error").own(),
            retriable: e.at("retriable").is_true(),
        })
    }

    fn silent() -> Box<Remote> {
        Box::new(Remote {
            code: "AGENT_UNAVAILABLE".own(),
            msg: "no answer".own(),
            retriable: true,
        })
    }

    /// As haven.v1 says it; `data.hint` keeps the DART's code.
    pub fn error(&self) -> Error {
        let c = match &*self.code {
            "INVALID_ARGUMENT" | "PAYLOAD_TOO_LARGE" | "IDEMPOTENCY_CONFLICT" => code::PARAMS,
            "UNAUTHORIZED"
            | "FORBIDDEN"
            | "METHOD_NOT_FOUND"
            | "CAPABILITY_UNAVAILABLE"
            | "PROTOCOL_MISMATCH"
            | "AGENT_UNAVAILABLE" => code::UNAVAILABLE,
            "BUDGET_EXCEEDED" => code::BUDGET,
            _ => code::PROVIDER,
        };
        let more = if self.retriable { " (retriable)" } else { "" };
        let hint = cat(&[&self.code, more]);
        let data = match c {
            code::UNAVAILABLE => r#"{"hint":$,"configured":true}"#,
            _ => r#"{"hint":$}"#,
        };
        Error::new(c, &["Slyyd: ", &self.msg]).with(fill(data, &[&hint]))
    }
}

/// The link is down or was lost, `configured` or not.
pub fn unavailable(msg: &[&str], configured: bool) -> Error {
    let yes = json::boolean(configured);
    Error::new(code::UNAVAILABLE, msg).with(fill(r#"{"configured":%}"#, &[yes]))
}

pub fn lost() -> Error {
    Error::new(code::UNAVAILABLE, &["connection to Slyyd lost"])
}

/// `connection/initialize`, the first request on every connection.
fn hello(c: &mut Conn) {
    c.send(&fill(
        r#"{"jsonrpc":"2.0","id":0,"method":"connection/initialize","params":{"protocolVersion":"1.0","client":{"name":"slyy-haven","version":$},"bindings":["RACP-WS"],"capabilities":{"toolRelay":true},"maxReceiveBytes":%}}"#,
        &[env!("CARGO_PKG_VERSION"), &int(MAX_MESSAGE as i64)],
    ));
}

const INITIALIZED: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#;

/// Read a helper's pipe; true once it ended.
fn finished(fd: &Fd, said: &mut Vec<u8>) -> bool {
    let mut b = [0; 512];
    loop {
        match sys::read(fd.0, &mut b) {
            Io::Some(n) => said.extend_from_slice(&b[..n]),
            Io::Wait => return false,
            Io::End => return true,
        }
    }
}

impl Link {
    pub fn new() -> Link {
        let mut salt = [0; 8];
        os::random(&mut salt);
        Link {
            stage: Stage::Down,
            state: "unpaired",
            racp: Text::new(),
            max_frame: MAX_FRAME,
            serves_runs: false,
            wanted: false,
            stopped: false,
            up_at: None,
            down_at: 0,
            retry_at: 0,
            wait: MIN_WAIT_MS,
            ping_at: 0,
            next: 0,
            salt: crate::code::hex(&salt),
            pending: Vec::new(),
            streams: Vec::new(),
            runs: Vec::new(),
            told: Text::new(),
            chore: None,
        }
    }

    pub fn is_up(&self) -> bool {
        matches!(self.stage, Stage::Up(_))
    }

    pub fn number(&mut self) -> i64 {
        self.next += 1;
        self.next
    }

    /// Send a message on the link, if it is up.
    pub fn send(&mut self, msg: &str) {
        if let Stage::Up(c) = &mut self.stage {
            c.send(msg);
        }
    }

    /// Answer a request of the DART's; `id` and `result` are JSON.
    pub fn answer(&mut self, id: &str, result: &str) {
        self.send(&fill(
            r#"{"jsonrpc":"2.0","id":%,"result":%}"#,
            &[id, result],
        ));
    }

    /// The text of a request to the DART. `rest` are the parameters after
    /// `context`, whose key names this one request.
    fn text(&self, id: i64, method: &str, rest: &str) -> Text {
        let key = cat(&[&self.salt, "-", &int(id)]);
        fill(
            r#"{"jsonrpc":"2.0","id":%,"method":$,"params":{"context":{"requestId":$,"idempotencyKey":$}%}}"#,
            &[&int(id), method, &key, &key, rest],
        )
    }

    pub fn request(&mut self, method: &str, rest: &str, kind: Kind) {
        let id = self.number();
        let msg = self.text(id, method, rest);
        let open = (id, sys::now() + CALL_MS, kind);
        self.pending.push(Box::new(open));
        self.send(&msg);
    }

    fn cancel_stream(&mut self, remote: &str, asker: Asker) {
        let rest = fill(r#","streamId":$"#, &[remote]);
        self.request("completion/cancel", &rest, Kind::Cancel(asker));
    }

    /// Descriptors to wait for, link then chore, and the next deadline.
    pub fn wants(&mut self, paired: bool, fds: &mut Vec<libc::pollfd>) -> u64 {
        const NONE: (i32, i16, u64) = (-1, 0, u64::MAX);
        let one = |c: &mut Conn, until: u64| {
            let (fd, events, at) = c.wants();
            (fd, events, at.min(until))
        };
        let link = match &mut self.stage {
            Stage::Down if !paired || self.stopped => NONE,
            Stage::Down => (-1, 0, self.due()),
            Stage::Token(fd, _) => (fd.0, libc::POLLIN, u64::MAX),
            Stage::Hello(c, until) => one(c, *until),
            Stage::Up(c) => {
                let first = self.pending.iter().map(|p| p.1).min();
                one(c, self.ping_at.min(first.unwrap_or(u64::MAX)))
            }
        };
        let chore = match &mut self.chore {
            None => NONE,
            Some((_, _, Chore::Pair(c, _, until))) => one(c, *until),
            Some((_, _, Chore::Store(fd, ..) | Chore::Forget(fd, _))) => {
                (fd.0, libc::POLLIN, u64::MAX)
            }
        };
        let mut next = u64::MAX;
        for (fd, events, at) in [link, chore] {
            next = next.min(at);
            fds.push(libc::pollfd {
                fd,
                events,
                revents: 0,
            });
        }
        next
    }

    /// When to try again. An app that asks shortens the wait to a second.
    fn due(&self) -> u64 {
        match self.wanted {
            true => self.retry_at.min(self.down_at + MIN_WAIT_MS),
            false => self.retry_at,
        }
    }

    /// Half of each wait is random, so that Havens which lost their DARTs
    /// together do not come back together. A link that was up for longer than
    /// the wait to come starts over at one second.
    fn wait_after(&mut self, now: u64) {
        if self.up_at.take().is_some_and(|t| now - t > self.wait) {
            self.wait = MIN_WAIT_MS;
        }
        let mut r = [0; 2];
        os::random(&mut r);
        let half = self.wait / 2;
        self.down_at = now;
        self.retry_at = now + half + half * u64::from(u16::from_ne_bytes(r)) / 0xffff;
        self.wait = (self.wait * 2).min(MAX_WAIT_MS);
    }
}

impl Haven {
    /// `link/status`, also the parameters of `link/changed`.
    pub fn link_status(&self) -> Text {
        let Some(p) = &self.st.paired else {
            return r#"{"state":"unpaired"}"#.own();
        };
        let racp = match self.link.racp.is_empty() {
            true => Text::new(),
            false => fill(r#","racp":$"#, &[&self.link.racp]),
        };
        let pinned = json::boolean(p.pin.is_some());
        fill(
            r#"{"state":$,"url":$,"device_id":$,"spki_pinned":%%}"#,
            &[self.link.state, &p.url, &p.device, pinned, &racp],
        )
    }

    /// Tell every app that said hello, if there is something new.
    fn announce(&mut self) {
        let status = self.link_status();
        if self.link.told == status {
            return;
        }
        let note = r#"{"jsonrpc":"2.0","method":"link/changed","params":%}"#;
        let note = fill(note, &[&status]);
        // The first status is no change.
        let first = self.link.told.is_empty();
        self.link.told = status;
        for a in self.apps.iter_mut().filter(|a| !first && a.name.is_some()) {
            a.tell(&note);
        }
    }

    /// The link is down, which an app that needs it shortens.
    pub fn link_down(&mut self) -> Error {
        self.link.wanted = true;
        unavailable(&["Slyyd link is ", self.link.state], true)
    }

    /// What is due by time.
    pub fn link_tick(&mut self) {
        let now = sys::now();
        let link = &mut self.link;
        match &link.stage {
            Stage::Down if self.st.paired.is_some() && !link.stopped && now >= link.due() => {
                link.wanted = false;
                link.state = "connecting";
                match keychain::start(Job::Read) {
                    Some(fd) => link.stage = Stage::Token(fd, Vec::new()),
                    None => self.link_failed(Fail::Io("no thread")),
                }
            }
            Stage::Hello(c, until) if now >= c.deadline().min(*until) => {
                self.link_failed(Fail::Io("no answer"));
            }
            Stage::Up(_) => self.requests_due(now),
            _ => {}
        }
        let late = match &self.link.chore {
            Some((_, _, Chore::Pair(c, _, until))) => now >= c.deadline().min(*until),
            _ => false,
        };
        if let (true, Some((conn, id, _))) = (late, self.link.chore.take_if(|_| late)) {
            let e = pair_error(Fail::Io("no answer"));
            self.reply(conn, &id, Err(e));
        }
        self.announce();
    }

    fn requests_due(&mut self, now: u64) {
        while let Some(i) = self.link.pending.iter().position(|p| p.1 <= now) {
            let (_, _, kind) = *self.link.pending.remove(i);
            match kind {
                Kind::Ping => return self.link_failed(Fail::Io("no answer to a ping")),
                Kind::Run(key, step) => self.run_unanswered(key, step, Remote::silent()),
                kind => self.answered(kind, Err(Remote::silent())),
            }
        }
        if now >= self.link.ping_at {
            self.link.ping_at = now + PING_MS;
            self.link.request("connection/ping", "", Kind::Ping);
        }
    }

    /// The link's descriptor is ready.
    pub fn link_ready(&mut self) {
        loop {
            let more = match &mut self.link.stage {
                Stage::Token(fd, said) => {
                    if !finished(fd, said) {
                        return;
                    }
                    let said = core::mem::take(said);
                    return self.dial(said);
                }
                Stage::Hello(c, _) | Stage::Up(c) => {
                    let was_open = c.is_open();
                    let r = c.run();
                    if !was_open && c.is_open() {
                        hello(c);
                    }
                    r
                }
                Stage::Down => return,
            };
            let more = match more {
                Ok(more) => more,
                Err(f) => return self.link_failed(f),
            };
            loop {
                let (Stage::Hello(c, _) | Stage::Up(c)) = &mut self.link.stage else {
                    return;
                };
                match if c.is_open() { c.take() } else { Ok(None) } {
                    Ok(Some(text)) => self.link_message(&text),
                    Ok(None) => break,
                    Err(f) => return self.link_failed(f),
                }
            }
            if !more {
                return;
            }
        }
    }

    /// The token was read: connect.
    fn dial(&mut self, said: Vec<u8>) {
        let Some(p) = &self.st.paired else { return };
        let token = said.split_first().map(|(_, t)| sys::utf8(t));
        let Some(token) = token.filter(|t| !t.is_empty()) else {
            return self.link_failed(Fail::Io("no device token in the Keychain"));
        };
        // A name, or a server known only by its certificate: made by an
        // earlier Haven. It has to be paired again.
        if !conn::is_direct(&p.url, p.pin.is_some()) {
            return self.link_failed(Fail::Key);
        }
        let trust = Trust::Pins(p.pin.unwrap_or_default(), p.pin_next);
        match Conn::open(&p.url, token, trust) {
            Ok(c) => self.link.stage = Stage::Hello(c, u64::MAX),
            Err(f) => self.link_failed(f),
        }
    }

    fn link_message(&mut self, text: &[u8]) {
        let Some(mut v) = json::read(text) else {
            return;
        };
        if let Stage::Hello(..) = self.link.stage {
            return self.greeted(&v);
        }
        let p = v.at("params");
        match (v.at("method").str(), v.get("id")) {
            (Some("completion/delta"), None) => self.delta(p),
            (Some("session/event"), None) => self.run_event(p),
            (Some("tool/execute"), Some(id)) => self.tool_execute(id.json(), p),
            (Some(m), Some(id)) => {
                let msg = cat(&["Haven does not handle ", m]);
                let no = fill(
                    r#"{"jsonrpc":"2.0","id":%,"error":{"code":-32601,"message":"method not found","data":{"code":"METHOD_NOT_FOUND","message":$,"retriable":false,"traceId":""}}}"#,
                    &[&id.json(), &msg],
                );
                self.link.send(&no);
            }
            (None, Some(&V::Num(id))) => {
                let Some(i) = self.link.pending.iter().position(|p| p.0 == id) else {
                    return;
                };
                let (_, _, kind) = *self.link.pending.remove(i);
                let r = match v.get("error") {
                    Some(e) => Err(Remote::from(e)),
                    None => Ok(v.take("result")),
                };
                self.answered(kind, r);
            }
            _ => {}
        }
    }

    /// The answer to `connection/initialize`: the link is up.
    fn greeted(&mut self, v: &V) {
        if v.at("id").num() != Some(0) {
            return;
        }
        if v.get("error").is_some() {
            return self.link_failed(Fail::Io("Slyyd refused connection/initialize"));
        }
        let Stage::Hello(mut c, _) = core::mem::replace(&mut self.link.stage, Stage::Down) else {
            return;
        };
        c.send(INITIALIZED);
        let (r, link) = (v.at("result"), &mut self.link);
        let can = r.at("capabilities");
        link.serves_runs = can.at("toolRelay").is_true() && can.at("serverRequests").is_true();
        link.racp = match r.at("protocolVersion").str() {
            Some(v) => cat(&["racp.v", v]),
            None => Text::new(),
        };
        let max = r.at("limits").at("maxFrameBytes").num();
        link.max_frame = max.map_or(MAX_FRAME, |n| n.max(0) as usize);
        link.stage = Stage::Up(c);
        link.state = "connected";
        link.up_at = Some(sys::now());
        link.ping_at = sys::now() + PING_MS;
        log(&["connected"]);
        self.announce();
    }

    /// The connection ended. Try again, unless only a new pairing helps.
    fn link_failed(&mut self, f: Fail) {
        let (why, state) = match f {
            Fail::Key => ("another key than the paired one", "repair_needed"),
            Fail::Refused(401) | Fail::Closed(REVOKED) => ("device revoked", "revoked"),
            Fail::Refused(_) => ("upgrade refused", "connecting"),
            Fail::Closed(_) => ("closed by Slyyd", "connecting"),
            Fail::Io(m) => (m, "connecting"),
        };
        log(&["link: ", why]);
        self.link.stopped = state != "connecting";
        self.link.wait_after(sys::now());
        self.end_link(state);
    }

    /// Fail what waited for the connection: a request in flight is never sent
    /// twice, and an open stream ends with an error.
    fn end_link(&mut self, state: &'static str) {
        let link = &mut self.link;
        link.stage = Stage::Down;
        link.state = state;
        link.racp = Text::new();
        link.serves_runs = false;
        let pending = core::mem::take(&mut link.pending);
        let streams = core::mem::take(&mut link.streams);
        for open in pending {
            match open.2 {
                Kind::Start(sid, id) => {
                    if let Some(s) = streams.iter().find(|s| s.id == sid) {
                        self.reply(s.conn, &id, Err(lost()));
                    }
                }
                Kind::Cancel(a) => self.stream_cancelled(a, Ok(false)),
                Kind::CancelRun(a) => self.run_cancelled(a, Ok(())),
                Kind::Run(..) | Kind::Ping => {}
            }
        }
        for s in streams.iter().filter(|s| s.remote.is_some()) {
            let error = lost().json();
            let rest = fill(r#","finish":"error","error":%"#, &[&error]);
            self.tell_delta(s.conn, s.id, &rest);
        }
        self.fail_runs();
        self.announce();
    }

    /// Pairing changed: drop the connection and start from there.
    fn restart_link(&mut self) {
        if let Stage::Up(c) = core::mem::replace(&mut self.link.stage, Stage::Down) {
            c.close();
        }
        self.link.stopped = false;
        self.link.retry_at = 0;
        self.link.wait = MIN_WAIT_MS;
        self.link.up_at = None;
        self.end_link(match self.st.paired {
            Some(_) => "connecting",
            None => "unpaired",
        });
    }

    fn answered(&mut self, kind: Kind, r: Said) {
        match kind {
            Kind::Ping => {}
            Kind::Start(sid, id) => self.stream_started(sid, &id, r),
            Kind::Cancel(a) => self.stream_cancelled(a, r.map(|v| v.at("cancelled").is_true())),
            Kind::CancelRun(a) => self.run_cancelled(a, r.map(|_| ())),
            Kind::Run(key, step) => self.run_step(key, step, r),
        }
    }

    // ---- chat ----

    /// Send `completion/stream`; the answer to request `id` follows Slyyd's.
    pub fn chat(&mut self, conn: u64, id: Text, rest: &str) -> Result<(), Error> {
        if !self.link.is_up() {
            return Err(self.link_down());
        }
        let link = &mut self.link;
        // Bigger than Slyyd takes: refuse it here instead of losing the link.
        let size = link.text(link.next + 2, "completion/stream", rest).len();
        if size > link.max_frame {
            return Err(too_large(size, link.max_frame));
        }
        let sid = link.number();
        link.streams.push(Box::new(Stream {
            id: sid,
            remote: None,
            conn,
            cancel: false,
        }));
        link.request("completion/stream", rest, Kind::Start(sid, id));
        Ok(())
    }

    fn stream_started(&mut self, sid: i64, id: &str, r: Said) {
        let link = &mut self.link;
        let Some(i) = link.streams.iter().position(|s| s.id == sid) else {
            return;
        };
        let conn = link.streams[i].conn;
        let remote = r.map(|v| v.at("streamId").str().map(str::own));
        let answer = match remote {
            Ok(Some(remote)) => {
                if link.streams[i].cancel {
                    link.cancel_stream(&remote, None);
                }
                link.streams[i].remote = Some(remote);
                Ok(fill(r#"{"stream_id":$}"#, &[&cat(&["s", &int(sid)])]))
            }
            no => {
                link.streams.remove(i);
                Err(match no {
                    Err(e) => e.error(),
                    _ => Error::new(code::PROVIDER, &["Slyyd sent no streamId"]),
                })
            }
        };
        self.reply(conn, id, answer);
    }

    fn tell_delta(&mut self, conn: u64, sid: i64, rest: &str) {
        let sid = cat(&["s", &int(sid)]);
        let note = fill(
            r#"{"jsonrpc":"2.0","method":"chat/delta","params":{"stream_id":$%}}"#,
            &[&sid, rest],
        );
        self.tell(conn, &note);
    }

    fn delta(&mut self, p: &V) {
        let remote = p.at("streamId").str();
        let of = |s: &Box<Stream>| s.remote.is_some() && s.remote.as_deref() == remote;
        let Some(i) = self.link.streams.iter().position(of) else {
            return;
        };
        let (conn, sid) = (self.link.streams[i].conn, self.link.streams[i].id);
        if p.get("finish").is_some() {
            self.link.streams.remove(i);
        }
        let mut rest = Text::new();
        if let Some(t) = p.at("text").str() {
            rest = fill(r#","text":$"#, &[t]);
        }
        // Contract: an error only comes with `finish: error`.
        if let Some(e) = p.get("error") {
            let e = Remote::from(e).error().json();
            rest.push_str(&fill(r#","finish":"error","error":%"#, &[&e]));
        } else if let Some(f) = p.at("finish").str() {
            rest.push_str(&fill(r#","finish":$"#, &[f]));
        }
        self.tell_delta(conn, sid, &rest);
    }

    /// `chat/cancel`: answered now, or when the DART did.
    pub fn chat_cancel(&mut self, conn: u64, id: Option<Text>, sid: &str) {
        let mine = |s: &&mut Box<Stream>| s.conn == conn && cat(&["s", &int(s.id)]) == sid;
        let asker = id.map(|id| (conn, id));
        match self.link.streams.iter_mut().find(mine) {
            None => self.stream_cancelled(asker, Ok(false)),
            Some(s) => match s.remote.clone() {
                Some(remote) => self.link.cancel_stream(&remote, asker),
                None => {
                    s.cancel = true;
                    self.stream_cancelled(asker, Ok(true));
                }
            },
        }
    }

    fn stream_cancelled(&mut self, asker: Asker, r: Result<bool, Box<Remote>>) {
        if let Some((conn, id)) = asker {
            let r = r.map(|b| fill(r#"{"cancelled":%}"#, &[json::boolean(b)]));
            self.reply(conn, &id, r.map_err(|e| e.error()));
        }
    }

    /// An app's connection closed: nobody reads its streams any more.
    pub fn streams_gone(&mut self, conn: u64) {
        let link = &mut self.link;
        let mut names = Vec::new();
        link.streams.retain_mut(|s| {
            if s.conn != conn {
                return true;
            }
            s.cancel = true;
            let name = s.remote.take();
            let unnamed = name.is_none();
            names.extend(name);
            unnamed
        });
        for n in names {
            link.cancel_stream(&n, None);
        }
    }

    // ---- pairing ----

    /// `link/pair`: ask the DART named in the code for a device token.
    pub fn pair(&mut self, conn: u64, id: Text, text: &str) -> Result<(), Error> {
        self.idle()?;
        let hint = |e: Error, h: &str| e.with(fill(r#"{"hint":$}"#, &[h]));
        let bad = Error::new(code::PARAMS, &["this is not a complete pairing code"]);
        let c = Code::parse(text).ok_or(hint(bad, "CODE"))?;
        let url = self.test_url(&c).unwrap_or(conn::url_of(&c.host, true));
        let to = Conn::open(&url, c.token(), Trust::Code(c.clone())).map_err(pair_error)?;
        let chore = Chore::Pair(to, c, u64::MAX);
        self.link.chore = Some((conn, id, chore));
        Ok(())
    }

    /// Debug builds: a test DART on this computer may do without TLS.
    #[cfg(debug_assertions)]
    fn test_url(&self, c: &Code) -> Option<Text> {
        let plain = sys::env(c"HAVEN_TEST_PLAIN").is_some() && c.host.starts_with("127.");
        plain.then(|| conn::url_of(&c.host, false))
    }

    #[cfg(not(debug_assertions))]
    fn test_url(&self, _: &Code) -> Option<Text> {
        None
    }

    fn idle(&self) -> Result<(), Error> {
        match self.link.chore {
            None => Ok(()),
            Some(_) => Err(Error::new(
                code::INTERNAL,
                &["still busy with the last request"],
            )),
        }
    }

    /// `link/unpair`: forget the token, then the pairing.
    pub fn unpair(&mut self, conn: u64, id: Text) -> Result<(), Error> {
        self.idle()?;
        let fd = keychain::start(Job::Delete).ok_or(keychain_error())?;
        self.link.chore = Some((conn, id, Chore::Forget(fd, Vec::new())));
        Ok(())
    }

    /// The chore's descriptor is ready.
    pub fn chore_ready(&mut self) {
        let Some((conn, id, chore)) = self.link.chore.take() else {
            return;
        };
        let next = match chore {
            Chore::Pair(c, code, until) => self.pair_step(c, code, until),
            Chore::Store(fd, mut said, p) => match finished(&fd, &mut said) {
                false => Continue(Chore::Store(fd, said, p)),
                true => Break(self.paired(!said.is_empty(), p)),
            },
            Chore::Forget(fd, mut said) => match finished(&fd, &mut said) {
                false => Continue(Chore::Forget(fd, said)),
                true => Break(self.unpaired(!said.is_empty())),
            },
        };
        match next {
            Continue(chore) => self.link.chore = Some((conn, id, chore)),
            Break(answer) => self.reply(conn, &id, answer),
        }
    }

    fn pair_step(
        &self,
        mut c: Box<Conn>,
        code: Code,
        mut until: u64,
    ) -> ControlFlow<Answer, Chore> {
        let was_open = c.is_open();
        if let Err(f) = c.run() {
            return Break(Err(pair_error(f)));
        }
        if !was_open && c.is_open() {
            hello(&mut c);
            until = sys::now() + CALL_MS;
        }
        while c.is_open() {
            let v = match c.take() {
                Ok(Some(text)) => json::read(&text).unwrap_or(V::Null),
                Ok(None) => break,
                Err(f) => return Break(Err(pair_error(f))),
            };
            let id = v.at("id").num().filter(|_| v.get("method").is_none());
            if let (Some(_), Some(e)) = (id, v.get("error")) {
                let e = Remote::from(e);
                let e = Error::new(code::REJECTED, &[&e.code, ": ", &e.msg]);
                return Break(Err(e.with(r#"{"hint":"REFUSED"}"#.own())));
            }
            match id {
                Some(0) => {
                    c.send(INITIALIZED);
                    let rest = r#","deviceLabel":"Slyy Haven""#;
                    c.send(&self.link.text(1, "connection/pair", rest));
                }
                Some(1) => {
                    let p = pairing(v.at("result"), &code, c.pin());
                    c.close();
                    let (p, token) = match p {
                        Some(p) => p,
                        None => {
                            let m = "Slyyd did not grant a controller device token";
                            return Break(Err(Error::new(code::REJECTED, &[m])));
                        }
                    };
                    return match keychain::start(Job::Store(token)) {
                        Some(fd) => Continue(Chore::Store(fd, Vec::new(), p)),
                        None => Break(Err(keychain_error())),
                    };
                }
                _ => {}
            }
        }
        Continue(Chore::Pair(c, code, until))
    }

    /// The token of a new pairing is in the Keychain, or not.
    fn paired(&mut self, kept: bool, p: Paired) -> Answer {
        if !kept {
            return Err(keychain_error());
        }
        if !self.st.set_paired(Some(p)) {
            // Its answer does not matter: without a pairing nobody uses it.
            drop(keychain::start(Job::Delete));
            return Err(not_written());
        }
        self.restart_link();
        Ok(self.link_status())
    }

    fn unpaired(&mut self, gone: bool) -> Answer {
        if !gone {
            return Err(keychain_error());
        }
        let was = json::boolean(self.st.paired.is_some());
        if !self.st.set_paired(None) {
            return Err(not_written());
        }
        self.restart_link();
        Ok(fill(r#"{"unpaired":%}"#, &[was]))
    }
}

/// What `connection/pair` granted: the pairing and the device token.
/// `completion/*` needs the role controller, which owner includes.
fn pairing(r: &V, c: &Code, pin: Option<[u8; 32]>) -> Option<(Paired, Text)> {
    let device = r.at("deviceId").str().filter(|d| !d.is_empty())?;
    let token = r
        .at("deviceToken")
        .str()
        .filter(|t| t.starts_with("pdt1."))?;
    let mut roles = r.at("roles").items().iter();
    roles.find(|x| matches!(x.str(), Some("controller" | "owner")))?;
    let p = Paired {
        url: conn::url_of(&c.host, pin.is_some()),
        pin,
        pin_next: None,
        device: device.own(),
    };
    Some((p, token.own()))
}

pub fn too_large(size: usize, max: usize) -> Error {
    let (size, max) = (int(size as i64), int(max as i64));
    let msg = [
        "request too large for Slyyd (",
        &size,
        " > ",
        &max,
        " bytes)",
    ];
    Error::new(code::PARAMS, &msg)
}

fn keychain_error() -> Error {
    Error::new(code::INTERNAL, &["the Keychain did not answer as expected"])
}

/// Why pairing failed. The hint is for Haven's window.
fn pair_error(f: Fail) -> Error {
    let (c, msg, hint) = match f {
        Fail::Key => (
            code::REJECTED,
            "another server than the one that made this code",
            "KEY",
        ),
        Fail::Refused(_) | Fail::Closed(REVOKED) => (
            code::REJECTED,
            "Slyyd refused the pairing code: it is used, too old or wrong",
            "REFUSED",
        ),
        Fail::Closed(_) => (code::UNAVAILABLE, "closed by Slyyd", "UNREACHABLE"),
        Fail::Io(m) => (code::UNAVAILABLE, m, "UNREACHABLE"),
    };
    Error::new(c, &[msg]).with(fill(r#"{"hint":$}"#, &[hint]))
}
