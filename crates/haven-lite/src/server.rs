//! haven.v1.1 on the local socket: the loop, the apps' connections and the
//! requests that need no DART. One JSON-RPC message per line.

use crate::json::{self, boolean, list};
use crate::link::{unavailable, Link};
use crate::os;
use crate::peer::{self, Check, Peer, Who};
use crate::prelude::*;
use crate::state::{Classes, State, DENIED_SECS};
use crate::sys::{self, Fd, Io};

/// Largest message from an app (chat history, attachments).
const MAX_MESSAGE: usize = 8 << 20;
/// An app that does not read what Haven sends loses its connection after this
/// long, or once this much waits for it.
const STALL_MS: u64 = 5000;
const MAX_WAITING: usize = 16 << 20;
/// Connections at a time; further ones wait. launchd allows 256 descriptors.
const MAX_APPS: usize = 100;

/// Exit code of a command that failed.
pub const FAILED: i32 = 1;

pub mod code {
    pub const PARSE: i64 = -32700;
    pub const REQUEST: i64 = -32600;
    pub const METHOD: i64 = -32601;
    pub const PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    pub const PROTOCOL: i64 = -32001;
    pub const HELLO: i64 = -32002;
    pub const DENIED: i64 = -32003;
    pub const FORBIDDEN: i64 = -32004;
    pub const BUDGET: i64 = -32005;
    pub const PROVIDER: i64 = -32006;
    pub const UNAVAILABLE: i64 = -32007;
    pub const REJECTED: i64 = -32008;
}

/// Behind a pointer: it is passed on in many places.
pub struct Error(Box<Parts>);

struct Parts {
    code: i64,
    msg: Text,
    /// JSON, or empty.
    data: Text,
}

impl Error {
    pub fn new(code: i64, msg: &[&str]) -> Error {
        Error(Box::new(Parts {
            code,
            msg: cat(msg),
            data: Text::new(),
        }))
    }

    pub fn code(mut self, code: i64) -> Error {
        self.0.code = code;
        self
    }

    /// With `error.data`, which is JSON.
    pub fn with(mut self, data: Text) -> Error {
        self.0.data = data;
        self
    }

    pub fn json(&self) -> Text {
        let e = &*self.0;
        let sep = if e.data.is_empty() { "" } else { r#","data":"# };
        fill(
            r#"{"code":%,"message":$%%}"#,
            &[&int(e.code), &e.msg, sep, &e.data],
        )
    }
}

/// A result as JSON, or an error.
pub type Answer = Result<Text, Error>;

pub fn bad(msg: &[&str]) -> Error {
    Error::new(code::PARAMS, msg)
}

pub fn no_grant(msg: &str) -> Error {
    Error::new(code::DENIED, &[msg]).with(r#"{"hint":"call grants/request"}"#.own())
}

pub fn not_paired() -> Error {
    unavailable(&["Haven is not paired with Slyyd"], false)
}

pub fn not_written() -> Error {
    Error::new(code::INTERNAL, &["Haven could not write its files"])
}

/// A required text; the error names the field as the contract does.
pub fn want<'a>(v: &'a V, at: &str, key: &str) -> Result<&'a str, Error> {
    let why = match (v, v.at(key)) {
        (V::Obj(_), V::Str(s)) => return Ok(s),
        (V::Obj(_), _) if v.get(key).is_none() => ": required",
        (V::Obj(_), _) => ": expected string",
        _ => return Err(bad(&[at, ": expected object"])),
    };
    Err(bad(&[at, ".", key, why]))
}

/// An optional true or false.
fn flag(v: &V, at: &str, key: &str) -> Result<Option<bool>, Error> {
    match v.at(key) {
        V::Null => Ok(None),
        V::Bool(b) => Ok(Some(*b)),
        _ => Err(bad(&[at, ".", key, ": expected boolean"])),
    }
}

/// One connection.
pub struct App {
    pub id: u64,
    fd: Fd,
    /// Until this ends, nothing is read from the connection.
    check: Option<Check>,
    /// The key grants are stored under.
    pub app: Text,
    haven: bool,
    /// What it calls itself, for display; known after `haven/initialize`.
    pub name: Option<Text>,
    /// It answers `app_tools/call` (hub spec 003, T1).
    pub app_tools: bool,
    buf: Vec<u8>,
    out: Vec<u8>,
    /// When it last read something, while `out` waits.
    read_at: u64,
    gone: bool,
}

impl App {
    pub fn tell(&mut self, msg: &str) {
        if self.out.is_empty() {
            self.read_at = sys::now();
        }
        self.out.extend_from_slice(msg.as_bytes());
        self.out.push(b'\n');
        self.gone |= self.out.len() > MAX_WAITING;
    }

    /// Send what the connection takes.
    fn flush(&mut self) {
        while !self.out.is_empty() && !self.gone {
            match sys::drain(self.fd.0, &mut self.out) {
                Io::Some(_) => self.read_at = sys::now(),
                Io::Wait => break,
                Io::End => self.gone = true,
            }
        }
        let stalled = !self.out.is_empty() && sys::now() >= self.read_at + STALL_MS;
        self.gone |= stalled;
    }

    fn admit(&mut self, p: Option<Peer>) {
        self.check = None;
        match p {
            Some(p) => (self.app, self.haven) = (p.app, p.haven),
            None => {
                log(&["refused a program that Slyy did not sign"]);
                self.gone = true;
            }
        }
    }
}

pub struct Haven {
    me: Text,
    pub apps: Vec<Box<App>>,
    next: u64,
    pub st: State,
    pub link: Link,
    /// The running `open` that brings up Haven's window.
    opening: Option<libc::pid_t>,
}

fn home(rest: &str) -> Text {
    cat(&[&sys::env(c"HOME").unwrap_or_default(), "/Library/", rest])
}

/// In the app group's folder, the one place sandboxed apps can reach.
fn socket_path() -> Text {
    let team = peer::TEAM.unwrap_or("UNSETTEAM");
    sys::env(c"HAVEN_SOCKET")
        .unwrap_or_else(|| home(&cat(&["Group Containers/", team, ".ai.slyy/haven.sock"])))
}

fn socket(
    path: &str,
    call: unsafe extern "C" fn(i32, *const libc::sockaddr, u32) -> i32,
) -> Option<Fd> {
    unsafe {
        let mut a: libc::sockaddr_un = core::mem::zeroed();
        a.sun_family = libc::AF_UNIX as _;
        if path.len() >= a.sun_path.len() {
            return None;
        }
        for (to, from) in a.sun_path.iter_mut().zip(path.bytes()) {
            *to = from as _;
        }
        let fd = Fd(libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0));
        let ok = call(fd.0, (&raw const a).cast(), size_of_val(&a) as u32) == 0;
        ok.then_some(fd)
    }
}

/// `havend socket`: where the socket will be, for the launch agent. launchd
/// makes the socket but not its folder, and the folder is this app group's.
pub fn show_socket() -> i32 {
    let path = socket_path();
    make_folder(&path);
    i32::from(!sys::write_all(1, cat(&[&path, "\n"]).as_bytes()))
}

fn make_folder(path: &str) {
    let dir = path.bytes().rposition(|c| c == b'/').unwrap_or(0);
    sys::make_dir(&path[..dir]);
}

/// Without launchd (development, tests): make the socket, for this user only.
fn listen(path: &str) -> Option<Fd> {
    make_folder(path);
    if socket(path, libc::connect).is_some() {
        log(&["already running"]);
        return None;
    }
    unsafe {
        libc::unlink(path.own().as_c().as_ptr());
        let old = libc::umask(0o177);
        let fd = socket(path, libc::bind);
        libc::umask(old);
        fd.filter(|fd| libc::listen(fd.0, 64) == 0)
    }
}

/// `havend serve`. Returns only if it cannot start.
pub fn serve() -> i32 {
    let dir = sys::env(c"HAVEN_DATA_DIR");
    let dir = dir.unwrap_or_else(|| home("Application Support/Slyy Haven"));
    let st = match State::load(dir) {
        Ok(st) => st,
        Err(file) => {
            log(&["damaged or unreadable: ", file]);
            return FAILED;
        }
    };
    let Some(listener) = os::launchd_socket().or_else(|| listen(&socket_path())) else {
        log(&["no socket"]);
        return FAILED;
    };
    sys::nonblocking(listener.0);
    let mut h = Haven {
        me: os::path_of(unsafe { libc::getpid() }),
        apps: Vec::new(),
        next: 0,
        st,
        link: Link::new(),
        opening: None,
    };
    loop {
        h.turn(&listener);
    }
}

impl Haven {
    fn turn(&mut self, listener: &Fd) {
        self.link_tick();
        let mut next = u64::MAX;
        let mut fds = Vec::with_capacity(self.apps.len() + 3);
        self.apps.iter_mut().for_each(|a| a.flush());
        while let Some(i) = self.apps.iter().position(|a| a.gone) {
            let a = self.apps.remove(i);
            // Its streams and runs are cancelled at the DART.
            self.stop_runs(Some(a.id), "");
            self.streams_gone(a.id);
        }
        for a in &self.apps {
            let (fd, events, at) = match &a.check {
                Some(c) => (c.out.0, libc::POLLIN, c.deadline),
                // Nothing more is read from an app that does not read.
                None if !a.out.is_empty() => (a.fd.0, libc::POLLOUT, a.read_at + STALL_MS),
                None => (a.fd.0, libc::POLLIN, u64::MAX),
            };
            next = next.min(at);
            fds.push(libc::pollfd {
                fd,
                events,
                revents: 0,
            });
        }
        next = next.min(self.link.wants(self.st.paired.is_some(), &mut fds));
        let full = self.apps.len() >= MAX_APPS;
        fds.push(libc::pollfd {
            fd: if full { -1 } else { listener.0 },
            events: libc::POLLIN,
            revents: 0,
        });
        // One millisecond more, so that what is due then is due.
        let left = next.saturating_sub(sys::now()).min(3_600_000) as i32 + 1;
        let left = if next == u64::MAX { -1 } else { left };
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, left) };
        let now = sys::now();
        let ready = |i: usize| fds[i].revents != 0;
        let n = self.apps.len();
        for i in 0..n {
            let a = &mut self.apps[i];
            match &mut a.check {
                Some(c) if ready(i) || now >= c.deadline => {
                    if let Some(p) = c.result() {
                        a.admit(p);
                    }
                }
                None if ready(i) && a.out.is_empty() => self.read(i),
                _ => {}
            }
        }
        if ready(n) {
            self.link_ready();
        }
        if ready(n + 1) {
            self.chore_ready();
        }
        if ready(n + 2) {
            self.accept(listener);
        }
        if self
            .opening
            .is_some_and(|pid| sys::ended(pid, false).is_some())
        {
            self.opening = None;
        }
    }

    fn accept(&mut self, listener: &Fd) {
        let (none, len) = (core::ptr::null_mut(), core::ptr::null_mut());
        let fd = unsafe { libc::accept(listener.0, none, len) };
        if fd < 0 {
            return;
        }
        let fd = Fd(fd);
        sys::nonblocking(fd.0);
        let who = peer::identify(&fd, &self.me);
        self.next += 1;
        let mut a = Box::new(App {
            id: self.next,
            fd,
            check: None,
            app: Text::new(),
            haven: false,
            name: None,
            app_tools: false,
            buf: Vec::new(),
            out: Vec::new(),
            read_at: 0,
            gone: false,
        });
        match who {
            Who::Known(p) => a.admit(Some(p)),
            Who::Checking(c) => a.check = Some(c),
            Who::Refused => a.admit(None),
        }
        self.apps.push(a);
    }

    /// Take one portion from an app, so that no app keeps the others waiting,
    /// and answer the whole lines in it.
    fn read(&mut self, i: usize) {
        let mut b = [0; 64 << 10];
        let a = &mut self.apps[i];
        let n = match sys::read(a.fd.0, &mut b) {
            Io::Some(n) => n,
            Io::Wait => return,
            Io::End => {
                a.gone = true;
                return;
            }
        };
        let mut from = a.buf.len();
        a.buf.extend_from_slice(&b[..n]);
        loop {
            let a = &mut self.apps[i];
            let Some(end) = a.buf[from..].iter().position(|c| *c == b'\n') else {
                a.gone |= a.buf.len() > MAX_MESSAGE;
                return;
            };
            let rest = a.buf.split_off(from + end + 1);
            let line = core::mem::replace(&mut a.buf, rest);
            from = 0;
            match core::str::from_utf8(&line) {
                Ok(l) if l.trim_ascii().is_empty() => {}
                Ok(l) => self.line(i, l),
                Err(_) => a.gone = true,
            }
            if self.apps[i].gone {
                return;
            }
        }
    }

    pub fn tell(&mut self, conn: u64, msg: &str) {
        if let Some(a) = self.apps.iter_mut().find(|a| a.id == conn) {
            a.tell(msg);
        }
    }

    pub fn reply(&mut self, conn: u64, id: &str, r: Answer) {
        let msg = match r {
            Ok(r) => fill(r#"{"jsonrpc":"2.0","id":%,"result":%}"#, &[id, &r]),
            Err(e) => fill(r#"{"jsonrpc":"2.0","id":%,"error":%}"#, &[id, &e.json()]),
        };
        self.tell(conn, &msg);
    }

    fn line(&mut self, i: usize, line: &str) {
        let conn = self.apps[i].id;
        let refuse = |h: &mut Haven, id: &str, c: i64, msg: &str| {
            h.reply(conn, id, Err(Error::new(c, &[msg])));
        };
        let Some(v) = json::parse(line) else {
            return refuse(self, "null", code::PARSE, "not JSON");
        };
        if v.get("method").is_none() && (v.get("result").is_some() || v.get("error").is_some()) {
            return self.app_answer(conn, &v);
        }
        let id = match v.get("id") {
            None => None,
            Some(id @ (V::Str(_) | V::Num(_) | V::Dec(_) | V::Null)) => Some(id.json()),
            Some(_) => return refuse(self, "null", code::REQUEST, "bad id"),
        };
        let to = id.clone().unwrap_or("null".own());
        if v.at("jsonrpc").str() != Some("2.0") {
            return refuse(self, &to, code::REQUEST, "jsonrpc must be \"2.0\"");
        }
        let Some(method) = v.at("method").str() else {
            return refuse(self, &to, code::REQUEST, "missing method");
        };
        let none = V::Obj(Box::default());
        let p = match v.get("params") {
            None => &none,
            Some(p @ (V::Obj(_) | V::Arr(_))) => p,
            Some(_) => return refuse(self, &to, code::PARAMS, "params must be object or array"),
        };
        match (self.request(i, method, &id, p), id) {
            (Ok(None), _) | (_, None) => {}
            (Ok(Some(r)), Some(id)) => self.reply(conn, &id, Ok(r)),
            (Err(e), Some(id)) => self.reply(conn, &id, Err(e)),
        }
    }

    /// `Ok(None)`: the answer follows later. Without an `id` there is nothing
    /// to answer; requests that only make sense with an answer are ignored.
    fn request(
        &mut self,
        i: usize,
        method: &str,
        id: &Option<Text>,
        p: &V,
    ) -> Result<Option<Text>, Error> {
        if method == "haven/initialize" {
            return self.initialize(i, p).map(Some);
        }
        let a = &self.apps[i];
        let conn = a.id;
        if a.name.is_none() {
            return Err(Error::new(code::HELLO, &["call haven/initialize first"]));
        }
        let own = matches!(
            method,
            "link/pair"
                | "link/unpair"
                | "grants/decide"
                | "grants/revoke"
                | "config/get"
                | "config/set"
        );
        if own && !a.haven {
            let msg = "only Haven's own settings may do this";
            return Err(Error::new(code::FORBIDDEN, &[msg]));
        }
        let with_id = || {
            id.clone()
                .ok_or(Error::new(code::REQUEST, &["an id is needed"]))
        };
        match method {
            "chat/stream" => self.chat_stream(i, with_id()?, p).map(|()| None),
            "chat/cancel" => {
                let sid = want(p, "ChatCancelParams", "stream_id")?;
                self.chat_cancel(conn, id.clone(), sid);
                Ok(None)
            }
            "assist/run" => self.assist(i, with_id()?, p).map(|()| None),
            "assist/cancel" => {
                let run_id = want(p, "AssistRunRef", "run_id")?;
                self.assist_cancel(conn, id.clone(), run_id);
                Ok(None)
            }
            "link/status" => Ok(Some(self.link_status())),
            "link/pair" => {
                let text = want(p, "LinkPairParams", "code")?;
                self.pair(conn, with_id()?, text).map(|()| None)
            }
            "link/unpair" => self.unpair(conn, with_id()?).map(|()| None),
            "models/list" => {
                let classes = self.st.grant(&self.apps[i].app).classes.all();
                let paired = boolean(self.st.paired.is_some());
                let r = r#"{"classes":%,"slyyd_configured":%}"#;
                Ok(Some(fill(r, &[&classes, paired])))
            }
            "grants/request" => self.grants_request(i, p).map(Some),
            "grants/list" => Ok(Some(self.grants_list(i))),
            "grants/decide" => self.decide(p).map(Some),
            "grants/revoke" => {
                let app = want(p, "GrantsRevokeParams", "app")?;
                let known = self.st.revoke(app).map_err(|()| not_written())?;
                // Its runs stop too.
                self.stop_runs(None, app);
                Ok(Some(fill(r#"{"revoked":%}"#, &[boolean(known)])))
            }
            "config/get" => {
                let host = self
                    .st
                    .paired
                    .as_ref()
                    .and_then(|p| crate::conn::host_of(&p.url));
                Ok(Some(match host {
                    Some(h) => fill(r#"{"slyyd":$}"#, &[h]),
                    None => r#"{"slyyd":null}"#.own(),
                }))
            }
            _ => Err(Error::new(code::METHOD, &["unknown method ", method])),
        }
    }

    fn initialize(&mut self, i: usize, p: &V) -> Answer {
        let asked = want(p, "InitializeParams", "protocol")?;
        let minor = asked.strip_prefix("haven.v1").and_then(|m| match m {
            "" => Some("0"),
            m => m.strip_prefix("."),
        });
        let Some(minor) = minor.filter(|m| !m.is_empty() && m.bytes().all(|c| c.is_ascii_digit()))
        else {
            let e = Error::new(code::PROTOCOL, &["unsupported protocol"]);
            return Err(e.with(r#"{"required":"haven.v1"}"#.own()));
        };
        // The highest version both speak.
        let agreed = match minor {
            "0" => "haven.v1",
            _ => "haven.v1.1",
        };
        let a = &mut self.apps[i];
        // For display only; who it is comes from the system.
        a.name = Some(display_name(p.at("app").at("name").str()));
        a.app_tools = p.at("capabilities").at("app_tools").is_true();
        // Only what the DART serves now, so an app can hide the rest.
        let assist = match self.link.serves_runs {
            true => r#","assist""#,
            false => "",
        };
        let app = a.app.clone();
        let g = self.own_grant(&app);
        Ok(fill(
            r#"{"protocol":$,"server":{"name":"havend","version":$},"peer":{"app":$,"signature_verified":%},"capabilities":["grants","models","chat","link"%],"grants":%}"#,
            &[
                agreed,
                env!("CARGO_PKG_VERSION"),
                &app,
                boolean(peer::TEAM.is_some()),
                assist,
                &g,
            ],
        ))
    }

    fn own_grant(&self, app: &str) -> Text {
        let g = self.st.grant(app);
        fill(
            r#"{"classes":%,"agent":%}"#,
            &[&g.classes.json(), boolean(g.agent)],
        )
    }

    fn chat_stream(&mut self, i: usize, id: Text, p: &V) -> Result<(), Error> {
        let class = match p.at("class") {
            V::Null => "smart",
            _ => want(p, "ChatStreamParams", "class")?,
        };
        let V::Arr(given) = p.at("messages") else {
            return Err(bad(&["ChatStreamParams.messages: required array"]));
        };
        // Rebuilt from the checked fields, so nothing unknown is passed on.
        let mut messages = Vec::new();
        for (i, m) in given.iter().enumerate() {
            let at = cat(&["ChatStreamParams.messages[", &int(i as i64), "]"]);
            let (role, content) = (want(m, &at, "role")?, want(m, &at, "content")?);
            if !matches!(role, "system" | "user" | "assistant") {
                return Err(bad(&["ChatStreamParams.messages: unknown role"]));
            }
            messages.push(fill(r#"{"role":$,"content":$}"#, &[role, content]));
        }
        if messages.is_empty() {
            return Err(bad(&["ChatStreamParams.messages: at least one message"]));
        }
        let max = match p.at("max_tokens") {
            V::Null => Text::new(),
            V::Num(n) => fill(r#","maxTokens":%"#, &[&int(*n)]),
            _ => return Err(bad(&["ChatStreamParams.max_tokens: expected integer"])),
        };
        let bit = Classes::one(class).ok_or(bad(&["unknown class"]))?;
        let a = &self.apps[i];
        if !self.st.grant(&a.app).classes.has(bit) {
            return Err(no_grant(&cat(&["no grant for class ", class])));
        }
        // RACP v1 has these two.
        if !matches!(class, "fast" | "smart") {
            let msg = ["class ", class, " is not offered by Slyyd yet"];
            let e = Error::new(code::PROVIDER, &msg);
            return Err(e.with(r#"{"hint":"CAPABILITY_UNAVAILABLE"}"#.own()));
        }
        if self.st.paired.is_none() {
            return Err(not_paired());
        }
        let rest = fill(
            r#","class":$,"messages":%%,"app":$"#,
            &[class, &list(messages.into_iter()), &max, &a.app],
        );
        self.chat(a.id, id, &rest)
    }

    fn grants_request(&mut self, i: usize, p: &V) -> Answer {
        let mut classes = Classes::default();
        match p.at("classes") {
            V::Null => {}
            V::Arr(given) => {
                for c in given.iter() {
                    let c = c
                        .str()
                        .and_then(Classes::one)
                        .ok_or(bad(&["unknown class"]))?;
                    classes = classes.with(c);
                }
            }
            _ => return Err(bad(&["Ask.classes: expected array"])),
        }
        let agent = flag(p, "Ask", "agent")?.unwrap_or(false);
        if classes.is_empty() && !agent {
            return Err(bad(&["ask for at least one class or agent access"]));
        }
        let a = &self.apps[i];
        let g = self.st.grant(&a.app);
        if g.classes.has(classes) && (g.agent || !agent) {
            return Ok(r#"{"status":"granted"}"#.own());
        }
        // Not in a loop (spec G1).
        let again = g.denied_at + DENIED_SECS;
        if g.denied_at > 0 && sys::unix() < again {
            let e = Error::new(code::DENIED, &["denied recently; ask again later"]);
            let data = r#"{"hint":"ask again after retry_after","retry_after":%}"#;
            return Err(e.with(fill(data, &[&int(again)])));
        }
        let name = a.name.as_deref().unwrap_or_default();
        let id = self.st.ask(&a.app, name, (classes, agent), a.id);
        self.open_window();
        let id = cat(&["r", &int(id)]);
        Ok(fill(r#"{"status":"pending","request_id":$}"#, &[&id]))
    }

    /// Bring up Haven's window, which shows the request. One at a time: a
    /// window that is coming up shows this request too.
    fn open_window(&mut self) {
        // The window does not look at a development build or a test.
        if self.opening.is_none() && peer::TEAM.is_some() && sys::env(c"HAVEN_SOCKET").is_none() {
            self.opening = sys::spawn(&["/usr/bin/open", "-b", "ai.slyy.haven"], None);
        }
    }

    fn grants_list(&self, i: usize) -> Text {
        let a = &self.apps[i];
        if !a.haven {
            return fill(
                r#"{"app":$,"grants":%}"#,
                &[&a.app, &self.own_grant(&a.app)],
            );
        }
        let apps = list(self.st.grants.iter().map(|g| {
            fill(
                r#"{"app":$,"name":$,"classes":%,"agent":%,"denied_at":%}"#,
                &[
                    &g.app,
                    &g.name,
                    &g.classes.json(),
                    boolean(g.agent),
                    &int(g.denied_at),
                ],
            )
        }));
        let pending = list(self.st.pending.iter().map(|p| {
            fill(
                r#"{"request_id":$,"app":$,"name":$,"ask":{"classes":%,"agent":%}}"#,
                &[
                    &cat(&["r", &int(p.id)]),
                    &p.app,
                    &p.name,
                    &p.classes.json(),
                    boolean(p.agent),
                ],
            )
        }));
        fill(r#"{"apps":%,"pending":%}"#, &[&apps, &pending])
    }

    fn decide(&mut self, p: &V) -> Answer {
        const AT: &str = "GrantsDecideParams";
        let id = want(p, AT, "request_id")?;
        let allow = flag(p, AT, "allow")?.ok_or(bad(&["GrantsDecideParams.allow: required"]))?;
        let done = self
            .st
            .decide(id, allow)
            .ok_or(bad(&["unknown request_id"]))?;
        let request = done.map_err(|()| not_written())?;
        let note = fill(
            r#"{"jsonrpc":"2.0","method":"grants/decided","params":{"request_id":$,"allowed":%}}"#,
            &[id, boolean(allow)],
        );
        for conn in request.waiters {
            self.tell(conn, &note);
        }
        Ok(r#"{"decided":true}"#.own())
    }
}

/// Unicode format characters (category Cf: bidi overrides, zero width, tags).
/// They can make a consent request show another name than its bytes say.
fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE007F)
}

/// An app's name for display: no control or format characters, 64 at most.
fn display_name(raw: Option<&str>) -> Text {
    let shown = |c: &char| !c.is_control() && !is_format(*c);
    let name: Text = raw
        .unwrap_or_default()
        .chars()
        .filter(shown)
        .take(64)
        .collect();
    match name.trim_ascii() {
        "" => "unknown app".own(),
        n => n.own(),
    }
}

/// `havend call <method>`: one request to the running daemon, with the
/// parameters on standard input, where no other process can read them. Prints
/// the result, or the error, as JSON.
pub fn call(method: &str) -> i32 {
    let done = || {
        let given = sys::utf8(&sys::read_all(0, 1 << 16)?);
        let given = if given.trim_ascii().is_empty() {
            "{}".own()
        } else {
            json::parse(&given)?.json()
        };
        let fd = socket(&socket_path(), libc::connect)?;
        // Another user's program at that path gets no pairing code.
        if os::peer_uid(fd.0) != Some(unsafe { libc::getuid() }) {
            return None;
        }
        let ask = fill(
            concat!(
                r#"{"jsonrpc":"2.0","id":1,"method":"haven/initialize","params":{"protocol":"haven.v1","app":{"name":"Slyy Haven"}}}"#,
                "\n",
                r#"{"jsonrpc":"2.0","id":2,"method":$,"params":%}"#,
                "\n"
            ),
            &[method, &given],
        );
        if !sys::write_all(fd.0, ask.as_bytes()) {
            return None;
        }
        let (mut buf, mut b) = (Vec::new(), [0; 4096]);
        loop {
            while let Some(end) = buf.iter().position(|c| *c == b'\n') {
                let rest = buf.split_off(end + 1);
                let line = core::mem::replace(&mut buf, rest);
                let v = json::read(&line)?;
                if v.at("id").num() == Some(2) {
                    let e = v.get("error");
                    let out = cat(&[&e.unwrap_or(v.at("result")).json(), "\n"]);
                    return Some(sys::write_all(1, out.as_bytes()) && e.is_none());
                }
            }
            match sys::read(fd.0, &mut b) {
                Io::Some(n) => buf.extend_from_slice(&b[..n]),
                Io::Wait => {}
                Io::End => return None,
            }
        }
    };
    match done() {
        Some(true) => 0,
        Some(false) => FAILED,
        None => {
            log(&["Haven is not running or did not answer"]);
            FAILED
        }
    }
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
        assert_eq!(display_name(Some("\u{2028}a")), "a");
    }
}
