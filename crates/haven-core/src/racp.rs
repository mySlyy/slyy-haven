//! Generated from contracts/racp/v1/racp.schema.json (sha256 6fc2f36c3f3d443253d97406603059d8a29333109133f7be7c6eeb5bb3bc8549) by mySlyy/.github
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
    pub const CONNECTION_INITIALIZE: &str = "connection/initialize";
    pub const CONNECTION_PING: &str = "connection/ping";
    pub const HOST_LIST: &str = "host/list";
    pub const PROJECT_LIST: &str = "project/list";
    pub const SESSION_LIST: &str = "session/list";
    pub const SESSION_GET: &str = "session/get";
    pub const SESSION_CREATE: &str = "session/create";
    pub const SESSION_ATTACH: &str = "session/attach";
    pub const SESSION_HISTORY: &str = "session/history";
    pub const EVENTS_SUBSCRIBE: &str = "events/subscribe";
    pub const EVENTS_UNSUBSCRIBE: &str = "events/unsubscribe";
    pub const EVENTS_ACK: &str = "events/ack";
    pub const TURN_START: &str = "turn/start";
    pub const TURN_GET: &str = "turn/get";
    pub const TURN_STOP: &str = "turn/stop";
    pub const TURN_INTERRUPT: &str = "turn/interrupt";
    pub const TURN_CANCEL: &str = "turn/cancel";
    pub const TURN_PRIORITIZE: &str = "turn/prioritize";
    pub const APPROVAL_RESPOND: &str = "approval/respond";
    pub const INPUT_RESPOND: &str = "input/respond";
    pub const ATTACHMENT_CREATE: &str = "attachment/create";
    pub const ATTACHMENT_COMPLETE: &str = "attachment/complete";
    pub const TOOLS_ADVERTISE: &str = "tools/advertise";
    pub const SESSION_REVOKE: &str = "session/revoke";
    pub const SESSION_ARCHIVE: &str = "session/archive";
    pub const SESSION_CONFIGURE: &str = "session/configure";
    pub const SESSION_FORK: &str = "session/fork";
    pub const SESSION_RENAME: &str = "session/rename";
    pub const SESSION_DERIVE_TITLE: &str = "session/deriveTitle";
    pub const SESSION_DELETE: &str = "session/delete";
    pub const SESSION_COMPACT: &str = "session/compact";
    pub const WORKSPACE_LIST: &str = "workspace/list";
    pub const WORKSPACE_READ: &str = "workspace/read";
    pub const WORKSPACE_DIFF: &str = "workspace/diff";
    pub const WORKSPACE_TOOL_EXECUTE: &str = "workspace/toolExecute";
    pub const WORKSPACE_TOOL_ABORT: &str = "workspace/toolAbort";
    pub const WORKSPACE_TOOL_SHELL: &str = "workspace/toolShell";
    pub const WORKSPACE_FILES: &str = "workspace/files";
    pub const WORKSPACE_PLUGIN_FILES: &str = "workspace/pluginFiles";
    pub const TERMINAL_OPEN: &str = "terminal/open";
    pub const TERMINAL_INPUT: &str = "terminal/input";
    pub const TERMINAL_RESIZE: &str = "terminal/resize";
    pub const TERMINAL_CLOSE: &str = "terminal/close";
    pub const CONNECTION_PAIR: &str = "connection/pair";
    pub const PROJECT_REGISTER: &str = "project/register";
    pub const PROJECT_BROWSE: &str = "project/browse";
    pub const DEVICE_ISSUE_PAIRING: &str = "device/issuePairing";
    pub const DEVICE_LIST: &str = "device/list";
    pub const DEVICE_REVOKE: &str = "device/revoke";
    pub const COMPLETION_STREAM: &str = "completion/stream";
    pub const COMPLETION_CANCEL: &str = "completion/cancel";
}

/// Requests the server sends to the client (`x-server-requests`).
pub mod server_request {
    pub const APPROVAL_REQUEST: &str = "approval/request";
    pub const INPUT_REQUEST: &str = "input/request";
    pub const TOOL_EXECUTE: &str = "tool/execute";
}

/// Notification names (`x-notifications`).
pub mod notification {
    pub const SESSION_EVENT: &str = "session/event";
    pub const EVENTS_CLOSED: &str = "events/closed";
    pub const NOTIFICATIONS_INITIALIZED: &str = "notifications/initialized";
    pub const COMPLETION_DELTA: &str = "completion/delta";
}

/// Error codes (`x-errors`).
pub mod error_code {
    pub const UNAUTHORIZED: &str = "UNAUTHORIZED";
    pub const FORBIDDEN: &str = "FORBIDDEN";
    pub const PROTOCOL_MISMATCH: &str = "PROTOCOL_MISMATCH";
    pub const METHOD_NOT_FOUND: &str = "METHOD_NOT_FOUND";
    pub const INVALID_ARGUMENT: &str = "INVALID_ARGUMENT";
    pub const NOT_FOUND: &str = "NOT_FOUND";
    pub const AGENT_UNAVAILABLE: &str = "AGENT_UNAVAILABLE";
    pub const AGENT_BUSY: &str = "AGENT_BUSY";
    pub const CONFLICT: &str = "CONFLICT";
    pub const IDEMPOTENCY_CONFLICT: &str = "IDEMPOTENCY_CONFLICT";
    pub const CURSOR_EXPIRED: &str = "CURSOR_EXPIRED";
    pub const CLIENT_TOO_SLOW: &str = "CLIENT_TOO_SLOW";
    pub const APPROVAL_EXPIRED: &str = "APPROVAL_EXPIRED";
    pub const APPROVAL_STALE: &str = "APPROVAL_STALE";
    pub const PAYLOAD_TOO_LARGE: &str = "PAYLOAD_TOO_LARGE";
    pub const RATE_LIMITED: &str = "RATE_LIMITED";
    pub const TOOL_FAILED: &str = "TOOL_FAILED";
    pub const PAIRING_FAILED: &str = "PAIRING_FAILED";
    pub const PAIRING_TOKEN_EXPIRED: &str = "PAIRING_TOKEN_EXPIRED";
    pub const CAPABILITY_UNAVAILABLE: &str = "CAPABILITY_UNAVAILABLE";
    pub const REMOTE_PATH_NOT_FOUND: &str = "REMOTE_PATH_NOT_FOUND";
    pub const REMOTE_PATH_FORBIDDEN: &str = "REMOTE_PATH_FORBIDDEN";
    pub const INTERNAL: &str = "INTERNAL";
}

pub type WorkspacePluginFilesResult = Value;

#[derive(Debug, Clone, PartialEq)]
pub struct WorkspacePluginFilesRequest {
    pub path: String,
    pub r#ref: String,
    pub operation: WorkspacePluginFilesRequestOperation,
    pub scope: Vec<String>,
}

impl WorkspacePluginFilesRequest {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "WorkspacePluginFilesRequest")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            path: {
                let p = format!("{}.path", path);
                let x = field(o, "path").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            r#ref: {
                let p = format!("{}.ref", path);
                let x = field(o, "ref").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            operation: {
                let p = format!("{}.operation", path);
                let x = field(o, "operation").ok_or_else(|| err(&p, "required"))?;
                WorkspacePluginFilesRequestOperation::from_json_at(x, &p)?
            },
            scope: {
                let p = format!("{}.scope", path);
                let x = field(o, "scope").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("path".to_string(), Value::Str((&self.path).clone())));
        m.push(("ref".to_string(), Value::Str((&self.r#ref).clone())));
        m.push(("operation".to_string(), (&self.operation).to_json()));
        m.push(("scope".to_string(), Value::Arr((&self.scope).iter().map(|y| Value::Str(y.clone())).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspacePluginFilesRequestOperation {
    List,
    Preview,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl WorkspacePluginFilesRequestOperation {
    pub fn as_str(&self) -> &str {
        match self {
            Self::List => "list",
            Self::Preview => "preview",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "list" => Self::List,
            "preview" => Self::Preview,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "WorkspacePluginFilesRequestOperation")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RequestContext {
    pub request_id: String,
    pub idempotency_key: Option<String>,
    pub expected_revision: Option<i64>,
    pub traceparent: Option<String>,
}

impl RequestContext {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "RequestContext")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            request_id: {
                let p = format!("{}.requestId", path);
                let x = field(o, "requestId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            idempotency_key: match some(o, "idempotencyKey") {
                Some(x) => { let p = format!("{}.idempotencyKey", path); Some(de_str(x, &p)?) }
                None => None,
            },
            expected_revision: match some(o, "expectedRevision") {
                Some(x) => { let p = format!("{}.expectedRevision", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            traceparent: match some(o, "traceparent") {
                Some(x) => { let p = format!("{}.traceparent", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("requestId".to_string(), Value::Str((&self.request_id).clone())));
        if let Some(x) = &self.idempotency_key { m.push(("idempotencyKey".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.expected_revision { m.push(("expectedRevision".to_string(), Value::Num(*x as f64))); }
        if let Some(x) = &self.traceparent { m.push(("traceparent".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub workspace_label: Option<String>,
    pub mode: SessionMode,
    pub status: SessionStatus,
    pub planning_state: SessionPlanningState,
    pub permission_mode: SessionPermissionMode,
    pub active_turn_id: Option<String>,
    pub queued_turn_ids: Vec<String>,
    pub revision: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl Session {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Session")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            title: {
                let p = format!("{}.title", path);
                let x = field(o, "title").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            project_id: match some(o, "projectId") {
                Some(x) => { let p = format!("{}.projectId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            workspace_label: match some(o, "workspaceLabel") {
                Some(x) => { let p = format!("{}.workspaceLabel", path); Some(de_str(x, &p)?) }
                None => None,
            },
            mode: {
                let p = format!("{}.mode", path);
                let x = field(o, "mode").ok_or_else(|| err(&p, "required"))?;
                SessionMode::from_json_at(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                SessionStatus::from_json_at(x, &p)?
            },
            planning_state: {
                let p = format!("{}.planningState", path);
                let x = field(o, "planningState").ok_or_else(|| err(&p, "required"))?;
                SessionPlanningState::from_json_at(x, &p)?
            },
            permission_mode: {
                let p = format!("{}.permissionMode", path);
                let x = field(o, "permissionMode").ok_or_else(|| err(&p, "required"))?;
                SessionPermissionMode::from_json_at(x, &p)?
            },
            active_turn_id: match some(o, "activeTurnId") {
                Some(x) => { let p = format!("{}.activeTurnId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            queued_turn_ids: {
                let p = format!("{}.queuedTurnIds", path);
                let x = field(o, "queuedTurnIds").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            revision: {
                let p = format!("{}.revision", path);
                let x = field(o, "revision").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            created_at: {
                let p = format!("{}.createdAt", path);
                let x = field(o, "createdAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            updated_at: {
                let p = format!("{}.updatedAt", path);
                let x = field(o, "updatedAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("title".to_string(), Value::Str((&self.title).clone())));
        if let Some(x) = &self.project_id { m.push(("projectId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.workspace_label { m.push(("workspaceLabel".to_string(), Value::Str(x.clone()))); }
        m.push(("mode".to_string(), (&self.mode).to_json()));
        m.push(("status".to_string(), (&self.status).to_json()));
        m.push(("planningState".to_string(), (&self.planning_state).to_json()));
        m.push(("permissionMode".to_string(), (&self.permission_mode).to_json()));
        if let Some(x) = &self.active_turn_id { m.push(("activeTurnId".to_string(), Value::Str(x.clone()))); }
        m.push(("queuedTurnIds".to_string(), Value::Arr((&self.queued_turn_ids).iter().map(|y| Value::Str(y.clone())).collect())));
        m.push(("revision".to_string(), Value::Num(*(&self.revision) as f64)));
        m.push(("createdAt".to_string(), Value::Str((&self.created_at).clone())));
        m.push(("updatedAt".to_string(), Value::Str((&self.updated_at).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionMode {
    Agent,
    Plan,
    Goal,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl SessionMode {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Agent => "agent",
            Self::Plan => "plan",
            Self::Goal => "goal",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "agent" => Self::Agent,
            "plan" => Self::Plan,
            "goal" => Self::Goal,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionMode")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStatus {
    Idle,
    Running,
    WaitingPermission,
    Aborted,
    Error,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl SessionStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::WaitingPermission => "waiting_permission",
            Self::Aborted => "aborted",
            Self::Error => "error",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "idle" => Self::Idle,
            "running" => Self::Running,
            "waiting_permission" => Self::WaitingPermission,
            "aborted" => Self::Aborted,
            "error" => Self::Error,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionPlanningState {
    Inactive,
    Planning,
    AwaitingApproval,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl SessionPlanningState {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Inactive => "inactive",
            Self::Planning => "planning",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "inactive" => Self::Inactive,
            "planning" => Self::Planning,
            "awaiting_approval" => Self::AwaitingApproval,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionPlanningState")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionPermissionMode {
    Ask,
    AcceptEdits,
    Auto,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl SessionPermissionMode {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Ask => "ask",
            Self::AcceptEdits => "accept-edits",
            Self::Auto => "auto",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "ask" => Self::Ask,
            "accept-edits" => Self::AcceptEdits,
            "auto" => Self::Auto,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionPermissionMode")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub id: String,
    pub session_id: String,
    pub status: TurnStatus,
    pub admission: TurnAdmission,
    pub queue_position: Option<i64>,
    pub effective_permission_mode: SessionPermissionMode,
    pub idempotency_key: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub error: Option<RemoteError>,
}

impl Turn {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Turn")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                TurnStatus::from_json_at(x, &p)?
            },
            admission: {
                let p = format!("{}.admission", path);
                let x = field(o, "admission").ok_or_else(|| err(&p, "required"))?;
                TurnAdmission::from_json_at(x, &p)?
            },
            queue_position: match some(o, "queuePosition") {
                Some(x) => { let p = format!("{}.queuePosition", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            effective_permission_mode: {
                let p = format!("{}.effectivePermissionMode", path);
                let x = field(o, "effectivePermissionMode").ok_or_else(|| err(&p, "required"))?;
                SessionPermissionMode::from_json_at(x, &p)?
            },
            idempotency_key: match some(o, "idempotencyKey") {
                Some(x) => { let p = format!("{}.idempotencyKey", path); Some(de_str(x, &p)?) }
                None => None,
            },
            started_at: match some(o, "startedAt") {
                Some(x) => { let p = format!("{}.startedAt", path); Some(de_str(x, &p)?) }
                None => None,
            },
            ended_at: match some(o, "endedAt") {
                Some(x) => { let p = format!("{}.endedAt", path); Some(de_str(x, &p)?) }
                None => None,
            },
            error: match some(o, "error") {
                Some(x) => { let p = format!("{}.error", path); Some(RemoteError::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("status".to_string(), (&self.status).to_json()));
        m.push(("admission".to_string(), (&self.admission).to_json()));
        if let Some(x) = &self.queue_position { m.push(("queuePosition".to_string(), Value::Num(*x as f64))); }
        m.push(("effectivePermissionMode".to_string(), (&self.effective_permission_mode).to_json()));
        if let Some(x) = &self.idempotency_key { m.push(("idempotencyKey".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.started_at { m.push(("startedAt".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.ended_at { m.push(("endedAt".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.error { m.push(("error".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnStatus {
    Queued,
    Running,
    WaitingApproval,
    WaitingInput,
    Completed,
    Interrupted,
    Failed,
    Canceled,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl TurnStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::WaitingInput => "waiting_input",
            Self::Completed => "completed",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "waiting_approval" => Self::WaitingApproval,
            "waiting_input" => Self::WaitingInput,
            "completed" => Self::Completed,
            "interrupted" => Self::Interrupted,
            "failed" => Self::Failed,
            "canceled" => Self::Canceled,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "TurnStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnAdmission {
    RejectIfBusy,
    Queue,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl TurnAdmission {
    pub fn as_str(&self) -> &str {
        match self {
            Self::RejectIfBusy => "reject_if_busy",
            Self::Queue => "queue",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "reject_if_busy" => Self::RejectIfBusy,
            "queue" => Self::Queue,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "TurnAdmission")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemoteError {
    pub code: String,
    pub message: String,
    pub retriable: bool,
    pub trace_id: String,
    pub details: Option<Value>,
}

impl RemoteError {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "RemoteError")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            code: {
                let p = format!("{}.code", path);
                let x = field(o, "code").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            message: {
                let p = format!("{}.message", path);
                let x = field(o, "message").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            retriable: {
                let p = format!("{}.retriable", path);
                let x = field(o, "retriable").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            trace_id: {
                let p = format!("{}.traceId", path);
                let x = field(o, "traceId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            details: match some(o, "details") {
                Some(x) => { let p = format!("{}.details", path); Some(x.clone()) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("code".to_string(), Value::Str((&self.code).clone())));
        m.push(("message".to_string(), Value::Str((&self.message).clone())));
        m.push(("retriable".to_string(), Value::Bool(*(&self.retriable))));
        m.push(("traceId".to_string(), Value::Str((&self.trace_id).clone())));
        if let Some(x) = &self.details { m.push(("details".to_string(), x.clone())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cursor {
    pub epoch: String,
    pub sequence: i64,
}

impl Cursor {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Cursor")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            epoch: {
                let p = format!("{}.epoch", path);
                let x = field(o, "epoch").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            sequence: {
                let p = format!("{}.sequence", path);
                let x = field(o, "sequence").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("epoch".to_string(), Value::Str((&self.epoch).clone())));
        m.push(("sequence".to_string(), Value::Num(*(&self.sequence) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventEnvelope {
    pub event_id: String,
    pub scope: EventEnvelopeScope,
    pub session_id: Option<String>,
    pub turn_id: Option<String>,
    pub epoch: String,
    pub sequence: Option<i64>,
    pub after_sequence: Option<i64>,
    pub revision: i64,
    pub kind: EventEnvelopeKind,
    pub occurred_at: String,
    pub parent_tool_call_id: Option<String>,
    pub nested_parent_tool_call_id: Option<String>,
    pub agent_name: Option<String>,
    pub payload: Value,
}

impl EventEnvelope {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "EventEnvelope")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            event_id: {
                let p = format!("{}.eventId", path);
                let x = field(o, "eventId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            scope: {
                let p = format!("{}.scope", path);
                let x = field(o, "scope").ok_or_else(|| err(&p, "required"))?;
                EventEnvelopeScope::from_json_at(x, &p)?
            },
            session_id: match some(o, "sessionId") {
                Some(x) => { let p = format!("{}.sessionId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            turn_id: match some(o, "turnId") {
                Some(x) => { let p = format!("{}.turnId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            epoch: {
                let p = format!("{}.epoch", path);
                let x = field(o, "epoch").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            sequence: match some(o, "sequence") {
                Some(x) => { let p = format!("{}.sequence", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            after_sequence: match some(o, "afterSequence") {
                Some(x) => { let p = format!("{}.afterSequence", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            revision: {
                let p = format!("{}.revision", path);
                let x = field(o, "revision").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            kind: {
                let p = format!("{}.kind", path);
                let x = field(o, "kind").ok_or_else(|| err(&p, "required"))?;
                EventEnvelopeKind::from_json_at(x, &p)?
            },
            occurred_at: {
                let p = format!("{}.occurredAt", path);
                let x = field(o, "occurredAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            parent_tool_call_id: match some(o, "parentToolCallId") {
                Some(x) => { let p = format!("{}.parentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            nested_parent_tool_call_id: match some(o, "nestedParentToolCallId") {
                Some(x) => { let p = format!("{}.nestedParentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            agent_name: match some(o, "agentName") {
                Some(x) => { let p = format!("{}.agentName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            payload: {
                let p = format!("{}.payload", path);
                let x = field(o, "payload").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("eventId".to_string(), Value::Str((&self.event_id).clone())));
        m.push(("scope".to_string(), (&self.scope).to_json()));
        if let Some(x) = &self.session_id { m.push(("sessionId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.turn_id { m.push(("turnId".to_string(), Value::Str(x.clone()))); }
        m.push(("epoch".to_string(), Value::Str((&self.epoch).clone())));
        if let Some(x) = &self.sequence { m.push(("sequence".to_string(), Value::Num(*x as f64))); }
        if let Some(x) = &self.after_sequence { m.push(("afterSequence".to_string(), Value::Num(*x as f64))); }
        m.push(("revision".to_string(), Value::Num(*(&self.revision) as f64)));
        m.push(("kind".to_string(), (&self.kind).to_json()));
        m.push(("occurredAt".to_string(), Value::Str((&self.occurred_at).clone())));
        if let Some(x) = &self.parent_tool_call_id { m.push(("parentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.nested_parent_tool_call_id { m.push(("nestedParentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.agent_name { m.push(("agentName".to_string(), Value::Str(x.clone()))); }
        m.push(("payload".to_string(), (&self.payload).clone()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventEnvelopeScope {
    Session,
    Host,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl EventEnvelopeScope {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Session => "session",
            Self::Host => "host",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "session" => Self::Session,
            "host" => Self::Host,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "EventEnvelopeScope")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventEnvelopeKind {
    SessionCreated,
    SessionChanged,
    SessionArchived,
    HostChanged,
    TurnQueued,
    TurnStarted,
    TurnCompleted,
    TurnInterrupted,
    TurnFailed,
    TurnCanceled,
    TurnActivity,
    ItemStarted,
    ItemDelta,
    ItemCompleted,
    ToolProgress,
    TerminalChanged,
    TerminalOutput,
    ApprovalRequested,
    ApprovalResolved,
    InputRequested,
    InputResolved,
    ResyncRequired,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl EventEnvelopeKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::SessionCreated => "session.created",
            Self::SessionChanged => "session.changed",
            Self::SessionArchived => "session.archived",
            Self::HostChanged => "host.changed",
            Self::TurnQueued => "turn.queued",
            Self::TurnStarted => "turn.started",
            Self::TurnCompleted => "turn.completed",
            Self::TurnInterrupted => "turn.interrupted",
            Self::TurnFailed => "turn.failed",
            Self::TurnCanceled => "turn.canceled",
            Self::TurnActivity => "turn.activity",
            Self::ItemStarted => "item.started",
            Self::ItemDelta => "item.delta",
            Self::ItemCompleted => "item.completed",
            Self::ToolProgress => "tool.progress",
            Self::TerminalChanged => "terminal.changed",
            Self::TerminalOutput => "terminal.output",
            Self::ApprovalRequested => "approval.requested",
            Self::ApprovalResolved => "approval.resolved",
            Self::InputRequested => "input.requested",
            Self::InputResolved => "input.resolved",
            Self::ResyncRequired => "resync.required",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "session.created" => Self::SessionCreated,
            "session.changed" => Self::SessionChanged,
            "session.archived" => Self::SessionArchived,
            "host.changed" => Self::HostChanged,
            "turn.queued" => Self::TurnQueued,
            "turn.started" => Self::TurnStarted,
            "turn.completed" => Self::TurnCompleted,
            "turn.interrupted" => Self::TurnInterrupted,
            "turn.failed" => Self::TurnFailed,
            "turn.canceled" => Self::TurnCanceled,
            "turn.activity" => Self::TurnActivity,
            "item.started" => Self::ItemStarted,
            "item.delta" => Self::ItemDelta,
            "item.completed" => Self::ItemCompleted,
            "tool.progress" => Self::ToolProgress,
            "terminal.changed" => Self::TerminalChanged,
            "terminal.output" => Self::TerminalOutput,
            "approval.requested" => Self::ApprovalRequested,
            "approval.resolved" => Self::ApprovalResolved,
            "input.requested" => Self::InputRequested,
            "input.resolved" => Self::InputResolved,
            "resync.required" => Self::ResyncRequired,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "EventEnvelopeKind")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemSummary {
    pub id: String,
    pub turn_id: String,
    pub item_type: ItemSummaryItemType,
    pub status: ItemSummaryStatus,
    pub sequence: Option<i64>,
    pub created_at: String,
    pub parent_tool_call_id: Option<String>,
    pub nested_parent_tool_call_id: Option<String>,
    pub agent_name: Option<String>,
    pub content: Value,
    pub proposal: Option<Proposal>,
}

impl ItemSummary {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ItemSummary")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            turn_id: {
                let p = format!("{}.turnId", path);
                let x = field(o, "turnId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            item_type: {
                let p = format!("{}.itemType", path);
                let x = field(o, "itemType").ok_or_else(|| err(&p, "required"))?;
                ItemSummaryItemType::from_json_at(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                ItemSummaryStatus::from_json_at(x, &p)?
            },
            sequence: match some(o, "sequence") {
                Some(x) => { let p = format!("{}.sequence", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            created_at: {
                let p = format!("{}.createdAt", path);
                let x = field(o, "createdAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            parent_tool_call_id: match some(o, "parentToolCallId") {
                Some(x) => { let p = format!("{}.parentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            nested_parent_tool_call_id: match some(o, "nestedParentToolCallId") {
                Some(x) => { let p = format!("{}.nestedParentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            agent_name: match some(o, "agentName") {
                Some(x) => { let p = format!("{}.agentName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            content: {
                let p = format!("{}.content", path);
                let x = field(o, "content").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
            proposal: match some(o, "proposal") {
                Some(x) => { let p = format!("{}.proposal", path); Some(Proposal::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("turnId".to_string(), Value::Str((&self.turn_id).clone())));
        m.push(("itemType".to_string(), (&self.item_type).to_json()));
        m.push(("status".to_string(), (&self.status).to_json()));
        if let Some(x) = &self.sequence { m.push(("sequence".to_string(), Value::Num(*x as f64))); }
        m.push(("createdAt".to_string(), Value::Str((&self.created_at).clone())));
        if let Some(x) = &self.parent_tool_call_id { m.push(("parentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.nested_parent_tool_call_id { m.push(("nestedParentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.agent_name { m.push(("agentName".to_string(), Value::Str(x.clone()))); }
        m.push(("content".to_string(), (&self.content).clone()));
        if let Some(x) = &self.proposal { m.push(("proposal".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemSummaryItemType {
    Message,
    Tool,
    Compaction,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ItemSummaryItemType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Message => "message",
            Self::Tool => "tool",
            Self::Compaction => "compaction",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "message" => Self::Message,
            "tool" => Self::Tool,
            "compaction" => Self::Compaction,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ItemSummaryItemType")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemSummaryStatus {
    Streaming,
    Completed,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ItemSummaryStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Streaming => "streaming",
            Self::Completed => "completed",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "streaming" => Self::Streaming,
            "completed" => Self::Completed,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ItemSummaryStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

/// hub specs/002 rule 13: output of the profile's propose tool, carried on item.completed. Never applied by the agent; the app shows it and the user decides. draft: body, subject?, to?, cc?. event: title, start, end?, allDay?, location?, attendees?, video?, notes? (ISO 8601). Writes are not proposals: they are approval.requested (rule 14). Haven maps fields 1:1 to haven.v1.1 Proposal (snake_case, kind -> type).
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub id: String,
    pub kind: ProposalKind,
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
}

impl Proposal {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Proposal")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            kind: {
                let p = format!("{}.kind", path);
                let x = field(o, "kind").ok_or_else(|| err(&p, "required"))?;
                ProposalKind::from_json_at(x, &p)?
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
            all_day: match some(o, "allDay") {
                Some(x) => { let p = format!("{}.allDay", path); Some(de_bool(x, &p)?) }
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
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("kind".to_string(), (&self.kind).to_json()));
        if let Some(x) = &self.body { m.push(("body".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.subject { m.push(("subject".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.to { m.push(("to".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.cc { m.push(("cc".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.title { m.push(("title".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.start { m.push(("start".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.end { m.push(("end".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.all_day { m.push(("allDay".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.location { m.push(("location".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.attendees { m.push(("attendees".to_string(), Value::Arr(x.iter().map(|y| Value::Str(y.clone())).collect()))); }
        if let Some(x) = &self.video { m.push(("video".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.notes { m.push(("notes".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalKind {
    Draft,
    Event,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ProposalKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Draft => "draft",
            Self::Event => "event",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "draft" => Self::Draft,
            "event" => Self::Event,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ProposalKind")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub session: Session,
    pub active_turn: Option<Turn>,
    pub queued_turns: Vec<Turn>,
    pub items: Vec<SessionSnapshotItemsItem>,
    pub active_items: Vec<SessionSnapshotItemsItem>,
    pub pending_approvals: Vec<ApprovalRequest>,
    pub pending_inputs: Vec<InputRequest>,
    pub has_more_history: bool,
    pub cursor: Cursor,
    pub revision: i64,
    pub generated_at: String,
}

impl SessionSnapshot {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionSnapshot")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            session: {
                let p = format!("{}.session", path);
                let x = field(o, "session").ok_or_else(|| err(&p, "required"))?;
                Session::from_json_at(x, &p)?
            },
            active_turn: match some(o, "activeTurn") {
                Some(x) => { let p = format!("{}.activeTurn", path); Some(Turn::from_json_at(x, &p)?) }
                None => None,
            },
            queued_turns: {
                let p = format!("{}.queuedTurns", path);
                let x = field(o, "queuedTurns").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(Turn::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            items: {
                let p = format!("{}.items", path);
                let x = field(o, "items").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(SessionSnapshotItemsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            active_items: {
                let p = format!("{}.activeItems", path);
                let x = field(o, "activeItems").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(SessionSnapshotItemsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            pending_approvals: {
                let p = format!("{}.pendingApprovals", path);
                let x = field(o, "pendingApprovals").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ApprovalRequest::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            pending_inputs: {
                let p = format!("{}.pendingInputs", path);
                let x = field(o, "pendingInputs").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InputRequest::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            has_more_history: {
                let p = format!("{}.hasMoreHistory", path);
                let x = field(o, "hasMoreHistory").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            cursor: {
                let p = format!("{}.cursor", path);
                let x = field(o, "cursor").ok_or_else(|| err(&p, "required"))?;
                Cursor::from_json_at(x, &p)?
            },
            revision: {
                let p = format!("{}.revision", path);
                let x = field(o, "revision").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            generated_at: {
                let p = format!("{}.generatedAt", path);
                let x = field(o, "generatedAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("session".to_string(), (&self.session).to_json()));
        if let Some(x) = &self.active_turn { m.push(("activeTurn".to_string(), x.to_json())); }
        m.push(("queuedTurns".to_string(), Value::Arr((&self.queued_turns).iter().map(|y| y.to_json()).collect())));
        m.push(("items".to_string(), Value::Arr((&self.items).iter().map(|y| y.to_json()).collect())));
        m.push(("activeItems".to_string(), Value::Arr((&self.active_items).iter().map(|y| y.to_json()).collect())));
        m.push(("pendingApprovals".to_string(), Value::Arr((&self.pending_approvals).iter().map(|y| y.to_json()).collect())));
        m.push(("pendingInputs".to_string(), Value::Arr((&self.pending_inputs).iter().map(|y| y.to_json()).collect())));
        m.push(("hasMoreHistory".to_string(), Value::Bool(*(&self.has_more_history))));
        m.push(("cursor".to_string(), (&self.cursor).to_json()));
        m.push(("revision".to_string(), Value::Num(*(&self.revision) as f64)));
        m.push(("generatedAt".to_string(), Value::Str((&self.generated_at).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshotItemsItem {
    pub id: String,
    pub turn_id: String,
    pub item_type: ItemSummaryItemType,
    pub status: ItemSummaryStatus,
    pub sequence: Option<i64>,
    pub created_at: String,
    pub parent_tool_call_id: Option<String>,
    pub nested_parent_tool_call_id: Option<String>,
    pub agent_name: Option<String>,
    pub content: Value,
}

impl SessionSnapshotItemsItem {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionSnapshotItemsItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            turn_id: {
                let p = format!("{}.turnId", path);
                let x = field(o, "turnId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            item_type: {
                let p = format!("{}.itemType", path);
                let x = field(o, "itemType").ok_or_else(|| err(&p, "required"))?;
                ItemSummaryItemType::from_json_at(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                ItemSummaryStatus::from_json_at(x, &p)?
            },
            sequence: match some(o, "sequence") {
                Some(x) => { let p = format!("{}.sequence", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            created_at: {
                let p = format!("{}.createdAt", path);
                let x = field(o, "createdAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            parent_tool_call_id: match some(o, "parentToolCallId") {
                Some(x) => { let p = format!("{}.parentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            nested_parent_tool_call_id: match some(o, "nestedParentToolCallId") {
                Some(x) => { let p = format!("{}.nestedParentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            agent_name: match some(o, "agentName") {
                Some(x) => { let p = format!("{}.agentName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            content: {
                let p = format!("{}.content", path);
                let x = field(o, "content").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("turnId".to_string(), Value::Str((&self.turn_id).clone())));
        m.push(("itemType".to_string(), (&self.item_type).to_json()));
        m.push(("status".to_string(), (&self.status).to_json()));
        if let Some(x) = &self.sequence { m.push(("sequence".to_string(), Value::Num(*x as f64))); }
        m.push(("createdAt".to_string(), Value::Str((&self.created_at).clone())));
        if let Some(x) = &self.parent_tool_call_id { m.push(("parentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.nested_parent_tool_call_id { m.push(("nestedParentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.agent_name { m.push(("agentName".to_string(), Value::Str(x.clone()))); }
        m.push(("content".to_string(), (&self.content).clone()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalRequest {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub kind: ApprovalRequestKind,
    pub summary: String,
    pub expires_at: String,
    pub revision: i64,
    pub tool_name: Option<String>,
    pub risk: Option<ApprovalRequestRisk>,
    pub agent_name: Option<String>,
    pub parent_tool_call_id: Option<String>,
    pub nested_parent_tool_call_id: Option<String>,
    pub title: Option<String>,
    pub question: Option<String>,
    pub artifact: Option<ApprovalRequestArtifact>,
    pub allowed_decisions: Vec<ApprovalRequestAllowedDecisionsItem>,
    pub allowed_permission_modes: Option<Vec<SessionPermissionMode>>,
}

impl ApprovalRequest {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalRequest")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            turn_id: {
                let p = format!("{}.turnId", path);
                let x = field(o, "turnId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            kind: {
                let p = format!("{}.kind", path);
                let x = field(o, "kind").ok_or_else(|| err(&p, "required"))?;
                ApprovalRequestKind::from_json_at(x, &p)?
            },
            summary: {
                let p = format!("{}.summary", path);
                let x = field(o, "summary").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            expires_at: {
                let p = format!("{}.expiresAt", path);
                let x = field(o, "expiresAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            revision: {
                let p = format!("{}.revision", path);
                let x = field(o, "revision").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            tool_name: match some(o, "toolName") {
                Some(x) => { let p = format!("{}.toolName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            risk: match some(o, "risk") {
                Some(x) => { let p = format!("{}.risk", path); Some(ApprovalRequestRisk::from_json_at(x, &p)?) }
                None => None,
            },
            agent_name: match some(o, "agentName") {
                Some(x) => { let p = format!("{}.agentName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            parent_tool_call_id: match some(o, "parentToolCallId") {
                Some(x) => { let p = format!("{}.parentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            nested_parent_tool_call_id: match some(o, "nestedParentToolCallId") {
                Some(x) => { let p = format!("{}.nestedParentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            title: match some(o, "title") {
                Some(x) => { let p = format!("{}.title", path); Some(de_str(x, &p)?) }
                None => None,
            },
            question: match some(o, "question") {
                Some(x) => { let p = format!("{}.question", path); Some(de_str(x, &p)?) }
                None => None,
            },
            artifact: match some(o, "artifact") {
                Some(x) => { let p = format!("{}.artifact", path); Some(ApprovalRequestArtifact::from_json_at(x, &p)?) }
                None => None,
            },
            allowed_decisions: {
                let p = format!("{}.allowedDecisions", path);
                let x = field(o, "allowedDecisions").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ApprovalRequestAllowedDecisionsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            allowed_permission_modes: match some(o, "allowedPermissionModes") {
                Some(x) => { let p = format!("{}.allowedPermissionModes", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(SessionPermissionMode::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("turnId".to_string(), Value::Str((&self.turn_id).clone())));
        m.push(("kind".to_string(), (&self.kind).to_json()));
        m.push(("summary".to_string(), Value::Str((&self.summary).clone())));
        m.push(("expiresAt".to_string(), Value::Str((&self.expires_at).clone())));
        m.push(("revision".to_string(), Value::Num(*(&self.revision) as f64)));
        if let Some(x) = &self.tool_name { m.push(("toolName".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.risk { m.push(("risk".to_string(), x.to_json())); }
        if let Some(x) = &self.agent_name { m.push(("agentName".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.parent_tool_call_id { m.push(("parentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.nested_parent_tool_call_id { m.push(("nestedParentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.title { m.push(("title".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.question { m.push(("question".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.artifact { m.push(("artifact".to_string(), x.to_json())); }
        m.push(("allowedDecisions".to_string(), Value::Arr((&self.allowed_decisions).iter().map(|y| y.to_json()).collect())));
        if let Some(x) = &self.allowed_permission_modes { m.push(("allowedPermissionModes".to_string(), Value::Arr(x.iter().map(|y| y.to_json()).collect()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalRequestKind {
    Tool,
    Plan,
    Goal,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ApprovalRequestKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Tool => "tool",
            Self::Plan => "plan",
            Self::Goal => "goal",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "tool" => Self::Tool,
            "plan" => Self::Plan,
            "goal" => Self::Goal,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalRequestKind")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalRequestRisk {
    Low,
    Medium,
    High,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ApprovalRequestRisk {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "low" => Self::Low,
            "medium" => Self::Medium,
            "high" => Self::High,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalRequestRisk")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalRequestArtifact {
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: i64,
}

impl ApprovalRequestArtifact {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalRequestArtifact")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            relative_path: {
                let p = format!("{}.relativePath", path);
                let x = field(o, "relativePath").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            sha256: {
                let p = format!("{}.sha256", path);
                let x = field(o, "sha256").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            size_bytes: {
                let p = format!("{}.sizeBytes", path);
                let x = field(o, "sizeBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("relativePath".to_string(), Value::Str((&self.relative_path).clone())));
        m.push(("sha256".to_string(), Value::Str((&self.sha256).clone())));
        m.push(("sizeBytes".to_string(), Value::Num(*(&self.size_bytes) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalRequestAllowedDecisionsItem {
    AllowOnce,
    AllowSession,
    Deny,
    Approve,
    Reject,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ApprovalRequestAllowedDecisionsItem {
    pub fn as_str(&self) -> &str {
        match self {
            Self::AllowOnce => "allow-once",
            Self::AllowSession => "allow-session",
            Self::Deny => "deny",
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "allow-once" => Self::AllowOnce,
            "allow-session" => Self::AllowSession,
            "deny" => Self::Deny,
            "approve" => Self::Approve,
            "reject" => Self::Reject,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalRequestAllowedDecisionsItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputRequest {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub expires_at: String,
    pub agent_name: Option<String>,
    pub parent_tool_call_id: Option<String>,
    pub nested_parent_tool_call_id: Option<String>,
    pub questions: Vec<InputRequestQuestionsItem>,
}

impl InputRequest {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InputRequest")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            turn_id: {
                let p = format!("{}.turnId", path);
                let x = field(o, "turnId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            expires_at: {
                let p = format!("{}.expiresAt", path);
                let x = field(o, "expiresAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            agent_name: match some(o, "agentName") {
                Some(x) => { let p = format!("{}.agentName", path); Some(de_str(x, &p)?) }
                None => None,
            },
            parent_tool_call_id: match some(o, "parentToolCallId") {
                Some(x) => { let p = format!("{}.parentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            nested_parent_tool_call_id: match some(o, "nestedParentToolCallId") {
                Some(x) => { let p = format!("{}.nestedParentToolCallId", path); Some(de_str(x, &p)?) }
                None => None,
            },
            questions: {
                let p = format!("{}.questions", path);
                let x = field(o, "questions").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InputRequestQuestionsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("turnId".to_string(), Value::Str((&self.turn_id).clone())));
        m.push(("expiresAt".to_string(), Value::Str((&self.expires_at).clone())));
        if let Some(x) = &self.agent_name { m.push(("agentName".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.parent_tool_call_id { m.push(("parentToolCallId".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.nested_parent_tool_call_id { m.push(("nestedParentToolCallId".to_string(), Value::Str(x.clone()))); }
        m.push(("questions".to_string(), Value::Arr((&self.questions).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputRequestQuestionsItem {
    pub id: String,
    pub question: String,
    pub options: Vec<String>,
    pub multi_select: bool,
}

impl InputRequestQuestionsItem {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InputRequestQuestionsItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            question: {
                let p = format!("{}.question", path);
                let x = field(o, "question").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            options: {
                let p = format!("{}.options", path);
                let x = field(o, "options").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            multi_select: {
                let p = format!("{}.multiSelect", path);
                let x = field(o, "multiSelect").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("question".to_string(), Value::Str((&self.question).clone())));
        m.push(("options".to_string(), Value::Arr((&self.options).iter().map(|y| Value::Str(y.clone())).collect())));
        m.push(("multiSelect".to_string(), Value::Bool(*(&self.multi_select))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalResponse {
    pub approval_id: String,
    pub decision: ApprovalRequestAllowedDecisionsItem,
    pub permission_mode: Option<SessionPermissionMode>,
    pub context: RequestContext,
}

impl ApprovalResponse {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalResponse")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            approval_id: {
                let p = format!("{}.approvalId", path);
                let x = field(o, "approvalId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            decision: {
                let p = format!("{}.decision", path);
                let x = field(o, "decision").ok_or_else(|| err(&p, "required"))?;
                ApprovalRequestAllowedDecisionsItem::from_json_at(x, &p)?
            },
            permission_mode: match some(o, "permissionMode") {
                Some(x) => { let p = format!("{}.permissionMode", path); Some(SessionPermissionMode::from_json_at(x, &p)?) }
                None => None,
            },
            context: {
                let p = format!("{}.context", path);
                let x = field(o, "context").ok_or_else(|| err(&p, "required"))?;
                RequestContext::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("approvalId".to_string(), Value::Str((&self.approval_id).clone())));
        m.push(("decision".to_string(), (&self.decision).to_json()));
        if let Some(x) = &self.permission_mode { m.push(("permissionMode".to_string(), x.to_json())); }
        m.push(("context".to_string(), (&self.context).to_json()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalResult {
    pub approval_id: String,
    pub status: ApprovalResultStatus,
    pub decision: Option<ApprovalRequestAllowedDecisionsItem>,
    pub permission_mode: Option<SessionPermissionMode>,
    pub already_resolved: bool,
    pub revision: i64,
}

impl ApprovalResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            approval_id: {
                let p = format!("{}.approvalId", path);
                let x = field(o, "approvalId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                ApprovalResultStatus::from_json_at(x, &p)?
            },
            decision: match some(o, "decision") {
                Some(x) => { let p = format!("{}.decision", path); Some(ApprovalRequestAllowedDecisionsItem::from_json_at(x, &p)?) }
                None => None,
            },
            permission_mode: match some(o, "permissionMode") {
                Some(x) => { let p = format!("{}.permissionMode", path); Some(SessionPermissionMode::from_json_at(x, &p)?) }
                None => None,
            },
            already_resolved: {
                let p = format!("{}.alreadyResolved", path);
                let x = field(o, "alreadyResolved").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            revision: {
                let p = format!("{}.revision", path);
                let x = field(o, "revision").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("approvalId".to_string(), Value::Str((&self.approval_id).clone())));
        m.push(("status".to_string(), (&self.status).to_json()));
        if let Some(x) = &self.decision { m.push(("decision".to_string(), x.to_json())); }
        if let Some(x) = &self.permission_mode { m.push(("permissionMode".to_string(), x.to_json())); }
        m.push(("alreadyResolved".to_string(), Value::Bool(*(&self.already_resolved))));
        m.push(("revision".to_string(), Value::Num(*(&self.revision) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalResultStatus {
    Resolved,
    Expired,
    Canceled,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl ApprovalResultStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Resolved => "resolved",
            Self::Expired => "expired",
            Self::Canceled => "canceled",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "resolved" => Self::Resolved,
            "expired" => Self::Expired,
            "canceled" => Self::Canceled,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ApprovalResultStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputResponse {
    pub input_id: String,
    pub answers: Vec<Vec<String>>,
    pub context: RequestContext,
}

impl InputResponse {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InputResponse")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            input_id: {
                let p = format!("{}.inputId", path);
                let x = field(o, "inputId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            answers: {
                let p = format!("{}.answers", path);
                let x = field(o, "answers").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            context: {
                let p = format!("{}.context", path);
                let x = field(o, "context").ok_or_else(|| err(&p, "required"))?;
                RequestContext::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("inputId".to_string(), Value::Str((&self.input_id).clone())));
        m.push(("answers".to_string(), Value::Arr((&self.answers).iter().map(|y| Value::Arr(y.iter().map(|y| Value::Str(y.clone())).collect())).collect())));
        m.push(("context".to_string(), (&self.context).to_json()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attachment {
    pub id: String,
    pub session_id: String,
    pub name: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub sha256: String,
    pub status: AttachmentStatus,
    pub expires_at: String,
}

impl Attachment {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Attachment")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            name: {
                let p = format!("{}.name", path);
                let x = field(o, "name").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            mime_type: {
                let p = format!("{}.mimeType", path);
                let x = field(o, "mimeType").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            size_bytes: {
                let p = format!("{}.sizeBytes", path);
                let x = field(o, "sizeBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            sha256: {
                let p = format!("{}.sha256", path);
                let x = field(o, "sha256").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                AttachmentStatus::from_json_at(x, &p)?
            },
            expires_at: {
                let p = format!("{}.expiresAt", path);
                let x = field(o, "expiresAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("mimeType".to_string(), Value::Str((&self.mime_type).clone())));
        m.push(("sizeBytes".to_string(), Value::Num(*(&self.size_bytes) as f64)));
        m.push(("sha256".to_string(), Value::Str((&self.sha256).clone())));
        m.push(("status".to_string(), (&self.status).to_json()));
        m.push(("expiresAt".to_string(), Value::Str((&self.expires_at).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentStatus {
    Pending,
    Ready,
    Expired,
    Rejected,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl AttachmentStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Expired => "expired",
            Self::Rejected => "rejected",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "pending" => Self::Pending,
            "ready" => Self::Ready,
            "expired" => Self::Expired,
            "rejected" => Self::Rejected,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "AttachmentStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostSummary {
    pub id: String,
    pub label: String,
    pub status: HostSummaryStatus,
    pub last_seen_at: String,
    pub protocol_version: String,
}

impl HostSummary {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "HostSummary")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            label: {
                let p = format!("{}.label", path);
                let x = field(o, "label").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            status: {
                let p = format!("{}.status", path);
                let x = field(o, "status").ok_or_else(|| err(&p, "required"))?;
                HostSummaryStatus::from_json_at(x, &p)?
            },
            last_seen_at: {
                let p = format!("{}.lastSeenAt", path);
                let x = field(o, "lastSeenAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            protocol_version: {
                let p = format!("{}.protocolVersion", path);
                let x = field(o, "protocolVersion").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("label".to_string(), Value::Str((&self.label).clone())));
        m.push(("status".to_string(), (&self.status).to_json()));
        m.push(("lastSeenAt".to_string(), Value::Str((&self.last_seen_at).clone())));
        m.push(("protocolVersion".to_string(), Value::Str((&self.protocol_version).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostSummaryStatus {
    Online,
    Offline,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl HostSummaryStatus {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "online" => Self::Online,
            "offline" => Self::Offline,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "HostSummaryStatus")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectSummary {
    pub id: String,
    pub label: String,
    pub archived: bool,
}

impl ProjectSummary {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ProjectSummary")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            id: {
                let p = format!("{}.id", path);
                let x = field(o, "id").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            label: {
                let p = format!("{}.label", path);
                let x = field(o, "label").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            archived: {
                let p = format!("{}.archived", path);
                let x = field(o, "archived").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("id".to_string(), Value::Str((&self.id).clone())));
        m.push(("label".to_string(), Value::Str((&self.label).clone())));
        m.push(("archived".to_string(), Value::Bool(*(&self.archived))));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParams {
    pub protocol_version: String,
    pub client: InitializeParamsClient,
    pub bindings: Vec<InitializeParamsBindingsItem>,
    pub capabilities: InitializeParamsCapabilities,
    pub max_receive_bytes: Option<i64>,
}

impl InitializeParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            protocol_version: {
                let p = format!("{}.protocolVersion", path);
                let x = field(o, "protocolVersion").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            client: {
                let p = format!("{}.client", path);
                let x = field(o, "client").ok_or_else(|| err(&p, "required"))?;
                InitializeParamsClient::from_json_at(x, &p)?
            },
            bindings: {
                let p = format!("{}.bindings", path);
                let x = field(o, "bindings").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeParamsBindingsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            capabilities: {
                let p = format!("{}.capabilities", path);
                let x = field(o, "capabilities").ok_or_else(|| err(&p, "required"))?;
                InitializeParamsCapabilities::from_json_at(x, &p)?
            },
            max_receive_bytes: match some(o, "maxReceiveBytes") {
                Some(x) => { let p = format!("{}.maxReceiveBytes", path); Some(de_i64(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("protocolVersion".to_string(), Value::Str((&self.protocol_version).clone())));
        m.push(("client".to_string(), (&self.client).to_json()));
        m.push(("bindings".to_string(), Value::Arr((&self.bindings).iter().map(|y| y.to_json()).collect())));
        m.push(("capabilities".to_string(), (&self.capabilities).to_json()));
        if let Some(x) = &self.max_receive_bytes { m.push(("maxReceiveBytes".to_string(), Value::Num(*x as f64))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParamsClient {
    pub name: String,
    pub version: String,
}

impl InitializeParamsClient {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParamsClient")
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitializeParamsBindingsItem {
    RACPWS,
    RACPHTTP,
    RACPGRPC,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl InitializeParamsBindingsItem {
    pub fn as_str(&self) -> &str {
        match self {
            Self::RACPWS => "RACP-WS",
            Self::RACPHTTP => "RACP-HTTP",
            Self::RACPGRPC => "RACP-GRPC",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "RACP-WS" => Self::RACPWS,
            "RACP-HTTP" => Self::RACPHTTP,
            "RACP-GRPC" => Self::RACPGRPC,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParamsBindingsItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeParamsCapabilities {
    pub event_replay: Option<bool>,
    pub approvals: Option<bool>,
    pub input_requests: Option<bool>,
    pub attachments: Option<bool>,
    pub turn_queue: Option<bool>,
    pub host_events: Option<bool>,
    pub history: Option<bool>,
    pub tool_relay: Option<bool>,
    pub terminal: Option<bool>,
}

impl InitializeParamsCapabilities {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeParamsCapabilities")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            event_replay: match some(o, "eventReplay") {
                Some(x) => { let p = format!("{}.eventReplay", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            approvals: match some(o, "approvals") {
                Some(x) => { let p = format!("{}.approvals", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            input_requests: match some(o, "inputRequests") {
                Some(x) => { let p = format!("{}.inputRequests", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            attachments: match some(o, "attachments") {
                Some(x) => { let p = format!("{}.attachments", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            turn_queue: match some(o, "turnQueue") {
                Some(x) => { let p = format!("{}.turnQueue", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            host_events: match some(o, "hostEvents") {
                Some(x) => { let p = format!("{}.hostEvents", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            history: match some(o, "history") {
                Some(x) => { let p = format!("{}.history", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            tool_relay: match some(o, "toolRelay") {
                Some(x) => { let p = format!("{}.toolRelay", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            terminal: match some(o, "terminal") {
                Some(x) => { let p = format!("{}.terminal", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.event_replay { m.push(("eventReplay".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.approvals { m.push(("approvals".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.input_requests { m.push(("inputRequests".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.attachments { m.push(("attachments".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.turn_queue { m.push(("turnQueue".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.host_events { m.push(("hostEvents".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.history { m.push(("history".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.tool_relay { m.push(("toolRelay".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.terminal { m.push(("terminal".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResult {
    pub protocol_version: String,
    pub server: InitializeResultServer,
    pub connection_id: String,
    pub principal: InitializeResultPrincipal,
    pub capabilities: InitializeResultCapabilities,
    pub limits: Limits,
    pub policy: Policy,
}

impl InitializeResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            protocol_version: {
                let p = format!("{}.protocolVersion", path);
                let x = field(o, "protocolVersion").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            server: {
                let p = format!("{}.server", path);
                let x = field(o, "server").ok_or_else(|| err(&p, "required"))?;
                InitializeResultServer::from_json_at(x, &p)?
            },
            connection_id: {
                let p = format!("{}.connectionId", path);
                let x = field(o, "connectionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            principal: {
                let p = format!("{}.principal", path);
                let x = field(o, "principal").ok_or_else(|| err(&p, "required"))?;
                InitializeResultPrincipal::from_json_at(x, &p)?
            },
            capabilities: {
                let p = format!("{}.capabilities", path);
                let x = field(o, "capabilities").ok_or_else(|| err(&p, "required"))?;
                InitializeResultCapabilities::from_json_at(x, &p)?
            },
            limits: {
                let p = format!("{}.limits", path);
                let x = field(o, "limits").ok_or_else(|| err(&p, "required"))?;
                Limits::from_json_at(x, &p)?
            },
            policy: {
                let p = format!("{}.policy", path);
                let x = field(o, "policy").ok_or_else(|| err(&p, "required"))?;
                Policy::from_json_at(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("protocolVersion".to_string(), Value::Str((&self.protocol_version).clone())));
        m.push(("server".to_string(), (&self.server).to_json()));
        m.push(("connectionId".to_string(), Value::Str((&self.connection_id).clone())));
        m.push(("principal".to_string(), (&self.principal).to_json()));
        m.push(("capabilities".to_string(), (&self.capabilities).to_json()));
        m.push(("limits".to_string(), (&self.limits).to_json()));
        m.push(("policy".to_string(), (&self.policy).to_json()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResultServer {
    pub name: String,
    pub version: String,
    pub host_id: Option<String>,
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
            host_id: match some(o, "hostId") {
                Some(x) => { let p = format!("{}.hostId", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("version".to_string(), Value::Str((&self.version).clone())));
        if let Some(x) = &self.host_id { m.push(("hostId".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResultPrincipal {
    pub subject: String,
    pub roles: Vec<InitializeResultPrincipalRolesItem>,
}

impl InitializeResultPrincipal {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResultPrincipal")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            subject: {
                let p = format!("{}.subject", path);
                let x = field(o, "subject").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            roles: {
                let p = format!("{}.roles", path);
                let x = field(o, "roles").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeResultPrincipalRolesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("subject".to_string(), Value::Str((&self.subject).clone())));
        m.push(("roles".to_string(), Value::Arr((&self.roles).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitializeResultPrincipalRolesItem {
    Viewer,
    Controller,
    Approver,
    Owner,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl InitializeResultPrincipalRolesItem {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Viewer => "viewer",
            Self::Controller => "controller",
            Self::Approver => "approver",
            Self::Owner => "owner",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "viewer" => Self::Viewer,
            "controller" => Self::Controller,
            "approver" => Self::Approver,
            "owner" => Self::Owner,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResultPrincipalRolesItem")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InitializeResultCapabilities {
    pub event_replay: bool,
    pub snapshot: bool,
    pub approvals: bool,
    pub input_requests: bool,
    pub attachments: bool,
    pub server_requests: bool,
    pub turn_queue: bool,
    pub host_events: bool,
    pub history: bool,
    pub remote_host_profile: bool,
    pub tool_relay: bool,
    pub terminal: bool,
    pub workspace_tools: Option<bool>,
    pub workspace_files: Option<bool>,
    pub workspace_plugin_files: Option<bool>,
    pub notifications: bool,
    pub bindings: Vec<InitializeParamsBindingsItem>,
}

impl InitializeResultCapabilities {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "InitializeResultCapabilities")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            event_replay: {
                let p = format!("{}.eventReplay", path);
                let x = field(o, "eventReplay").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            snapshot: {
                let p = format!("{}.snapshot", path);
                let x = field(o, "snapshot").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            approvals: {
                let p = format!("{}.approvals", path);
                let x = field(o, "approvals").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            input_requests: {
                let p = format!("{}.inputRequests", path);
                let x = field(o, "inputRequests").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            attachments: {
                let p = format!("{}.attachments", path);
                let x = field(o, "attachments").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            server_requests: {
                let p = format!("{}.serverRequests", path);
                let x = field(o, "serverRequests").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            turn_queue: {
                let p = format!("{}.turnQueue", path);
                let x = field(o, "turnQueue").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            host_events: {
                let p = format!("{}.hostEvents", path);
                let x = field(o, "hostEvents").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            history: {
                let p = format!("{}.history", path);
                let x = field(o, "history").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            remote_host_profile: {
                let p = format!("{}.remoteHostProfile", path);
                let x = field(o, "remoteHostProfile").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            tool_relay: {
                let p = format!("{}.toolRelay", path);
                let x = field(o, "toolRelay").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            terminal: {
                let p = format!("{}.terminal", path);
                let x = field(o, "terminal").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            workspace_tools: match some(o, "workspaceTools") {
                Some(x) => { let p = format!("{}.workspaceTools", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            workspace_files: match some(o, "workspaceFiles") {
                Some(x) => { let p = format!("{}.workspaceFiles", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            workspace_plugin_files: match some(o, "workspacePluginFiles") {
                Some(x) => { let p = format!("{}.workspacePluginFiles", path); Some(de_bool(x, &p)?) }
                None => None,
            },
            notifications: {
                let p = format!("{}.notifications", path);
                let x = field(o, "notifications").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            bindings: {
                let p = format!("{}.bindings", path);
                let x = field(o, "bindings").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeParamsBindingsItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("eventReplay".to_string(), Value::Bool(*(&self.event_replay))));
        m.push(("snapshot".to_string(), Value::Bool(*(&self.snapshot))));
        m.push(("approvals".to_string(), Value::Bool(*(&self.approvals))));
        m.push(("inputRequests".to_string(), Value::Bool(*(&self.input_requests))));
        m.push(("attachments".to_string(), Value::Bool(*(&self.attachments))));
        m.push(("serverRequests".to_string(), Value::Bool(*(&self.server_requests))));
        m.push(("turnQueue".to_string(), Value::Bool(*(&self.turn_queue))));
        m.push(("hostEvents".to_string(), Value::Bool(*(&self.host_events))));
        m.push(("history".to_string(), Value::Bool(*(&self.history))));
        m.push(("remoteHostProfile".to_string(), Value::Bool(*(&self.remote_host_profile))));
        m.push(("toolRelay".to_string(), Value::Bool(*(&self.tool_relay))));
        m.push(("terminal".to_string(), Value::Bool(*(&self.terminal))));
        if let Some(x) = &self.workspace_tools { m.push(("workspaceTools".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.workspace_files { m.push(("workspaceFiles".to_string(), Value::Bool(*x))); }
        if let Some(x) = &self.workspace_plugin_files { m.push(("workspacePluginFiles".to_string(), Value::Bool(*x))); }
        m.push(("notifications".to_string(), Value::Bool(*(&self.notifications))));
        m.push(("bindings".to_string(), Value::Arr((&self.bindings).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub max_frame_bytes: i64,
    pub max_prompt_bytes: i64,
    pub max_attachment_bytes: i64,
    pub max_subscriptions_per_connection: i64,
    pub max_queued_turns_per_session: i64,
    pub replay_window_events: i64,
    pub replay_window_ms: i64,
    pub max_connected_clients: i64,
    pub terminal_replay_ring_bytes: i64,
    pub max_open_terminals_per_session: i64,
}

impl Limits {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Limits")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            max_frame_bytes: {
                let p = format!("{}.maxFrameBytes", path);
                let x = field(o, "maxFrameBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_prompt_bytes: {
                let p = format!("{}.maxPromptBytes", path);
                let x = field(o, "maxPromptBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_attachment_bytes: {
                let p = format!("{}.maxAttachmentBytes", path);
                let x = field(o, "maxAttachmentBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_subscriptions_per_connection: {
                let p = format!("{}.maxSubscriptionsPerConnection", path);
                let x = field(o, "maxSubscriptionsPerConnection").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_queued_turns_per_session: {
                let p = format!("{}.maxQueuedTurnsPerSession", path);
                let x = field(o, "maxQueuedTurnsPerSession").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            replay_window_events: {
                let p = format!("{}.replayWindowEvents", path);
                let x = field(o, "replayWindowEvents").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            replay_window_ms: {
                let p = format!("{}.replayWindowMs", path);
                let x = field(o, "replayWindowMs").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_connected_clients: {
                let p = format!("{}.maxConnectedClients", path);
                let x = field(o, "maxConnectedClients").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            terminal_replay_ring_bytes: {
                let p = format!("{}.terminalReplayRingBytes", path);
                let x = field(o, "terminalReplayRingBytes").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
            max_open_terminals_per_session: {
                let p = format!("{}.maxOpenTerminalsPerSession", path);
                let x = field(o, "maxOpenTerminalsPerSession").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("maxFrameBytes".to_string(), Value::Num(*(&self.max_frame_bytes) as f64)));
        m.push(("maxPromptBytes".to_string(), Value::Num(*(&self.max_prompt_bytes) as f64)));
        m.push(("maxAttachmentBytes".to_string(), Value::Num(*(&self.max_attachment_bytes) as f64)));
        m.push(("maxSubscriptionsPerConnection".to_string(), Value::Num(*(&self.max_subscriptions_per_connection) as f64)));
        m.push(("maxQueuedTurnsPerSession".to_string(), Value::Num(*(&self.max_queued_turns_per_session) as f64)));
        m.push(("replayWindowEvents".to_string(), Value::Num(*(&self.replay_window_events) as f64)));
        m.push(("replayWindowMs".to_string(), Value::Num(*(&self.replay_window_ms) as f64)));
        m.push(("maxConnectedClients".to_string(), Value::Num(*(&self.max_connected_clients) as f64)));
        m.push(("terminalReplayRingBytes".to_string(), Value::Num(*(&self.terminal_replay_ring_bytes) as f64)));
        m.push(("maxOpenTerminalsPerSession".to_string(), Value::Num(*(&self.max_open_terminals_per_session) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    pub remote_max_permission_mode: SessionPermissionMode,
    pub apply_ceiling_to_paired_devices: bool,
    pub approval_lifetime_ms: i64,
}

impl Policy {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "Policy")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            remote_max_permission_mode: {
                let p = format!("{}.remoteMaxPermissionMode", path);
                let x = field(o, "remoteMaxPermissionMode").ok_or_else(|| err(&p, "required"))?;
                SessionPermissionMode::from_json_at(x, &p)?
            },
            apply_ceiling_to_paired_devices: {
                let p = format!("{}.applyCeilingToPairedDevices", path);
                let x = field(o, "applyCeilingToPairedDevices").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
            approval_lifetime_ms: {
                let p = format!("{}.approvalLifetimeMs", path);
                let x = field(o, "approvalLifetimeMs").ok_or_else(|| err(&p, "required"))?;
                de_i64(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("remoteMaxPermissionMode".to_string(), (&self.remote_max_permission_mode).to_json()));
        m.push(("applyCeilingToPairedDevices".to_string(), Value::Bool(*(&self.apply_ceiling_to_paired_devices))));
        m.push(("approvalLifetimeMs".to_string(), Value::Num(*(&self.approval_lifetime_ms) as f64)));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSummary {
    pub device_id: String,
    pub label: String,
    pub roles: Vec<InitializeResultPrincipalRolesItem>,
    pub created_at: String,
    pub last_seen_at: Option<String>,
    pub revoked_at: Option<String>,
}

impl DeviceSummary {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "DeviceSummary")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            device_id: {
                let p = format!("{}.deviceId", path);
                let x = field(o, "deviceId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            label: {
                let p = format!("{}.label", path);
                let x = field(o, "label").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            roles: {
                let p = format!("{}.roles", path);
                let x = field(o, "roles").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeResultPrincipalRolesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            created_at: {
                let p = format!("{}.createdAt", path);
                let x = field(o, "createdAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            last_seen_at: match some(o, "lastSeenAt") {
                Some(x) => { let p = format!("{}.lastSeenAt", path); Some(de_str(x, &p)?) }
                None => None,
            },
            revoked_at: match some(o, "revokedAt") {
                Some(x) => { let p = format!("{}.revokedAt", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("deviceId".to_string(), Value::Str((&self.device_id).clone())));
        m.push(("label".to_string(), Value::Str((&self.label).clone())));
        m.push(("roles".to_string(), Value::Arr((&self.roles).iter().map(|y| y.to_json()).collect())));
        m.push(("createdAt".to_string(), Value::Str((&self.created_at).clone())));
        if let Some(x) = &self.last_seen_at { m.push(("lastSeenAt".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.revoked_at { m.push(("revokedAt".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IssuePairingParams {
    pub roles: Option<Vec<InitializeResultPrincipalRolesItem>>,
    pub lifetime_ms: Option<i64>,
}

impl IssuePairingParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "IssuePairingParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            roles: match some(o, "roles") {
                Some(x) => { let p = format!("{}.roles", path); Some(de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeResultPrincipalRolesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?) }
                None => None,
            },
            lifetime_ms: match some(o, "lifetimeMs") {
                Some(x) => { let p = format!("{}.lifetimeMs", path); Some(de_i64(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.roles { m.push(("roles".to_string(), Value::Arr(x.iter().map(|y| y.to_json()).collect()))); }
        if let Some(x) = &self.lifetime_ms { m.push(("lifetimeMs".to_string(), Value::Num(*x as f64))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IssuePairingResult {
    pub token: String,
    pub expires_at: String,
    pub roles: Vec<InitializeResultPrincipalRolesItem>,
}

impl IssuePairingResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "IssuePairingResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            token: {
                let p = format!("{}.token", path);
                let x = field(o, "token").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            expires_at: {
                let p = format!("{}.expiresAt", path);
                let x = field(o, "expiresAt").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            roles: {
                let p = format!("{}.roles", path);
                let x = field(o, "roles").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeResultPrincipalRolesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("token".to_string(), Value::Str((&self.token).clone())));
        m.push(("expiresAt".to_string(), Value::Str((&self.expires_at).clone())));
        m.push(("roles".to_string(), Value::Arr((&self.roles).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PairResult {
    pub device_id: String,
    pub device_token: String,
    pub roles: Vec<InitializeResultPrincipalRolesItem>,
}

impl PairResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "PairResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            device_id: {
                let p = format!("{}.deviceId", path);
                let x = field(o, "deviceId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            device_token: {
                let p = format!("{}.deviceToken", path);
                let x = field(o, "deviceToken").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            roles: {
                let p = format!("{}.roles", path);
                let x = field(o, "roles").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(InitializeResultPrincipalRolesItem::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("deviceId".to_string(), Value::Str((&self.device_id).clone())));
        m.push(("deviceToken".to_string(), Value::Str((&self.device_token).clone())));
        m.push(("roles".to_string(), Value::Arr((&self.roles).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionMessage {
    pub role: CompletionMessageRole,
    pub content: String,
}

impl CompletionMessage {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionMessage")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            role: {
                let p = format!("{}.role", path);
                let x = field(o, "role").ok_or_else(|| err(&p, "required"))?;
                CompletionMessageRole::from_json_at(x, &p)?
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
pub enum CompletionMessageRole {
    System,
    User,
    Assistant,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl CompletionMessageRole {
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
        Self::from_json_at(v, "CompletionMessageRole")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionStreamParams {
    pub context: CompletionStreamParamsContext,
    pub class: CompletionStreamParamsClass,
    pub messages: Vec<CompletionMessage>,
    pub max_tokens: Option<i64>,
    pub app: Option<String>,
}

impl CompletionStreamParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionStreamParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            context: {
                let p = format!("{}.context", path);
                let x = field(o, "context").ok_or_else(|| err(&p, "required"))?;
                CompletionStreamParamsContext::from_json_at(x, &p)?
            },
            class: {
                let p = format!("{}.class", path);
                let x = field(o, "class").ok_or_else(|| err(&p, "required"))?;
                CompletionStreamParamsClass::from_json_at(x, &p)?
            },
            messages: {
                let p = format!("{}.messages", path);
                let x = field(o, "messages").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(CompletionMessage::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            max_tokens: match some(o, "maxTokens") {
                Some(x) => { let p = format!("{}.maxTokens", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            app: match some(o, "app") {
                Some(x) => { let p = format!("{}.app", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("context".to_string(), (&self.context).to_json()));
        m.push(("class".to_string(), (&self.class).to_json()));
        m.push(("messages".to_string(), Value::Arr((&self.messages).iter().map(|y| y.to_json()).collect())));
        if let Some(x) = &self.max_tokens { m.push(("maxTokens".to_string(), Value::Num(*x as f64))); }
        if let Some(x) = &self.app { m.push(("app".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionStreamParamsContext {
    pub request_id: String,
    pub idempotency_key: String,
    pub expected_revision: Option<i64>,
    pub traceparent: Option<String>,
}

impl CompletionStreamParamsContext {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionStreamParamsContext")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            request_id: {
                let p = format!("{}.requestId", path);
                let x = field(o, "requestId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            idempotency_key: {
                let p = format!("{}.idempotencyKey", path);
                let x = field(o, "idempotencyKey").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            expected_revision: match some(o, "expectedRevision") {
                Some(x) => { let p = format!("{}.expectedRevision", path); Some(de_i64(x, &p)?) }
                None => None,
            },
            traceparent: match some(o, "traceparent") {
                Some(x) => { let p = format!("{}.traceparent", path); Some(de_str(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("requestId".to_string(), Value::Str((&self.request_id).clone())));
        m.push(("idempotencyKey".to_string(), Value::Str((&self.idempotency_key).clone())));
        if let Some(x) = &self.expected_revision { m.push(("expectedRevision".to_string(), Value::Num(*x as f64))); }
        if let Some(x) = &self.traceparent { m.push(("traceparent".to_string(), Value::Str(x.clone()))); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionStreamParamsClass {
    Fast,
    Smart,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl CompletionStreamParamsClass {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Fast => "fast",
            Self::Smart => "smart",
            Self::Unknown(s) => s,
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "fast" => Self::Fast,
            "smart" => Self::Smart,
            other => Self::Unknown(other.to_string()),
        }
    }
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionStreamParamsClass")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionStreamResult {
    pub stream_id: String,
}

impl CompletionStreamResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionStreamResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            stream_id: {
                let p = format!("{}.streamId", path);
                let x = field(o, "streamId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("streamId".to_string(), Value::Str((&self.stream_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionDeltaParams {
    pub stream_id: String,
    pub text: Option<String>,
    pub finish: Option<CompletionDeltaParamsFinish>,
    pub error: Option<RemoteError>,
}

impl CompletionDeltaParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionDeltaParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            stream_id: {
                let p = format!("{}.streamId", path);
                let x = field(o, "streamId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            text: match some(o, "text") {
                Some(x) => { let p = format!("{}.text", path); Some(de_str(x, &p)?) }
                None => None,
            },
            finish: match some(o, "finish") {
                Some(x) => { let p = format!("{}.finish", path); Some(CompletionDeltaParamsFinish::from_json_at(x, &p)?) }
                None => None,
            },
            error: match some(o, "error") {
                Some(x) => { let p = format!("{}.error", path); Some(RemoteError::from_json_at(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("streamId".to_string(), Value::Str((&self.stream_id).clone())));
        if let Some(x) = &self.text { m.push(("text".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.finish { m.push(("finish".to_string(), x.to_json())); }
        if let Some(x) = &self.error { m.push(("error".to_string(), x.to_json())); }
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionDeltaParamsFinish {
    Stop,
    Length,
    Cancelled,
    Error,
    /// A value this build does not know (newer peer, same major).
    Unknown(String),
}

impl CompletionDeltaParamsFinish {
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
        Self::from_json_at(v, "CompletionDeltaParamsFinish")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        Ok(Self::parse(&de_str(v, path)?))
    }
    pub fn to_json(&self) -> Value {
        Value::Str(self.as_str().to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionCancelParams {
    pub context: RequestContext,
    pub stream_id: String,
}

impl CompletionCancelParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionCancelParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            context: {
                let p = format!("{}.context", path);
                let x = field(o, "context").ok_or_else(|| err(&p, "required"))?;
                RequestContext::from_json_at(x, &p)?
            },
            stream_id: {
                let p = format!("{}.streamId", path);
                let x = field(o, "streamId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("context".to_string(), (&self.context).to_json()));
        m.push(("streamId".to_string(), Value::Str((&self.stream_id).clone())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompletionCancelResult {
    pub cancelled: bool,
}

impl CompletionCancelResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "CompletionCancelResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            cancelled: {
                let p = format!("{}.cancelled", path);
                let x = field(o, "cancelled").ok_or_else(|| err(&p, "required"))?;
                de_bool(x, &p)?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("cancelled".to_string(), Value::Bool(*(&self.cancelled))));
        Value::Obj(m)
    }
}

/// hub specs/002: a tool one app answers, advertised for one session (controller profile of tools/advertise). Name and description limits equal haven.v1.1 AppTool; the <agent> part must equal the session's agent. inputSchema: JSON Schema object, <= 8 KiB serialized.
#[derive(Debug, Clone, PartialEq)]
pub struct RelayedTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

impl RelayedTool {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "RelayedTool")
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
                let p = format!("{}.inputSchema", path);
                let x = field(o, "inputSchema").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("name".to_string(), Value::Str((&self.name).clone())));
        m.push(("description".to_string(), Value::Str((&self.description).clone())));
        m.push(("inputSchema".to_string(), (&self.input_schema).clone()));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolsAdvertiseParams {
    pub context: CompletionStreamParamsContext,
    pub session_id: String,
    pub tools: Vec<RelayedTool>,
}

impl ToolsAdvertiseParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolsAdvertiseParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            context: {
                let p = format!("{}.context", path);
                let x = field(o, "context").ok_or_else(|| err(&p, "required"))?;
                CompletionStreamParamsContext::from_json_at(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            tools: {
                let p = format!("{}.tools", path);
                let x = field(o, "tools").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(RelayedTool::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("context".to_string(), (&self.context).to_json()));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("tools".to_string(), Value::Arr((&self.tools).iter().map(|y| y.to_json()).collect())));
        Value::Obj(m)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolsAdvertiseResult {
    pub tools: Vec<String>,
}

impl ToolsAdvertiseResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolsAdvertiseResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            tools: {
                let p = format!("{}.tools", path);
                let x = field(o, "tools").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(de_str(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("tools".to_string(), Value::Arr((&self.tools).iter().map(|y| Value::Str(y.clone())).collect())));
        Value::Obj(m)
    }
}

/// Server request tool/execute (spec 19 §9.4), sent only on the connection that advertised the tool (tools/advertise, owner or controller profile). args are the agent's, untrusted.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolExecuteParams {
    pub execution_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub args: Value,
}

impl ToolExecuteParams {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolExecuteParams")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            execution_id: {
                let p = format!("{}.executionId", path);
                let x = field(o, "executionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            session_id: {
                let p = format!("{}.sessionId", path);
                let x = field(o, "sessionId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            turn_id: {
                let p = format!("{}.turnId", path);
                let x = field(o, "turnId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            tool_call_id: {
                let p = format!("{}.toolCallId", path);
                let x = field(o, "toolCallId").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            tool_name: {
                let p = format!("{}.toolName", path);
                let x = field(o, "toolName").ok_or_else(|| err(&p, "required"))?;
                de_str(x, &p)?
            },
            args: {
                let p = format!("{}.args", path);
                let x = field(o, "args").ok_or_else(|| err(&p, "required"))?;
                x.clone()
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("executionId".to_string(), Value::Str((&self.execution_id).clone())));
        m.push(("sessionId".to_string(), Value::Str((&self.session_id).clone())));
        m.push(("turnId".to_string(), Value::Str((&self.turn_id).clone())));
        m.push(("toolCallId".to_string(), Value::Str((&self.tool_call_id).clone())));
        m.push(("toolName".to_string(), Value::Str((&self.tool_name).clone())));
        m.push(("args".to_string(), (&self.args).clone()));
        Value::Obj(m)
    }
}

/// Answer to tool/execute, <= Limits.maxFrameBytes. A failing tool is a result with isError=true. Haven maps it 1:1 from haven.v1.1 AppToolsCallResult {content, is_error}.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolExecuteResult {
    pub result: Vec<ToolContent>,
    pub is_error: Option<bool>,
}

impl ToolExecuteResult {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "ToolExecuteResult")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            result: {
                let p = format!("{}.result", path);
                let x = field(o, "result").ok_or_else(|| err(&p, "required"))?;
                de_arr(x, &p)?.iter().enumerate().map(|(i, x)| { let p = format!("{}[{}]", &p, i); Ok(ToolContent::from_json_at(x, &p)?) }).collect::<Result<Vec<_>, DecodeError>>()?
            },
            is_error: match some(o, "isError") {
                Some(x) => { let p = format!("{}.isError", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        m.push(("result".to_string(), Value::Arr((&self.result).iter().map(|y| y.to_json()).collect())));
        if let Some(x) = &self.is_error { m.push(("isError".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

/// One part of a relayed tool result. Only text so far (spec 002 O3: images).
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

/// hub specs/002: optional fields added to session/create params (spec 19 §7). agent: the agent profile (slyyd config, run by pi), a request slyyd checks against what the app key may run (rule 11); app: haven.v1 app key, metering only (rule 8); ephemeral: hidden from other devices' session/list (rule 12).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionCreateAssistFields {
    pub agent: Option<String>,
    pub app: Option<String>,
    pub ephemeral: Option<bool>,
}

impl SessionCreateAssistFields {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "SessionCreateAssistFields")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            agent: match some(o, "agent") {
                Some(x) => { let p = format!("{}.agent", path); Some(de_str(x, &p)?) }
                None => None,
            },
            app: match some(o, "app") {
                Some(x) => { let p = format!("{}.app", path); Some(de_str(x, &p)?) }
                None => None,
            },
            ephemeral: match some(o, "ephemeral") {
                Some(x) => { let p = format!("{}.ephemeral", path); Some(de_bool(x, &p)?) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.agent { m.push(("agent".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.app { m.push(("app".to_string(), Value::Str(x.clone()))); }
        if let Some(x) = &self.ephemeral { m.push(("ephemeral".to_string(), Value::Bool(*x))); }
        Value::Obj(m)
    }
}

/// hub specs/002: optional field added to turn/start params (spec 19 §7.3). appContext is untrusted data, <= Limits.maxPromptBytes serialized.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnStartAssistFields {
    pub app_context: Option<Value>,
}

impl TurnStartAssistFields {
    pub fn from_json(v: &Value) -> Result<Self, DecodeError> {
        Self::from_json_at(v, "TurnStartAssistFields")
    }
    pub fn from_json_at(v: &Value, path: &str) -> Result<Self, DecodeError> {
        let o = de_obj(v, path)?;
        Ok(Self {
            app_context: match some(o, "appContext") {
                Some(x) => { let p = format!("{}.appContext", path); Some(x.clone()) }
                None => None,
            },
        })
    }
    pub fn to_json(&self) -> Value {
        let mut m: Vec<(String, Value)> = Vec::new();
        if let Some(x) = &self.app_context { m.push(("appContext".to_string(), x.clone())); }
        Value::Obj(m)
    }
}
