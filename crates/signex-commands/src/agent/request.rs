//! The request line: its two forms, the one parser that reads both, and the
//! one encoder that writes them.

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use super::{PROTOCOL, operand_text};
use crate::permission::AgentPermissionMode;

/// The longest request line, in bytes, newline excluded. A line over it is
/// refused and the connection closed, as the bytes after it cannot be framed.
pub const MAX_REQUEST_BYTES: usize = 1024 * 1024;

/// A request that names no protocol, as every client wrote it before there
/// was a version. Its fields are frozen: a new one goes to [`WireRequestV1`].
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

/// A [`PROTOCOL`] request: `grants` is named `claimed_rights` (ADR-0006), the
/// rest means what it means in [`WireRequest`].
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireRequestV1 {
    #[serde(rename = "protocol")]
    _protocol: IgnoredAny,
    token: String,
    id: String,
    #[serde(default)]
    args: Map<String, Value>,
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    claimed_rights: Vec<String>,
    #[serde(default)]
    if_revision: Option<u64>,
    #[serde(default)]
    mode: Option<String>,
}

impl From<WireRequestV1> for WireRequest {
    fn from(wire: WireRequestV1) -> Self {
        Self {
            token: wire.token,
            id: wire.id,
            args: wire.args,
            client: wire.client,
            grants: wire.claimed_rights,
            if_revision: wire.if_revision,
            mode: wire.mode,
        }
    }
}

/// A request that is well formed; its token is not checked yet. Nothing after
/// the parser knows which form it came in.
#[derive(Debug)]
pub struct Request {
    pub token: String,
    pub id: String,
    /// `name`, `text` pairs, the text being what `CommandArgs::parse_operands`
    /// reads: the same forms `signex-cli` sends.
    pub operands: Vec<(String, String)>,
    pub client: Option<String>,
    /// What the client says it may do. A claim: it gives no right.
    pub claimed_rights: Vec<String>,
    pub if_revision: Option<u64>,
    /// The client's own mode; the stricter of it and the person's applies.
    pub mode: Option<AgentPermissionMode>,
}

/// Why a line is no request. The app words it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The JSON reader's own words.
    Malformed(String),
    /// An argument of an unsupported shape, with the reason.
    Operand(String),
    /// `mode` names no permission mode.
    UnknownMode(String),
    /// `protocol` names a version this app does not read.
    UnknownProtocol(String),
}

/// One input line: `{"token": "...", "id": "...", "args": {...}}`, with or
/// without a `protocol`. Unknown fields and arguments of an unsupported shape
/// are refused.
pub fn parse_request(line: &str) -> Result<Request, RequestError> {
    let wire = match named_protocol(line) {
        None => read(line)?,
        Some(Value::String(name)) if name == PROTOCOL => read::<WireRequestV1>(line)?.into(),
        Some(Value::String(other)) => return Err(RequestError::UnknownProtocol(other)),
        Some(other) => return Err(RequestError::UnknownProtocol(other.to_string())),
    };
    checked(wire)
}

/// The `protocol` the line names. A line that is no JSON object names none:
/// the reader of the unversioned form then says what is wrong with it.
fn named_protocol(line: &str) -> Option<Value> {
    #[derive(Deserialize)]
    struct Named {
        #[serde(default)]
        protocol: Option<Value>,
    }
    serde_json::from_str::<Named>(line).ok()?.protocol
}

fn read<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, RequestError> {
    serde_json::from_str(line).map_err(|error| RequestError::Malformed(error.to_string()))
}

fn checked(wire: WireRequest) -> Result<Request, RequestError> {
    let operands = wire
        .args
        .iter()
        .map(|(name, value)| Ok((name.clone(), operand_text(name, value)?)))
        .collect::<Result<_, String>>()
        .map_err(RequestError::Operand)?;
    let mode = wire
        .mode
        .map(|name| AgentPermissionMode::from_name(&name).ok_or(RequestError::UnknownMode(name)))
        .transpose()?;
    Ok(Request {
        token: wire.token,
        id: wire.id,
        operands,
        client: wire.client,
        claimed_rights: wire.grants,
        if_revision: wire.if_revision,
        mode,
    })
}

/// The form of a request an app reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestForm {
    /// Without a `protocol`. Every app reads it.
    Unversioned,
    /// [`PROTOCOL`].
    V1,
}

impl RequestForm {
    /// The form to send to an app that advertises `protocol` in its registry
    /// entry. An app from before the versions advertises none and refuses the
    /// `protocol` field, so it is sent the unversioned form.
    pub fn for_app(protocol: Option<&str>) -> Self {
        if protocol == Some(PROTOCOL) {
            Self::V1
        } else {
            Self::Unversioned
        }
    }
}

/// One request line, without its newline: the token, the id and the operands
/// as the wire reads them (text, except the edit list, which is JSON), the
/// client's name with the rights it claims, and the run's permission mode.
pub fn request_line(
    form: RequestForm,
    token: &str,
    id: &str,
    operands: &[(String, String)],
    identity: Option<&(String, Vec<String>)>,
    mode: Option<AgentPermissionMode>,
) -> Result<String, String> {
    let mut args = Map::new();
    for (name, text) in operands {
        let value = if name == "edits" {
            serde_json::from_str(text).map_err(|error| format!("`edits` is not JSON: {error}"))?
        } else {
            Value::String(text.clone())
        };
        args.insert(name.clone(), value);
    }
    let mut request = Map::new();
    request.insert("token".into(), token.into());
    request.insert("id".into(), id.into());
    request.insert("args".into(), Value::Object(args));
    let rights_field = match form {
        RequestForm::Unversioned => "grants",
        RequestForm::V1 => {
            request.insert("protocol".into(), PROTOCOL.into());
            "claimed_rights"
        }
    };
    if let Some((client, rights)) = identity {
        request.insert("client".into(), client.clone().into());
        request.insert(rights_field.into(), rights.clone().into());
    }
    if let Some(mode) = mode {
        request.insert("mode".into(), mode.name().into());
    }
    Ok(Value::Object(request).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORMS: [RequestForm; 2] = [RequestForm::Unversioned, RequestForm::V1];

    fn plain(form: RequestForm, id: &str, operands: &[(String, String)]) -> Result<String, String> {
        request_line(form, "tok", id, operands, None, None)
    }

    #[test]
    fn a_request_line_carries_the_token_the_id_texts_and_the_edit_list_as_json() {
        let edits = r#"[{"id":"place_junction","args":{"at":"1,2"}}]"#;
        for form in FORMS {
            let line = plain(
                form,
                "apply_edits",
                &[
                    ("document".into(), "doc".into()),
                    ("edits".into(), edits.into()),
                ],
            )
            .unwrap();
            let value: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(value["token"], "tok");
            assert_eq!(value["id"], "apply_edits");
            assert_eq!(value["args"]["document"], "doc");
            assert_eq!(value["args"]["edits"][0]["id"], "place_junction");
            let bad = plain(form, "apply_edits", &[("edits".into(), "nope".into())]);
            assert!(bad.unwrap_err().contains("`edits` is not JSON"));
        }
    }

    /// #2253: the client's name and rights ride on the request, and only when
    /// it has them; the app's wire reads them back from either form.
    #[test]
    fn a_request_may_name_the_client_and_its_rights_and_the_app_reads_them() {
        let identity = (
            "signex-cli".to_string(),
            vec!["read".to_string(), "save".to_string()],
        );
        for form in FORMS {
            let named =
                request_line(form, "tok", "list_documents", &[], Some(&identity), None).unwrap();
            let read = parse_request(&named).unwrap();
            assert_eq!(read.client.as_deref(), Some("signex-cli"));
            assert_eq!(read.claimed_rights, ["read", "save"]);

            let plain = plain(form, "list_documents", &[]).unwrap();
            let value: Value = serde_json::from_str(&plain).unwrap();
            for field in ["client", "grants", "claimed_rights"] {
                assert!(value.get(field).is_none(), "{field}: {plain}");
            }
            let bare = parse_request(&plain).unwrap();
            assert!(bare.client.is_none() && bare.claimed_rights.is_empty());
        }
    }

    /// #2274: a run's permission mode rides on the request by its name and
    /// the app's wire reads it back; a name that is no mode is refused.
    #[test]
    fn a_request_may_name_the_runs_mode_and_the_app_reads_it() {
        for form in FORMS {
            let auto_edit = Some(AgentPermissionMode::AutoEdit);
            let line = request_line(form, "tok", "list_documents", &[], None, auto_edit).unwrap();
            let value: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(value["mode"], "auto-edit");
            assert_eq!(parse_request(&line).unwrap().mode, auto_edit);
            let plain = plain(form, "list_documents", &[]).unwrap();
            assert!(parse_request(&plain).unwrap().mode.is_none());
        }
        let bad = r#"{"token":"tok","id":"list_documents","mode":"yolo"}"#;
        assert_eq!(
            parse_request(bad).unwrap_err(),
            RequestError::UnknownMode("yolo".into())
        );
    }

    /// Each form reads its own field set only: the name of the claimed rights
    /// is the one difference.
    #[test]
    fn each_form_refuses_the_other_forms_field() {
        let versioned =
            r#"{"protocol":"signex-agent/1","token":"t","id":"undo","grants":["read"]}"#;
        let unversioned = r#"{"token":"t","id":"undo","claimed_rights":["read"]}"#;
        for (line, field) in [(versioned, "grants"), (unversioned, "claimed_rights")] {
            let Err(RequestError::Malformed(why)) = parse_request(line) else {
                panic!("{line} was read");
            };
            assert!(why.contains(&format!("unknown field `{field}`")), "{why}");
        }
    }

    #[test]
    fn a_protocol_that_is_not_known_is_refused_by_its_name() {
        for (value, name) in [(r#""signex-agent/2""#, "signex-agent/2"), ("1", "1")] {
            let line = format!(r#"{{"protocol":{value},"token":"t","id":"undo"}}"#);
            assert_eq!(
                parse_request(&line).unwrap_err(),
                RequestError::UnknownProtocol(name.into())
            );
        }
    }

    #[test]
    fn only_an_app_that_advertises_this_version_is_sent_it() {
        assert_eq!(RequestForm::for_app(Some(PROTOCOL)), RequestForm::V1);
        for other in [None, Some("signex-agent/2")] {
            assert_eq!(RequestForm::for_app(other), RequestForm::Unversioned);
        }
    }

    #[test]
    fn a_versioned_request_has_these_bytes() {
        let identity = ("signex-cli".to_string(), vec!["read".to_string()]);
        let line = request_line(
            RequestForm::V1,
            "tok",
            "document_info",
            &[("document".into(), "doc".into())],
            Some(&identity),
            Some(AgentPermissionMode::Plan),
        );
        assert_eq!(
            line.unwrap(),
            r#"{"args":{"document":"doc"},"claimed_rights":["read"],"client":"signex-cli","id":"document_info","mode":"plan","protocol":"signex-agent/1","token":"tok"}"#
        );
    }
}
