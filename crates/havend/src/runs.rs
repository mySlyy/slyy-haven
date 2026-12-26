//! App runs over the Slyyd link: haven.v1.1 `assist/*` (hub ADR 0008, specs
//! 002 and 003). Each run is one ephemeral RACP session
//! with one turn; `run_id` is the turn's id.
//!
//! Haven keeps no prompt or answer: what the I/O thread takes from one side
//! it passes to the other. It enforces what does not depend on Slyyd: the
//! grant (server.rs) and whose run it is.

use crate::link::{answer_error, unavailable, Inner, Kind, Link, Out, WeakWriter, CALL_TIMEOUT};
use crate::state::Writer;
use haven_core::assist::{self, Progress};
use haven_core::json::Value;
use haven_core::proto::{self, error_code as code, notification, LinkStatusState as LS};
use haven_core::racp::{self, method as rm};
use haven_core::rpc::{self, RpcError};
use std::sync::Arc;
use std::time::Instant;

/// The request a run is waiting for.
pub enum Step {
    Session,
    Turn,
}

pub struct Run {
    key: u64,
    conn: u64,
    w: WeakWriter,
    app: String,
    /// The `assist/run` request, until it is answered.
    id: Option<Value>,
    /// What the run was asked, until it is sent.
    ask: Option<proto::AssistRunParams>,
    session: Option<String>,
    run_id: Option<String>,
    /// Being cancelled.
    stopped: bool,
    progress: Progress,
}

impl Run {
    /// Answer `assist/run`, once.
    fn answer(&mut self, r: Result<String, RpcError>, out: &mut Out) {
        if let (Some(id), Some(w)) = (self.id.take(), self.w.upgrade()) {
            let msg = match r {
                Ok(run_id) => rpc::result(id, proto::AssistRunResult { run_id }.to_json()),
                Err(e) => rpc::error(id, e),
            };
            out.push((w, msg));
        }
    }
}

fn revoked() -> RpcError {
    RpcError::new(code::GRANT_DENIED, "the agent grant was revoked")
}

fn id_of(r: &Value, key: &str) -> Option<String> {
    let id = r.get(key)?.get("id")?.as_str()?;
    (!id.is_empty()).then(|| id.to_string())
}

impl Inner {
    fn step(&mut self, salt: &str, key: u64, method: &str, params: Vec<(String, Value)>, s: Step) {
        let deadline = Instant::now() + CALL_TIMEOUT;
        self.enqueue(salt, method, params, deadline, Kind::Run(key, s));
    }

    fn cancel_run(&mut self, salt: &str, run_id: &str, reply: Option<(WeakWriter, Value)>) {
        let params = vec![("turnId".into(), Value::str(run_id))];
        let deadline = Instant::now() + CALL_TIMEOUT;
        self.enqueue(
            salt,
            rm::TURN_CANCEL,
            params,
            deadline,
            Kind::CancelRun(reply),
        );
    }

    /// Slyyd answered (or did not answer in time) one of a run's requests:
    /// send the next one, or tell the app its run id.
    pub fn run_step(
        &mut self,
        salt: &str,
        key: u64,
        step: Step,
        res: Result<&Value, racp::RemoteError>,
        out: &mut Out,
    ) {
        let Some(i) = self.runs.iter().position(|r| r.key == key) else {
            return;
        };
        let bad = || RpcError::new(code::PROVIDER_ERROR, "Slyyd sent no valid answer");
        let run = &mut self.runs[i];
        let next = match (step, res) {
            (_, Err(e)) => Err(answer_error(assist::run_error(&e))),
            (Step::Turn, Ok(r)) => match id_of(r, "turn") {
                None => Err(bad()),
                Some(id) if run.stopped => {
                    self.cancel_run(salt, &id, None);
                    Err(revoked())
                }
                Some(id) => {
                    run.run_id = Some(id.clone());
                    run.answer(Ok(id), out);
                    if run.progress.over {
                        self.runs.remove(i);
                    }
                    return;
                }
            },
            (_, Ok(_)) if run.stopped => Err(revoked()),
            (Step::Session, Ok(r)) => match (id_of(r, "session"), &run.ask) {
                (Some(ses), Some(ask)) => {
                    run.session = Some(ses.clone());
                    Ok(turn(ses, ask))
                }
                _ => Err(bad()),
            },
        };
        match next {
            Ok((method, params, step)) => {
                if matches!(step, Step::Turn) {
                    self.runs[i].ask = None;
                }
                self.step(salt, key, method, params, step);
            }
            Err(e) => self.runs.remove(i).answer(Err(e), out),
        }
    }

    /// A `session/event`: what the app hears of it.
    pub fn run_event(&mut self, p: &Value, out: &mut Out) {
        let ses = p.get("sessionId").and_then(Value::as_str);
        let Some(i) = self.run_of(ses) else { return };
        let run = &mut self.runs[i];
        let turn = p.get("turnId").and_then(Value::as_str);
        // Events may come before the answer to turn/start.
        let Some(id) = run.run_id.clone().or(turn.map(str::to_string)) else {
            return;
        };
        if run.progress.over {
            return;
        }
        let events = run.progress.events(&id, p);
        if let Some(w) = run.w.upgrade() {
            for e in events {
                let note = rpc::notification(notification::ASSIST_EVENT, e);
                out.push((w.clone(), note));
            }
        }
        if run.progress.over && run.id.is_none() {
            self.runs.remove(i);
        }
    }

    fn run_of(&self, session: Option<&str>) -> Option<usize> {
        self.runs
            .iter()
            .position(|r| r.session.is_some() && r.session.as_deref() == session)
    }

    /// Stop every run `pick` chooses. The ones Slyyd has not named yet are
    /// cancelled when it does.
    fn stop(&mut self, salt: &str, forget: bool, pick: impl Fn(&Run) -> bool) -> bool {
        let mut ids = Vec::new();
        self.runs.retain_mut(|r| {
            if !pick(r) || r.stopped {
                return true;
            }
            r.stopped = true;
            ids.extend(r.run_id.clone());
            !(forget && r.run_id.is_some())
        });
        for id in &ids {
            self.cancel_run(salt, id, None);
        }
        !ids.is_empty()
    }

    /// The link is lost: every run ends with an error.
    pub fn fail_runs(&mut self, gone: &dyn Fn() -> proto::Error, out: &mut Out) {
        for mut r in std::mem::take(&mut self.runs) {
            if r.id.is_some() {
                r.answer(Err(answer_error(gone())), out);
            } else if let (Some(id), Some(w)) = (r.run_id, r.w.upgrade()) {
                let e = Value::obj([
                    ("run_id", Value::Str(id)),
                    ("kind", Value::str("error")),
                    ("error", gone().to_json()),
                ]);
                out.push((w, rpc::notification(notification::ASSIST_EVENT, e)));
            }
        }
    }
}

type Next = (&'static str, Vec<(String, Value)>, Step);

fn turn(session: String, ask: &proto::AssistRunParams) -> Next {
    let params = assist::turn(&session, &ask.prompt, ask.context.as_ref());
    (rm::TURN_START, params, Step::Turn)
}

impl Link {
    /// `assist/run`, `size` bytes long on the wire. `Ok` means the I/O thread
    /// answers request `id` on `w`.
    pub fn run_agent(
        &self,
        conn: u64,
        w: &Writer,
        id: Value,
        app: &str,
        ask: proto::AssistRunParams,
        size: usize,
    ) -> Result<(), RpcError> {
        let mut g = self.inner.lock().unwrap();
        if g.state != LS::Connected {
            return Err(unavailable(format!("Slyyd link is {}", g.state.as_str())));
        }
        if !g.serves_runs {
            return Err(RpcError::new(
                code::METHOD_NOT_FOUND,
                "this Slyyd does not serve app runs yet",
            ));
        }
        // Bigger than Slyyd takes: refuse here instead of losing the link.
        if size + 4096 > g.max_frame {
            let max = g.max_frame;
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                format!("request too large for Slyyd ({size} > {max} bytes)"),
            ));
        }
        g.next_id += 1;
        let key = g.next_id;
        let params = assist::session(&ask.agent, app);
        g.runs.push(Run {
            key,
            conn,
            w: Arc::downgrade(w),
            app: app.to_string(),
            id: Some(id),
            ask: Some(ask),
            session: None,
            run_id: None,
            stopped: false,
            progress: Progress::default(),
        });
        g.step(&self.salt, key, rm::SESSION_CREATE, params, Step::Session);
        drop(g);
        self.wake();
        Ok(())
    }

    /// `assist/cancel`: `Some(result)` to answer now, `None` when the I/O
    /// thread answers after Slyyd did. A run that ended, or is another app's,
    /// needs no cancelling.
    pub fn cancel_agent(
        &self,
        conn: u64,
        w: &Writer,
        id: Option<Value>,
        run_id: &str,
    ) -> Option<Value> {
        let mut g = self.inner.lock().unwrap();
        let mine = |r: &&mut Run| r.conn == conn && r.run_id.as_deref() == Some(run_id);
        let Some(run) = g.runs.iter_mut().find(mine) else {
            return Some(Value::Obj(Vec::new()));
        };
        run.stopped = true;
        g.cancel_run(&self.salt, run_id, id.map(|id| (Arc::downgrade(w), id)));
        drop(g);
        self.wake();
        None
    }

    /// An app connection closed: cancel its runs (hub spec 003, H3).
    pub fn runs_gone(&self, conn: u64) {
        self.stop_runs(true, |r| r.conn == conn);
    }

    /// The user took an app's grant back: its runs stop too.
    pub fn grant_revoked(&self, app: &str) {
        self.stop_runs(false, |r| r.app == app);
    }

    fn stop_runs(&self, forget: bool, pick: impl Fn(&Run) -> bool) {
        let mut g = self.inner.lock().unwrap();
        let wake = g.stop(&self.salt, forget, pick);
        drop(g);
        if wake {
            self.wake();
        }
    }
}
