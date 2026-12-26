//! JSON-RPC 2.0 over a byte stream, one message per line (NDJSON).
//! JSON escapes newlines inside strings, so a raw `\n` always ends a message.

use crate::json::{self, Value};
use std::io::{self, BufRead, Write};

/// Protocol name and major version. Minor additions keep the major.
pub const PROTOCOL: &str = "haven.v1";
/// With `assist/*` and `app_tools/call` (hub ADR 0008).
pub const PROTOCOL_MINOR: &str = "haven.v1.1";
/// Largest accepted message (requests carry chat history and attachments).
pub const MAX_MESSAGE: usize = 8 * 1024 * 1024;

/// Error codes, from the contract (`x-errors`). -32700..-32600 are JSON-RPC's;
/// Haven's own live in -32000..-32099.
pub use crate::proto::error_code as code;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// `None` for notifications.
    pub id: Option<Value>,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

/// Parse one message. On failure returns the error response to send back.
pub fn parse_request(line: &str) -> Result<Request, (Value, RpcError)> {
    parse_value(line).and_then(request_of)
}

pub fn parse_value(line: &str) -> Result<Value, (Value, RpcError)> {
    json::parse(line).map_err(|e| (Value::Null, RpcError::new(code::PARSE_ERROR, e.msg)))
}

/// A response to a request Haven sent (haven.v1.1 `app_tools/call`).
pub fn is_response(v: &Value) -> bool {
    v.get("method").is_none() && (v.get("result").is_some() || v.get("error").is_some())
}

pub fn request_of(mut v: Value) -> Result<Request, (Value, RpcError)> {
    let id = match v.get("id") {
        None => None,
        Some(id @ (Value::Str(_) | Value::Num(_) | Value::Dec(_) | Value::Null)) => {
            Some(id.clone())
        }
        Some(_) => return Err((Value::Null, RpcError::new(code::INVALID_REQUEST, "bad id"))),
    };
    let reply_id = id.clone().unwrap_or(Value::Null);
    if v.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err((
            reply_id,
            RpcError::new(code::INVALID_REQUEST, "jsonrpc must be \"2.0\""),
        ));
    }
    let method = match v.get("method").and_then(Value::as_str) {
        Some(m) => m.to_string(),
        None => {
            return Err((
                reply_id,
                RpcError::new(code::INVALID_REQUEST, "missing method"),
            ))
        }
    };
    // Moved out, not copied: params can be megabytes of chat history.
    let params = match v.take("params") {
        None => Value::Obj(Vec::new()),
        Some(p @ (Value::Obj(_) | Value::Arr(_))) => p,
        Some(_) => {
            return Err((
                reply_id,
                RpcError::new(code::INVALID_PARAMS, "params must be object or array"),
            ))
        }
    };
    Ok(Request { id, method, params })
}

pub fn request(id: i64, method: &str, params: Value) -> String {
    request_with(Value::Num(id as f64), method, params)
}

pub fn request_with(id: Value, method: &str, params: Value) -> String {
    Value::obj([
        ("jsonrpc", Value::str("2.0")),
        ("id", id),
        ("method", Value::str(method)),
        ("params", params),
    ])
    .to_json()
}

pub fn notification(method: &str, params: Value) -> String {
    Value::obj([
        ("jsonrpc", Value::str("2.0")),
        ("method", Value::str(method)),
        ("params", params),
    ])
    .to_json()
}

pub fn result(id: Value, result: Value) -> String {
    Value::obj([
        ("jsonrpc", Value::str("2.0")),
        ("id", id),
        ("result", result),
    ])
    .to_json()
}

pub fn error(id: Value, e: RpcError) -> String {
    let mut err = vec![
        ("code".to_string(), Value::Num(e.code as f64)),
        ("message".to_string(), Value::Str(e.message)),
    ];
    if let Some(d) = e.data {
        err.push(("data".to_string(), d));
    }
    Value::obj([
        ("jsonrpc", Value::str("2.0")),
        ("id", id),
        ("error", Value::Obj(err)),
    ])
    .to_json()
}

/// Read one line, capped at `MAX_MESSAGE`. `Ok(None)` on clean EOF.
pub fn read_message<R: BufRead>(r: &mut R, buf: &mut Vec<u8>) -> io::Result<Option<String>> {
    buf.clear();
    loop {
        let chunk = r.fill_buf()?;
        if chunk.is_empty() {
            return if buf.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "partial message",
                ))
            };
        }
        let (take, done) = match chunk.iter().position(|&c| c == b'\n') {
            Some(n) => (n + 1, true),
            None => (chunk.len(), false),
        };
        if buf.len() + take > MAX_MESSAGE + 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "message too large",
            ));
        }
        buf.extend_from_slice(&chunk[..take]);
        r.consume(take);
        if done {
            buf.pop();
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return String::from_utf8(std::mem::take(buf))
                .map(Some)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not UTF-8"));
        }
    }
}

pub fn write_message<W: Write>(w: &mut W, msg: &str) -> io::Result<()> {
    w.write_all(msg.as_bytes())?;
    w.write_all(b"\n")?;
    w.flush()
}

/// The highest version both sides speak, for a compatible request.
pub fn agreed(requested: &str) -> &'static str {
    let minor = requested.strip_prefix(PROTOCOL).unwrap_or_default();
    match minor {
        "" | ".0" => PROTOCOL,
        _ => PROTOCOL_MINOR,
    }
}

/// Check a client's requested protocol ("haven.v1" or "haven.v1.3") against ours.
pub fn protocol_compatible(requested: &str) -> bool {
    requested == PROTOCOL
        || requested.strip_prefix(PROTOCOL).is_some_and(|rest| {
            rest.strip_prefix('.')
                .is_some_and(|m| !m.is_empty() && m.bytes().all(|c| c.is_ascii_digit()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_request_and_notification() {
        let r = parse_request(r#"{"jsonrpc":"2.0","id":7,"method":"models/list"}"#).unwrap();
        assert_eq!(r.id, Some(Value::Num(7.0)));
        assert_eq!(r.method, "models/list");
        let n = parse_request(r#"{"jsonrpc":"2.0","method":"chat/cancel","params":{"id":"a"}}"#)
            .unwrap();
        assert!(n.id.is_none());
    }

    #[test]
    fn rejects_bad_requests() {
        assert_eq!(parse_request("{").unwrap_err().1.code, code::PARSE_ERROR);
        assert_eq!(
            parse_request(r#"{"id":1,"method":"x"}"#)
                .unwrap_err()
                .1
                .code,
            code::INVALID_REQUEST
        );
        assert_eq!(
            parse_request(r#"{"jsonrpc":"2.0","id":1,"method":"x","params":3}"#)
                .unwrap_err()
                .1
                .code,
            code::INVALID_PARAMS
        );
    }

    #[test]
    fn a_response_is_not_a_request() {
        let is = |s: &str| is_response(&parse_value(s).unwrap());
        assert!(is(r#"{"jsonrpc":"2.0","id":"t1","result":{}}"#));
        assert!(is(r#"{"jsonrpc":"2.0","id":"t1","error":{"code":1}}"#));
        assert!(!is(r#"{"jsonrpc":"2.0","id":1,"method":"x","result":{}}"#));
        assert!(!is(r#"{"jsonrpc":"2.0","id":1}"#));
    }

    #[test]
    fn framing() {
        let mut r = Cursor::new(b"{\"a\":1}\r\n{\"b\":\"x\\ny\"}\n".to_vec());
        let mut buf = Vec::new();
        assert_eq!(
            read_message(&mut r, &mut buf).unwrap().unwrap(),
            "{\"a\":1}"
        );
        assert_eq!(
            read_message(&mut r, &mut buf).unwrap().unwrap(),
            "{\"b\":\"x\\ny\"}"
        );
        assert!(read_message(&mut r, &mut buf).unwrap().is_none());
    }

    #[test]
    fn protocol_versions() {
        assert!(protocol_compatible("haven.v1"));
        assert!(protocol_compatible("haven.v1.4"));
        assert!(!protocol_compatible("haven.v2"));
        assert!(!protocol_compatible("haven.v10"));
        assert!(!protocol_compatible("haven.v1."));
        assert_eq!(agreed("haven.v1"), "haven.v1");
        assert_eq!(agreed("haven.v1.0"), "haven.v1");
        assert_eq!(agreed("haven.v1.1"), "haven.v1.1");
        assert_eq!(agreed("haven.v1.7"), "haven.v1.1");
    }
}
