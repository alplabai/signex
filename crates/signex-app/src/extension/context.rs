//! The active context an extension reads (#3085): the active project, the
//! focused document and its selection. Read-only, built from state the
//! application already holds, with no file or network IO. A change reaches
//! each extension as a [`ContextChanged`] message, at most once per frame.
//! Rules: `docs/EXTENSION_API.md`, "The active context".

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_types::document_id::DocumentId;

use super::{ExtensionHost, ExtensionMsg};
use crate::app::Message;
pub use crate::app::document_ids::DocumentKind;

/// What the person is working on. Empty while the focused document belongs
/// to no open project, and while no tab is open and no project is active.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExtensionContext {
    /// The project of the focused document; with no tab open, the active
    /// project.
    pub project: Option<ActiveProject>,
    /// The document in the main window's front tab.
    pub document: Option<FocusedDocument>,
    /// The focused document's selection, in the order its editor keeps it.
    /// Empty for a document whose selection is not reported (see
    /// [`SelectedObject`]).
    pub selection: Vec<SelectedObject>,
}

/// The context with nothing in it, which a view drawn outside the host
/// reads.
pub(super) static EMPTY: ExtensionContext = ExtensionContext {
    project: None,
    document: None,
    selection: Vec::new(),
};

/// The active project.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ActiveProject {
    /// The id stored in its `.snxprj`; `None` for a file that holds none.
    pub id: Option<DocumentId>,
    /// The folder its `.snxprj` is in.
    pub folder: PathBuf,
    /// Its name.
    pub name: String,
}

/// The focused document.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FocusedDocument {
    /// The id stored in the document, the one the catalog's read commands
    /// take.
    pub id: Option<DocumentId>,
    /// What it is.
    pub kind: DocumentKind,
    /// Its file; `None` for a library component row, which has none.
    pub path: Option<PathBuf>,
    /// The revision `read_document` reports: a sheet's or a board's; `None`
    /// for every other kind.
    pub revision: Option<u64>,
}

/// One selected object: its id and its kind, as the editor's selection
/// holds it. Only a schematic sheet's and a board's selections are
/// reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SelectedObject {
    /// An object on a schematic sheet.
    Sheet(signex_types::schematic::SelectedItem),
    /// An item on a board.
    Board(pcb_geom::ItemRef),
}

/// The payload of the message that tells an extension the context changed:
/// its project, its document, the document's revision or its selection.
/// Only the application makes one.
#[derive(Debug, Clone)]
pub struct ContextChanged {
    context: Arc<ExtensionContext>,
}

impl ContextChanged {
    /// The context as it is now.
    pub fn context(&self) -> &ExtensionContext {
        &self.context
    }
}

/// The context the host last read and whether the extensions still owe a
/// message for it.
#[derive(Debug, Default)]
pub(super) struct ContextFeed {
    held: Arc<ExtensionContext>,
    owed: bool,
}

impl ExtensionHost {
    /// The context as last read, which every view hook receives.
    pub fn context(&self) -> &ExtensionContext {
        &self.context.held
    }

    /// Keep `now` when it differs from the context held, and owe the
    /// extensions a message for it.
    pub(crate) fn observe_context(&mut self, now: ExtensionContext) {
        if *self.context.held != now {
            self.context.held = Arc::new(now);
            self.context.owed = true;
        }
    }

    /// Is a change waiting for the next frame?
    pub(crate) fn is_context_owed(&self) -> bool {
        self.context.owed
    }

    /// Hand each installed extension the context held, once for every
    /// change observed since the last delivery.
    pub(crate) fn deliver_context(&mut self) -> Task<Message> {
        if !std::mem::take(&mut self.context.owed) {
            return Task::none();
        }
        let changed = ContextChanged {
            context: Arc::clone(&self.context.held),
        };
        let from_agent = self.agent_origin;
        let tasks: Vec<_> = self
            .installed
            .iter_mut()
            .map(|entry| {
                let message = ExtensionMsg::new(entry.id.clone(), changed.clone());
                super::task_guard::guard(entry.extension.update(message), from_agent, &entry.id)
            })
            .collect();
        Task::batch(tasks)
    }
}
