//! Generated from contracts/haven/v1/haven.schema.json (sha256 c4b2b840942c5d369ecff464f8cc9a5ab60679db112d546c057da2b62fc8e857) by mySlyy/.github
//! scripts/gen_contracts.py v2. Do not edit: change the hub schema and regenerate.
//! Decoders ignore unknown keys (newer minor on the other side); value rules
//! (lengths, patterns, ranges) are not checked here.
#![allow(dead_code, unused_variables, clippy::all)]

use crate::json::Value;

/// Where and why a value did not match the contract shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError {
    pub path: String,
    pub msg: &'static str,
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.path, self.msg)
    }
}

fn err(path: &str, msg: &'static str) -> DecodeError {
    DecodeError { path: path.to_string(), msg }
}

fn de_obj<'a>(v: &'a Value, path: &str) -> Result<&'a [(String, Value)], DecodeError> {
    match v {
        Value::Obj(o) => Ok(o),
        _ => Err(err(path, "expected object")),
    }
}

fn de_str(v: &Value, path: &str) -> Result<String, DecodeError> {
    v.as_str().map(str::to_string).ok_or_else(|| err(path, "expected string"))
}

fn de_bool(v: &Value, path: &str) -> Result<bool, DecodeError> {
    v.as_bool().ok_or_else(|| err(path, "expected boolean"))
}

fn de_f64(v: &Value, path: &str) -> Result<f64, DecodeError> {
    v.as_f64().ok_or_else(|| err(path, "expected number"))
}

fn de_i64(v: &Value, path: &str) -> Result<i64, DecodeError> {
    let n = de_f64(v, path)?;
    // 2^53: beyond it an f64 no longer holds every integer exactly.
    if n.fract() != 0.0 || n.abs() > 9_007_199_254_740_992.0 {
        return Err(err(path, "expected integer"));
    }
    Ok(n as i64)
}

fn de_arr<'a>(v: &'a Value, path: &str) -> Result<&'a [Value], DecodeError> {
    v.as_arr().ok_or_else(|| err(path, "expected array"))
}

fn field<'a>(o: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    o.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// Present and not null.
fn some<'a>(o: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    field(o, key).filter(|v| !matches!(v, Value::Null))
}

/// Method names (`x-methods`).
pub mod method {
    pub const HAVEN_INITIALIZE: &str = "haven/initialize";
    pub const MODELS_LIST: &str = "models/list";
    pub const GRANTS_REQUEST: &str = "grants/request";
    pub const GRANTS_LIST: &str = "grants/list";
    pub const GRANTS_DECIDE: &str = "grants/decide";
    pub const GRANTS_REVOKE: &str = "grants/revoke";
    pub const CONFIG_GET: &str = "config/get";
    pub const CONFIG_SET: &str = "config/set";
    pub const CHAT_STREAM: &str = "chat/stream";
    pub const CHAT_CANCEL: &str = "chat/cancel";
    pub const LINK_PAIR: &str = "link/pair";
    pub const LINK_STATUS: &str = "link/status";
    pub const LINK_UNPAIR: &str = "link/unpair";
    pub const AGENT_OPEN: &str = "agent/open";
    pub const AGENT_SEND: &str = "agent/send";
    pub const AGENT_CLOSE: &str = "agent/close";
    pub const ASSIST_RUN: &str = "assist/run";
    pub const ASSIST_CANCEL: &str = "assist/cancel";
    pub const ASSIST_CONFIRM: &str = "assist/confirm";
}

/// Requests the server sends to the client (`x-server-requests`).
pub mod server_request {
    pub const APP_TOOLS_CALL: &str = "app_tools/call";
}

/// Notification names (`x-notifications`).
pub mod notification {
    pub const GRANTS_DECIDED: &str = "grants/decided";
    pub const CHAT_DELTA: &str = "chat/delta";
    pub const AGENT_FRAME: &str = "agent/frame";
    pub const AGENT_CLOSED: &str = "agent/closed";
    pub const LINK_CHANGED: &str = "link/changed";
    pub const ASSIST_EVENT: &str = "assist/event";
}

/// Error codes (`x-errors`).
pub mod error_code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    pub const PROTOCOL_MISMATCH: i64 = -32001;
    pub const NOT_INITIALIZED: i64 = -32002;
    pub const GRANT_DENIED: i64 = -32003;
    pub const FORBIDDEN: i64 = -32004;
    pub const BUDGET_EXCEEDED: i64 = -32005;
    pub const PROVIDER_ERROR: i64 = -32006;
    pub const SLYYD_UNAVAILABLE: i64 = -32007;
    pub const PAIRING_REJECTED: i64 = -32008;
}

/// Slyyd maps a class to a concrete model. Unknown values decode to unknown (ADR 0002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelClass {
    Fast,
    Smart,
    Vision,
    Embed,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ModelClass {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Fast => "fast",
            Self::Smart => "smart",
            Self::Vision => "vision",
            Self::Embed => "embed",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "fast" => Self::Fast,
            "smart" => Self::Smart,
            "vision" => Self::Vision,
            "embed" => Self::Embed,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ModelClass")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppGrant {
    pub classes: Vec<ModelClass>,
    pub agent: bool,
}

impl AppGrant {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AppGrant")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            classes: {
                let p = format!("{}.classes", path);
                let x = field(o, "classes").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ModelClass::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            agent: {
                let p = format!("{}.agent", path);
                let x = field(o, "agent").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("classes".to_string(), Value::Arr((&self.classes).iter().map(|y| y.to_json()).collect())));
        m.push(("agent".to_string(), Value::Bool(*(&self.agent))));
        Value::Obj(m)
    }
}

/// At least one class or agent=true. Duplicates dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub classes: Option<Vec<ModelClass>>,
    pub agent: Option<bool>,
}

impl Ask {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Ask")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            classes: match some(o, "classes") {
                Some(x) => { let p = format!("{}.classes", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ModelClass::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
            agent: match some(o, "agent") {
                Some(x) => { let p = format!("{}.agent", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.classes { m.push(("classes".to_string(), Value::Arr(x.iter().map(|y| y.to_json()).collect()))); }
        if let Some(x) = &self.agent { m.push(("agent".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    pub role: ChatMessageRole,
    pub content: String,
}

impl ChatMessage {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatMessage")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            role: {
                let p = format!("{}.role", path);
                let x = field(o, "role").ok_or_else(|| err(&p, "required"))?;
                ChatMessageRole::from_json_at(x, &p)?
            },
            content: {
                let p = format!("{}.content", path);
                let x = field(o, "content").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("role".to_string(), (&self.role).to_json()));
        m.push(("content".to_string(), Value::Str((&self.content).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatMessageRole {
    System,
    User,
    Assistant,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ChatMessageRole {
    pub fn as_str(&self) -> &str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "system" => Self::System,
            "user" => Self::User,
            "assistant" => Self::Assistant,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatMessageRole")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: i64,
    pub message: String,
    pub data: Option<ErrorData>,
}

impl Error {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Error")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            code: {
                let p = format!("{}.code", path);
                let x = field(o, "code").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            message: {
                let p = format!("{}.message", path);
                let x = field(o, "message").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            data: match some(o, "data") {
                Some(x) => { let p = format!("{}.data", path); Some(ErrorData::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("code".to_string(), Value::Num(*(&self.code) as f64)));
        m.push(("message".to_string(), Value::Str((&self.message).clone())));
        if let Some(x) = &self.data { m.push(("data".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

/// Optional error.data. PROTOCOL_MISMATCH -> required; GRANT_DENIED -> hint, retry_after; SLYYD_UNAVAILABLE -> configured.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorData {
    pub required: Option<String>,
    pub hint: Option<String>,
    /// Unix seconds when a new grants/request is accepted (24 h deny cooldown)
    pub retry_after: Option<i64>,
    pub configured: Option<bool>,
}

impl ErrorData {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ErrorData")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            required: match some(o, "required") {
                Some(x) => { let p = format!("{}.required", path); Some(de_str(x, &p)?) }
                None => None,
            },
            hint: match some(o, "hint") {
                Some(x) => { let p = format!("{}.hint", path); Some(de_str(x, &p)?) }
                None => None,
            },
            retry_after: match some(o, "retry_after") {
                Some(x) => { let p = format!("{}.retry_after", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            configured: match some(o, "configured") {
                Some(x) => { let p = format!("{}.configured", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.required { m.push(("required".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.hint { m.push(("hint".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.retry_after { m.push(("retry_after".to_string(), Value::Num(*x as f64))); }
        if let Some(x) = &self.configured { m.push(("configured".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParams {
    pub protocol: String,
    pub app: Option<InitializeParamsApp>,
    /// What the app supports (haven.v1.1). app_tools: the app answers app_tools/call.
    pub capabilities: Option<InitializeParamsCapabilities>,
}

impl InitializeParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            protocol: {
                let p = format!("{}.protocol", path);
                let x = field(o, "protocol").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            app: match some(o, "app") {
                Some(x) => { let p = format!("{}.app", path); Some(InitializeParamsApp::from_json_at(x, &p)?) }
                None => None,
            },
            capabilities: match some(o, "capabilities") {
                Some(x) => { let p = format!("{}.capabilities", path); Some(InitializeParamsCapabilities::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("protocol".to_string(), Value::Str((&self.protocol).clone())));
        if let Some(x) = &self.app { m.push(("app".to_string(), x.to_json())); }
        if let Some(x) = &self.capabilities { m.push(("capabilities".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParamsApp {
    /// Display only. No control or format (bidi) characters. Identity is the socket peer, never this: the consent listing shows the verified app key and signature_verified next to it.
    pub name: Option<String>,
    pub version: Option<String>,
}

impl InitializeParamsApp {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParamsApp")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            name: match some(o, "name") {
                Some(x) => { let p = format!("{}.name", path); Some(de_str(x, &p)?) }
                None => None,
            },
            version: match some(o, "version") {
                Some(x) => { let p = format!("{}.version", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.name { m.push(("name".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.version { m.push(("version".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

/// What the app supports (haven.v1.1). app_tools: the app answers app_tools/call.
#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParamsCapabilities {
    pub app_tools: Option<bool>,
}

impl InitializeParamsCapabilities {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParamsCapabilities")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app_tools: match some(o, "app_tools") {
                Some(x) => { let p = format!("{}.app_tools", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.app_tools { m.push(("app_tools".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResult {
    /// Highest version both sides speak, e.g. haven.v1.1
    pub protocol: String,
    pub server: InitializeResultServer,
    pub peer: InitializeResultPeer,
    pub capabilities: Vec<String>,
    pub grants: AppGrant,
}

impl InitializeResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            protocol: {
                let p = format!("{}.protocol", path);
                let x = field(o, "protocol").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            server: {
                let p = format!("{}.server", path);
                let x = field(o, "server").ok_or_else(|| err(&p, "required"))?;
                InitializeResultServer::from_json_at(x, &p)?
            },
            peer: {
                let p = format!("{}.peer", path);
                let x = field(o, "peer").ok_or_else(|| err(&p, "required"))?;
                InitializeResultPeer::from_json_at(x, &p)?
            },
            capabilities: {
                let p = format!("{}.capabilities", path);
                let x = field(o, "capabilities").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            grants: {
                let p = format!("{}.grants", path);
                let x = field(o, "grants").ok_or_else(|| err(&p, "required"))?;
                AppGrant::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("protocol".to_string(), Value::Str((&self.protocol).clone())));
        m.push(("server".to_string(), (&self.server).to_json()));
        m.push(("peer".to_string(), (&self.peer).to_json()));
        m.push(("capabilities".to_string(), Value::Arr((&self.capabilities).iter().map(|y| Value::Str(y.clone())).collect())));
        m.push(("grants".to_string(), (&self.grants).to_json()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResultServer {
    pub name: String,
    pub version: String,
}

impl InitializeResultServer {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResultServer")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            version: {
                let p = format!("{}.version", path);
                let x = field(o, "version").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("version".to_string(), Value::Str((&self.version).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResultPeer {
    /// App key Haven derived from the peer
    pub app: String,
    pub signature_verified: bool,
}

impl InitializeResultPeer {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResultPeer")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app: {
                let p = format!("{}.app", path);
                let x = field(o, "app").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            signature_verified: {
                let p = format!("{}.signature_verified", path);
                let x = field(o, "signature_verified").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("app".to_string(), Value::Str((&self.app).clone())));
        m.push(("signature_verified".to_string(), Value::Bool(*(&self.signature_verified))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelsListResult {
    pub classes: Vec<ModelsListResultClassesItem>,
    pub slyyd_configured: bool,
}

impl ModelsListResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ModelsListResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            classes: {
                let p = format!("{}.classes", path);
                let x = field(o, "classes").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ModelsListResultClassesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            slyyd_configured: {
                let p = format!("{}.slyyd_configured", path);
                let x = field(o, "slyyd_configured").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("classes".to_string(), Value::Arr((&self.classes).iter().map(|y| y.to_json()).collect())));
        m.push(("slyyd_configured".to_string(), Value::Bool(*(&self.slyyd_configured))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelsListResultClassesItem {
    pub class: ModelClass,
    pub granted: bool,
}

impl ModelsListResultClassesItem {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ModelsListResultClassesItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            class: {
                let p = format!("{}.class", path);
                let x = field(o, "class").ok_or_else(|| err(&p, "required"))?;
                ModelClass::from_json_at(x, &p)?
            },
            granted: {
                let p = format!("{}.granted", path);
                let x = field(o, "granted").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("class".to_string(), (&self.class).to_json()));
        m.push(("granted".to_string(), Value::Bool(*(&self.granted))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsRequestResult {
    pub status: GrantsRequestResultStatus,
    /// Only when pending
    pub request_id: Option<String>,
}

impl GrantsRequestResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsRequestResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                GrantsRequestResultStatus::from_json_at(x, &p)?
            },
            request_id: match some(o, "request_id") {
                Some(x) => { let p = format!("{}.request_id", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("status".to_string(), (&self.status).to_json()));
        if let Some(x) = &self.request_id { m.push(("request_id".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantsRequestResultStatus {
    Granted,
    Pending,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl GrantsRequestResultStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Granted => "granted",
            Self::Pending => "pending",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "granted" => Self::Granted,
            "pending" => Self::Pending,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsRequestResultStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

/// Caller is an app: its own grant
#[derive(Debug, Clone, PartialEq)]
pub struct GrantsListResultApp {
    pub app: String,
    pub grants: AppGrant,
}

impl GrantsListResultApp {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsListResultApp")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app: {
                let p = format!("{}.app", path);
                let x = field(o, "app").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            grants: {
                let p = format!("{}.grants", path);
                let x = field(o, "grants").ok_or_else(|| err(&p, "required"))?;
                AppGrant::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("app".to_string(), Value::Str((&self.app).clone())));
        m.push(("grants".to_string(), (&self.grants).to_json()));
        Value::Obj(m)
    }
}

/// Caller is Haven's own UI: all apps
#[derive(Debug, Clone, PartialEq)]
pub struct GrantsListResultHaven {
    pub apps: Vec<GrantsListResultHavenAppsItem>,
    pub pending: Vec<GrantsListResultHavenPendingItem>,
}

impl GrantsListResultHaven {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsListResultHaven")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            apps: {
                let p = format!("{}.apps", path);
                let x = field(o, "apps").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(GrantsListResultHavenAppsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            pending: {
                let p = format!("{}.pending", path);
                let x = field(o, "pending").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(GrantsListResultHavenPendingItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("apps".to_string(), Value::Arr((&self.apps).iter().map(|y| y.to_json()).collect())));
        m.push(("pending".to_string(), Value::Arr((&self.pending).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsListResultHavenAppsItem {
    pub app: String,
    pub name: String,
    pub classes: Vec<ModelClass>,
    pub agent: bool,
    /// Unix seconds, 0 = never
    pub denied_at: i64,
}

impl GrantsListResultHavenAppsItem {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsListResultHavenAppsItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app: {
                let p = format!("{}.app", path);
                let x = field(o, "app").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            classes: {
                let p = format!("{}.classes", path);
                let x = field(o, "classes").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ModelClass::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            agent: {
                let p = format!("{}.agent", path);
                let x = field(o, "agent").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            denied_at: {
                let p = format!("{}.denied_at", path);
                let x = field(o, "denied_at").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("app".to_string(), Value::Str((&self.app).clone())));
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("classes".to_string(), Value::Arr((&self.classes).iter().map(|y| y.to_json()).collect())));
        m.push(("agent".to_string(), Value::Bool(*(&self.agent))));
        m.push(("denied_at".to_string(), Value::Num(*(&self.denied_at) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsListResultHavenPendingItem {
    pub request_id: String,
    pub app: String,
    pub name: String,
    pub ask: Ask,
}

impl GrantsListResultHavenPendingItem {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsListResultHavenPendingItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            request_id: {
                let p = format!("{}.request_id", path);
                let x = field(o, "request_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            app: {
                let p = format!("{}.app", path);
                let x = field(o, "app").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            ask: {
                let p = format!("{}.ask", path);
                let x = field(o, "ask").ok_or_else(|| err(&p, "required"))?;
                Ask::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("request_id".to_string(), Value::Str((&self.request_id).clone())));
        m.push(("app".to_string(), Value::Str((&self.app).clone())));
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("ask".to_string(), (&self.ask).to_json()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsDecideParams {
    pub request_id: String,
    pub allow: bool,
}

impl GrantsDecideParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsDecideParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            request_id: {
                let p = format!("{}.request_id", path);
                let x = field(o, "request_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            allow: {
                let p = format!("{}.allow", path);
                let x = field(o, "allow").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("request_id".to_string(), Value::Str((&self.request_id).clone())));
        m.push(("allow".to_string(), Value::Bool(*(&self.allow))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsRevokeParams {
    pub app: String,
}

impl GrantsRevokeParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsRevokeParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app: {
                let p = format!("{}.app", path);
                let x = field(o, "app").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("app".to_string(), Value::Str((&self.app).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigGetResult {
    /// host:port
    pub slyyd: Option<String>,
}

impl ConfigGetResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ConfigGetResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            slyyd: {
                let p = format!("{}.slyyd", path);
                let x = field(o, "slyyd").ok_or_else(|| err(&p, "required"))?;
                if matches!(x, Value::Null) { None } else { Some(de_str(x, &p)?) }
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("slyyd".to_string(), match &self.slyyd { Some(x) => Value::Str(x.clone()), None => Value::Null }));
        Value::Obj(m)
    }
}

/// Developer override of the DART endpoint. Normal path: link/pair sets it from the pairing code (ADR 0005, P7).
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigSetParams {
    /// host:port, or null to clear
    pub slyyd: Option<String>,
}

impl ConfigSetParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ConfigSetParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            slyyd: {
                let p = format!("{}.slyyd", path);
                let x = field(o, "slyyd").ok_or_else(|| err(&p, "required"))?;
                if matches!(x, Value::Null) { None } else { Some(de_str(x, &p)?) }
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("slyyd".to_string(), match &self.slyyd { Some(x) => Value::Str(x.clone()), None => Value::Null }));
        Value::Obj(m)
    }
}

/// No tools: agent runs with tools use assist/run (haven.v1.1, ADR 0008). class defaults to smart.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatStreamParams {
    pub class: Option<ModelClass>,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: Option<i64>,
}

impl ChatStreamParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatStreamParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            class: match some(o, "class") {
                Some(x) => { let p = format!("{}.class", path); Some(ModelClass::from_json_at(x, &p)?) }
                None => None,
            },
            messages: {
                let p = format!("{}.messages", path);
                let x = field(o, "messages").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ChatMessage::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            max_tokens: match some(o, "max_tokens") {
                Some(x) => { let p = format!("{}.max_tokens", path); Some(de_i64(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.class { m.push(("class".to_string(), x.to_json())); }
        m.push(("messages".to_string(), Value::Arr((&self.messages).iter().map(|y| y.to_json()).collect())));
        if let Some(x) = &self.max_tokens { m.push(("max_tokens".to_string(), Value::Num(*x as f64))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatStreamResult {
    pub stream_id: String,
}

impl ChatStreamResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatStreamResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            stream_id: {
                let p = format!("{}.stream_id", path);
                let x = field(o, "stream_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("stream_id".to_string(), Value::Str((&self.stream_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatCancelParams {
    pub stream_id: String,
}

impl ChatCancelParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatCancelParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            stream_id: {
                let p = format!("{}.stream_id", path);
                let x = field(o, "stream_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("stream_id".to_string(), Value::Str((&self.stream_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrantsDecidedParams {
    pub request_id: String,
    pub allowed: bool,
}

impl GrantsDecidedParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "GrantsDecidedParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            request_id: {
                let p = format!("{}.request_id", path);
                let x = field(o, "request_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            allowed: {
                let p = format!("{}.allowed", path);
                let x = field(o, "allowed").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("request_id".to_string(), Value::Str((&self.request_id).clone())));
        m.push(("allowed".to_string(), Value::Bool(*(&self.allowed))));
        Value::Obj(m)
    }
}

/// Zero or more deltas with text, then exactly one with finish. error only with finish=error.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatDeltaParams {
    pub stream_id: String,
    pub text: Option<String>,
    pub finish: Option<ChatDeltaParamsFinish>,
    pub error: Option<Error>,
}

impl ChatDeltaParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatDeltaParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            stream_id: {
                let p = format!("{}.stream_id", path);
                let x = field(o, "stream_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            text: match some(o, "text") {
                Some(x) => { let p = format!("{}.text", path); Some(de_str(x, &p)?) }
                None => None,
            },
            finish: match some(o, "finish") {
                Some(x) => { let p = format!("{}.finish", path); Some(ChatDeltaParamsFinish::from_json_at(x, &p)?) }
                None => None,
            },
            error: match some(o, "error") {
                Some(x) => { let p = format!("{}.error", path); Some(Error::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("stream_id".to_string(), Value::Str((&self.stream_id).clone())));
        if let Some(x) = &self.text { m.push(("text".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.finish { m.push(("finish".to_string(), x.to_json())); }
        if let Some(x) = &self.error { m.push(("error".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatDeltaParamsFinish {
    Stop,
    Length,
    Cancelled,
    Error,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ChatDeltaParamsFinish {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Stop => "stop",
            Self::Length => "length",
            Self::Cancelled => "cancelled",
            Self::Error => "error",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "stop" => Self::Stop,
            "length" => Self::Length,
            "cancelled" => Self::Cancelled,
            "error" => Self::Error,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ChatDeltaParamsFinish")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinkPairParams {
    /// QR payload {"slyy":1,"url","token":"ppt1.…","exp","spki","spki_next"} as text, or the ppt1. code alone when url is set
    pub code: String,
    /// Only when code is a bare ppt1. token
    pub url: Option<String>,
}

impl LinkPairParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "LinkPairParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            code: {
                let p = format!("{}.code", path);
                let x = field(o, "code").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            url: match some(o, "url") {
                Some(x) => { let p = format!("{}.url", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("code".to_string(), Value::Str((&self.code).clone())));
        if let Some(x) = &self.url { m.push(("url".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

/// Never contains the device token (ground rule 11 as amended by ADR 0005).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkStatus {
    /// repair_needed: the DART key matches neither pin (ADR 0005 pin rotation); Haven refuses to connect until paired again
    pub state: LinkStatusState,
    /// wss://<dart-host>/v1/racp/ws
    pub url: Option<String>,
    pub device_id: Option<String>,
    pub spki_pinned: Option<bool>,
    /// RACP version negotiated, e.g. racp.v1
    pub racp: Option<String>,
}

impl LinkStatus {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "LinkStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            state: {
                let p = format!("{}.state", path);
                let x = field(o, "state").ok_or_else(|| err(&p, "required"))?;
                LinkStatusState::from_json_at(x, &p)?
            },
            url: match some(o, "url") {
                Some(x) => { let p = format!("{}.url", path); Some(de_str(x, &p)?) }
                None => None,
            },
            device_id: match some(o, "device_id") {
                Some(x) => { let p = format!("{}.device_id", path); Some(de_str(x, &p)?) }
                None => None,
            },
            spki_pinned: match some(o, "spki_pinned") {
                Some(x) => { let p = format!("{}.spki_pinned", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            racp: match some(o, "racp") {
                Some(x) => { let p = format!("{}.racp", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("state".to_string(), (&self.state).to_json()));
        if let Some(x) = &self.url { m.push(("url".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.device_id { m.push(("device_id".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.spki_pinned { m.push(("spki_pinned".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.racp { m.push(("racp".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

/// repair_needed: the DART key matches neither pin (ADR 0005 pin rotation); Haven refuses to connect until paired again
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStatusState {
    Unpaired,
    Paired,
    Connecting,
    Connected,
    Revoked,
    RepairNeeded,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl LinkStatusState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Unpaired => "unpaired",
            Self::Paired => "paired",
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Revoked => "revoked",
            Self::RepairNeeded => "repair_needed",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "unpaired" => Self::Unpaired,
            "paired" => Self::Paired,
            "connecting" => Self::Connecting,
            "connected" => Self::Connected,
            "revoked" => Self::Revoked,
            "repair_needed" => Self::RepairNeeded,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "LinkStatusState")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentOpenParams {
    pub subprotocol: String,
}

impl AgentOpenParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AgentOpenParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            subprotocol: {
                let p = format!("{}.subprotocol", path);
                let x = field(o, "subprotocol").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("subprotocol".to_string(), Value::Str((&self.subprotocol).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentOpenResult {
    pub channel_id: String,
    pub racp: String,
}

impl AgentOpenResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AgentOpenResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            channel_id: {
                let p = format!("{}.channel_id", path);
                let x = field(o, "channel_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            racp: {
                let p = format!("{}.racp", path);
                let x = field(o, "racp").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("channel_id".to_string(), Value::Str((&self.channel_id).clone())));
        m.push(("racp".to_string(), Value::Str((&self.racp).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentFrame {
    pub channel_id: String,
    /// One RACP JSON-RPC text frame, opaque to Haven (not parsed beyond size). Auth frames are refused: Haven adds its own device credential.
    pub frame: String,
}

impl AgentFrame {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AgentFrame")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            channel_id: {
                let p = format!("{}.channel_id", path);
                let x = field(o, "channel_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            frame: {
                let p = format!("{}.frame", path);
                let x = field(o, "frame").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("channel_id".to_string(), Value::Str((&self.channel_id).clone())));
        m.push(("frame".to_string(), Value::Str((&self.frame).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentCloseParams {
    pub channel_id: String,
}

impl AgentCloseParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AgentCloseParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            channel_id: {
                let p = format!("{}.channel_id", path);
                let x = field(o, "channel_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("channel_id".to_string(), Value::Str((&self.channel_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentClosedParams {
    pub channel_id: String,
    /// WebSocket close code from Slyyd, e.g. 4401 revoked
    pub code: i64,
    pub reason: Option<String>,
}

impl AgentClosedParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AgentClosedParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            channel_id: {
                let p = format!("{}.channel_id", path);
                let x = field(o, "channel_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            code: {
                let p = format!("{}.code", path);
                let x = field(o, "code").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            reason: match some(o, "reason") {
                Some(x) => { let p = format!("{}.reason", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("channel_id".to_string(), Value::Str((&self.channel_id).clone())));
        m.push(("code".to_string(), Value::Num(*(&self.code) as f64)));
        if let Some(x) = &self.reason { m.push(("reason".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

/// A tool the app answers itself, for one run. Name is <agent>__<tool>; input_schema is JSON Schema. Read-only by contract: app tools never change data.
#[derive(Debug, Clone, PartialEq)]
pub struct AppTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

impl AppTool {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AppTool")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            description: {
                let p = format!("{}.description", path);
                let x = field(o, "description").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            input_schema: {
                let p = format!("{}.input_schema", path);
                let x = field(o, "input_schema").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("description".to_string(), Value::Str((&self.description).clone())));
        m.push(("input_schema".to_string(), (&self.input_schema).clone()));
        Value::Obj(m)
    }
}

/// What the app knows where the user asked. kind is app-defined (Mailr: composing, reading, mailbox).
#[derive(Debug, Clone, PartialEq)]
pub struct AssistContext {
    pub kind: String,
    pub text: Option<String>,
    /// IANA name, e.g. Europe/Berlin
    pub time_zone: Option<String>,
    pub now: Option<String>,
}

impl AssistContext {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistContext")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            kind: {
                let p = format!("{}.kind", path);
                let x = field(o, "kind").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            text: match some(o, "text") {
                Some(x) => { let p = format!("{}.text", path); Some(de_str(x, &p)?) }
                None => None,
            },
            time_zone: match some(o, "time_zone") {
                Some(x) => { let p = format!("{}.time_zone", path); Some(de_str(x, &p)?) }
                None => None,
            },
            now: match some(o, "now") {
                Some(x) => { let p = format!("{}.now", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("kind".to_string(), Value::Str((&self.kind).clone())));
        if let Some(x) = &self.text { m.push(("text".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.time_zone { m.push(("time_zone".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.now { m.push(("now".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistRunParams {
    /// Agent profile in the DART (slyyd config, run by pi), e.g. mailr. Slyyd decides which profiles an app key may run.
    pub agent: String,
    pub prompt: String,
    pub context: Option<AssistContext>,
    pub tools: Option<Vec<AppTool>>,
}

impl AssistRunParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistRunParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            agent: {
                let p = format!("{}.agent", path);
                let x = field(o, "agent").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            prompt: {
                let p = format!("{}.prompt", path);
                let x = field(o, "prompt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            context: match some(o, "context") {
                Some(x) => { let p = format!("{}.context", path); Some(AssistContext::from_json_at(x, &p)?) }
                None => None,
            },
            tools: match some(o, "tools") {
                Some(x) => { let p = format!("{}.tools", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(AppTool::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("agent".to_string(), Value::Str((&self.agent).clone())));
        m.push(("prompt".to_string(), Value::Str((&self.prompt).clone())));
        if let Some(x) = &self.context { m.push(("context".to_string(), x.to_json())); }
        if let Some(x) = &self.tools { m.push(("tools".to_string(), Value::Arr(x.iter().map(|y| y.to_json()).collect()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistRunResult {
    pub run_id: String,
}

impl AssistRunResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistRunResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            run_id: {
                let p = format!("{}.run_id", path);
                let x = field(o, "run_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("run_id".to_string(), Value::Str((&self.run_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistRunRef {
    pub run_id: String,
}

impl AssistRunRef {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistRunRef")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            run_id: {
                let p = format!("{}.run_id", path);
                let x = field(o, "run_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("run_id".to_string(), Value::Str((&self.run_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistConfirmParams {
    pub run_id: String,
    pub proposal_id: String,
}

impl AssistConfirmParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistConfirmParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            run_id: {
                let p = format!("{}.run_id", path);
                let x = field(o, "run_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            proposal_id: {
                let p = format!("{}.proposal_id", path);
                let x = field(o, "proposal_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("run_id".to_string(), Value::Str((&self.run_id).clone())));
        m.push(("proposal_id".to_string(), Value::Str((&self.proposal_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistConfirmResult {
    /// What the write did, for the user
    pub text: String,
}

impl AssistConfirmResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistConfirmResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            text: {
                let p = format!("{}.text", path);
                let x = field(o, "text").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("text".to_string(), Value::Str((&self.text).clone())));
        Value::Obj(m)
    }
}

/// Never applied by the agent; the app shows it and the user decides. draft: body, subject?, to?, cc?. event: title, start, end?, all_day?, location?, attendees?, video?, notes? (ISO 8601). action: proposal_id, title, detail, tool, arguments; runs only after assist/confirm.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub r#type: ProposalType,
    pub body: Option<String>,
    pub subject: Option<String>,
    pub to: Option<Vec<String>>,
    pub cc: Option<Vec<String>>,
    pub title: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub all_day: Option<bool>,
    pub location: Option<String>,
    pub attendees: Option<Vec<String>>,
    pub video: Option<bool>,
    pub notes: Option<String>,
    pub proposal_id: Option<String>,
    pub detail: Option<String>,
    /// <source>__<tool> in slyyd
    pub tool: Option<String>,
    pub arguments: Option<Value>,
}

impl Proposal {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Proposal")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            r#type: {
                let p = format!("{}.type", path);
                let x = field(o, "type").ok_or_else(|| err(&p, "required"))?;
                ProposalType::from_json_at(x, &p)?
            },
            body: match some(o, "body") {
                Some(x) => { let p = format!("{}.body", path); Some(de_str(x, &p)?) }
                None => None,
            },
            subject: match some(o, "subject") {
                Some(x) => { let p = format!("{}.subject", path); Some(de_str(x, &p)?) }
                None => None,
            },
            to: match some(o, "to") {
                Some(x) => { let p = format!("{}.to", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
            cc: match some(o, "cc") {
                Some(x) => { let p = format!("{}.cc", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
            title: match some(o, "title") {
                Some(x) => { let p = format!("{}.title", path); Some(de_str(x, &p)?) }
                None => None,
            },
            start: match some(o, "start") {
                Some(x) => { let p = format!("{}.start", path); Some(de_str(x, &p)?) }
                None => None,
            },
            end: match some(o, "end") {
                Some(x) => { let p = format!("{}.end", path); Some(de_str(x, &p)?) }
                None => None,
            },
            all_day: match some(o, "all_day") {
                Some(x) => { let p = format!("{}.all_day", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            location: match some(o, "location") {
                Some(x) => { let p = format!("{}.location", path); Some(de_str(x, &p)?) }
                None => None,
            },
            attendees: match some(o, "attendees") {
                Some(x) => { let p = format!("{}.attendees", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
            video: match some(o, "video") {
                Some(x) => { let p = format!("{}.video", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            notes: match some(o, "notes") {
                Some(x) => { let p = format!("{}.notes", path); Some(de_str(x, &p)?) }
                None => None,
            },
            proposal_id: match some(o, "proposal_id") {
                Some(x) => { let p = format!("{}.proposal_id", path); Some(de_str(x, &p)?) }
                None => None,
            },
            detail: match some(o, "detail") {
                Some(x) => { let p = format!("{}.detail", path); Some(de_str(x, &p)?) }
                None => None,
            },
            tool: match some(o, "tool") {
                Some(x) => { let p = format!("{}.tool", path); Some(de_str(x, &p)?) }
                None => None,
            },
            arguments: match some(o, "arguments") {
                Some(x) => { let p = format!("{}.arguments", path); Some(x.clone()) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("type".to_string(), (&self.r#type).to_json()));
        if let Some(x) = &self.body { m.push(("body".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.subject { m.push(("subject".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.to { m.push(("to".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.cc { m.push(("cc".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.title { m.push(("title".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.start { m.push(("start".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.end { m.push(("end".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.all_day { m.push(("all_day".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.location { m.push(("location".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.attendees { m.push(("attendees".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.video { m.push(("video".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.notes { m.push(("notes".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.proposal_id { m.push(("proposal_id".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.detail { m.push(("detail".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.tool { m.push(("tool".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.arguments { m.push(("arguments".to_string(), x.clone())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalType {
    Draft,
    Event,
    Action,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ProposalType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Draft => "draft",
            Self::Event => "event",
            Self::Action => "action",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "draft" => Self::Draft,
            "event" => Self::Event,
            "action" => Self::Action,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ProposalType")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

/// In order per run; may arrive before the assist/run response (buffer by run_id). Unknown kinds are ignored. text: append text. step: what the agent did. source: a cited non-app source. proposal: see Proposal. done / error: end of run.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistEvent {
    pub run_id: String,
    pub kind: AssistEventKind,
    pub text: Option<String>,
    pub title: Option<String>,
    pub uri: Option<String>,
    pub proposal: Option<Proposal>,
    pub error: Option<Error>,
}

impl AssistEvent {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistEvent")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            run_id: {
                let p = format!("{}.run_id", path);
                let x = field(o, "run_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            kind: {
                let p = format!("{}.kind", path);
                let x = field(o, "kind").ok_or_else(|| err(&p, "required"))?;
                AssistEventKind::from_json_at(x, &p)?
            },
            text: match some(o, "text") {
                Some(x) => { let p = format!("{}.text", path); Some(de_str(x, &p)?) }
                None => None,
            },
            title: match some(o, "title") {
                Some(x) => { let p = format!("{}.title", path); Some(de_str(x, &p)?) }
                None => None,
            },
            uri: match some(o, "uri") {
                Some(x) => { let p = format!("{}.uri", path); Some(de_str(x, &p)?) }
                None => None,
            },
            proposal: match some(o, "proposal") {
                Some(x) => { let p = format!("{}.proposal", path); Some(Proposal::from_json_at(x, &p)?) }
                None => None,
            },
            error: match some(o, "error") {
                Some(x) => { let p = format!("{}.error", path); Some(Error::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("run_id".to_string(), Value::Str((&self.run_id).clone())));
        m.push(("kind".to_string(), (&self.kind).to_json()));
        if let Some(x) = &self.text { m.push(("text".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.title { m.push(("title".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.uri { m.push(("uri".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.proposal { m.push(("proposal".to_string(), x.to_json())); }
        if let Some(x) = &self.error { m.push(("error".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssistEventKind {
    Text,
    Step,
    Source,
    Proposal,
    Done,
    Error,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl AssistEventKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Text => "text",
            Self::Step => "step",
            Self::Source => "source",
            Self::Proposal => "proposal",
            Self::Done => "done",
            Self::Error => "error",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "text" => Self::Text,
            "step" => Self::Step,
            "source" => Self::Source,
            "proposal" => Self::Proposal,
            "done" => Self::Done,
            "error" => Self::Error,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AssistEventKind")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppToolsCallParams {
    pub run_id: String,
    pub name: String,
    pub arguments: Value,
}

impl AppToolsCallParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AppToolsCallParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            run_id: {
                let p = format!("{}.run_id", path);
                let x = field(o, "run_id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            arguments: {
                let p = format!("{}.arguments", path);
                let x = field(o, "arguments").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("run_id".to_string(), Value::Str((&self.run_id).clone())));
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("arguments".to_string(), (&self.arguments).clone()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolContent {
    pub r#type: ToolContentType,
    pub text: String,
}

impl ToolContent {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolContent")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            r#type: {
                let p = format!("{}.type", path);
                let x = field(o, "type").ok_or_else(|| err(&p, "required"))?;
                ToolContentType::from_json_at(x, &p)?
            },
            text: {
                let p = format!("{}.text", path);
                let x = field(o, "text").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("type".to_string(), (&self.r#type).to_json()));
        m.push(("text".to_string(), Value::Str((&self.text).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolContentType {
    Text,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ToolContentType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Text => "text",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "text" => Self::Text,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolContentType")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

/// A failing tool is a result with is_error=true (the agent sees it), not a JSON-RPC error.
#[derive(Debug, Clone, PartialEq)]
pub struct AppToolsCallResult {
    pub content: Vec<ToolContent>,
    pub is_error: Option<bool>,
}

impl AppToolsCallResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AppToolsCallResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            content: {
                let p = format!("{}.content", path);
                let x = field(o, "content").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ToolContent::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            is_error: match some(o, "is_error") {
                Some(x) => { let p = format!("{}.is_error", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("content".to_string(), Value::Arr((&self.content).iter().map(|y| y.to_json()).collect())));
        if let Some(x) = &self.is_error { m.push(("is_error".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}
