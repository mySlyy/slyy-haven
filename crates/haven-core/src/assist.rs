//! haven.v1.1 `assist/*` to RACP sessions and turns, and back (hub ADR 0008,
//! spec 002). Mapping only: no sockets, no state beyond one run's text.

use crate::json::Value;
use crate::link::{haven_error, remote_error};
use crate::proto::{self, error_code as code};
use crate::racp;

/// Tools one run may list (contract `AssistRunParams.tools`).
const MAX_TOOLS: usize = 32;
const MAX_DESCRIPTION: usize = 2048;
const MAX_SCHEMA: usize = 8 * 1024;

/// The error of a run that was canceled at Slyyd, in `data.hint`.
const CANCELED: &str = "CANCELED";

type Fields = Vec<(String, Value)>;

fn fields<const N: usize>(v: [(&str, Value); N]) -> Fields {
    v.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

/// `[a-z][a-z0-9_]*`, at most `max` long: agent profiles and tool names.
fn word(s: &str, max: usize) -> bool {
    s.len() <= max
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The rules the generated decoder leaves to the receiver. `app_tools`: the
/// app announced it answers `app_tools/call` (hub spec 003, T1).
pub fn check(p: &proto::AssistRunParams, app_tools: bool) -> Result<(), String> {
    if !word(&p.agent, 32) {
        return Err("AssistRunParams.agent: not an agent name".into());
    }
    if p.prompt.trim().is_empty() {
        return Err("AssistRunParams.prompt: empty".into());
    }
    let tools = p.tools.as_deref().unwrap_or_default();
    if !tools.is_empty() && !app_tools {
        return Err("tools need capabilities.app_tools in haven/initialize".into());
    }
    if tools.len() > MAX_TOOLS {
        return Err(format!("at most {MAX_TOOLS} tools"));
    }
    for (i, t) in tools.iter().enumerate() {
        let name = t.name.strip_prefix(p.agent.as_str());
        if !name
            .and_then(|n| n.strip_prefix("__"))
            .is_some_and(|n| word(n, 64))
        {
            return Err(format!("a tool's name must be {}__<tool>", p.agent));
        }
        if t.description.chars().count() > MAX_DESCRIPTION {
            return Err(format!("{}: description too long", t.name));
        }
        if t.input_schema.to_json().len() > MAX_SCHEMA {
            return Err(format!("{}: input_schema over 8 KiB", t.name));
        }
        if tools[..i].iter().any(|o| o.name == t.name) {
            return Err(format!("{} is listed twice", t.name));
        }
    }
    Ok(())
}

/// Whether this Slyyd serves app runs, from its `connection/initialize`
/// result. Asked up front, so a run never fails halfway on an older one.
pub fn served(init: &Value) -> bool {
    let has = |k: &str| {
        init.get("capabilities")
            .and_then(|c| c.get(k))
            .and_then(Value::as_bool)
            == Some(true)
    };
    has("toolRelay") && has("serverRequests")
}

/// `session/create`: one ephemeral session per run.
pub fn session(agent: &str, app: &str) -> Fields {
    fields([
        ("agent", Value::str(agent)),
        ("app", Value::str(app)),
        ("ephemeral", Value::Bool(true)),
    ])
}

/// `tools/advertise`.
pub fn advertise(session: &str, tools: &[proto::AppTool]) -> Fields {
    let tools = tools
        .iter()
        .map(|t| {
            Value::obj([
                ("name", Value::str(t.name.as_str())),
                ("description", Value::str(t.description.as_str())),
                ("inputSchema", t.input_schema.clone()),
            ])
        })
        .collect();
    fields([
        ("sessionId", Value::str(session)),
        ("tools", Value::Arr(tools)),
    ])
}

/// `turn/start`. The context is what the app shows, untrusted data to the
/// agent; only the contract's fields are passed on.
pub fn turn(session: &str, prompt: &str, context: Option<&proto::AssistContext>) -> Fields {
    let mut v = fields([
        ("sessionId", Value::str(session)),
        ("input", Value::obj([("text", Value::str(prompt))])),
    ]);
    if let Some(c) = context {
        let mut m = fields([("kind", Value::str(c.kind.as_str()))]);
        for (k, x) in [
            ("text", &c.text),
            ("timeZone", &c.time_zone),
            ("now", &c.now),
        ] {
            if let Some(x) = x {
                m.push((k.into(), Value::str(x.as_str())));
            }
        }
        v.push(("appContext".into(), Value::Obj(m)));
    }
    v
}

/// A `ToolExecuteResult`.
pub fn tool_text(text: &str, failed: bool) -> Value {
    let part = Value::obj([("type", Value::str("text")), ("text", Value::str(text))]);
    Value::obj([
        ("result", Value::Arr(vec![part])),
        ("isError", Value::Bool(failed)),
    ])
}

/// The app's response to `app_tools/call` as a `ToolExecuteResult`. An error
/// or a malformed answer is a failed tool.
pub fn tool_result(response: &Value) -> Value {
    let r = response.get("result");
    let text = |p: &Value| {
        let is_text = p.get("type").and_then(Value::as_str) == Some("text");
        let text = p.get("text").and_then(Value::as_str).filter(|_| is_text)?;
        Some(Value::obj([
            ("type", Value::str("text")),
            ("text", Value::str(text)),
        ]))
    };
    let parts = r
        .and_then(|r| r.get("content"))
        .and_then(Value::as_arr)
        .and_then(|a| a.iter().map(text).collect::<Option<Vec<_>>>());
    let Some(parts) = parts else {
        return tool_text("TOOL_FAILED: the app could not answer", true);
    };
    let failed = r.and_then(|r| r.get("is_error")).and_then(Value::as_bool) == Some(true);
    Value::obj([
        ("result", Value::Arr(parts)),
        ("isError", Value::Bool(failed)),
    ])
}

/// A refused or failed run as the app sees it.
pub fn run_error(e: &racp::RemoteError) -> proto::Error {
    let mut out = haven_error(e);
    match e.code.as_str() {
        // Spec 002 rule 11: this app may not run this agent.
        racp::error_code::FORBIDDEN => out.code = code::GRANT_DENIED,
        racp::error_code::METHOD_NOT_FOUND => out.code = code::METHOD_NOT_FOUND,
        _ => {}
    }
    out
}

/// What one run has sent its app so far.
#[derive(Default)]
pub struct Progress {
    /// The message the last text belonged to.
    message: Option<String>,
    /// `done` or `error` went out: nothing follows.
    pub over: bool,
}

impl Progress {
    /// The `assist/event`s for one `session/event`; kinds the app has no use
    /// for give none.
    pub fn events(&mut self, run_id: &str, e: &Value) -> Vec<Value> {
        let null = Value::Null;
        let p = e.get("payload").unwrap_or(&null);
        let event = |kind: &str, more: Fields| {
            let mut v = fields([("run_id", Value::str(run_id)), ("kind", Value::str(kind))]);
            v.extend(more);
            Value::Obj(v)
        };
        match e.get("kind").and_then(Value::as_str) {
            Some("item.delta") => {
                let text = p
                    .get("event")
                    .and_then(|d| d.get("deltaText"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if text.is_empty() {
                    return Vec::new();
                }
                // The agent's messages reach the app as one text: a new one
                // starts a new paragraph.
                let id = p.get("itemId").and_then(Value::as_str);
                let next = self.message.is_some() && self.message.as_deref() != id;
                self.message = Some(id.unwrap_or_default().to_string());
                let gap = if next { "\n\n" } else { "" };
                vec![event(
                    "text",
                    fields([("text", Value::Str(format!("{gap}{text}")))]),
                )]
            }
            Some("item.completed") => p
                .get("item")
                .map(|item| completed(item, &event))
                .unwrap_or_default(),
            Some("turn.completed") => {
                self.over = true;
                vec![event("done", Vec::new())]
            }
            Some(kind @ ("turn.failed" | "turn.canceled")) => {
                self.over = true;
                let e = p.get("turn").and_then(|t| t.get("error"));
                let error = match e {
                    Some(e) => run_error(&remote_error(e)),
                    None if kind == "turn.canceled" => ended(CANCELED, "The run was canceled."),
                    None => ended(racp::error_code::INTERNAL, "The run failed."),
                };
                vec![event("error", fields([("error", error.to_json())]))]
            }
            _ => Vec::new(),
        }
    }
}

fn ended(hint: &str, message: &str) -> proto::Error {
    proto::Error {
        code: code::PROVIDER_ERROR,
        message: message.into(),
        data: Some(proto::ErrorData {
            required: None,
            hint: Some(hint.into()),
            retry_after: None,
            configured: None,
        }),
    }
}

/// `item.completed`: a proposal, the records an answer cites, or a step the
/// agent took outside the app. The app shows its own tools itself, so only
/// items Slyyd gave a title are steps.
fn completed(item: &Value, event: &dyn Fn(&str, Fields) -> Value) -> Vec<Value> {
    if let Some(p) = item.get("proposal") {
        return proposal(p)
            .map(|p| event("proposal", fields([("proposal", p)])))
            .into_iter()
            .collect();
    }
    let Some(c) = item.get("content") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(title) = c.get("title").and_then(Value::as_str) {
        let failed = c.get("isError").and_then(Value::as_bool) == Some(true);
        let mark = if failed { " (failed)" } else { "" };
        out.push(event(
            "step",
            fields([("text", Value::Str(format!("{title}{mark}")))]),
        ));
    }
    for s in c.get("sources").and_then(Value::as_arr).unwrap_or_default() {
        let get = |k: &str| s.get(k).and_then(Value::as_str);
        if let (Some(title), Some(uri)) = (get("title"), get("uri")) {
            out.push(event(
                "source",
                fields([("title", Value::str(title)), ("uri", Value::str(uri))]),
            ));
        }
    }
    out
}

/// RACP `Proposal` to haven.v1.1: `kind` is `type`, names are snake_case.
/// Rebuilt from the contract's fields and their types, so nothing unknown is
/// passed on. (The generated `proto::Proposal` codec costs 8 KB for this.)
fn proposal(p: &Value) -> Option<Value> {
    let kind = p.get("kind").and_then(Value::as_str)?;
    if !matches!(kind, "draft" | "event") {
        return None;
    }
    let mut m = fields([("type", Value::str(kind))]);
    let Value::Obj(given) = p else { return None };
    for (k, v) in given {
        let (name, ok) = match k.as_str() {
            "allDay" => ("all_day", v.as_bool().is_some()),
            "video" => ("video", v.as_bool().is_some()),
            "to" | "cc" | "attendees" => {
                let list = v.as_arr();
                (
                    k.as_str(),
                    list.is_some_and(|a| a.iter().all(|x| x.as_str().is_some())),
                )
            }
            "body" | "subject" | "title" | "start" | "end" | "location" | "notes" => {
                (k.as_str(), v.as_str().is_some())
            }
            _ => continue,
        };
        if !ok {
            return None;
        }
        m.push((name.to_string(), v.clone()));
    }
    Some(Value::Obj(m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn run(json: &str) -> proto::AssistRunParams {
        proto::AssistRunParams::from_json(&parse(json).unwrap()).unwrap()
    }

    const TOOL: &str =
        r#"{"name":"mailr__read_mail","description":"Read","input_schema":{"type":"object"}}"#;

    #[test]
    fn a_run_is_checked_before_anything_is_sent() {
        let ok = format!(r#"{{"agent":"mailr","prompt":"Hi","tools":[{TOOL}]}}"#);
        assert_eq!(check(&run(&ok), true), Ok(()));
        assert_eq!(
            check(&run(r#"{"agent":"mailr","prompt":"Hi"}"#), false),
            Ok(())
        );
        let refused = |json: &str, app_tools: bool| check(&run(json), app_tools).unwrap_err();
        // T1: an app that did not announce app_tools is never sent a call.
        assert!(refused(&ok, false).contains("app_tools"));
        assert!(refused(r#"{"agent":"Mailr","prompt":"Hi"}"#, true).contains("agent"));
        assert!(refused(r#"{"agent":"","prompt":"Hi"}"#, true).contains("agent"));
        assert!(refused(r#"{"agent":"mailr","prompt":" "}"#, true).contains("prompt"));
        for name in [
            "read_mail",
            "other__read",
            "mailr__",
            "mailr__Read",
            "mailr__a b",
        ] {
            let bad = ok.replace("mailr__read_mail", name);
            assert!(refused(&bad, true).contains("mailr__"), "{name}");
        }
        let twice = format!(r#"{{"agent":"mailr","prompt":"Hi","tools":[{TOOL},{TOOL}]}}"#);
        assert!(refused(&twice, true).contains("twice"));
        let many = vec![TOOL; 33].join(",");
        let many = format!(r#"{{"agent":"mailr","prompt":"Hi","tools":[{many}]}}"#);
        assert!(refused(&many, true).contains("32"));
        // Spec 002: a schema has at most 8 KiB, and Haven is the one to say so.
        let sized = |n: usize| {
            let schema = format!(
                r#"{{"title":"{}"}}"#,
                "x".repeat(n - r#"{"title":""}"#.len())
            );
            ok.replace(r#"{"type":"object"}"#, &schema)
        };
        assert_eq!(check(&run(&sized(8192)), true), Ok(()));
        assert!(refused(&sized(8193), true).contains("8 KiB"));
    }

    #[test]
    fn requests_use_the_racp_names() {
        let p = run(&format!(
            r#"{{"agent":"mailr","prompt":"Who is this?","context":{{"kind":"reading","text":"Hello","time_zone":"Europe/Vienna","now":"2026-12-25T09:00:00Z"}},"tools":[{TOOL}]}}"#
        ));
        assert_eq!(
            Value::Obj(session("mailr", "exe:/app")).to_json(),
            r#"{"agent":"mailr","app":"exe:/app","ephemeral":true}"#
        );
        assert_eq!(
            Value::Obj(advertise("ses_1", p.tools.as_deref().unwrap())).to_json(),
            r#"{"sessionId":"ses_1","tools":[{"name":"mailr__read_mail","description":"Read","inputSchema":{"type":"object"}}]}"#
        );
        assert_eq!(
            Value::Obj(turn("ses_1", &p.prompt, p.context.as_ref())).to_json(),
            r#"{"sessionId":"ses_1","input":{"text":"Who is this?"},"appContext":{"kind":"reading","text":"Hello","timeZone":"Europe/Vienna","now":"2026-12-25T09:00:00Z"}}"#
        );
        assert_eq!(
            Value::Obj(turn("ses_1", "Hi", None)).to_json(),
            r#"{"sessionId":"ses_1","input":{"text":"Hi"}}"#
        );
    }

    #[test]
    fn an_app_answer_becomes_a_tool_result() {
        let r = |json: &str| tool_result(&parse(json).unwrap()).to_json();
        assert_eq!(
            r(r#"{"id":"t1","result":{"content":[{"type":"text","text":"3 hits"}]}}"#),
            r#"{"result":[{"type":"text","text":"3 hits"}],"isError":false}"#
        );
        assert_eq!(
            r(r#"{"id":"t1","result":{"content":[{"type":"text","text":"no"}],"is_error":true}}"#),
            r#"{"result":[{"type":"text","text":"no"}],"isError":true}"#
        );
        // An error or a malformed answer is a failed tool, never a success.
        for bad in [
            r#"{"id":"t1","error":{"code":-32602,"message":"unknown run"}}"#,
            r#"{"id":"t1","result":{"content":"3 hits"}}"#,
            r#"{"id":"t1","result":{"content":[{"type":"image","text":"x"}]}}"#,
            r#"{"id":"t1","result":null}"#,
        ] {
            assert!(r(bad).contains(r#""isError":true"#), "{bad}");
        }
    }

    fn feed(p: &mut Progress, kind: &str, payload: &str) -> Vec<String> {
        let e = parse(&format!(
            r#"{{"sessionId":"ses_1","turnId":"turn_1","kind":"{kind}","payload":{payload}}}"#
        ))
        .unwrap();
        p.events("turn_1", &e).iter().map(Value::to_json).collect()
    }

    fn delta(p: &mut Progress, item: &str, text: &str) -> Vec<String> {
        feed(
            p,
            "item.delta",
            &format!(
                r#"{{"itemType":"message","itemId":"{item}","event":{{"deltaText":"{text}"}}}}"#
            ),
        )
    }

    #[test]
    fn text_arrives_in_order_and_messages_stay_apart() {
        let mut p = Progress::default();
        assert_eq!(
            delta(&mut p, "m1", "Let me "),
            [r#"{"run_id":"turn_1","kind":"text","text":"Let me "}"#]
        );
        assert_eq!(
            delta(&mut p, "m1", "look."),
            [r#"{"run_id":"turn_1","kind":"text","text":"look."}"#]
        );
        assert_eq!(
            delta(&mut p, "m2", "Anna wrote twice."),
            [r#"{"run_id":"turn_1","kind":"text","text":"\n\nAnna wrote twice."}"#]
        );
        assert!(delta(&mut p, "m2", "").is_empty());
    }

    #[test]
    fn steps_sources_and_proposals() {
        let mut p = Progress::default();
        let tool = |content: &str| {
            format!(
                r#"{{"itemType":"tool","itemId":"tc_1","item":{{"id":"tc_1","itemType":"tool","content":{content}}}}}"#
            )
        };
        // The app shows its own tools itself; only the DART's are steps.
        assert!(feed(
            &mut p,
            "item.completed",
            &tool(r#"{"toolName":"mailr__read_mail","isError":false}"#)
        )
        .is_empty());
        assert_eq!(
            feed(
                &mut p,
                "item.completed",
                &tool(
                    r#"{"toolName":"records__search","title":"records · Search Nordwerk","isError":false}"#
                )
            ),
            [r#"{"run_id":"turn_1","kind":"step","text":"records · Search Nordwerk"}"#]
        );
        assert_eq!(
            feed(
                &mut p,
                "item.completed",
                &tool(r#"{"toolName":"records__get","title":"records · Get HR-7","isError":true}"#)
            ),
            [r#"{"run_id":"turn_1","kind":"step","text":"records · Get HR-7 (failed)"}"#]
        );
        assert_eq!(
            feed(
                &mut p,
                "item.completed",
                r#"{"itemType":"message","itemId":"m1","item":{"itemType":"message","content":{"sources":[{"title":"Contract 2025","uri":"records://CON-1"}]}}}"#
            ),
            [
                r#"{"run_id":"turn_1","kind":"source","title":"Contract 2025","uri":"records://CON-1"}"#
            ]
        );
        let got = feed(
            &mut p,
            "item.completed",
            r#"{"itemType":"tool","itemId":"tc_2","item":{"itemType":"tool","content":{"toolName":"slyyd__propose_event"},"proposal":{"id":"prop_1","kind":"event","title":"Call","start":"2026-12-28","allDay":true,"attendees":["a@example.com"],"extra":"x"}}}"#,
        );
        assert_eq!(
            got,
            [
                r#"{"run_id":"turn_1","kind":"proposal","proposal":{"type":"event","title":"Call","start":"2026-12-28","all_day":true,"attendees":["a@example.com"]}}"#
            ]
        );
        // Neither is a field of the wrong type.
        assert!(feed(
            &mut p,
            "item.completed",
            r#"{"item":{"proposal":{"id":"prop_2","kind":"draft","body":"Hi","to":"anna"}}}"#
        )
        .is_empty());
        // A kind this Haven does not know is not passed on as something else.
        assert!(feed(
            &mut p,
            "item.completed",
            r#"{"item":{"proposal":{"id":"prop_2","kind":"payment","title":"Pay"}}}"#
        )
        .is_empty());
    }

    #[test]
    fn a_run_ends_once_with_done_or_error() {
        let mut p = Progress::default();
        assert!(feed(&mut p, "turn.started", r#"{"turn":{"id":"turn_1"}}"#).is_empty());
        assert!(!p.over);
        assert_eq!(
            feed(&mut p, "turn.completed", r#"{"turn":{"id":"turn_1"}}"#),
            [r#"{"run_id":"turn_1","kind":"done"}"#]
        );
        assert!(p.over);

        let mut p = Progress::default();
        let e = feed(
            &mut p,
            "turn.failed",
            r#"{"turn":{"id":"turn_1","error":{"code":"RATE_LIMITED","message":"model provider is rate limiting","retriable":true,"traceId":"t"}}}"#,
        );
        assert!(p.over);
        assert!(
            e[0].contains(r#""kind":"error""#)
                && e[0].contains("-32006")
                && e[0].contains("RATE_LIMITED (retriable)"),
            "{e:?}"
        );

        let mut p = Progress::default();
        let e = feed(&mut p, "turn.canceled", r#"{"turn":{"id":"turn_1"}}"#);
        assert!(p.over && e[0].contains("CANCELED"), "{e:?}");
        assert!(feed(&mut p, "session.changed", "{}").is_empty());
    }

    #[test]
    fn refusals_map_to_what_the_app_can_act_on() {
        let e = |c: &str| {
            let v = parse(&format!(
                r#"{{"code":-32000,"message":"m","data":{{"code":"{c}","message":"m","retriable":false,"traceId":"t"}}}}"#
            ));
            run_error(&remote_error(&v.unwrap())).code
        };
        // Rule 11: this app may not run this profile.
        assert_eq!(e("FORBIDDEN"), code::GRANT_DENIED);
        // A slyyd that does not serve sessions: "not available yet".
        assert_eq!(e("METHOD_NOT_FOUND"), code::METHOD_NOT_FOUND);
        assert_eq!(e("INVALID_ARGUMENT"), code::INVALID_PARAMS);
        assert_eq!(e("RATE_LIMITED"), code::PROVIDER_ERROR);
        assert_eq!(e("AGENT_UNAVAILABLE"), code::SLYYD_UNAVAILABLE);
    }

    #[test]
    fn served_only_with_sessions_and_tool_relay() {
        let served = |json: &str| served(&parse(json).unwrap());
        assert!(served(
            r#"{"capabilities":{"serverRequests":true,"toolRelay":true}}"#
        ));
        assert!(!served(
            r#"{"capabilities":{"serverRequests":true,"toolRelay":false}}"#
        ));
        assert!(!served(r#"{"capabilities":{}}"#));
        assert!(!served("{}"));
    }
}
