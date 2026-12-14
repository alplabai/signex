//! The core writes of an older step taken back (#3895) and of a document put
//! back to a revision (#3894): each lands as one new undo step, so the person
//! can undo it. The rules are in `docs/AGENT_EDITS.md`, "Reverting an older
//! step" and "Restoring revisions".

use std::collections::HashMap;
use std::path::PathBuf;

use signex_engine::{Command, RevisionDropped, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::DocumentState;
use super::sheet_refs::file_label as file_name;
use crate::app::core::document_key::DocumentKey;
use crate::app::core::origin::Origin;
use crate::library::state::{EditorAddress, RowEditorView, row_editor_mut};

impl DocumentState {
    /// Open a transaction on each sheet and install its replacement in it,
    /// for the caller to commit under one group. All or none: a sheet that
    /// is not loaded, read-only or refuses the sheet rolls back every one
    /// begun before it.
    pub(crate) fn stage_sheet_replacements(
        &mut self,
        sheets: Vec<(PathBuf, SchematicSheet)>,
    ) -> Result<(), String> {
        let mut begun: Vec<PathBuf> = Vec::new();
        let mut failure: Option<String> = None;
        for (path, sheet) in sheets {
            let Some(engine) = self.engines.get_mut(&path) else {
                failure = Some(format!("{} is not loaded", file_name(&path)));
                break;
            };
            if let Err(error) = engine.begin_transaction() {
                failure = Some(format!("{}: {error}", file_name(&path)));
                break;
            }
            begun.push(path.clone());
            let document = Box::new(sheet);
            if let Err(error) = engine.execute(Command::ReplaceDocument { document }) {
                failure = Some(format!("{}: {error}", file_name(&path)));
                break;
            }
        }
        let Some(why) = failure else {
            return Ok(());
        };
        for path in &begun {
            if let Some(engine) = self.engines.get_mut(path) {
                engine.rollback_transaction();
            }
        }
        Err(why)
    }

    /// Record `group` as an agent's step labelled `label`, made under
    /// `origin`: `revert` can take it back, and Messages names it.
    pub(crate) fn record_agent_step(&mut self, group: UndoGroupId, label: String, origin: &Origin) {
        self.agent_edits.record_step(group, label, origin);
    }

    /// The revision the library document `key` names last changed at in a
    /// way its undo steps do not show (#3931): a symbol or footprint draft's
    /// own revision, which every change and every opening moves; when a
    /// block diagram was opened; when a row's history was opened, restarted
    /// or rebased. `None` for a sheet, a board, a project and a document
    /// not open.
    pub(crate) fn history_changed_at(&self, key: &DocumentKey) -> Option<u64> {
        match key {
            DocumentKey::Symbol(path) => {
                (self.symbol_editors.get(path)).map(|e| e.draft.revision())
            }
            DocumentKey::Footprint(path) => {
                (self.footprint_editors.get(path)).map(|e| e.draft.revision())
            }
            DocumentKey::BlockDiagram(path) => {
                (self.block_diagrams.editors.get(path)).map(|e| e.opened_at)
            }
            DocumentKey::Row(address) => {
                (self.row_drafts.get(address)).map(|d| d.history.changed_at())
            }
            DocumentKey::Schematic(_) | DocumentKey::Pcb(_) | DocumentKey::Project(_) => None,
        }
    }

    /// Put the document `key` names back to `revision` as one undo step
    /// (#3894): a symbol or footprint file, a block diagram or a component
    /// row (`views` holds the rows' views). `Ok(false)` when it still is at
    /// that revision, `None` when it is not open or not one of those kinds.
    /// A block diagram's tab view and dirty mark are the caller's.
    pub(crate) fn restore_library_revision(
        &mut self,
        key: &DocumentKey,
        views: &mut HashMap<EditorAddress, RowEditorView>,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>> {
        Some(match key {
            DocumentKey::Symbol(path) => self
                .symbol_editors
                .get_mut(path)?
                .restore_revision(revision),
            DocumentKey::Footprint(path) => {
                (self.footprint_editors.get_mut(path)?).restore_revision(revision)
            }
            DocumentKey::BlockDiagram(path) => {
                let depth = self.undo_depth;
                (self.block_diagrams.editors.get_mut(path)?).restore_revision(revision, depth)
            }
            DocumentKey::Row(address) => {
                let mut editor = row_editor_mut(&mut self.row_drafts, views, address)?;
                editor.restore_revision(revision)
            }
            DocumentKey::Schematic(_) | DocumentKey::Pcb(_) | DocumentKey::Project(_) => {
                return None;
            }
        })
    }
}
