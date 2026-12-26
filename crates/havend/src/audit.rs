//! `audit.jsonl` in the state folder: one line per pairing, consent decision
//! and relayed or refused app tool (hub spec 002, rule 10). It names devices,
//! apps, agents and tools, never what was said, and stays on this computer:
//! sending it anywhere is not decided (P10).

use crate::state;
use haven_core::json::Value;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

/// Names in an event are cut here: Slyyd chooses some of them.
const MAX_NAME: usize = 128;

pub struct Audit {
    path: PathBuf,
    lock: Mutex<()>,
}

/// A name as an event carries it.
pub fn name(s: &str) -> Value {
    Value::Str(s.chars().take(MAX_NAME).collect())
}

impl Audit {
    pub fn new(path: PathBuf) -> Audit {
        Audit {
            path,
            lock: Mutex::new(()),
        }
    }

    /// Append one event. A full disk must not stop Haven, so a failure is
    /// logged and nothing else.
    pub fn write<const N: usize>(&self, event: &str, more: [(&str, Value); N]) {
        let mut v = vec![
            ("at".to_string(), Value::Num(state::now() as f64)),
            ("event".to_string(), Value::str(event)),
        ];
        v.extend(more.map(|(k, x)| (k.to_string(), x)));
        let line = Value::Obj(v).to_json() + "\n";
        let _guard = self.lock.lock().unwrap();
        if let Err(e) = self.append(&line) {
            eprintln!("havend: could not write {}: {e}", self.path.display());
        }
    }

    fn append(&self, line: &str) -> io::Result<()> {
        let mut o = std::fs::OpenOptions::new();
        o.append(true).create(true);
        o.mode(0o600);
        o.open(&self.path)?.write_all(line.as_bytes())
    }
}
