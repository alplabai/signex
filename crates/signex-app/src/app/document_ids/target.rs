//! Resolving a `Document` operand ([`DocumentTarget`], in `signex-commands`)
//! to the document it names.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub use signex_commands::DocumentTarget;
use signex_types::document_id::DocumentId;

use super::entries::DocumentEntry;
use crate::app::Signex;
use crate::app::core::call_context::{CallContext, CallIds, IndexedNames, ReuseFolders};
use crate::app::core::paste_numbering::PasteFacts;
use crate::app::document::DocumentKey;
use crate::app::engine_ids::app_ids;
use crate::app::state::scope::path_key_with;
use crate::app::state::{DocumentState, WindowKind};

impl Signex {
    /// What the shell tells the core with a call on `target` (`()` for a
    /// query): whether an agent's request is being served, the documents with
    /// a window of their own, the app's id source, the day and the person an
    /// edit is stamped with and the catalog rows.
    pub(crate) fn call_context<Target>(&self, target: Target) -> CallContext<Target> {
        call_context(self, target)
    }

    /// [`DocumentState::resolve_document_target`] for the request being
    /// served.
    pub(crate) fn resolve_document_target(
        &self,
        target: &DocumentTarget,
    ) -> Result<DocumentEntry, String> {
        resolve_document_target(self, target)
    }

    /// [`DocumentState::entry_named`].
    pub(crate) fn entry_named(
        &self,
        entries: Vec<DocumentEntry>,
        target: &DocumentTarget,
    ) -> Option<DocumentEntry> {
        entry_named(self, entries, target)
    }

    /// The revision `read_document` reports for `entry`: a loaded sheet's
    /// engine revision or an open board's. `None` for every other document,
    /// which has no revision to compare.
    pub(crate) fn document_revision(&self, entry: &DocumentEntry) -> Option<u64> {
        document_revision(self, entry)
    }

    /// [`DocumentState::held_document_revision`].
    pub(crate) fn held_document_revision(&self, key: &DocumentKey) -> Option<u64> {
        held_document_revision(self, key)
    }

    /// [`DocumentState::held_document_id`].
    pub(crate) fn held_document_id(&self, key: &DocumentKey) -> Option<DocumentId> {
        held_document_id(self, key)
    }
}

fn call_context<Target>(app: &Signex, target: Target) -> CallContext<Target> {
    let shown = app.ui_state.windows.values().filter_map(|kind| match kind {
        WindowKind::UndockedTab { path, .. } => Some(path.clone()),
        _ => None,
    });
    CallContext {
        target,
        implied_sheet: None,
        project_documents_only: app.agent.serving,
        in_own_window: shown.collect(),
        person_busy: None,
        sketch_steps: None,
        shown_designators: None,
        rule_profiles: None,
        ids: CallIds::new(app_ids()),
        stamp: app.checklist_stamp(),
        catalog: Arc::clone(app.commands.catalog()),
        indexed_names: IndexedNames::default(),
        sheets_above: HashSet::new(),
        view_grid_mm: 0.0,
        paste: PasteFacts::default(),
        reuse_folders: ReuseFolders::default(),
        implied_board: None,
        linked_sheet: None,
        from_view: false,
        library_refusals: HashMap::new(),
    }
}

fn resolve_document_target(app: &Signex, target: &DocumentTarget) -> Result<DocumentEntry, String> {
    app.document_state
        .resolve_document_target(&app.call_context(()), target)
}

fn entry_named(
    app: &Signex,
    entries: Vec<DocumentEntry>,
    target: &DocumentTarget,
) -> Option<DocumentEntry> {
    app.document_state.entry_named(entries, target)
}

fn document_revision(app: &Signex, entry: &DocumentEntry) -> Option<u64> {
    let key = entry.key.as_ref()?;
    if matches!(key, DocumentKey::Schematic(_)) && !entry.loaded {
        return None;
    }
    app.held_document_revision(key)
}

fn held_document_revision(app: &Signex, key: &DocumentKey) -> Option<u64> {
    app.document_state.held_document_revision(key)
}

fn held_document_id(app: &Signex, key: &DocumentKey) -> Option<DocumentId> {
    app.document_state.held_document_id(key)
}

impl DocumentState {
    /// The document `target` names, among every document listed (loaded or
    /// only referenced by an open project). Never the active document: a
    /// target that names nothing is refused with the reason.
    pub(crate) fn resolve_document_target(
        &self,
        call: &CallContext<()>,
        target: &DocumentTarget,
    ) -> Result<DocumentEntry, String> {
        let mut entries = self.document_entries(call);
        // An agent's listing leaves out the open projects' own files; one may
        // still be named, and the agent gate decides what may act on it
        // (`query_provenance` only, #3067).
        if call.project_documents_only {
            let projects = self.all_document_entries(&call.in_own_window).into_iter();
            entries.extend(projects.filter(|e| matches!(e.key, Some(DocumentKey::Project(_)))));
        }
        let named = self.entry_named(entries, target);
        match target {
            DocumentTarget::Id(id) => named.ok_or_else(|| format!("no document has the id {id}")),
            DocumentTarget::Path(text) => named
                // A block diagram is not listed in its project: one in a
                // project's folder is named by path, opened on demand.
                .or_else(|| self.unopened_block_diagram(Path::new(text)))
                .ok_or_else(|| format!("not an open or referenced document: {text}")),
        }
    }

    /// The entry among `entries` that `target` names: by its id, or by its
    /// path under the path's identity rule.
    pub(crate) fn entry_named(
        &self,
        entries: Vec<DocumentEntry>,
        target: &DocumentTarget,
    ) -> Option<DocumentEntry> {
        match target {
            DocumentTarget::Id(id) => entries.into_iter().find(|entry| entry.id == Some(*id)),
            DocumentTarget::Path(text) => {
                let fold = |path: &Path| self.identity_decision(path).fold;
                let given = Path::new(text);
                let key = path_key_with(given, fold(given));
                entries.into_iter().find(|entry| {
                    (entry.path.as_deref())
                        .is_some_and(|path| path_key_with(path, fold(path)) == key)
                })
            }
        }
    }

    /// The revision of the document held under `key`: a sheet's engine
    /// revision or a board's; `None` for every other kind.
    pub(crate) fn held_document_revision(&self, key: &DocumentKey) -> Option<u64> {
        match key {
            DocumentKey::Schematic(path) => {
                self.engines.get(path).map(signex_engine::Engine::revision)
            }
            DocumentKey::Pcb(path) => self.pcb_revisions.get(path).copied(),
            _ => None,
        }
    }

    /// The id the document held under `key` is listed with
    /// (`all_document_entries`), read from the document itself; `None`
    /// when nothing is held under it.
    pub(crate) fn held_document_id(&self, key: &DocumentKey) -> Option<DocumentId> {
        match key {
            DocumentKey::Schematic(path) => self
                .engines
                .get(path)
                .and_then(|engine| DocumentId::from_uuid(engine.document().uuid)),
            DocumentKey::Pcb(path) => self
                .pcb_board(path)
                .and_then(|board| DocumentId::from_uuid(board.uuid)),
            DocumentKey::Symbol(path) => self
                .symbol_editors
                .get(path)
                .and_then(|editor| DocumentId::from_uuid(editor.draft.file.file_uuid)),
            DocumentKey::Footprint(path) => self
                .footprint_editors
                .get(path)
                .and_then(|editor| DocumentId::from_uuid(editor.draft.file.file_uuid)),
            DocumentKey::BlockDiagram(path) => self
                .block_diagrams
                .editors
                .get(path)
                .map(|editor| editor.diagram.id),
            DocumentKey::Project(id) => self.project_by_id(*id)?.data.document_id,
            DocumentKey::Row(address) if self.row_drafts.contains_key(address) => {
                DocumentId::from_uuid(address.row_id.0)
            }
            DocumentKey::Row(_) => None,
        }
    }
}
