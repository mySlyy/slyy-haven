//! Runs one streamed completion against a provider and hands deltas to a sink.

use crate::{keystore, net};
use haven_core::anthropic::{self, Delta};
use haven_core::http::{self, Body, Url};
use haven_core::json::Value;
use haven_core::sse;
use std::io::BufReader;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Resolve the model for a request: explicit Claude model id, else class default.
pub fn resolve_model(p: &Value) -> Result<String, &'static str> {
    if let Some(m) = p.get("model").and_then(Value::as_str) {
        if m.starts_with("claude-")
            && m.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.')
        {
            return Ok(m.to_string());
        }
        return Err("unknown model");
    }
    let class = p.get("class").and_then(Value::as_str).unwrap_or("smart");
    anthropic::default_model(class)
        .map(str::to_string)
        .ok_or("no model for this class")
}

/// Cancellation handle shared with chat/cancel.
#[derive(Default)]
pub struct Cancel {
    flag: AtomicBool,
    sock: Mutex<Option<TcpStream>>,
}

impl Cancel {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        if let Some(s) = self.sock.lock().unwrap().as_ref() {
            net::shutdown(s);
        }
    }
    fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

const MAX_ERROR_BODY: usize = 64 * 1024;

/// Stream one completion. Every outcome ends with exactly one `Done` or `Error`.
pub fn stream_anthropic(model: &str, p: &Value, cancel: Arc<Cancel>, mut sink: impl FnMut(Delta)) {
    let fail = |kind: &str, msg: String| Delta::Error {
        kind: kind.into(),
        message: msg,
    };
    let (body, headers) = match anthropic::build_request(model, p) {
        Ok(x) => x,
        Err(e) => return sink(fail("invalid_request", e.into())),
    };
    let key = match keystore::get("anthropic") {
        Ok(Some(k)) => k,
        Ok(None) => {
            return sink(fail(
                "no_provider_key",
                "no Anthropic key configured in Haven".into(),
            ))
        }
        Err(e) => return sink(fail("keystore", e.to_string())),
    };
    let url = Url::parse(anthropic::API_URL).expect("static url");
    let mut conn = match net::connect(&url) {
        Ok(c) => c,
        Err(e) => return sink(fail("network", e.to_string())),
    };
    if let Ok(s) = conn.shutdown_handle() {
        *cancel.sock.lock().unwrap() = Some(s);
    }
    if cancel.is_cancelled() {
        return sink(fail("cancelled", "cancelled".into()));
    }
    let mut hs: Vec<(&str, &str)> = headers.to_vec();
    hs.push(("x-api-key", key.as_str()));
    hs.push(("accept", "text/event-stream"));
    hs.push((
        "user-agent",
        concat!("slyy-haven/", env!("CARGO_PKG_VERSION")),
    ));
    if let Err(e) = http::write_request(&mut conn, "POST", &url, &hs, body.as_bytes()) {
        return sink(fail("network", e.to_string()));
    }
    drop(key);
    let mut r = BufReader::new(conn);
    let head = match http::read_head(&mut r) {
        Ok(h) => h,
        Err(e) if cancel.is_cancelled() => return sink(fail("cancelled", e.to_string())),
        Err(e) => return sink(fail("network", e.to_string())),
    };
    let mut body = match Body::new(r, &head) {
        Ok(b) => b,
        Err(e) => return sink(fail("network", e.to_string())),
    };
    if head.status != 200 {
        let raw = body.read_capped(MAX_ERROR_BODY).unwrap_or_default();
        return sink(anthropic::http_error(head.status, &raw));
    }
    let mut events = sse::Reader::new(BufReader::new(body));
    let mut mapper = anthropic::StreamMapper::default();
    loop {
        match events.next_event() {
            Ok(Some(ev)) => {
                for d in mapper.feed(&ev) {
                    let end = matches!(d, Delta::Done(_) | Delta::Error { .. });
                    sink(d);
                    if end {
                        return;
                    }
                }
            }
            Ok(None) => return sink(fail("network", "stream ended early".into())),
            Err(_) if cancel.is_cancelled() => return sink(fail("cancelled", "cancelled".into())),
            Err(e) => return sink(fail("network", e.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haven_core::json::parse;

    #[test]
    fn model_resolution() {
        assert_eq!(
            resolve_model(&parse(r#"{}"#).unwrap()).unwrap(),
            "claude-opus-5-5"
        );
        assert_eq!(
            resolve_model(&parse(r#"{"class":"fast"}"#).unwrap()).unwrap(),
            "claude-haiku-5-5"
        );
        assert_eq!(
            resolve_model(&parse(r#"{"model":"claude-sonnet-5-5"}"#).unwrap()).unwrap(),
            "claude-sonnet-5-5"
        );
        assert!(resolve_model(&parse(r#"{"model":"gpt-x"}"#).unwrap()).is_err());
        assert!(resolve_model(&parse(r#"{"model":"claude-a\r\nb"}"#).unwrap()).is_err());
        assert!(resolve_model(&parse(r#"{"class":"embed"}"#).unwrap()).is_err());
    }
}
