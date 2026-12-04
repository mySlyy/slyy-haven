//! Per-app grants (spec G1/G2): which model classes an app may use and
//! whether it may reach Slyyd agents. Pure logic + JSON persistence format;
//! the daemon owns the file and the locking.

use crate::json::{self, Value};
use crate::proto;

pub const CLASSES: &[&str] = &["fast", "smart", "vision", "embed"];
/// After a denial, a new request from the same app is refused without asking
/// again for this long (spec G1: "not in a loop").
pub const DENY_COOLDOWN_SECS: u64 = 24 * 3600;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppGrant {
    pub name: String,
    pub classes: Vec<String>,
    pub agent: bool,
    /// Unix seconds of the last denial, 0 if none.
    pub denied_at: u64,
}

/// What an app asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ask {
    pub classes: Vec<String>,
    pub agent: bool,
}

impl Ask {
    /// `grants/request` params: shape from the contract (`proto::Ask`), then the
    /// rules the generator leaves to the receiver (known class, at least one ask).
    pub fn from_params(p: &Value) -> Result<Ask, String> {
        let wire = proto::Ask::from_json(p).map_err(|e| e.to_string())?;
        let mut classes: Vec<String> = Vec::new();
        for c in wire.classes.unwrap_or_default() {
            if matches!(c, proto::ModelClass::Unknown(_)) {
                return Err("unknown class".into());
            }
            // Duplicates dropped (contract: uniqueItems).
            if !classes.iter().any(|x| x == c.as_str()) {
                classes.push(c.as_str().to_string());
            }
        }
        let agent = wire.agent.unwrap_or(false);
        if classes.is_empty() && !agent {
            return Err("ask for at least one class or agent access".into());
        }
        Ok(Ask { classes, agent })
    }

    /// Wire form for `grants/list` (pending items).
    pub fn to_proto(&self) -> proto::Ask {
        proto::Ask {
            classes: Some(
                self.classes
                    .iter()
                    .map(|c| proto::ModelClass::parse(c))
                    .collect(),
            ),
            agent: Some(self.agent),
        }
    }

    pub fn to_value(&self) -> Value {
        Value::obj([
            (
                "classes",
                Value::Arr(self.classes.iter().map(|c| Value::str(c.clone())).collect()),
            ),
            ("agent", Value::Bool(self.agent)),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Everything asked for is already granted.
    Granted,
    /// Recently denied: refuse without prompting.
    Denied,
    /// Needs the user's consent.
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Store {
    /// Keyed by app identity (e.g. "team:ABCDE12345/ai.slyy.mailr").
    pub apps: Vec<(String, AppGrant)>,
}

impl Store {
    pub fn get(&self, app: &str) -> Option<&AppGrant> {
        self.apps.iter().find(|(k, _)| k == app).map(|(_, g)| g)
    }

    fn entry(&mut self, app: &str, name: &str) -> &mut AppGrant {
        if let Some(i) = self.apps.iter().position(|(k, _)| k == app) {
            return &mut self.apps[i].1;
        }
        self.apps.push((
            app.to_string(),
            AppGrant {
                name: name.to_string(),
                ..Default::default()
            },
        ));
        &mut self.apps.last_mut().unwrap().1
    }

    pub fn allows_class(&self, app: &str, class: &str) -> bool {
        self.get(app)
            .is_some_and(|g| g.classes.iter().any(|c| c == class))
    }

    pub fn allows_agent(&self, app: &str) -> bool {
        self.get(app).is_some_and(|g| g.agent)
    }

    pub fn decide(&self, app: &str, ask: &Ask, now: u64) -> Decision {
        let Some(g) = self.get(app) else {
            return Decision::Ask;
        };
        let covered = ask.classes.iter().all(|c| g.classes.contains(c)) && (!ask.agent || g.agent);
        if covered {
            Decision::Granted
        } else if g.denied_at != 0 && now.saturating_sub(g.denied_at) < DENY_COOLDOWN_SECS {
            Decision::Denied
        } else {
            Decision::Ask
        }
    }

    /// Record the user's answer to a consent prompt.
    pub fn resolve(&mut self, app: &str, name: &str, ask: &Ask, allow: bool, now: u64) {
        let g = self.entry(app, name);
        if allow {
            for c in &ask.classes {
                if !g.classes.contains(c) {
                    g.classes.push(c.clone());
                }
            }
            g.agent |= ask.agent;
            g.denied_at = 0;
        } else {
            g.denied_at = now;
        }
    }

    /// Remove all grants of an app (spec G2: revoke takes effect on the next call).
    pub fn revoke(&mut self, app: &str) -> bool {
        let before = self.apps.len();
        self.apps.retain(|(k, _)| k != app);
        before != self.apps.len()
    }

    pub fn to_json(&self) -> String {
        let apps = self
            .apps
            .iter()
            .map(|(k, g)| {
                (
                    k.clone(),
                    Value::obj([
                        ("name", Value::str(g.name.clone())),
                        (
                            "classes",
                            Value::Arr(g.classes.iter().map(|c| Value::str(c.clone())).collect()),
                        ),
                        ("agent", Value::Bool(g.agent)),
                        ("denied_at", Value::Num(g.denied_at as f64)),
                    ]),
                )
            })
            .collect();
        Value::obj([("version", Value::Num(1.0)), ("apps", Value::Obj(apps))]).to_json()
    }

    pub fn from_json(s: &str) -> Result<Store, &'static str> {
        let v = json::parse(s).map_err(|_| "grants file is not JSON")?;
        if v.get("version").and_then(Value::as_f64) != Some(1.0) {
            return Err("unsupported grants file version");
        }
        let Some(Value::Obj(apps)) = v.get("apps") else {
            return Err("grants file lacks apps");
        };
        let mut store = Store::default();
        for (k, g) in apps {
            let classes = g
                .get("classes")
                .and_then(Value::as_arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Value::as_str)
                .filter(|c| CLASSES.contains(c))
                .map(str::to_string)
                .collect();
            store.apps.push((
                k.clone(),
                AppGrant {
                    name: g
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    classes,
                    agent: g.get("agent").and_then(Value::as_bool).unwrap_or(false),
                    denied_at: g
                        .get("denied_at")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        .max(0.0) as u64,
                },
            ));
        }
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    const MAILR: &str = "team:ABCDE12345/ai.slyy.mailr";

    #[test]
    fn ask_parsing() {
        let a =
            Ask::from_params(&parse(r#"{"classes":["fast","fast","smart"]}"#).unwrap()).unwrap();
        assert_eq!(a.classes, vec!["fast", "smart"]);
        assert!(!a.agent);
        assert!(Ask::from_params(&parse(r#"{"classes":["huge"]}"#).unwrap()).is_err());
        assert!(Ask::from_params(&parse(r#"{}"#).unwrap()).is_err());
        assert!(
            Ask::from_params(&parse(r#"{"agent":true}"#).unwrap())
                .unwrap()
                .agent
        );
    }

    #[test]
    fn grant_deny_cooldown_revoke() {
        let mut s = Store::default();
        let fast = Ask {
            classes: vec!["fast".into()],
            agent: false,
        };
        assert_eq!(s.decide(MAILR, &fast, 100), Decision::Ask);
        s.resolve(MAILR, "Slyy Mailr", &fast, false, 100);
        assert_eq!(s.decide(MAILR, &fast, 200), Decision::Denied);
        assert_eq!(
            s.decide(MAILR, &fast, 100 + DENY_COOLDOWN_SECS),
            Decision::Ask
        );
        s.resolve(MAILR, "Slyy Mailr", &fast, true, 300);
        assert_eq!(s.decide(MAILR, &fast, 301), Decision::Granted);
        assert!(s.allows_class(MAILR, "fast"));
        assert!(!s.allows_class(MAILR, "smart"));
        assert!(!s.allows_agent(MAILR));
        // Asking for more than granted needs consent again.
        let more = Ask {
            classes: vec!["fast".into(), "smart".into()],
            agent: false,
        };
        assert_eq!(s.decide(MAILR, &more, 302), Decision::Ask);
        assert!(s.revoke(MAILR));
        assert!(!s.allows_class(MAILR, "fast"));
    }

    #[test]
    fn persistence_roundtrip() {
        let mut s = Store::default();
        s.resolve(
            MAILR,
            "Slyy \"Mailr\"",
            &Ask {
                classes: vec!["vision".into()],
                agent: true,
            },
            true,
            5,
        );
        let back = Store::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
        assert!(Store::from_json("{}").is_err());
        assert!(Store::from_json(r#"{"version":2,"apps":{}}"#).is_err());
        // Unknown classes in a tampered file are dropped, not trusted.
        let t =
            Store::from_json(r#"{"version":1,"apps":{"x":{"classes":["smart","root"]}}}"#).unwrap();
        assert_eq!(t.get("x").unwrap().classes, vec!["smart"]);
    }
}
