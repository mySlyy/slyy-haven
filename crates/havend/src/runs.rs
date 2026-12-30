//! App runs over the Slyyd link: haven.v1.1 `assist/*` and `app_tools/call`
//! (hub ADR 0008, specs 002 and 003). Each run is one ephemeral RACP session
//! with one turn; `run_id` is the turn's id.
//!
//! Haven keeps no prompt, answer or tool result: what the I/O thread takes
//! from one side it passes to the other. It enforces what does not depend on
//! Slyyd: the grant (server.rs), whose run it is, and that an app is only
//! asked for tools it listed in that run.

use crate::audit::{self, Audit};
use crate::link::{answer_error, deliver, Inner, Kind, Link, Out, WeakWriter, CALL_TIMEOUT};
use crate::state::Writer;
use haven_core::assist::{self, Progress};
use haven_core::json::Value;
use haven_core::proto::{
    self, error_code as code, notification, server_request, LinkStatusState as LS,
};
use haven_core::racp::{self, method as rm};
use haven_core::rpc::{self, RpcError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Runs one app may have open. Slyyd allows 4 in all by default, so one app
/// alone cannot keep the others out.
const MAX_RUNS_PER_APP: usize = 3;
/// How long a turn that was never confirmed is watched for, to cancel it.
const FORGET_AFTER: Duration = Duration::from_secs(600);

/// The request a run is waiting for.
pub enum Step {
    Session,
    Tools,
    Turn,
}

pub struct Run {
    key: u64,
    conn: u64,
    w: WeakWriter,
    app: String,
    agent: String,
    /// The `assist/run` request, until it is answered.
    id: Option<Value>,
    /// What the run was asked, until it is sent.
    ask: Option<proto::AssistRunParams>,
    /// The tools the app listed, by name.
    tools: Vec<String>,
    session: Option<String>,
    run_id: Option<String>,
    /// Being cancelled: the app is asked for nothing more. Without a `run_id`
    /// yet, the run is kept only to cancel its turn once Slyyd names it.
    stopped: bool,
    /// Nobody expects an answer to its `turn/start` any more; it goes then.
    forget_at: Option<Instant>,
    progress: Progress,
    /// Open `app_tools/call`s: the id the app has, and Slyyd's.
    calls: Vec<(String, Value)>,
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

    /// One line about a tool of this run. Slyyd's own audit names the same
    /// session.
    fn audit(&self, audit: &Audit, event: &str, more: (&str, Value)) {
        let session = self.session.as_deref().map_or(Value::Null, audit::name);
        let who = [
            ("app", audit::name(&self.app)),
            ("agent", audit::name(&self.agent)),
            ("session", session),
            more,
        ];
        audit.write(event, &who);
    }

    /// The app hears nothing after this.
    fn end(&mut self, e: proto::Error, out: &mut Out) {
        if self.id.is_some() {
            self.answer(Err(answer_error(e)), out);
        } else if let (Some(id), Some(w), false) =
            (&self.run_id, self.w.upgrade(), self.progress.over)
        {
            let e = Value::obj([
                ("run_id", Value::str(id.as_str())),
                ("kind", Value::str("error")),
                ("error", e.to_json()),
            ]);
            out.push((w, rpc::notification(notification::ASSIST_EVENT, e)));
        }
        self.progress.over = true;
    }
}

fn revoked() -> proto::Error {
    proto::Error {
        code: code::GRANT_DENIED,
        message: "the agent grant was revoked".into(),
        data: None,
    }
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
        if run.stopped {
            self.runs.remove(i);
            if let (Step::Turn, Some(id)) = (step, res.ok().and_then(|r| id_of(r, "turn"))) {
                self.cancel_run(salt, &id, None);
            }
            return;
        }
        if let Step::Tools = step {
            match &res {
                Ok(_) => {
                    let tools = run.tools.iter().map(|t| audit::name(t)).collect();
                    let tools = ("tools", Value::Arr(tools));
                    run.audit(&self.audit, "tools.advertised", tools);
                }
                Err(e) => {
                    let code = ("code", audit::name(&e.code));
                    run.audit(&self.audit, "tools.refused", code);
                }
            }
        }
        let next = match (step, res) {
            (_, Err(e)) => Err(answer_error(assist::run_error(&e))),
            (Step::Turn, Ok(r)) => match id_of(r, "turn") {
                None => Err(bad()),
                Some(id) => {
                    run.run_id = Some(id.clone());
                    run.answer(Ok(id), out);
                    if run.progress.over {
                        self.runs.remove(i);
                    }
                    return;
                }
            },
            (Step::Session, Ok(r)) => match (id_of(r, "session"), &run.ask) {
                (Some(ses), Some(ask)) => {
                    run.session = Some(ses.clone());
                    match ask.tools.as_deref() {
                        Some(tools) if !tools.is_empty() => Ok((
                            rm::TOOLS_ADVERTISE,
                            assist::advertise(&ses, tools),
                            Step::Tools,
                        )),
                        _ => Ok(turn(ses, ask)),
                    }
                }
                _ => Err(bad()),
            },
            (Step::Tools, Ok(_)) => match (run.session.clone(), &run.ask) {
                (Some(ses), Some(ask)) => Ok(turn(ses, ask)),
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

    /// Slyyd did not answer in time. A turn it may have started anyway must
    /// not go on without an app: it is cancelled at its first event.
    pub fn run_unanswered(
        &mut self,
        salt: &str,
        key: u64,
        step: Step,
        e: racp::RemoteError,
        out: &mut Out,
    ) {
        match self.runs.iter_mut().find(|r| r.key == key) {
            Some(run) if matches!(step, Step::Turn) => {
                run.stopped = true;
                run.forget_at = Some(Instant::now() + FORGET_AFTER);
                run.end(assist::run_error(&e), out);
            }
            _ => self.run_step(salt, key, step, Err(e), out),
        }
    }

    /// A `session/event`: what the app hears of it.
    pub fn run_event(&mut self, salt: &str, p: &Value, out: &mut Out) {
        let ses = p.get("sessionId").and_then(Value::as_str);
        let Some(i) = self.run_of(ses) else { return };
        let run = &mut self.runs[i];
        let turn = p.get("turnId").and_then(Value::as_str);
        // Events may come before the answer to turn/start.
        let Some(id) = run.run_id.clone().or(turn.map(str::to_string)) else {
            return;
        };
        if run.stopped && run.run_id.is_none() {
            self.runs.remove(i);
            return self.cancel_run(salt, &id, None);
        }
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

    /// `tool/execute`: ask the app, if it is there and listed the tool. A
    /// refusal is a failed tool, so the agent can go on without it.
    pub fn tool_execute(&mut self, id: Value, p: &Value, out: &mut Out) {
        let get = |k: &str| p.get(k).and_then(Value::as_str);
        let name = get("toolName").unwrap_or_default();
        let of = self.run_of(get("sessionId"));
        let to = of.and_then(|i| {
            let r = &self.runs[i];
            let run_id = r.run_id.as_deref().or(get("turnId"))?.to_string();
            let ask = !r.stopped && !r.progress.over && r.tools.iter().any(|t| t == name);
            Some((i, run_id, r.w.upgrade().filter(|_| ask)?))
        });
        let tool = ("tool", audit::name(name));
        let Some((i, run_id, w)) = to else {
            match of {
                Some(i) => self.runs[i].audit(&self.audit, "tool.refused", tool),
                None => self.audit.write("tool.refused", &[tool]),
            }
            let failed = assist::tool_text("TOOL_FAILED: the app does not offer this tool", true);
            self.queue.push(rpc::result(id, failed));
            return;
        };
        self.next_id += 1;
        let ask = format!("t{}", self.next_id);
        let empty = Value::Obj(Vec::new());
        let args = p.get("args").filter(|a| matches!(a, Value::Obj(_)));
        let params = Value::obj([
            ("run_id", Value::Str(run_id)),
            ("name", Value::str(name)),
            ("arguments", args.cloned().unwrap_or(empty)),
        ]);
        let msg = rpc::request_with(
            Value::str(ask.as_str()),
            server_request::APP_TOOLS_CALL,
            params,
        );
        out.push((w, msg));
        self.runs[i].audit(&self.audit, "tool.relayed", tool);
        self.runs[i].calls.push((ask, id));
    }

    /// Tools the app was asked for and will not answer any more.
    fn fail_calls(&mut self, calls: Vec<(String, Value)>) {
        for (_, id) in calls {
            let failed = assist::tool_text("TOOL_FAILED: the run was stopped", true);
            self.queue.push(rpc::result(id, failed));
        }
    }

    /// End every run `pick` chooses, here and at Slyyd. The ones Slyyd has not
    /// named yet are cancelled when it does.
    fn stop(&mut self, salt: &str, out: &mut Out, pick: impl Fn(&Run) -> bool) {
        let (mut ids, mut calls) = (Vec::new(), Vec::new());
        self.runs.retain_mut(|r| {
            if !pick(r) {
                return true;
            }
            if !r.stopped {
                ids.extend(r.run_id.clone());
            }
            r.stopped = true;
            calls.append(&mut r.calls);
            r.end(revoked(), out);
            r.run_id.is_none()
        });
        for id in ids {
            self.cancel_run(salt, &id, None);
        }
        self.fail_calls(calls);
    }

    /// The link is lost: every run ends with an error.
    pub fn fail_runs(&mut self, gone: &dyn Fn() -> proto::Error, out: &mut Out) {
        for mut r in std::mem::take(&mut self.runs) {
            r.end(gone(), out);
        }
    }
}

type Next = (&'static str, Vec<(String, Value)>, Step);

fn turn(session: String, ask: &proto::AssistRunParams) -> Next {
    let params = assist::turn(&session, &ask.prompt, ask.context.as_ref());
    (rm::TURN_START, params, Step::Turn)
}

impl Link {
    /// Whether the connected Slyyd serves app runs.
    pub fn serves_runs(&self) -> bool {
        let g = self.inner.lock().unwrap();
        g.state == LS::Connected && g.serves_runs
    }

    /// `assist/run`, `size` bytes long on the wire. `Ok` means the I/O thread
    /// answers request `id` on `w`.
    pub fn run_agent(
        &self,
        conn: u64,
        w: WeakWriter,
        id: Value,
        app: &str,
        ask: proto::AssistRunParams,
        size: usize,
    ) -> Result<(), RpcError> {
        let mut g = self.inner.lock().unwrap();
        if g.state != LS::Connected {
            return Err(self.not_now(g));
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
        let now = Instant::now();
        g.runs.retain(|r| !r.forget_at.is_some_and(|t| t <= now));
        let open = |r: &&Run| r.app == app && r.forget_at.is_none();
        if g.runs.iter().filter(open).count() >= MAX_RUNS_PER_APP {
            let e = RpcError::new(code::PROVIDER_ERROR, "this app has too many runs open");
            let hint = Value::str("RATE_LIMITED (retriable)");
            return Err(e.with_data(Value::obj([("hint", hint)])));
        }
        g.next_id += 1;
        let key = g.next_id;
        let params = assist::session(&ask.agent, app);
        let tools = ask.tools.iter().flatten().map(|t| t.name.clone()).collect();
        g.runs.push(Run {
            key,
            conn,
            w,
            app: app.to_string(),
            agent: ask.agent.clone(),
            id: Some(id),
            ask: Some(ask),
            tools,
            session: None,
            run_id: None,
            stopped: false,
            forget_at: None,
            progress: Progress::default(),
            calls: Vec::new(),
        });
        g.step(&self.salt, key, rm::SESSION_CREATE, params, Step::Session);
        drop(g);
        self.wake();
        // The grant may have gone between the caller's check and the run's
        // entry in the list, where a revocation looks for it.
        if !self.st.lock().unwrap().grants.allows_agent(app) {
            self.grant_revoked(app);
        }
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
        let calls = std::mem::take(&mut run.calls);
        g.cancel_run(&self.salt, run_id, id.map(|id| (Arc::downgrade(w), id)));
        g.fail_calls(calls);
        drop(g);
        self.wake();
        None
    }

    /// An app's response to `app_tools/call`. One nobody waits for (any more)
    /// is dropped (hub spec 003, T2).
    pub fn app_answer(&self, conn: u64, response: &Value) {
        let Some(id) = response.get("id").and_then(Value::as_str) else {
            return;
        };
        let mut g = self.inner.lock().unwrap();
        let call = g.runs.iter_mut().filter(|r| r.conn == conn).find_map(|r| {
            let i = r.calls.iter().position(|c| c.0 == id)?;
            Some(r.calls.remove(i).1)
        });
        let Some(racp_id) = call else { return };
        let mut msg = rpc::result(racp_id.clone(), assist::tool_result(response));
        if msg.len() > g.max_frame {
            let failed = assist::tool_text("TOOL_FAILED: the result is too large", true);
            msg = rpc::result(racp_id, failed);
        }
        g.queue.push(msg);
        drop(g);
        self.wake();
    }

    /// An app connection closed: cancel its runs (hub spec 003, H3). Nobody
    /// is left to tell.
    pub fn runs_gone(&self, conn: u64) {
        self.stop_runs(|r| r.conn == conn);
    }

    /// The user took an app's grant back: its runs stop too.
    pub fn grant_revoked(&self, app: &str) {
        deliver(self.stop_runs(|r| r.app == app));
    }

    fn stop_runs(&self, pick: impl Fn(&Run) -> bool) -> Out {
        let mut out = Vec::new();
        let mut g = self.inner.lock().unwrap();
        g.stop(&self.salt, &mut out, pick);
        let wake = !g.queue.is_empty();
        drop(g);
        if wake {
            self.wake();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use std::sync::{Mutex, Weak};

    const APP: &str = "exe:test";

    /// A connected link with one run asked for, and its state folder.
    fn asked(name: &str, granted: bool) -> (Arc<Link>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("haven-runs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if granted {
            let g = format!(
                r#"{{"version":1,"apps":{{"{APP}":{{"name":"T","classes":[],"agent":true,"denied_at":0}}}}}}"#
            );
            std::fs::write(dir.join("grants.json"), g).unwrap();
        }
        let link = Link::new(Arc::new(Mutex::new(State::load(dir.clone()).unwrap()))).unwrap();
        {
            let mut g = link.inner.lock().unwrap();
            g.state = LS::Connected;
            g.serves_runs = true;
        }
        run(&link, APP).unwrap();
        (link, dir)
    }

    fn run(link: &Link, app: &str) -> Result<(), RpcError> {
        let ask = haven_core::json::parse(r#"{"agent":"mailr","prompt":"Hi"}"#).unwrap();
        let ask = proto::AssistRunParams::from_json(&ask).unwrap();
        link.run_agent(1, Weak::new(), Value::Num(1.0), app, ask, 10)
    }

    /// `turn/start` of the first run got no answer in time.
    fn unanswered(link: &Link) {
        let mut g = link.inner.lock().unwrap();
        let key = g.runs[0].key;
        let e = racp::RemoteError {
            code: racp::error_code::AGENT_UNAVAILABLE.into(),
            message: "no answer".into(),
            retriable: true,
            trace_id: String::new(),
            details: None,
        };
        g.run_unanswered("", key, Step::Turn, e, &mut Vec::new());
    }

    fn session(link: &Link) {
        let mut g = link.inner.lock().unwrap();
        let key = g.runs[0].key;
        let r = haven_core::json::parse(r#"{"session":{"id":"ses"}}"#).unwrap();
        g.run_step("", key, Step::Session, Ok(&r), &mut Vec::new());
    }

    fn event(link: &Link) {
        let e = r#"{"sessionId":"ses","turnId":"turn-7","kind":"turn.started","payload":{}}"#;
        let e = haven_core::json::parse(e).unwrap();
        let mut g = link.inner.lock().unwrap();
        g.run_event("", &e, &mut Vec::new());
    }

    fn sent(link: &Link, needle: &str) -> usize {
        let g = link.inner.lock().unwrap();
        g.queue.iter().filter(|m| m.contains(needle)).count()
    }

    #[test]
    fn a_grant_revoked_while_the_run_is_registered_starts_no_turn() {
        let (link, dir) = asked("race", false);
        session(&link);
        assert_eq!(sent(&link, "turn/start"), 0);
        assert!(link.inner.lock().unwrap().runs.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_turn_whose_start_was_never_answered_is_cancelled_when_it_shows_up() {
        let (link, dir) = asked("late", true);
        session(&link);
        assert_eq!(sent(&link, "turn/start"), 1);
        unanswered(&link);
        event(&link);
        event(&link);
        assert_eq!(sent(&link, r#""turnId":"turn-7""#), 1);
        assert!(link.inner.lock().unwrap().runs.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_app_cannot_take_every_run() {
        let (link, dir) = asked("cap", true);
        for _ in 1..MAX_RUNS_PER_APP {
            run(&link, APP).unwrap();
        }
        let e = run(&link, APP).unwrap_err();
        assert_eq!(e.code, code::PROVIDER_ERROR);
        let hint = e.data.as_ref().and_then(|d| d.get("hint")?.as_str());
        assert_eq!(hint, Some("RATE_LIMITED (retriable)"));
        assert!(run(&link, "exe:other").is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_turn_nobody_answered_for_takes_no_place_and_is_forgotten_in_time() {
        let (link, dir) = asked("lost", true);
        session(&link);
        unanswered(&link);
        for _ in 0..MAX_RUNS_PER_APP {
            run(&link, APP).unwrap();
        }
        let left = |link: &Link| link.inner.lock().unwrap().runs.len();
        assert_eq!(
            left(&link),
            MAX_RUNS_PER_APP + 1,
            "kept to cancel a late turn"
        );
        link.inner.lock().unwrap().runs[0].forget_at = Some(Instant::now());
        let _ = run(&link, APP);
        assert_eq!(left(&link), MAX_RUNS_PER_APP);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_run_revoked_before_it_has_a_name_is_cancelled_once_it_has() {
        let (link, dir) = asked("unnamed", true);
        session(&link);
        link.grant_revoked(APP);
        event(&link);
        assert_eq!(sent(&link, r#""turnId":"turn-7""#), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
