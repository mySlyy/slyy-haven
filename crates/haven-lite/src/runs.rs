//! App runs: haven.v1.1 `assist/*` and `app_tools/call` over the link (hub
//! ADR 0008, specs 002 and 003). Each run is one ephemeral RACP session with
//! one turn; `run_id` is the turn's id.
//!
//! Haven keeps no prompt, answer or tool result. It enforces what does not
//! depend on the DART: the grant, whose run it is, and that an app is asked
//! only for tools it listed in that run.

use crate::json::{boolean, list};
use crate::link::{lost, too_large, Asker, Kind, Remote, Said};
use crate::prelude::*;
use crate::server::{bad, code, no_grant, not_paired, want, Error, Haven};
use crate::state;
use crate::sys;

/// Runs one app may have open: the DART allows 4 in all by default.
const MAX_RUNS: usize = 3;
const MAX_TOOLS: usize = 32;
const MAX_DESCRIPTION: usize = 2048;
const MAX_SCHEMA: usize = 8 << 10;
/// How long a turn that was never confirmed is watched for, to cancel it.
const FORGET_MS: u64 = 600_000;

/// The request a run is waiting for.
#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Session,
    Tools,
    Turn,
}

pub struct Run {
    key: i64,
    conn: u64,
    app: Text,
    agent: Text,
    /// The `assist/run` request, until it is answered.
    id: Option<Text>,
    /// What to send with `turn/start` and `tools/advertise`, until it is sent.
    input: Text,
    offer: Text,
    /// The tools the app listed, by name.
    tools: Vec<Text>,
    session: Option<Text>,
    run_id: Option<Text>,
    /// The app is asked for nothing more. Without a `run_id` the run is kept
    /// only to cancel its turn once the DART names it.
    stopped: bool,
    forget_at: Option<u64>,
    /// `done` or `error` went out: nothing follows.
    over: bool,
    /// The message the last text belonged to.
    message: Option<Text>,
    /// Open `app_tools/call`s: the id the app has, and the DART's.
    calls: Vec<Box<(Text, Text)>>,
}

/// `[a-z][a-z0-9_]*`, at most `max` long.
fn word(s: &str, max: usize) -> bool {
    let ok = |c: u8| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'_');
    s.len() <= max && matches!(s.bytes().next(), Some(b'a'..=b'z')) && s.bytes().all(ok)
}

/// One text part as a `ToolExecuteResult`.
fn tool_failed(why: &str) -> Text {
    let text = cat(&["TOOL_FAILED: ", why]);
    fill(
        r#"{"result":[{"type":"text","text":$}],"isError":true}"#,
        &[&text],
    )
}

/// The app's response to `app_tools/call` as a `ToolExecuteResult`. An error
/// or a malformed answer is a failed tool.
fn tool_result(v: &V) -> Text {
    let r = v.at("result");
    let text = |p: &V| {
        let text = p
            .at("text")
            .str()
            .filter(|_| p.at("type").str() == Some("text"))?;
        Some(fill(r#"{"type":"text","text":$}"#, &[text]))
    };
    let V::Arr(parts) = r.at("content") else {
        return tool_failed("the app could not answer");
    };
    if parts.iter().any(|p| text(p).is_none()) {
        return tool_failed("the app could not answer");
    }
    let parts = list(parts.iter().filter_map(text));
    let failed = boolean(r.at("is_error").is_true());
    fill(r#"{"result":%,"isError":%}"#, &[&parts, failed])
}

/// A refused or failed run as the app sees it (spec 002, rule 11).
fn run_error(e: &Remote) -> Error {
    match &*e.code {
        "FORBIDDEN" => e.error().code(code::DENIED),
        "METHOD_NOT_FOUND" => e.error().code(code::METHOD),
        _ => e.error(),
    }
}

/// What an `assist/run` asks for, checked: agent, tool names, and what goes
/// out with `turn/start` and `tools/advertise`.
struct Ask {
    agent: Text,
    tools: Vec<Text>,
    input: Text,
    offer: Text,
}

fn check(p: &V, app_tools: bool) -> Result<Ask, Error> {
    const AT: &str = "AssistRunParams";
    let agent = want(p, AT, "agent")?;
    let prompt = want(p, AT, "prompt")?;
    if !word(agent, 32) {
        return Err(bad(&["AssistRunParams.agent: not an agent name"]));
    }
    if prompt.trim_ascii().is_empty() {
        return Err(bad(&["AssistRunParams.prompt: empty"]));
    }
    let mut input = fill(r#","input":{"text":$}"#, &[prompt]);
    // What the app shows: untrusted data to the agent. Only the contract's
    // fields are passed on.
    let c = p.at("context");
    if !c.is_null() {
        const AT: &str = "AssistRunParams.context";
        let mut ctx = fill(r#"{"kind":$"#, &[want(c, AT, "kind")?]);
        for (k, name) in [("text", "text"), ("time_zone", "timeZone"), ("now", "now")] {
            if !c.at(k).is_null() {
                ctx.push_str(&fill(",$:$", &[name, want(c, AT, k)?]));
            }
        }
        input = cat(&[&input, r#","appContext":"#, &ctx, "}"]);
    }
    let given = match p.at("tools") {
        V::Null => &[],
        V::Arr(a) => &a[..],
        _ => return Err(bad(&["AssistRunParams.tools: expected array"])),
    };
    if !given.is_empty() && !app_tools {
        return Err(bad(&[
            "tools need capabilities.app_tools in haven/initialize",
        ]));
    }
    if given.len() > MAX_TOOLS {
        return Err(bad(&["at most 32 tools"]));
    }
    let mut tools: Vec<Text> = Vec::new();
    let mut offers = Vec::new();
    for (i, t) in given.iter().enumerate() {
        let at = cat(&["AssistRunParams.tools[", &int(i as i64), "]"]);
        let name = want(t, &at, "name")?;
        let description = want(t, &at, "description")?;
        let Some(schema) = t.get("input_schema").map(V::json) else {
            return Err(bad(&[&at, ".input_schema: required"]));
        };
        let own = name.strip_prefix(agent).and_then(|n| n.strip_prefix("__"));
        let wrong = match () {
            _ if !own.is_some_and(|n| word(n, 64)) => "the name must be <agent>__<tool>",
            _ if description.chars().count() > MAX_DESCRIPTION => "description too long",
            _ if schema.len() > MAX_SCHEMA => "input_schema over 8 KiB",
            _ if tools.iter().any(|o| *o == name) => "listed twice",
            _ => "",
        };
        if !wrong.is_empty() {
            return Err(bad(&[&at, ": ", wrong]));
        }
        tools.push(name.own());
        offers.push(fill(
            r#"{"name":$,"description":$,"inputSchema":%}"#,
            &[name, description, &schema],
        ));
    }
    Ok(Ask {
        agent: agent.own(),
        tools,
        input,
        offer: cat(&[r#","tools":"#, &list(offers.into_iter())]),
    })
}

impl Haven {
    /// `assist/run`: an agent run in the DART for this app. Which agents an app
    /// may run is the DART's decision; that it may use agents at all is the
    /// user's, here. The answer to request `id` follows the DART's.
    pub fn assist(&mut self, i: usize, id: Text, p: &V) -> Result<(), Error> {
        let a = &self.apps[i];
        let (conn, app) = (a.id, a.app.clone());
        let ask = check(p, a.app_tools)?;
        if !self.st.grant(&app).agent {
            return Err(no_grant("no grant for agents"));
        }
        if self.st.paired.is_none() {
            return Err(not_paired());
        }
        if !self.link.is_up() {
            return Err(self.link_down());
        }
        let link = &mut self.link;
        if !link.serves_runs {
            return Err(Error::new(
                code::METHOD,
                &["this Slyyd does not serve app runs yet"],
            ));
        }
        // Bigger than Slyyd takes: refuse it here instead of losing the link.
        let size = ask.input.len().max(ask.offer.len()) + 4096;
        if size > link.max_frame {
            return Err(too_large(size, link.max_frame));
        }
        let now = sys::now();
        link.runs.retain(|r| r.forget_at.is_none_or(|t| t > now));
        let open = |r: &&Box<Run>| r.app == app && r.forget_at.is_none();
        if link.runs.iter().filter(open).count() >= MAX_RUNS {
            let e = Error::new(code::PROVIDER, &["this app has too many runs open"]);
            return Err(e.with(r#"{"hint":"RATE_LIMITED (retriable)"}"#.own()));
        }
        let key = link.number();
        let rest = fill(
            r#","agent":$,"app":$,"ephemeral":true"#,
            &[&ask.agent, &app],
        );
        link.runs.push(Box::new(Run {
            key,
            conn,
            app,
            agent: ask.agent,
            id: Some(id),
            input: ask.input,
            offer: ask.offer,
            tools: ask.tools,
            session: None,
            run_id: None,
            stopped: false,
            forget_at: None,
            over: false,
            message: None,
            calls: Vec::new(),
        }));
        link.request("session/create", &rest, Kind::Run(key, Step::Session));
        Ok(())
    }

    /// The DART answered one of a run's requests: send the next one, or tell
    /// the app its run id.
    pub fn run_step(&mut self, key: i64, step: Step, r: Said) {
        let Some(i) = self.link.runs.iter().position(|r| r.key == key) else {
            return;
        };
        let name = |what: &str| {
            let id = r.as_ref().ok()?.at(what).at("id").str()?;
            (!id.is_empty()).then(|| id.own())
        };
        let run = &mut self.link.runs[i];
        if run.stopped {
            self.link.runs.remove(i);
            if let (Step::Turn, Some(id)) = (step, name("turn")) {
                self.cancel_run(&id, None);
            }
            return;
        }
        if step == Step::Tools {
            let tools = list(run.tools.iter().map(|t| fill("$", &[&state::name(t)])));
            match &r {
                Ok(_) => self.audit_run(i, "tools.advertised", r#","tools":%"#, &tools),
                Err(e) => self.audit_run(i, "tools.refused", r#","code":$"#, &e.code),
            }
        }
        let run = &mut self.link.runs[i];
        let next = match step {
            _ if r.is_err() => None,
            Step::Session => {
                run.session = name("session");
                match run.tools.is_empty() {
                    true => Some(Step::Turn),
                    false => Some(Step::Tools),
                }
            }
            Step::Tools => Some(Step::Turn),
            Step::Turn => {
                run.run_id = name("turn");
                None
            }
        };
        let (conn, id) = (run.conn, run.id.clone().unwrap_or_default());
        if let (Some(step), Some(session)) = (next, &run.session) {
            let (method, rest) = match step {
                Step::Tools => ("tools/advertise", &mut run.offer),
                _ => ("turn/start", &mut run.input),
            };
            let rest = core::mem::take(rest);
            let rest = cat(&[&fill(r#","sessionId":$"#, &[session]), &rest]);
            return self.link.request(method, &rest, Kind::Run(key, step));
        }
        let answer = match (&run.run_id, &r) {
            (Some(run_id), Ok(_)) => {
                run.id = None;
                Ok(fill(r#"{"run_id":$}"#, &[run_id]))
            }
            (_, Err(e)) => Err(run_error(e)),
            _ => Err(Error::new(code::PROVIDER, &["Slyyd sent no valid answer"])),
        };
        if answer.is_err() || run.over {
            self.link.runs.remove(i);
        }
        self.reply(conn, &id, answer);
    }

    /// The DART did not answer in time. A turn it may have started anyway must
    /// not go on without an app: it is cancelled at its first event.
    pub fn run_unanswered(&mut self, key: i64, step: Step, e: Box<Remote>) {
        let i = self.link.runs.iter().position(|r| r.key == key);
        match i {
            Some(i) if step == Step::Turn => {
                self.link.runs[i].stopped = true;
                self.link.runs[i].forget_at = Some(sys::now() + FORGET_MS);
                self.end_run(i, run_error(&e));
            }
            _ => self.run_step(key, step, Err(e)),
        }
    }

    /// The app hears nothing of this run after this.
    fn end_run(&mut self, i: usize, e: Error) {
        let run = &mut self.link.runs[i];
        let was_over = core::mem::replace(&mut run.over, true);
        let conn = run.conn;
        if let Some(id) = run.id.take() {
            self.reply(conn, &id, Err(e));
        } else if let (false, Some(run_id)) = (was_over, run.run_id.clone()) {
            let more = fill(r#","error":%"#, &[&e.json()]);
            self.tell_event(conn, &run_id, "error", &more);
        }
    }

    fn tell_event(&mut self, conn: u64, run_id: &str, kind: &str, more: &str) {
        let note = fill(
            r#"{"jsonrpc":"2.0","method":"assist/event","params":{"run_id":$,"kind":$%}}"#,
            &[run_id, kind, more],
        );
        self.tell(conn, &note);
    }

    /// One line about this run's tools. The DART's own audit names the same
    /// session.
    fn audit_run(&self, i: usize, event: &str, more: &str, arg: &str) {
        let r = &self.link.runs[i];
        let more = cat(&[r#""app":$,"agent":$,"session":$"#, more]);
        let session = r.session.as_deref().unwrap_or_default();
        self.st
            .audit(event, &more, &[&r.app, &r.agent, session, arg]);
    }

    /// A `session/event`: what the app hears of it.
    pub fn run_event(&mut self, e: &V) {
        let Some(i) = self.run_of(e.at("sessionId")) else {
            return;
        };
        let run = &mut self.link.runs[i];
        // Events may come before the answer to `turn/start`.
        let named = run.run_id.clone();
        let Some(id) = named.or(e.at("turnId").str().map(str::own)) else {
            return;
        };
        if run.stopped && run.run_id.is_none() {
            self.link.runs.remove(i);
            return self.cancel_run(&id, None);
        }
        if run.over {
            return;
        }
        let (conn, p) = (run.conn, e.at("payload"));
        match e.at("kind").str().unwrap_or_default() {
            "item.delta" => {
                let text = p.at("event").at("deltaText").str().unwrap_or_default();
                if text.is_empty() {
                    return;
                }
                // The agent's messages reach the app as one text: a new one
                // starts a new paragraph.
                let from = p.at("itemId").str().unwrap_or_default().own();
                let next = run.message.as_ref().is_some_and(|m| *m != from);
                run.message = Some(from);
                let text = cat(&[if next { "\n\n" } else { "" }, text]);
                self.tell_event(conn, &id, "text", &fill(r#","text":$"#, &[&text]));
            }
            "item.completed" => self.item(conn, &id, p.at("item")),
            "turn.completed" => {
                run.over = true;
                self.tell_event(conn, &id, "done", "");
            }
            kind @ ("turn.failed" | "turn.canceled") => {
                run.over = true;
                let ended = |hint: &str, msg: &str| {
                    let hint = fill(r#"{"hint":$}"#, &[hint]);
                    Error::new(code::PROVIDER, &[msg]).with(hint)
                };
                let e = match p.at("turn").get("error") {
                    Some(e) => run_error(&Remote::from(e)),
                    None if kind == "turn.canceled" => ended("CANCELED", "The run was canceled."),
                    None => ended("INTERNAL", "The run failed."),
                };
                let more = fill(r#","error":%"#, &[&e.json()]);
                self.tell_event(conn, &id, "error", &more);
            }
            _ => {}
        }
        let run = &self.link.runs[i];
        if run.over && run.id.is_none() {
            self.link.runs.remove(i);
        }
    }

    /// `item.completed`: a proposal, the records an answer cites, or a step the
    /// agent took outside the app. The app shows its own tools itself, so only
    /// items the DART gave a title are steps.
    fn item(&mut self, conn: u64, id: &str, item: &V) {
        if let Some(p) = item.get("proposal") {
            if let Some(p) = proposal(p) {
                self.tell_event(conn, id, "proposal", &fill(r#","proposal":%"#, &[&p]));
            }
            return;
        }
        let c = item.at("content");
        if let Some(title) = c.at("title").str() {
            let failed = c.at("isError").is_true();
            let title = cat(&[title, if failed { " (failed)" } else { "" }]);
            self.tell_event(conn, id, "step", &fill(r#","text":$"#, &[&title]));
        }
        for s in c.at("sources").items() {
            if let (Some(title), Some(uri)) = (s.at("title").str(), s.at("uri").str()) {
                let more = fill(r#","title":$,"uri":$"#, &[title, uri]);
                self.tell_event(conn, id, "source", &more);
            }
        }
    }

    fn run_of(&self, session: &V) -> Option<usize> {
        let session = session.str()?;
        let of = |r: &Box<Run>| r.session.as_deref() == Some(session);
        self.link.runs.iter().position(of)
    }

    /// `tool/execute`: ask the app, if it is there and listed the tool. A
    /// refusal is a failed tool, so the agent can go on without it.
    pub fn tool_execute(&mut self, id: Text, p: &V) {
        let name = p.at("toolName").str().unwrap_or_default();
        let of = self.run_of(p.at("sessionId"));
        let ask = of.and_then(|i| {
            let r = &self.link.runs[i];
            let run_id = r.run_id.as_deref().or(p.at("turnId").str())?;
            let there = self.apps.iter().any(|a| a.id == r.conn);
            let ok = there && !r.stopped && !r.over && r.tools.iter().any(|t| *t == name);
            ok.then(|| (i, run_id.own()))
        });
        let Some((i, run_id)) = ask else {
            match of {
                Some(i) => self.audit_run(i, "tool.refused", r#","tool":$"#, name),
                None => self.st.audit("tool.refused", r#""tool":$"#, &[name]),
            }
            let no = tool_failed("the app does not offer this tool");
            return self.link.answer(&id, &no);
        };
        let ask = cat(&["t", &int(self.link.number())]);
        let args = match p.at("args") {
            a @ V::Obj(_) => a.json(),
            _ => "{}".own(),
        };
        let msg = fill(
            r#"{"jsonrpc":"2.0","id":$,"method":"app_tools/call","params":{"run_id":$,"name":$,"arguments":%}}"#,
            &[&ask, &run_id, name, &args],
        );
        self.audit_run(i, "tool.relayed", r#","tool":$"#, name);
        let run = &mut self.link.runs[i];
        run.calls.push(Box::new((ask, id)));
        let conn = run.conn;
        self.tell(conn, &msg);
    }

    /// An app's response to `app_tools/call`. One nobody waits for (any more)
    /// is dropped (hub spec 003, T2).
    pub fn app_answer(&mut self, conn: u64, v: &V) {
        let Some(id) = v.at("id").str() else { return };
        let mine = self.link.runs.iter_mut().filter(|r| r.conn == conn);
        let call = mine.into_iter().find_map(|r| {
            let i = r.calls.iter().position(|c| c.0 == id)?;
            Some(r.calls.remove(i).1)
        });
        let Some(remote) = call else { return };
        let mut r = tool_result(v);
        if r.len() + 64 > self.link.max_frame {
            r = tool_failed("the result is too large");
        }
        self.link.answer(&remote, &r);
    }

    fn cancel_run(&mut self, run_id: &str, asker: Asker) {
        let rest = fill(r#","turnId":$"#, &[run_id]);
        self.link
            .request("turn/cancel", &rest, Kind::CancelRun(asker));
    }

    /// `assist/cancel`. A run that ended, or is another app's, needs no
    /// cancelling. The run's end comes as its own event.
    pub fn assist_cancel(&mut self, conn: u64, id: Option<Text>, run_id: &str) {
        let asker = id.map(|id| (conn, id));
        let mine = |r: &&mut Box<Run>| r.conn == conn && r.run_id.as_deref() == Some(run_id);
        let Some(run) = self.link.runs.iter_mut().find(mine) else {
            return self.run_cancelled(asker, Ok(()));
        };
        run.stopped = true;
        let calls = core::mem::take(&mut run.calls);
        self.cancel_run(run_id, asker);
        self.fail_calls(calls);
    }

    pub fn run_cancelled(&mut self, asker: Asker, r: Result<(), Box<Remote>>) {
        if let Some((conn, id)) = asker {
            let r = r.map(|()| "{}".own());
            self.reply(conn, &id, r.map_err(|e| run_error(&e)));
        }
    }

    /// Tools an app was asked for and will not answer any more.
    fn fail_calls(&mut self, calls: Vec<Box<(Text, Text)>>) {
        for call in calls {
            self.link
                .answer(&call.1, &tool_failed("the run was stopped"));
        }
    }

    /// End the runs of a closed connection (hub spec 003, H3) or of an app
    /// whose grant was taken back, here and at the DART. The ones the DART has
    /// not named yet are cancelled when it does.
    pub fn stop_runs(&mut self, conn: Option<u64>, app: &str) {
        let mut i = 0;
        while i < self.link.runs.len() {
            let r = &mut self.link.runs[i];
            if Some(r.conn) != conn && r.app != app {
                i += 1;
                continue;
            }
            let calls = core::mem::take(&mut r.calls);
            let was_stopped = core::mem::replace(&mut r.stopped, true);
            let run_id = r.run_id.clone();
            self.end_run(
                i,
                Error::new(code::DENIED, &["the agent grant was revoked"]),
            );
            self.fail_calls(calls);
            match run_id {
                Some(id) => {
                    self.link.runs.remove(i);
                    if !was_stopped {
                        self.cancel_run(&id, None);
                    }
                }
                None => i += 1,
            }
        }
    }

    /// The link is lost: every run ends with an error.
    pub fn fail_runs(&mut self) {
        for i in 0..self.link.runs.len() {
            self.end_run(i, lost());
        }
        self.link.runs = Vec::new();
    }
}

/// RACP `Proposal` to haven.v1.1: `kind` is `type`, names are snake_case.
/// Rebuilt from the contract's fields and their types, so nothing unknown is
/// passed on.
fn proposal(p: &V) -> Option<Text> {
    let kind = p
        .at("kind")
        .str()
        .filter(|k| matches!(*k, "draft" | "event"))?;
    let V::Obj(given) = p else { return None };
    let mut out = fill(r#"{"type":$"#, &[kind]);
    for (k, v) in given.iter() {
        let texts = |v: &V| matches!(v, V::Arr(a) if a.iter().all(|x| x.str().is_some()));
        let (name, ok) = match &**k {
            "allDay" => ("all_day", matches!(v, V::Bool(_))),
            "video" => ("video", matches!(v, V::Bool(_))),
            "to" | "cc" | "attendees" => (&**k, texts(v)),
            "body" | "subject" | "title" | "start" | "end" | "location" | "notes" => {
                (&**k, v.str().is_some())
            }
            _ => continue,
        };
        if !ok {
            return None;
        }
        out.push_str(&fill(",$:%", &[name, &v.json()]));
    }
    out.push('}');
    Some(out)
}
