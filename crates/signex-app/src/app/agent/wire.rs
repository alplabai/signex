//! The JSON Lines wire format of the agent channel: one request object per
//! line in, one reply object per line out. The reply is the envelope the
//! headless runner prints (`signex-cli`), with the command id first.
//! Fields and limits: `docs/AGENT_SOCKET.md`.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use signex_i18n::{RenderTranslatable as _, Translatable, ids};

use super::reply::{MessageLine, Status};
use crate::keymap::permission::AgentPermissionMode;

/// The longest request line, in bytes, newline excluded. A line over it is
/// refused and the connection closed, as the bytes after it cannot be framed.
pub(crate) const MAX_REQUEST_BYTES: usize = 1024 * 1024;

/// The longest reply line a client reads, in bytes, newline included. An
/// answer that would not fit is refused by the command that makes it
/// (`render_view`, #3075).
pub(crate) const MAX_REPLY_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRequest {
    token: String,
    id: String,
    #[serde(default)]
    args: Map<String, Value>,
    /// The client's name, e.g. `signex-cli`; journaled, never trusted.
    #[serde(default)]
    client: Option<String>,
    /// What the client says it may do (`read`, `edit`, `save`, `allow-path:..`);
    /// journaled so a person can see under which rights an agent worked.
    #[serde(default)]
    grants: Vec<String>,
    /// The revision the `document` operand's document must still be at
    /// (#2495); the request is refused when it moved.
    #[serde(default)]
    if_revision: Option<u64>,
    /// The permission mode the client runs under (#2274), e.g. a
    /// `signex-cli --mode` run's. It can only make the app's mode stricter.
    #[serde(default)]
    mode: Option<String>,
}

/// A request that is well formed; its token is not checked yet.
#[derive(Debug)]
pub(super) struct Request {
    pub(super) token: String,
    pub(super) id: String,
    /// `name`, `text` pairs, the text being what `CommandArgs::parse_operands`
    /// reads: the same forms `signex-cli` sends.
    pub(super) operands: Vec<(String, String)>,
    pub(super) client: Option<String>,
    pub(super) grants: Vec<String>,
    pub(super) if_revision: Option<u64>,
    /// The client's own mode; the stricter of it and the person's applies.
    pub(super) mode: Option<AgentPermissionMode>,
}

/// One input line: `{"token": "...", "id": "...", "args": {...}}`. Unknown
/// fields and arguments of an unsupported shape are refused with a reason.
pub(super) fn parse_request(line: &str) -> Result<Request, String> {
    let wire: WireRequest =
        serde_json::from_str(line).map_err(|error| format!("malformed request: {error}"))?;
    let operands = wire
        .args
        .iter()
        .map(|(name, value)| Ok((name.clone(), crate::headless::operand_text(name, value)?)))
        .collect::<Result<_, String>>()?;
    let mode = match wire.mode.as_deref() {
        None => None,
        Some(name) => Some(AgentPermissionMode::from_name(name).ok_or_else(|| {
            Translatable::new(ids::COMMAND_NEEDS_AGENT_BAD_MODE)
                .arg("mode", name)
                .render_en_us()
        })?),
    };
    Ok(Request {
        token: wire.token,
        id: wire.id,
        operands,
        client: wire.client,
        grants: wire.grants,
        if_revision: wire.if_revision,
        mode,
    })
}

#[derive(Serialize)]
struct WireReply<'a> {
    id: Option<&'a str>,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'a str>,
    /// The name of a refusal that has one (#4132).
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<&'a Value>,
    messages: &'a [MessageLine],
    changed: &'a [String],
}

/// One reply line, without its newline. `code` is the name of a refusal
/// that has one.
pub(super) fn reply_line(
    id: Option<&str>,
    status: Status,
    reason: Option<&str>,
    code: Option<&str>,
    data: Option<&Value>,
    messages: &[MessageLine],
    changed: &[String],
) -> String {
    let reply = WireReply {
        id,
        status,
        reason,
        code,
        data,
        messages,
        changed,
    };
    serde_json::to_string(&reply).unwrap_or_else(|error| {
        format!(r#"{{"id":null,"status":"failed","reason":"reply not encodable: {error}","messages":[],"changed":[]}}"#)
    })
}
