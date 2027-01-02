//! The running app's local agent channel (#1924): a person keeps Signex open
//! and an agent edits the same project through the CLI, without taking the
//! person's focus, tab, selection or tool.
//!
//! The listener (`listener`, `transport`) is an iced `Subscription`; each
//! request line becomes a [`AgentMsg::Request`] that `Signex::update` runs
//! like a click (`handler`), so a person's edit and an agent's request never
//! interleave. Which commands are accepted is derived from the catalog
//! (`allow`); the reply is the headless runner's envelope (`reply`). The
//! security rules, the wire format and the registry format are in
//! `docs/AGENT_SOCKET.md`.

mod allow;
mod answered_refusal;
mod consent;
mod deferred;
mod document_gate;
mod files;
mod footprint_gate;
mod handler;
pub mod journal;
mod listener;
mod origin;
mod owed_copper;
mod owed_solve;
mod permission;
mod project_lease;
mod reply;
mod request_events;
mod save_settled;
mod state;
mod token;
mod transport;
mod typed_text;
mod window_layout;
mod wire;
mod write_target;

#[cfg(test)]
pub(in crate::app) mod tests;

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use iced::futures::channel::oneshot;

pub(crate) use crate::app::core::origin::Origin;
// The agent runner of the request path routes it (`command::request`), and
// the parity table lists the route (`command::parity`).
pub(in crate::app) use allow::is_window_layout;
pub use allow::{is_agent_window_command, names_document_on_channel};
pub use deferred::QueryAnswered;
pub(crate) use deferred::{OwedWork, WaitingCommand, waiting_on};
pub(crate) use owed_copper::CheckedEdit;
pub use permission::{AgentModeDraft, AgentPeer, ApprovalAnswer};
pub(crate) use permission::{agent_peer_label, mode_label, peer_of};
#[cfg(test)]
pub(crate) use reply::outcome_verdict;
pub use reply::{ChangeSnapshot, RequestMessages, changed_between, messages_since};
pub(crate) use request_events::{as_step_events, outside_request_events};
pub use save_settled::SaveSettled;
pub(crate) use signex_commands::agent::{MessageLine, Status};
pub(crate) use state::AgentState;
pub(crate) use typed_text::keeping_typed_text;

/// The agent channel's messages: `Message::Agent(..)`.
#[derive(Debug, Clone)]
pub enum AgentMsg {
    /// A request line arrived on a connection (or the connection could not
    /// frame one); the app answers it through the call's reply.
    Request(AgentCall),
    /// A client was turned away at connect, before a byte was read.
    PeerRefused { pid: Option<u32>, reason: String },
    /// The listener of `boot_id` is up at `endpoint` (a socket path or a pipe
    /// name). A report of a boot id that is no longer the app's is ignored.
    ListenerStarted { boot_id: String, endpoint: String },
    /// The listener of `boot_id` could not start or gave up.
    ListenerFailed { boot_id: String, reason: String },
    /// The listener of `boot_id` accepted its first connection: it works, so
    /// a failure after this starts the restart count again.
    ListenerHealthy { boot_id: String },
    /// A registry write of the listener `boot_id` finished. A result of a
    /// listener that is gone is ignored.
    RegistrySynced {
        boot_id: String,
        result: Result<(), String>,
    },
    /// The retry timer: write the registry again (see `registry_retry`).
    RegistryRetryTick,
    /// The backoff after a failed listener is over: start a new one, unless
    /// `boot_id` is no longer the app's.
    RestartListener { boot_id: String },
    /// The disk reads an agent's edit waited for landed (#2199): run it now
    /// and answer its caller (the socket, or a headless run).
    EditReadsLoaded(Box<crate::app::command::ReadsLoaded>),
    /// The run a check (`check_erc`, `check_drc`) waited for finished
    /// (#2199): answer its caller (the socket, or a headless run).
    CheckFinished(Box<crate::app::command::queries::CheckFinished>),
    /// The DRC check a route, via or dragging move's answer waited for
    /// landed (#4114): answer its caller (the socket, or a headless run).
    CopperChecked(Box<crate::app::command::CopperChecked>),
    /// The notebook files a `list_annotations` request waited for were read
    /// (mockup row 198): answer its caller.
    AnnotationsListed(Box<crate::app::command::queries::AnnotationsListed>),
    /// The notebook read a measurement command waited for landed (mockup
    /// row 199): answer its caller (the socket, or a headless run).
    NotebookRead(Box<crate::app::notebook_measurements::NotebookRead>),
    /// The off-thread work a query waited for finished (`query_bom`, #2938;
    /// `query_rail_budget`, #2943; `query_power_tree`, #1313): answer its
    /// caller (the socket, or a headless run).
    QueryAnswered(Box<QueryAnswered>),
    /// Files a query waited for were read, or its wait for a bind ended
    /// (`list_diff_pairs`, #2326): its next round, or its answer.
    ReadingLanded(Box<crate::app::command::queries::ReadingLanded>),
    /// The write of a save a socket request waited on settled (#4035):
    /// answer its caller with what the write came to.
    SaveSettled(Box<SaveSettled>),
    /// A client connected and passed the peer check (#2253).
    ConnectionOpened { pid: Option<u32> },
    /// A connection ended: the client left, idled out or was dropped.
    ConnectionClosed {
        pid: Option<u32>,
        connection: ConnectionId,
    },
    /// The person answered the request waiting on `ticket` for their
    /// approval (#2274), on the approval line.
    ApprovalAnswered { ticket: u64, answer: ApprovalAnswer },
    /// The request waiting on `ticket` for the person's approval waited
    /// `permission::APPROVAL_TIMEOUT` with no answer.
    ApprovalTimedOut { ticket: u64 },
    /// The answer guard `guard` ran `answer_guard::ANSWER_GUARD`: the waiting
    /// request's answers take clicks again (#3320).
    AnswerGuardEnded { guard: u64 },
    /// The task that appended a project's queued journal lines, from the
    /// queue of `lane`, is done; `failures` is what could not be written, to
    /// be said in Messages. `project` is the project's folder; `queue` the
    /// project instance whose queue drained, `None` for a write no queue
    /// task made (a close, the quit, a line refused before it was queued).
    /// `owner` is the project instance whose lines these are, `None` when
    /// no one instance's (the quit, a line of a project not open). `kept`,
    /// a close's ticket for its failures kept in the journal gate: said
    /// here only while kept, as a quit that ran first said them.
    JournalDrained {
        project: std::path::PathBuf,
        queue: Option<crate::app::ProjectId>,
        owner: Option<crate::app::ProjectId>,
        lane: journal::Lane,
        failures: Vec<String>,
        kept: Option<u64>,
    },
    /// A close's flush of project instance `owner` (folder `project`)
    /// could not write some admission lines: `failures`, said in the
    /// window each once per failure run of the project (#4224), while
    /// still `kept` (see `JournalDrained`).
    AdmissionJournalFlushedAtClose {
        project: std::path::PathBuf,
        owner: crate::app::ProjectId,
        failures: Vec<String>,
        kept: Option<u64>,
    },
}

/// What a connection read, before the app has looked at it.
#[derive(Clone)]
pub(crate) enum Input {
    Line(String),
    /// A line over [`signex_commands::agent::MAX_REQUEST_BYTES`].
    Oversized,
    NotUtf8,
}

/// One request and the way to answer it.
#[derive(Clone)]
pub struct AgentCall {
    pub(crate) pid: Option<u32>,
    pub(crate) input: Input,
    pub(crate) reply: AgentReply,
}

/// Never prints the request: its line carries the session token.
impl fmt::Debug for AgentCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let size = match &self.input {
            Input::Line(line) => line.len(),
            Input::Oversized | Input::NotUtf8 => 0,
        };
        write!(f, "AgentCall {{ pid: {:?}, bytes: {size} }}", self.pid)
    }
}

/// One connection of the agent socket (#3701): the listener that accepted it
/// (its boot id) and its number there. A request's waiting work is keyed on
/// it, never on the client's process and name, which a new process can take.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConnectionId {
    listener: Arc<str>,
    number: u64,
}

impl ConnectionId {
    pub(crate) fn new(listener: &str, number: u64) -> Self {
        Self {
            listener: listener.into(),
            number,
        }
    }
}

/// Where the answer to one request goes: back to its connection. A `Message`
/// is `Clone`, so the sender sits behind a lock and is used once.
#[derive(Clone)]
pub struct AgentReply {
    sender: Arc<Mutex<Option<oneshot::Sender<String>>>>,
    connection: ConnectionId,
}

impl AgentReply {
    /// A reply back to `connection`.
    pub(crate) fn channel_on(connection: ConnectionId) -> (Self, oneshot::Receiver<String>) {
        let (sender, receiver) = oneshot::channel();
        let sender = Arc::new(Mutex::new(Some(sender)));
        (Self { sender, connection }, receiver)
    }

    /// A reply on a connection no test closes.
    #[cfg(test)]
    pub(crate) fn channel() -> (Self, oneshot::Receiver<String>) {
        Self::channel_on(ConnectionId::new("", 0))
    }

    /// The connection the request came on.
    pub(crate) fn connection(&self) -> &ConnectionId {
        &self.connection
    }

    /// Answer with `line`. The first answer is sent; a second is dropped.
    pub(crate) fn send(&self, line: String) {
        let sender = (self.sender.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(sender) = sender {
            // The connection may have closed meanwhile; there is nobody to tell.
            sender.send(line).ok();
        }
    }
}

impl fmt::Debug for AgentReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AgentReply")
    }
}
