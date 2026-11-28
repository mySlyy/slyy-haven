//! Shared daemon state: grants (persisted), pending consent requests, config.
//! Files hold no secrets. Writes are atomic (temp + rename), mode 0600.

use haven_core::grants::{Ask, Store};
use haven_core::json::{self, Value};
use std::collections::HashMap;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Called when a pending request is decided (allowed?).
pub type Notify = Box<dyn FnOnce(bool) + Send>;

pub struct Pending {
    pub app: String,
    pub name: String,
    pub ask: Ask,
    notify: Vec<Notify>,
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
        let ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-');
        ok.then(|| Slyyd {
            host: host.to_ascii_lowercase(),
            port,
        })
    }
}

pub struct State {
    dir: PathBuf,
    pub grants: Store,
    pub pending: HashMap<String, Pending>,
    next_id: u64,
    pub slyyd: Option<Slyyd>,
}

pub type Shared = Arc<Mutex<State>>;

fn write_atomic(path: &Path, data: &str) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(data.as_bytes())?;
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
        let slyyd = match std::fs::read_to_string(dir.join("config.json")) {
            Ok(s) => json::parse(&s).ok().and_then(|v| {
                v.get("slyyd")
                    .and_then(Value::as_str)
                    .and_then(Slyyd::parse)
            }),
            Err(_) => None,
        };
        Ok(State {
            dir,
            grants,
            pending: HashMap::new(),
            next_id: 0,
            slyyd,
        })
    }

    pub fn save_grants(&self) -> io::Result<()> {
        write_atomic(&self.dir.join("grants.json"), &self.grants.to_json())
    }

    pub fn set_slyyd(&mut self, s: Option<Slyyd>) -> io::Result<()> {
        let v = match &s {
            Some(s) => Value::str(format!("{}:{}", s.host, s.port)),
            None => Value::Null,
        };
        write_atomic(
            &self.dir.join("config.json"),
            &Value::obj([("version", Value::Num(1.0)), ("slyyd", v)]).to_json(),
        )?;
        self.slyyd = s;
        Ok(())
    }

    /// Queue a consent request; an identical open request is reused.
    pub fn add_pending(&mut self, app: &str, name: &str, ask: Ask, notify: Notify) -> String {
        if let Some((id, p)) = self
            .pending
            .iter_mut()
            .find(|(_, p)| p.app == app && p.ask == ask)
        {
            p.notify.push(notify);
            return id.clone();
        }
        self.next_id += 1;
        let id = format!("r{}", self.next_id);
        self.pending.insert(
            id.clone(),
            Pending {
                app: app.to_string(),
                name: name.to_string(),
                ask,
                notify: vec![notify],
            },
        );
        id
    }

    /// Apply the user's decision. Returns false for an unknown request id.
    pub fn decide(&mut self, id: &str, allow: bool) -> io::Result<bool> {
        let Some(p) = self.pending.remove(id) else {
            return Ok(false);
        };
        self.grants.resolve(&p.app, &p.name, &p.ask, allow, now());
        self.save_grants()?;
        for n in p.notify {
            n(allow);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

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
        assert!(Slyyd::parse("https://vm:1").is_none());
    }

    #[test]
    fn pending_and_persistence() {
        let dir = std::env::temp_dir().join(format!("haven-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = State::load(dir.clone()).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let ask = Ask {
            classes: vec!["fast".into()],
            agent: false,
        };
        let h = hits.clone();
        let a = s.add_pending(
            "exe:/x",
            "X",
            ask.clone(),
            Box::new(move |ok| {
                assert!(ok);
                h.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let h = hits.clone();
        let b = s.add_pending(
            "exe:/x",
            "X",
            ask,
            Box::new(move |_| {
                h.fetch_add(1, Ordering::SeqCst);
            }),
        );
        assert_eq!(a, b, "identical requests share one prompt");
        assert!(s.decide(&a, true).unwrap());
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert!(!s.decide(&a, true).unwrap());
        s.set_slyyd(Slyyd::parse("vm:9000")).unwrap();
        let back = State::load(dir.clone()).unwrap();
        assert!(back.grants.allows_class("exe:/x", "fast"));
        assert_eq!(back.slyyd, Slyyd::parse("vm:9000"));
        let mode = std::fs::metadata(dir.join("grants.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
