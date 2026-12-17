//! Resolving a `Document` operand ([`DocumentTarget`], in `signex-commands`)
//! to the document it names.

use std::path::Path;

pub use signex_commands::DocumentTarget;
use signex_types::document_id::DocumentId;

use super::entries::DocumentEntry;
use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::state::scope::path_key_with;

impl Signex {
    /// The document `target` names, among every document listed (loaded or
    /// only referenced by an open project). Never the active document: a
    /// target that names nothing is refused with the reason.
    pub(crate) fn resolve_document_target(
        &self,
        target: &DocumentTarget,
    ) -> Result<DocumentEntry, String> {
        let mut entries = self.document_entries();
        // An agent's listing leaves out the open projects' own files; one may
        // still be named, and the agent gate decides what may act on it
        // (`query_provenance` only, #3067).
        if self.agent.serving {
            let projects = self.all_document_entries().into_iter();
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
                let given = Path::new(text);
                let key = path_key_with(given, self.identity_fold_for(given));
                entries.into_iter().find(|entry| {
                    (entry.path.as_deref()).is_some_and(|path| {
                        path_key_with(path, self.identity_fold_for(path)) == key
                    })
                })
            }
        }
    }

    /// The revision `read_document` reports for `entry`: a loaded sheet's
    /// engine revision or an open board's. `None` for every other document,
    /// which has no revision to compare.
    pub(crate) fn document_revision(&self, entry: &DocumentEntry) -> Option<u64> {
        let key = entry.key.as_ref()?;
        if matches!(key, DocumentKey::Schematic(_)) && !entry.loaded {
            return None;
        }
        self.held_document_revision(key)
    }

    /// The revision of the document held under `key`: a sheet's engine
    /// revision or a board's; `None` for every other kind.
    pub(crate) fn held_document_revision(&self, key: &DocumentKey) -> Option<u64> {
        let docs = &self.document_state;
        match key {
            DocumentKey::Schematic(path) => {
                docs.engines.get(path).map(signex_engine::Engine::revision)
            }
            DocumentKey::Pcb(path) => docs.pcb_revisions.get(path).copied(),
            _ => None,
        }
    }

    /// The id the document held under `key` is listed with
    /// (`all_document_entries`), read from the document itself; `None`
    /// when nothing is held under it.
    pub(crate) fn held_document_id(&self, key: &DocumentKey) -> Option<DocumentId> {
        let docs = &self.document_state;
        match key {
            DocumentKey::Schematic(path) => docs
                .engines
                .get(path)
                .and_then(|engine| DocumentId::from_uuid(engine.document().uuid)),
            DocumentKey::Pcb(path) => docs
                .pcb_board(path)
                .and_then(|board| DocumentId::from_uuid(board.uuid)),
            DocumentKey::Symbol(path) => docs
                .symbol_editors
                .get(path)
                .and_then(|editor| DocumentId::from_uuid(editor.draft.file.file_uuid)),
            DocumentKey::Footprint(path) => docs
                .footprint_editors
                .get(path)
                .and_then(|editor| DocumentId::from_uuid(editor.draft.file.file_uuid)),
            DocumentKey::BlockDiagram(path) => docs
                .block_diagrams
                .editors
                .get(path)
                .map(|editor| editor.diagram.id),
            DocumentKey::Project(id) => docs.project_by_id(*id)?.data.document_id,
            DocumentKey::Row(address) if docs.row_drafts.contains_key(address) => {
                DocumentId::from_uuid(address.row_id.0)
            }
            DocumentKey::Row(_) => None,
        }
    }
}
