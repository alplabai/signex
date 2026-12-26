//! The events of the agent's request running now, for its reply (epic #2326;
//! `docs/AGENT_SOCKET.md`, "Events"). They are kept from the core's own as
//! they are projected, and go out only with the reply to that request: no
//! bus, no subscriber (ADR-0006 D12). What the person was typing and the
//! request landed is not the agent's, so it is left out.

use signex_commands::agent::{Event, EventCause, Status};

use crate::app::Signex;
use crate::app::core::event::{ChangeCause, DocumentChanged};
use crate::app::root_binding::folder_key;

/// What the request running now changed so far; nothing is kept while none
/// runs, so an edit of the person's never reaches a reply.
#[derive(Debug, Default)]
pub(crate) struct RequestEvents {
    running: bool,
    /// Inside [`as_step_events`]: every change kept is a step's.
    stepping: bool,
    changes: Vec<DocumentChanged>,
}

impl RequestEvents {
    /// A request begins, or goes on after it waited with the changes of
    /// `earlier`.
    pub(super) fn begin(&mut self, earlier: Vec<DocumentChanged>) {
        *self = Self {
            running: true,
            changes: earlier,
            ..Self::default()
        };
    }

    /// Keep `changed` for the reply of the request running now.
    pub(crate) fn keep(&mut self, changed: &DocumentChanged) {
        if !self.running {
            return;
        }
        let mut kept = changed.clone();
        if self.stepping {
            kept.cause = ChangeCause::Step;
        }
        merge(&mut self.changes, kept);
    }

    /// The request ends or begins to wait: what it changed so far.
    pub(super) fn end(&mut self) -> Vec<DocumentChanged> {
        std::mem::take(self).changes
    }
}

impl Signex {
    /// A request of a headless run begins: its events gather until
    /// [`Self::take_request_events`].
    pub fn begin_request_events(&mut self) {
        begin_request_events(self)
    }

    /// The events for the reply with `status`, each of a document it lists as
    /// `changed`: a trial run on a copy (`preview_edits`) and an edit taken
    /// back again changed none, and a refusal has none.
    pub fn take_request_events(&mut self, status: Status, changed: &[String]) -> Vec<Event> {
        take_request_events(self, status, changed)
    }
}

fn begin_request_events(app: &mut Signex) {
    app.agent.request_events.begin(Vec::new());
}

fn take_request_events(app: &mut Signex, status: Status, changed: &[String]) -> Vec<Event> {
    let changes = app.agent.request_events.end();
    if status == Status::Refused {
        return Vec::new();
    }
    changes
        .iter()
        .filter(|change| changed.contains(&change.path.display().to_string()))
        .filter_map(projected)
        .collect()
}

/// Run `f`, a change of the person's that an agent's request lands: none of
/// its events is the request's.
pub(crate) fn outside_request_events(app: &mut Signex, f: impl FnOnce(&mut Signex)) {
    let request = std::mem::take(&mut app.agent.request_events);
    f(app);
    app.agent.request_events = request;
}

/// Run `f`, the tail of an undo step taken back or made again that settles as
/// an edit does: the reply says `step`. The core's own cause stays `Edit`,
/// since `Step` would also recount the sheet's missing-junction row (#4110).
pub(crate) fn as_step_events(app: &mut Signex, f: impl FnOnce(&mut Signex)) {
    let outer = std::mem::replace(&mut app.agent.request_events.stepping, true);
    f(app);
    app.agent.request_events.stepping = outer;
}

/// One entry per document and cause, its collections together.
fn merge(changes: &mut Vec<DocumentChanged>, changed: DocumentChanged) {
    let same = changes
        .iter_mut()
        .find(|change| change.path == changed.path && change.cause == changed.cause);
    match same {
        Some(change) => change.patch |= changed.patch,
        None => changes.push(changed),
    }
}

/// `changed` as the wire says it. `None` for an empty patch, which only asks
/// for a repaint, and for a path with no store key (one that is not absolute).
fn projected(changed: &DocumentChanged) -> Option<Event> {
    let names = changed.patch.collection_names();
    let collections: Vec<String> = names.map(str::to_string).collect();
    if collections.is_empty() {
        return None;
    }
    Some(Event::DocumentChanged {
        document: folder_key(&changed.path)?,
        collections,
        cause: match changed.cause {
            ChangeCause::Edit => EventCause::Edit,
            ChangeCause::Step => EventCause::Step,
        },
    })
}
