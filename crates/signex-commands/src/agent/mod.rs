//! The wire of the agent channel (#1924, epic #2326): one JSON object per
//! line, a request to a running Signex and its reply. The app's socket and
//! `signex-cli` both read and write it through these types, so there is one
//! definition of it. Fields, limits and versions: `docs/AGENT_SOCKET.md`,
//! "Wire format".

mod edit_list;
mod event;
mod hello;
mod operand_text;
mod reply;
mod request;

pub use edit_list::{
    EditSpec, MAX_EDITS, edit_list_text, parse_documents, parse_edit_list, parse_expect_revisions,
    parse_revisions,
};
pub use event::{Event, EventCause};
pub use hello::{HELLO, Hello};
pub use operand_text::operand_text;
pub use reply::{MAX_REPLY_BYTES, MessageLine, Reply, Status, parse_reply, reply_line};
pub use request::{
    MAX_REQUEST_BYTES, Request, RequestError, RequestForm, parse_request, request_line,
};

/// The version of the wire, apart from the crate's own version. A request
/// that names it is read strictly; one that names none is read as before
/// there was a version.
pub const PROTOCOL: &str = "signex-agent/1";
