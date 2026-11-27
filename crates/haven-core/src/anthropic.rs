//! Anthropic Messages API adapter (raw HTTP; there is no official Rust SDK).
//! Builds the streaming request and maps SSE events to Haven chat deltas.

use crate::json::Value;
use crate::sse::Event;

pub const API_URL: &str = "https://api.anthropic.com/v1/messages";
pub const API_VERSION: &str = "2026-10-21";
pub const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Streaming leaves room for long answers; HTTP timeouts are not a concern.
pub const DEFAULT_MAX_TOKENS: u64 = 64_000;

/// Default model per Haven class. User settings override these (M2).
pub fn default_model(class: &str) -> Option<&'static str> {
    match class {
        "smart" | "vision" => Some("claude-opus-5-5"),
        "fast" => Some("claude-haiku-5-5"),
        _ => None, // "embed": not offered by this provider
    }
}

/// Models with server-side refusal fallback (`fallbacks: "default"`).
fn supports_fallbacks(model: &str) -> bool {
    matches!(
        model,
        "claude-fable-5-2"
            | "claude-fable-5-1"
            | "claude-opus-5-5"
            | "claude-opus-5"
            | "claude-sonnet-5-5"
    )
}

/// Extra request headers (static names and values).
pub type Headers = Vec<(&'static str, &'static str)>;

/// Request body + extra headers for a streamed completion.
///
/// `p` is the app's `chat/stream` params: `messages` (Anthropic shape, passed
/// through so images and tool blocks work), optional `system`, `max_tokens`,
/// `tools`, `effort`.
pub fn build_request(model: &str, p: &Value) -> Result<(String, Headers), &'static str> {
    let messages = p
        .get("messages")
        .filter(|m| m.as_arr().is_some())
        .ok_or("messages must be an array")?;
    let max_tokens = p
        .get("max_tokens")
        .and_then(Value::as_f64)
        .unwrap_or(DEFAULT_MAX_TOKENS as f64);
    if !(1.0..=128_000.0).contains(&max_tokens) {
        return Err("max_tokens out of range");
    }
    let mut body = vec![
        ("model".to_string(), Value::str(model)),
        ("max_tokens".to_string(), Value::Num(max_tokens.floor())),
        ("stream".to_string(), Value::Bool(true)),
        // M5: automatic prompt caching on the stable prefix.
        (
            "cache_control".to_string(),
            Value::obj([("type", Value::str("ephemeral"))]),
        ),
    ];
    if let Some(s) = p.get("system") {
        body.push(("system".to_string(), s.clone()));
    }
    if let Some(t) = p.get("tools") {
        body.push(("tools".to_string(), t.clone()));
    }
    if let Some(e) = p.get("effort").and_then(Value::as_str) {
        if !matches!(e, "low" | "medium" | "high" | "xhigh" | "max") {
            return Err("bad effort");
        }
        body.push((
            "output_config".to_string(),
            Value::obj([("effort", Value::str(e))]),
        ));
    }
    let mut headers = vec![
        ("anthropic-version", API_VERSION),
        ("content-type", "application/json"),
    ];
    if supports_fallbacks(model) {
        body.push(("fallbacks".to_string(), Value::str("default")));
        headers.push(("anthropic-beta", FALLBACK_BETA));
    }
    body.push(("messages".to_string(), messages.clone()));
    Ok((Value::Obj(body).to_json(), headers))
}

/// What Haven sends to the app as `chat/delta` notifications.
#[derive(Debug, Clone, PartialEq)]
pub enum Delta {
    Text(String),
    /// A complete tool_use block (input JSON assembled from partial deltas).
    ToolUse {
        id: String,
        name: String,
        input: String,
    },
    Done(Usage),
    Error {
        kind: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    pub stop_reason: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

impl Delta {
    pub fn to_value(&self) -> Value {
        match self {
            Delta::Text(t) => Value::obj([
                ("type", Value::str("text")),
                ("text", Value::str(t.clone())),
            ]),
            Delta::ToolUse { id, name, input } => Value::obj([
                ("type", Value::str("tool_use")),
                ("id", Value::str(id.clone())),
                ("name", Value::str(name.clone())),
                (
                    "input",
                    crate::json::parse(input).unwrap_or(Value::Obj(Vec::new())),
                ),
            ]),
            Delta::Done(u) => Value::obj([
                ("type", Value::str("done")),
                ("stop_reason", Value::str(u.stop_reason.clone())),
                ("model", Value::str(u.model.clone())),
                (
                    "usage",
                    Value::obj([
                        ("input_tokens", Value::Num(u.input_tokens as f64)),
                        ("output_tokens", Value::Num(u.output_tokens as f64)),
                        ("cache_read_tokens", Value::Num(u.cache_read_tokens as f64)),
                        (
                            "cache_write_tokens",
                            Value::Num(u.cache_write_tokens as f64),
                        ),
                    ]),
                ),
            ]),
            Delta::Error { kind, message } => Value::obj([
                ("type", Value::str("error")),
                ("kind", Value::str(kind.clone())),
                ("message", Value::str(message.clone())),
            ]),
        }
    }
}

/// Stateful mapper: feed SSE events in order, get deltas out.
#[derive(Default)]
pub struct StreamMapper {
    usage: Usage,
    tool: Option<(String, String, String)>,
}

fn num(v: Option<&Value>) -> u64 {
    v.and_then(Value::as_f64)
        .map(|n| n.max(0.0) as u64)
        .unwrap_or(0)
}

impl StreamMapper {
    pub fn feed(&mut self, ev: &Event) -> Vec<Delta> {
        let Ok(d) = crate::json::parse(&ev.data) else {
            return vec![Delta::Error {
                kind: "bad_stream".into(),
                message: "unparseable event".into(),
            }];
        };
        let ty = d
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or(ev.event.as_str());
        match ty {
            "message_start" => {
                if let Some(m) = d.get("message") {
                    self.usage.model = m
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if let Some(u) = m.get("usage") {
                        self.usage.input_tokens = num(u.get("input_tokens"));
                        self.usage.cache_read_tokens = num(u.get("cache_read_input_tokens"));
                        self.usage.cache_write_tokens = num(u.get("cache_creation_input_tokens"));
                    }
                }
                vec![]
            }
            "content_block_start" => {
                if let Some(b) = d.get("content_block") {
                    if b.get("type").and_then(Value::as_str) == Some("tool_use") {
                        let s = |k| b.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                        self.tool = Some((s("id"), s("name"), String::new()));
                    }
                }
                vec![]
            }
            "content_block_delta" => {
                let delta = d.get("delta");
                match delta.and_then(|x| x.get("type")).and_then(Value::as_str) {
                    Some("text_delta") => delta
                        .and_then(|x| x.get("text"))
                        .and_then(Value::as_str)
                        .map(|t| vec![Delta::Text(t.to_string())])
                        .unwrap_or_default(),
                    Some("input_json_delta") => {
                        if let (Some(t), Some(pj)) = (
                            self.tool.as_mut(),
                            delta
                                .and_then(|x| x.get("partial_json"))
                                .and_then(Value::as_str),
                        ) {
                            t.2.push_str(pj);
                        }
                        vec![]
                    }
                    _ => vec![], // thinking / signature deltas are not forwarded
                }
            }
            "content_block_stop" => match self.tool.take() {
                Some((id, name, input)) => vec![Delta::ToolUse { id, name, input }],
                None => vec![],
            },
            "message_delta" => {
                if let Some(r) = d
                    .get("delta")
                    .and_then(|x| x.get("stop_reason"))
                    .and_then(Value::as_str)
                {
                    self.usage.stop_reason = r.to_string();
                }
                if let Some(u) = d.get("usage") {
                    self.usage.output_tokens = num(u.get("output_tokens"));
                }
                vec![]
            }
            "message_stop" => vec![Delta::Done(std::mem::take(&mut self.usage))],
            "error" => {
                let e = d.get("error");
                let s = |k| {
                    e.and_then(|x| x.get(k))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string()
                };
                vec![Delta::Error {
                    kind: s("type"),
                    message: s("message"),
                }]
            }
            _ => vec![], // ping and future event types
        }
    }
}

/// Map a non-200 response body to an error delta.
pub fn http_error(status: u16, body: &[u8]) -> Delta {
    let v = std::str::from_utf8(body)
        .ok()
        .and_then(|s| crate::json::parse(s).ok());
    let e = v.as_ref().and_then(|v| v.get("error"));
    let s = |k| {
        e.and_then(|x| x.get(k))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    Delta::Error {
        kind: s("type").unwrap_or_else(|| format!("http_{status}")),
        message: s("message").unwrap_or_else(|| format!("provider returned HTTP {status}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;
    use crate::sse::Reader;
    use std::io::Cursor;

    #[test]
    fn request_shape() {
        let p = parse(
            r#"{"messages":[{"role":"user","content":"hi"}],"system":"be brief","effort":"low"}"#,
        )
        .unwrap();
        let (body, headers) = build_request("claude-opus-5-5", &p).unwrap();
        let b = parse(&body).unwrap();
        assert_eq!(b.get("model").unwrap().as_str(), Some("claude-opus-5-5"));
        assert_eq!(b.get("stream").unwrap().as_bool(), Some(true));
        assert_eq!(b.get("max_tokens").unwrap().as_f64(), Some(64000.0));
        assert_eq!(b.get("fallbacks").unwrap().as_str(), Some("default"));
        assert!(b.get("cache_control").is_some());
        assert!(headers.contains(&("anthropic-beta", FALLBACK_BETA)));
        assert!(headers.contains(&("anthropic-version", API_VERSION)));

        let (body, headers) = build_request("claude-haiku-5-5", &p).unwrap();
        assert!(parse(&body).unwrap().get("fallbacks").is_none());
        assert!(!headers.iter().any(|(k, _)| *k == "anthropic-beta"));

        assert!(build_request("m", &parse(r#"{"messages":"x"}"#).unwrap()).is_err());
        assert!(build_request("m", &parse(r#"{"messages":[],"effort":"huge"}"#).unwrap()).is_err());
    }

    #[test]
    fn maps_stream() {
        let sse = concat!(
            "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-opus-5-5\",\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":4}}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"thinking\",\"thinking\":\"\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
            "event: ping\ndata: {\"type\":\"ping\"}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hel\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"lo\"}}\n\n",
            "event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":2,\"content_block\":{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"mail__search\",\"input\":{}}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"q\\\":\"}}\n\n",
            "event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":2,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"\\\"x\\\"}\"}}\n\n",
            "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":2}\n\n",
            "event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"},\"usage\":{\"output_tokens\":12}}\n\n",
            "event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
        );
        let mut r = Reader::new(Cursor::new(sse.as_bytes()));
        let mut m = StreamMapper::default();
        let mut out = Vec::new();
        while let Some(ev) = r.next_event().unwrap() {
            out.extend(m.feed(&ev));
        }
        assert_eq!(out[0], Delta::Text("Hel".into()));
        assert_eq!(out[1], Delta::Text("lo".into()));
        assert_eq!(
            out[2],
            Delta::ToolUse {
                id: "t1".into(),
                name: "mail__search".into(),
                input: "{\"q\":\"x\"}".into()
            }
        );
        match &out[3] {
            Delta::Done(u) => {
                assert_eq!(
                    (
                        u.stop_reason.as_str(),
                        u.input_tokens,
                        u.output_tokens,
                        u.cache_read_tokens
                    ),
                    ("tool_use", 10, 12, 4)
                );
                assert_eq!(u.model, "claude-opus-5-5");
            }
            d => panic!("{d:?}"),
        }
        assert_eq!(out.len(), 4);
    }

    #[test]
    fn errors() {
        let d = http_error(401, br#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
        assert_eq!(
            d,
            Delta::Error {
                kind: "authentication_error".into(),
                message: "invalid x-api-key".into()
            }
        );
        assert!(
            matches!(http_error(502, b"<html>"), Delta::Error { kind, .. } if kind == "http_502")
        );
    }
}
