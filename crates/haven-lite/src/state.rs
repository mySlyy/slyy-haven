//! What Haven keeps on disk, in the files and format of Haven 0.3, so that an
//! upgrade and a way back need nothing: `grants.json`, `config.json` and
//! `audit.jsonl`. No secrets. A change is written first and counts after that.
//! A damaged file stops Haven; replacing it silently would hide the damage.

use crate::code::{b64, unb64};
use crate::conn::host_of;
use crate::json::{self, boolean, list};
use crate::prelude::*;
use crate::sys;

/// Open consent requests kept at most, the oldest go first.
const MAX_PENDING: usize = 64;
/// An unanswered request is dropped after this; the app may ask again.
const PENDING_SECS: i64 = 3600;
/// After a denial the same app is refused without asking for this long.
pub const DENIED_SECS: i64 = 24 * 3600;
/// Names in an audit event are cut here: the DART chooses some of them.
const MAX_NAME: usize = 128;

const CLASSES: [&str; 4] = ["fast", "smart", "vision", "embed"];

/// Model classes as bits, in the order of `CLASSES`.
#[derive(Clone, Copy, PartialEq, Default)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Classes(u8);

impl Classes {
    pub fn one(name: &str) -> Option<Classes> {
        let i = CLASSES.iter().position(|c| *c == name)?;
        Some(Classes(1 << i))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn with(self, more: Classes) -> Classes {
        Classes(self.0 | more.0)
    }

    pub fn has(self, all: Classes) -> bool {
        self.0 & all.0 == all.0
    }

    pub fn json(self) -> Text {
        let bits = CLASSES.iter().enumerate();
        list(
            bits.filter(|(i, _)| self.0 >> i & 1 == 1)
                .map(|(_, c)| fill("$", &[c])),
        )
    }

    /// `models/list`: every class and whether it is among these.
    pub fn all(self) -> Text {
        list(CLASSES.iter().enumerate().map(|(i, c)| {
            let has = boolean(self.0 >> i & 1 == 1);
            fill(r#"{"class":$,"granted":%}"#, &[c, has])
        }))
    }
}

#[derive(Clone, Default)]
pub struct Grant {
    pub app: Text,
    pub name: Text,
    pub classes: Classes,
    pub agent: bool,
    /// Unix seconds of the last denial, 0 if none.
    pub denied_at: i64,
}

/// A consent request waiting for the user.
pub struct Pending {
    pub id: i64,
    pub app: Text,
    pub name: Text,
    pub classes: Classes,
    pub agent: bool,
    created: i64,
    /// Connections that hear the decision.
    pub waiters: Vec<u64>,
}

pub struct Paired {
    pub url: Text,
    pub pin: Option<[u8; 32]>,
    pub pin_next: Option<[u8; 32]>,
    pub device: Text,
}

#[derive(Default)]
pub struct State {
    dir: Text,
    pub grants: Vec<Box<Grant>>,
    pub pending: Vec<Box<Pending>>,
    next: i64,
    pub paired: Option<Paired>,
    /// Haven 0.3's developer override, kept for a way back.
    slyyd: Text,
}

fn text(v: &V) -> Text {
    v.str().unwrap_or_default().own()
}

impl State {
    /// The error names the damaged file.
    pub fn load(dir: Text) -> Result<State, &'static str> {
        sys::make_dir(&dir);
        let read = |name: &str| match sys::read_file(&cat(&[&dir, name])) {
            Ok(None) => Some(V::Null),
            Ok(Some(b)) => json::read(&b).filter(|v| v.at("version").num() == Some(1)),
            Err(()) => None,
        };
        let grants = "/grants.json";
        let config = "/config.json";
        let g = read(grants).ok_or(grants)?;
        let c = read(config).ok_or(config)?;
        let mut s = State {
            grants: load_grants(&g).ok_or(grants)?,
            paired: load_paired(c.at("paired")).ok_or(config)?,
            slyyd: c.at("slyyd").json(),
            ..State::default()
        };
        s.dir = dir;
        Ok(s)
    }

    pub fn grant(&self, app: &str) -> Box<Grant> {
        let g = self.grants.iter().find(|g| g.app == app);
        g.cloned().unwrap_or_default()
    }

    /// Write `next`, then use it.
    fn set_grants(&mut self, next: Vec<Box<Grant>>) -> bool {
        let mut out = r#"{"version":1,"apps":{"#.own();
        for (i, g) in next.iter().enumerate() {
            let one = fill(
                r#"$:{"name":$,"classes":%,"agent":%,"denied_at":%}"#,
                &[
                    &g.app,
                    &g.name,
                    &g.classes.json(),
                    boolean(g.agent),
                    &int(g.denied_at),
                ],
            );
            out.push_str(if i > 0 { "," } else { "" });
            out.push_str(&one);
        }
        out.push_str("}}");
        let ok = sys::write_file(&cat(&[&self.dir, "/grants.json"]), &out);
        if ok {
            self.grants = next;
        }
        ok
    }

    /// Queue a consent request; an open one that asks the same is used again.
    pub fn ask(&mut self, app: &str, name: &str, want: (Classes, bool), waiter: u64) -> i64 {
        let now = sys::unix();
        self.pending.retain(|p| now - p.created < PENDING_SECS);
        let same = |p: &&mut Box<Pending>| p.app == app && (p.classes, p.agent) == want;
        if let Some(p) = self.pending.iter_mut().find(same) {
            if !p.waiters.contains(&waiter) {
                p.waiters.push(waiter);
            }
            return p.id;
        }
        if self.pending.len() == MAX_PENDING {
            self.pending.remove(0);
        }
        self.next += 1;
        self.pending.push(Box::new(Pending {
            id: self.next,
            app: app.own(),
            name: name.own(),
            classes: want.0,
            agent: want.1,
            created: now,
            waiters: vec![waiter],
        }));
        self.next
    }

    /// Apply the user's decision and return the request it answers. `None`
    /// for an unknown or expired one; the inner error if it was not stored.
    pub fn decide(&mut self, id: &str, allow: bool) -> Option<Result<Box<Pending>, ()>> {
        let now = sys::unix();
        self.pending.retain(|p| now - p.created < PENDING_SECS);
        let is = |p: &Box<Pending>| cat(&["r", &int(p.id)]) == id;
        let i = self.pending.iter().position(is)?;
        let p = &self.pending[i];
        let mut next = self.grants.clone();
        let at = next.iter().position(|g| g.app == p.app);
        let at = at.unwrap_or_else(|| {
            next.push(Box::new(Grant {
                app: p.app.clone(),
                name: p.name.clone(),
                ..Grant::default()
            }));
            next.len() - 1
        });
        let g = &mut next[at];
        if allow {
            g.classes = g.classes.with(p.classes);
            g.agent |= p.agent;
        }
        g.denied_at = if allow { 0 } else { now };
        if !self.set_grants(next) {
            return Some(Err(()));
        }
        let p = self.pending.remove(i);
        let event = if allow {
            "grant.allowed"
        } else {
            "grant.denied"
        };
        let args = [&*p.app, &p.classes.json(), boolean(p.agent)];
        self.audit(event, r#""app":$,"classes":%,"agent":%"#, &args);
        Some(Ok(p))
    }

    /// Take back everything an app was granted.
    pub fn revoke(&mut self, app: &str) -> Result<bool, ()> {
        let mut next = self.grants.clone();
        next.retain(|g| g.app != app);
        let known = next.len() < self.grants.len();
        if !self.set_grants(next) {
            return Err(());
        }
        if known {
            self.audit("grant.revoked", r#""app":$"#, &[app]);
        }
        Ok(known)
    }

    pub fn set_paired(&mut self, next: Option<Paired>) -> bool {
        let pin = |p: &Option<[u8; 32]>| match p {
            Some(p) => fill("$", &[&b64(p)]),
            None => "null".own(),
        };
        let paired = match &next {
            Some(p) => fill(
                r#"{"url":$,"spki":%,"spki_next":%,"device_id":$}"#,
                &[&p.url, &pin(&p.pin), &pin(&p.pin_next), &p.device],
            ),
            None => "null".own(),
        };
        let out = fill(
            r#"{"version":1,"slyyd":%,"paired":%}"#,
            &[&self.slyyd, &paired],
        );
        if !sys::write_file(&cat(&[&self.dir, "/config.json"]), &out) {
            return false;
        }
        let was = core::mem::replace(&mut self.paired, next);
        match (&self.paired, was) {
            (Some(p), _) => self.audit(
                "device.paired",
                r#""device":$,"url":$,"pinned":%"#,
                &[&p.device, &p.url, boolean(p.pin.is_some())],
            ),
            (None, Some(p)) => self.audit("device.unpaired", r#""device":$"#, &[&p.device]),
            _ => {}
        }
        true
    }

    /// One line in `audit.jsonl`: who was let in, what was offered, relayed or
    /// refused (hub spec 002, rule 10). Names only, never what was said.
    pub fn audit(&self, event: &str, more: &str, args: &[&str]) {
        // A `%` argument is short or a list of names cut by the caller.
        let kinds = more.bytes().filter(|c| matches!(c, b'$' | b'%'));
        let args: Vec<Text> = args
            .iter()
            .zip(kinds)
            .map(|(a, k)| if k == b'$' { name(a) } else { (*a).own() })
            .collect();
        let args: Vec<&str> = args.iter().map(|a| &**a).collect();
        let at = int(sys::unix());
        let head = fill(r#"{"at":%,"event":$,"#, &[&at, event]);
        let line = cat(&[&head, &fill(more, &args), "}\n"]);
        let path = cat(&[&self.dir, "/audit.jsonl"]);
        let file = sys::open(&path, libc::O_WRONLY | libc::O_APPEND | libc::O_CREAT);
        // A full disk must not stop Haven.
        if !file.is_some_and(|f| sys::write_all(f.0, line.as_bytes())) {
            log(&["could not write audit.jsonl"]);
        }
    }
}

/// A name as an audit event carries it.
pub fn name(s: &str) -> Text {
    s.chars().take(MAX_NAME).collect()
}

fn load_grants(v: &V) -> Option<Vec<Box<Grant>>> {
    let V::Obj(apps) = v.at("apps") else {
        return v.is_null().then(Vec::new);
    };
    let one = |(app, g): &(Text, V)| {
        let known = g.at("classes").items().iter();
        let known = known.filter_map(|c| Classes::one(c.str()?));
        Box::new(Grant {
            app: app.clone(),
            name: text(g.at("name")),
            classes: known.fold(Classes::default(), Classes::with),
            agent: g.at("agent").is_true(),
            denied_at: g.at("denied_at").num().unwrap_or(0).max(0),
        })
    };
    Some(apps.iter().map(one).collect())
}

fn load_paired(v: &V) -> Option<Option<Paired>> {
    if v.is_null() {
        return Some(None);
    }
    let pin = |key: &str| match v.at(key) {
        V::Null => Some(None),
        p => unb64(p.str()?).map(Some),
    };
    let url = v.at("url").str()?;
    host_of(url)?;
    Some(Some(Paired {
        url: url.own(),
        pin: pin("spki")?,
        pin_next: pin("spki_next")?,
        device: v.at("device_id").str()?.own(),
    }))
}
