//! Reading the active context (#3085) out of the model after each update,
//! and the frame tick that delivers a change to the extensions.

use std::path::Path;

use iced::{Subscription, Task};

use super::SelectedObject;
use super::context::{ActiveProject, DocumentKind, ExtensionContext, FocusedDocument};
use crate::app::{DocumentKey, LoadedProject, Message, Signex, TabInfo, TabKind, UiMsg};

/// What the context is read from: the project and the front tab.
struct ContextSource<'a> {
    project: &'a LoadedProject,
    tab: Option<&'a TabInfo>,
}

impl Signex {
    /// The project and the front tab the context reads. The project is
    /// `DocumentState::active_document_project` (#406), the one export,
    /// ERC and annotate scope by: the sheet in front has the project that
    /// lists it or holds it in its hierarchy, and none when it is loose;
    /// any other tab, or no tab, has the active project. `None` while
    /// that project is none. A tab's `project_id` is not read: the open
    /// sets it by folder, which #406 does not.
    fn context_source(&self) -> Option<ContextSource<'_>> {
        let docs = &self.document_state;
        // With no project loaded nothing owns a document: skip the
        // ownership stamp.
        if docs.projects.is_empty() {
            return None;
        }
        Some(ContextSource {
            project: docs.active_document_project()?,
            tab: docs.tabs.get(docs.active_tab),
        })
    }

    /// The active context as the model holds it now.
    pub(crate) fn read_extension_context(&self) -> ExtensionContext {
        let Some(source) = self.context_source() else {
            return ExtensionContext::default();
        };
        let project = Some(ActiveProject {
            id: source.project.data.document_id,
            folder: source.project.dir().to_path_buf(),
            name: source.project.data.name.clone(),
        });
        let Some(tab) = source.tab else {
            return ExtensionContext {
                project,
                ..ExtensionContext::default()
            };
        };
        let document = DocumentKey::of(tab).map(|key| FocusedDocument {
            id: self.held_document_id(&key),
            kind: DocumentKind::of_key(&key),
            path: self.held_document_path(&key).map(Path::to_path_buf),
            revision: self.held_document_revision(&key),
        });
        ExtensionContext {
            project,
            document,
            selection: self.focused_selection(tab).collect(),
        }
    }

    /// Does `held` say what [`Self::read_extension_context`] would read
    /// now? Compares in place, so an update that changed nothing copies
    /// and allocates nothing for the project or the selection.
    fn is_extension_context(&self, held: &ExtensionContext) -> bool {
        let Some(source) = self.context_source() else {
            return *held == ExtensionContext::default();
        };
        let project = source.project;
        let same_project = held.project.as_ref().is_some_and(|shown| {
            shown.id == project.data.document_id
                && shown.folder == project.dir()
                && shown.name == project.data.name
        });
        let Some(tab) = source.tab else {
            return same_project && held.document.is_none() && held.selection.is_empty();
        };
        let same_document = match (DocumentKey::of(tab), held.document.as_ref()) {
            (None, None) => true,
            (Some(key), Some(shown)) => {
                shown.id == self.held_document_id(&key)
                    && shown.kind == DocumentKind::of_key(&key)
                    && shown.path.as_deref() == self.held_document_path(&key)
                    && shown.revision == self.held_document_revision(&key)
            }
            _ => false,
        };
        same_project
            && same_document
            && self
                .focused_selection(tab)
                .eq(held.selection.iter().copied())
    }

    /// The file of the document held under `key`; `None` for a component
    /// row.
    fn held_document_path<'a>(&'a self, key: &'a DocumentKey) -> Option<&'a Path> {
        match key {
            DocumentKey::Schematic(path)
            | DocumentKey::Pcb(path)
            | DocumentKey::Symbol(path)
            | DocumentKey::Footprint(path)
            | DocumentKey::BlockDiagram(path) => Some(path),
            DocumentKey::Project(id) => self
                .document_state
                .project_by_id(*id)
                .map(|project| project.path.as_path()),
            DocumentKey::Row(_) => None,
        }
    }

    /// The selection of the front tab, shown on the main window's canvas.
    /// A selection the canvas holds for another document is not its.
    fn focused_selection<'a>(
        &'a self,
        tab: &'a TabInfo,
    ) -> impl Iterator<Item = SelectedObject> + 'a {
        let docs = &self.document_state;
        let interaction = &self.interaction_state;
        let path = tab.path.as_path();
        let sheet = (matches!(tab.kind, TabKind::Schematic)
            && docs.active_path.as_deref() == Some(path))
        .then(|| interaction.active_canvas().selected.iter().copied());
        let board = (matches!(tab.kind, TabKind::Pcb)
            && interaction.pcb_selection.document() == Some(path))
        .then(|| interaction.pcb_selection.selection().items());
        let sheet = sheet.into_iter().flatten().map(SelectedObject::Sheet);
        let board = board.into_iter().flatten().map(SelectedObject::Board);
        sheet.chain(board)
    }

    /// Read the context after an update and owe the extensions a message
    /// when it changed. Reads nothing when no extension is installed.
    pub(crate) fn sync_extension_context(&mut self) {
        if self.extensions.is_empty() {
            return;
        }
        let held = self.extensions.context();
        if self.is_extension_context(held) {
            debug_assert_eq!(
                *held,
                self.read_extension_context(),
                "the in-place compare missed a field"
            );
            return;
        }
        let now = self.read_extension_context();
        self.extensions.observe_context(now);
    }

    /// One frame tick while a context change or an agent connections
    /// change (#4179) is owed, so changes made within a frame reach the
    /// extensions as one message.
    pub(crate) fn extension_context_subscription(&self) -> Subscription<Message> {
        if self.extensions.is_context_owed() || self.extensions.is_agent_connections_owed() {
            iced::window::frames().map(|_| Message::Ui(UiMsg::ExtensionContextTicked))
        } else {
            Subscription::none()
        }
    }

    /// The frame tick: deliver the owed context change, then the owed agent
    /// connections change.
    pub(crate) fn deliver_extension_context(&mut self) -> Task<Message> {
        let context = self.extensions.deliver_context();
        Task::batch([context, self.extensions.deliver_agent_connections()])
    }
}
