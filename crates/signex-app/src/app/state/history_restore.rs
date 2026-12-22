//! The core writes of an older step taken back (#3895) and of a document put
//! back to a revision (#3894): each lands as one new undo step, so the person
//! can undo it. The rules are in `docs/AGENT_EDITS.md`, "Reverting an older
//! step" and "Restoring revisions". Also a refused Apply's sheet entries taken
//! back with nothing to redo (#4146).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_engine::{Command, DocumentPatch, EngineError, RevisionDropped, UndoGroupId};
use signex_types::schematic::SchematicSheet;

use super::DocumentState;
use super::sheet_refs::file_label as file_name;
use crate::app::core::document_key::DocumentKey;
use crate::app::core::event::{Notice, engine_notices};
use crate::app::core::origin::Origin;
use crate::app::{UndoGroupKind, UndoGroupSheets};
use crate::library::state::{EditorAddress, RowEditorView, row_editor_mut};

/// What [`DocumentState::discard_sheet_group_top`] did to one sheet.
#[derive(Debug, Default)]
pub(crate) struct SheetGroupDiscard {
    /// What moved on the sheet.
    pub(crate) patch: DocumentPatch,
    /// The engine's notices, for Messages.
    pub(crate) notices: Vec<Notice>,
    /// The refusal that stopped the take-back part-way.
    pub(crate) error: Option<EngineError>,
    /// The engine's revision moved, on success or on an error: the sheet's
    /// unsaved mark and views must follow it (#4176).
    pub(crate) moved: bool,
    /// No step of the group is left in the sheet's history: the sheet was
    /// taken back (#4176). A sheet can move without this.
    pub(crate) taken: bool,
}

impl SheetGroupDiscard {
    /// The patch to settle the sheet with when its revision moved: what the
    /// steps reported, the whole sheet when they reported nothing.
    pub(crate) fn settle_patch(&self) -> Option<DocumentPatch> {
        self.moved.then(|| {
            if self.patch == DocumentPatch::NONE {
                DocumentPatch::FULL
            } else {
                self.patch
            }
        })
    }
}

impl DocumentState {
    /// Take back every entry of `group` on top of the sheet at `path`, with
    /// nothing left to redo (#4146): what moved, the engine's notices, the
    /// error that stopped it, and whether the revision moved and the group
    /// left the sheet's history (#4176). `None` when no sheet is held at
    /// `path`.
    pub(crate) fn discard_sheet_group_top(
        &mut self,
        path: &Path,
        group: UndoGroupId,
    ) -> Option<SheetGroupDiscard> {
        let engine = self.engines.get_mut(path)?;
        let revision = engine.revision();
        let mut discard = SheetGroupDiscard::default();
        // One call for all of them: a value being typed lands after the last
        // step of the group, not under one of them (#4176).
        match engine.discard_undo_group(group) {
            Ok(pair) => discard.patch = pair.map_or(DocumentPatch::NONE, |pair| pair.document),
            Err(error) => discard.error = Some(error),
        }
        discard.notices = engine_notices(engine);
        discard.moved = engine.revision() != revision;
        discard.taken = !engine.holds_group(group);
        Some(discard)
    }

    /// Drop the record of `group` and hand it back, for a take-back that
    /// walks its sheets (#4146).
    pub(crate) fn take_undo_group_record(&mut self, group: UndoGroupId) -> Option<UndoGroupSheets> {
        self.undo_groups.remove(&group)
    }

    /// After a take-back of `group` (#4176): while any sheet,
    /// board, net-class or rules history still holds the group, `record`
    /// (taken out by the caller) is put back without the documents in
    /// `taken`, which no longer hold it, and the command client's label
    /// stays, so a later `revert` or Undo reaches what is left. Once none
    /// holds it, both go. Whether the group is gone.
    pub(crate) fn settle_taken_group(
        &mut self,
        group: UndoGroupId,
        record: Option<UndoGroupSheets>,
        taken: &[PathBuf],
    ) -> bool {
        if !(self.history_holds(group) || self.project_history_holds(group)) {
            self.agent_edits.forget_step(group);
            return true;
        }
        if let Some(mut record) = record {
            record.live.retain(|path| !taken.contains(path));
            record.boards.retain(|path| !taken.contains(path));
            record.undone.retain(|path| !taken.contains(path));
            self.record_undo_group(group, record);
        }
        false
    }

    /// Add `board` to the record of `group`, a record of `kind` when the
    /// group has none yet (#4146).
    pub(crate) fn add_board_to_undo_group(
        &mut self,
        group: UndoGroupId,
        board: &Path,
        kind: UndoGroupKind,
    ) {
        let record = self
            .undo_groups
            .entry(group)
            .or_insert_with(|| UndoGroupSheets {
                kind,
                ..UndoGroupSheets::default()
            });
        record.boards.push(board.to_path_buf());
    }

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
