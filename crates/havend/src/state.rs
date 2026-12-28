//! Shared daemon state: grants (persisted), pending consent requests, config
//! (Slyyd pairing: URL, SPKI pins, device id). Files hold no secrets: the
//! device token lives in the OS keystore. Writes are atomic (temp + rename),
//! mode 0600.
//!
//! Every change is written to disk first and committed to memory only after
//! the write succeeded. Nothing here writes to a socket: callers get the
//! waiting connections back and notify them after releasing the state lock.

use crate::audit::{self, Audit};
use haven_core::grants::{Ask, Store};
use haven_core::json::{self, Value};
use haven_core::{crypto, link};
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

/// One app connection's writer, shared by its reader thread and notifiers.
pub type Writer = Arc<Mutex<BufWriter<UnixStream>>>;

/// Open consent requests kept at most (oldest dropped first).
pub const MAX_PENDING: usize = 64;
/// An unanswered consent request is dropped after this; the app may ask again.
pub const PENDING_TTL_SECS: u64 = 3600;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct Pending {
    pub app: String,
    pub name: String,
    pub ask: Ask,
    created: u64,
    /// Connections waiting for `grants/decided`. Weak: a closed connection is
    /// freed at once instead of being kept alive by its open request.
    waiters: Vec<Weak<Mutex<BufWriter<UnixStream>>>>,
}

/// Where Slyyd listens (no secret; set in Haven settings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slyyd {
    pub host: String,
    pub port: u16,
}

impl Slyyd {
    pub fn parse(s: &str) -> Option<Slyyd> {
        let (host, port) = s.trim().rsplit_once(':')?;
        let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
        haven_core::http::valid_host(host).then(|| Slyyd {
            host: host.to_ascii_lowercase(),
            port,
        })
    }
}

impl std::fmt::Display for Slyyd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.host, self.port)
    }
}

/// The Slyyd this Haven is paired with (hub ADR 0005). Not secret; the
/// device token is in the keystore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    /// `wss://<dart-host>/v1/racp/ws`
    pub url: String,
    pub spki: Option<[u8; 32]>,
    pub spki_next: Option<[u8; 32]>,
    pub device_id: String,
}

impl Paired {
    fn to_value(&self) -> Value {
        let pin = |p: &Option<[u8; 32]>| match p {
            Some(p) => Value::str(crypto::b64(p)),
            None => Value::Null,
        };
        Value::obj([
            ("url", Value::str(&self.url)),
            ("spki", pin(&self.spki)),
            ("spki_next", pin(&self.spki_next)),
            ("device_id", Value::str(&self.device_id)),
        ])
    }

    fn from_value(v: &Value) -> Option<Paired> {
        let pin = |k: &str| match v.get(k) {
            None | Some(Value::Null) => Some(None),
            Some(x) => x.as_str().and_then(link::parse_pin).map(Some),
        };
        let url = v.get("url")?.as_str()?;
        link::Endpoint::parse(url)?;
        Some(Paired {
            url: url.to_string(),
            spki: pin("spki")?,
            spki_next: pin("spki_next")?,
            device_id: v.get("device_id")?.as_str()?.to_string(),
        })
    }
}

pub struct State {
    dir: PathBuf,
    pub grants: Store,
    /// Open consent requests in creation order (ids increase).
    pub pending: Vec<(String, Pending)>,
    next_id: u64,
    /// Developer override (`config/set slyyd`); a pairing wins over it.
    pub slyyd: Option<Slyyd>,
    pub paired: Option<Paired>,
    pub audit: Arc<Audit>,
}

pub type Shared = Arc<Mutex<State>>;

/// Replace `path` with `data` in one step (temp file and rename).
pub fn write_atomic(path: &Path, data: &[u8], mode: u32) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(mode)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

impl State {
    pub fn load(dir: PathBuf) -> io::Result<State> {
        std::fs::create_dir_all(&dir)?;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        let grants = match std::fs::read_to_string(dir.join("grants.json")) {
            Ok(s) => Store::from_json(&s).map_err(|e| {
                io::Error::new(io::ErrorKind::InvalidData, format!("grants.json: {e}"))
            })?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Store::default(),
            Err(e) => return Err(e),
        };
        // A damaged config.json stops the daemon just like a damaged
        // grants.json: silently dropping it would hide a broken setup.
        let (slyyd, paired) = match std::fs::read_to_string(dir.join("config.json")) {
            Ok(s) => {
                let bad = |m: &str| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("config.json: {m}"))
                };
                let v = json::parse(&s).map_err(|_| bad("not JSON"))?;
                let slyyd = match v.get("slyyd") {
                    None | Some(Value::Null) => None,
                    Some(x) => Some(
                        x.as_str()
                            .and_then(Slyyd::parse)
                            .ok_or_else(|| bad("slyyd must be host:port"))?,
                    ),
                };
                let paired = match v.get("paired") {
                    None | Some(Value::Null) => None,
                    Some(x) => Some(Paired::from_value(x).ok_or_else(|| bad("bad paired"))?),
                };
                (slyyd, paired)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (None, None),
            Err(e) => return Err(e),
        };
        let audit = Arc::new(Audit::new(dir.join("audit.jsonl")));
        Ok(State {
            audit,
            dir,
            grants,
            pending: Vec::new(),
            next_id: 0,
            slyyd,
            paired,
        })
    }

    fn write_grants(&self, store: &Store) -> io::Result<()> {
        write_atomic(
            &self.dir.join("grants.json"),
            store.to_json().as_bytes(),
            0o600,
        )
    }

    /// Revoke an app: written to disk, then applied.
    pub fn revoke(&mut self, app: &str) -> io::Result<bool> {
        let mut next = self.grants.clone();
        let revoked = next.revoke(app);
        self.write_grants(&next)?;
        self.grants = next;
        if revoked {
            self.audit
                .write("grant.revoked", &[("app", audit::name(app))]);
        }
        Ok(revoked)
    }

    fn write_config(&self, slyyd: &Option<Slyyd>, paired: &Option<Paired>) -> io::Result<()> {
        let v = match slyyd {
            Some(s) => Value::str(s.to_string()),
            None => Value::Null,
        };
        let p = paired.as_ref().map_or(Value::Null, Paired::to_value);
        write_atomic(
            &self.dir.join("config.json"),
            Value::obj([("version", Value::Num(1.0)), ("slyyd", v), ("paired", p)])
                .to_json()
                .as_bytes(),
            0o600,
        )
    }

    pub fn set_slyyd(&mut self, s: Option<Slyyd>) -> io::Result<()> {
        self.write_config(&s, &self.paired)?;
        self.slyyd = s;
        Ok(())
    }

    pub fn set_paired(&mut self, p: Option<Paired>) -> io::Result<()> {
        self.write_config(&self.slyyd, &p)?;
        let was = std::mem::replace(&mut self.paired, p);
        if let Some(p) = &self.paired {
            let more = [
                ("device", audit::name(&p.device_id)),
                ("url", audit::name(&p.url)),
                ("pinned", Value::Bool(p.spki.is_some())),
            ];
            self.audit.write("device.paired", &more);
        } else if let Some(p) = was {
            let device = [("device", audit::name(&p.device_id))];
            self.audit.write("device.unpaired", &device);
        }
        Ok(())
    }

    /// The endpoint in effect: the paired Slyyd wins over the developer
    /// override (`host:port` for display).
    pub fn endpoint(&self) -> Option<String> {
        match &self.paired {
            Some(p) => link::Endpoint::parse(&p.url).map(|e| e.url.host_header()),
            None => self.slyyd.as_ref().map(Slyyd::to_string),
        }
    }

    /// Drop expired requests, then the oldest ones beyond the cap.
    fn prune(&mut self, now: u64) {
        self.pending
            .retain(|(_, p)| now.saturating_sub(p.created) < PENDING_TTL_SECS);
        while self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
    }

    /// Queue a consent request; an identical open request is reused and the
    /// caller is added to its waiters once.
    pub fn add_pending(&mut self, app: &str, name: &str, ask: Ask, waiter: &Writer) -> String {
        let now = now();
        self.pending
            .retain(|(_, p)| now.saturating_sub(p.created) < PENDING_TTL_SECS);
        let weak = Arc::downgrade(waiter);
        if let Some((id, p)) = self
            .pending
            .iter_mut()
            .find(|(_, p)| p.app == app && p.ask == ask)
        {
            p.waiters.retain(|w| w.strong_count() > 0);
            if !p.waiters.iter().any(|w| w.ptr_eq(&weak)) {
                p.waiters.push(weak);
            }
            return id.clone();
        }
        self.prune(now);
        self.next_id += 1;
        let id = format!("r{}", self.next_id);
        self.pending.push((
            id.clone(),
            Pending {
                app: app.to_string(),
                name: name.to_string(),
                ask,
                created: now,
                waiters: vec![weak],
            },
        ));
        id
    }

    /// Apply the user's decision: written to disk, then applied. Returns the
    /// connections still waiting, to be notified after the lock is released;
    /// `None` for an unknown or expired request id.
    pub fn decide(&mut self, id: &str, allow: bool) -> io::Result<Option<Vec<Writer>>> {
        let Some(i) = self.pending.iter().position(|(k, _)| k == id) else {
            return Ok(None);
        };
        let now = now();
        let p = &self.pending[i].1;
        if now.saturating_sub(p.created) >= PENDING_TTL_SECS {
            self.pending.remove(i);
            return Ok(None);
        }
        let mut next = self.grants.clone();
        next.resolve(&p.app, &p.name, &p.ask, allow, now);
        self.write_grants(&next)?;
        self.grants = next;
        let (_, p) = self.pending.remove(i);
        let event = if allow {
            "grant.allowed"
        } else {
            "grant.denied"
        };
        let classes = p.ask.classes.iter().map(Value::str).collect();
        let more = [
            ("app", audit::name(&p.app)),
            ("classes", Value::Arr(classes)),
            ("agent", Value::Bool(p.ask.agent)),
        ];
        self.audit.write(event, &more);
        Ok(Some(p.waiters.iter().filter_map(Weak::upgrade).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slyyd_parse() {
        assert_eq!(
            Slyyd::parse("vm.example.com:7443"),
            Some(Slyyd {
                host: "vm.example.com".into(),
                port: 7443
            })
        );
        assert!(Slyyd::parse("vm.example.com").is_none());
        assert!(Slyyd::parse("vm:0").is_none());
        assert!(Slyyd::parse("bad host:1").is_none());
        assert_eq!(
            Slyyd::parse("VM.example.com:7443").unwrap().to_string(),
            "vm.example.com:7443"
        );
        assert!(Slyyd::parse("https://vm:1").is_none());
    }

    fn writer() -> Writer {
        let (a, _b) = UnixStream::pair().unwrap();
        Arc::new(Mutex::new(BufWriter::new(a)))
    }

    #[test]
    fn pending_and_persistence() {
        let dir = std::env::temp_dir().join(format!("haven-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let ask = Ask {
            classes: vec!["fast".into()],
            agent: false,
        };
        let (w1, w2) = (writer(), writer());
        let a = s.add_pending("exe:/x", "X", ask.clone(), &w1);
        let b = s.add_pending("exe:/x", "X", ask.clone(), &w2);
        let c = s.add_pending("exe:/x", "X", ask.clone(), &w2);
        assert_eq!(a, b, "identical requests share one prompt");
        assert_eq!(b, c);
        let waiters = s.decide(&a, true).unwrap().unwrap();
        assert_eq!(waiters.len(), 2, "each connection notified once");
        assert!(s.decide(&a, true).unwrap().is_none());
        s.set_slyyd(Slyyd::parse("vm:9000")).unwrap();
        let paired = Paired {
            url: "wss://dart.example.com/v1/racp/ws".into(),
            spki: Some([3; 32]),
            spki_next: None,
            device_id: "d1".into(),
        };
        s.set_paired(Some(paired.clone())).unwrap();
        let back = State::load(dir.clone()).unwrap();
        assert!(back.grants.allows_class("exe:/x", "fast"));
        assert_eq!(back.slyyd, Slyyd::parse("vm:9000"));
        assert_eq!(back.paired, Some(paired));
        assert_eq!(
            back.endpoint().as_deref(),
            Some("dart.example.com"),
            "pairing wins"
        );
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!text.contains("pdt1."), "no token in files");
        let mode = std::fs::metadata(dir.join("grants.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_config_is_an_error() {
        let dir = std::env::temp_dir().join(format!("haven-state-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{not json").unwrap();
        assert!(State::load(dir.clone()).is_err());
        std::fs::write(
            dir.join("config.json"),
            r#"{"version":1,"slyyd":"bad host"}"#,
        )
        .unwrap();
        assert!(State::load(dir.clone()).is_err());
        std::fs::write(dir.join("config.json"), r#"{"version":1,"slyyd":null}"#).unwrap();
        assert!(State::load(dir.clone()).unwrap().slyyd.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closed_connections_are_not_kept_alive() {
        let dir = std::env::temp_dir().join(format!("haven-state-weak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let ask = Ask {
            classes: vec!["vision".into()],
            agent: false,
        };
        let w = writer();
        let id = s.add_pending("exe:/y", "Y", ask, &w);
        drop(w);
        // The request survives the app; the connection does not.
        assert!(s.decide(&id, true).unwrap().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_is_capped() {
        let dir = std::env::temp_dir().join(format!("haven-state-cap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let w = writer();
        for i in 0..(MAX_PENDING + 10) {
            let ask = Ask {
                classes: vec!["fast".into()],
                agent: false,
            };
            s.add_pending(&format!("exe:/app{i}"), "A", ask, &w);
        }
        assert!(s.pending.len() <= MAX_PENDING);
        assert_eq!(s.pending.first().unwrap().0, "r11", "oldest dropped first");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_write_changes_nothing() {
        let dir = std::env::temp_dir().join(format!("haven-state-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let ask = Ask {
            classes: vec!["smart".into()],
            agent: false,
        };
        let w = writer();
        let id = s.add_pending("exe:/z", "Z", ask, &w);
        // A directory where grants.json's temp file must go makes the write fail.
        std::fs::create_dir_all(dir.join("grants.tmp")).unwrap();
        assert!(s.decide(&id, true).is_err());
        assert!(!s.grants.allows_class("exe:/z", "smart"), "not applied");
        assert_eq!(s.pending.len(), 1, "request still open");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
