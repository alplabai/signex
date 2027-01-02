//! A block diagram: held by its slice (`app/block_diagram`), which keeps the
//! editor of a tab closed dirty.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::{RevisionDropped, StepMark, StepProvenance};
use signex_types::block_diagram::{BLOCK_DIAGRAM_EXTENSION, ReadBlockDiagram, SNXBLK_VERSION};
use signex_types::format_version::FormatVersion;

use super::file_reader::{FileReader, LandedRead, ReadRefusal, ReadTarget, text_of};
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NeverSaved, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadOnly, RecoveryCopies, SaveAs, SaveLanded, SaveStatus, SavedMarks, SettleFor,
    SettleScope, SpellingTwins, StepHistory, TrackedStates, WaitingSave,
};
use crate::app::block_diagram::view_of;
use crate::app::command::Ran;
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::document_files::{
    drop_unread_block_diagram, log_overwriting, refuse_tab_save,
};
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::{EditStamp, RestoreJobDocument, RestoreKind};
use crate::app::state::sheet_stamp::stamp_of;
use crate::app::state::{DocumentState, QuitWaitUnsaved};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct BlockDiagramKind;

fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    app.begin_block_diagram_save_asked(path, asked_by, queued_before)
        .map_err(|refusal| refusal.into_save_error())
}

/// In a tab of its own (mockup row 171).
fn open_diagram(
    app: &mut Signex,
    path: PathBuf,
    _asked_by: &Subject,
) -> anyhow::Result<Task<Message>> {
    Ok(app.open_block_diagram_file(path))
}

impl OpenDocumentKind for BlockDiagramKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::BlockDiagram(_)))
    }

    /// Its slice keeps the paths being written apart from the save records.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        let diagrams = &docs.block_diagrams;
        let editor = diagrams.editors.get(path)?;
        let is_newer = editor.is_read_only();
        let read_only = is_newer.then(|| ReadOnly::NewerFormat(editor.token.clone()));
        let save = SaveStatus {
            is_running: diagrams.saving.contains(path),
            ..SaveStatus::recorded(docs, path)
        };
        Some(DocumentStatus {
            is_unsaved: editor.is_dirty(),
            save,
            read_only,
            save_refused: editor.save_refusal(),
        })
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::BlockDiagram(_))
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &[BLOCK_DIAGRAM_EXTENSION]
    }

    fn noun(&self) -> &'static str {
        "block diagram"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SNXBLK_VERSION)
    }

    fn reloads(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    /// Not probed ahead today, unlike a sheet's folder.
    fn probes_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    fn follows_disk(&self) -> bool {
        false
    }

    fn held_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.block_diagrams.editors.keys().cloned().collect()
    }

    fn leased_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        self.held_over_switch(docs)
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    /// Not when it is shown: only a person's save of it asks for the folder.
    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// The diagram's own file; a restore reads it back into the tab.
    fn history_file<'a>(&self, tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        match tab {
            TabKind::BlockDiagram(held) => Some(held),
            _ => None,
        }
    }

    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        self.shows(tab).then_some(RestoreKind::BlockDiagram)
    }

    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        Some(&BlockDiagramKind)
    }

    fn settle(&self, _app: &mut Signex, _path: &Path, _why: SettleFor) -> Result<(), String> {
        Ok(())
    }

    fn settle_drafts(&self, _app: &mut Signex, _scope: SettleScope) {}

    fn settle_mode(&self, _app: &mut Signex, _scope: SettleScope) -> bool {
        true
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        self.begin_path_save(app, path, asked_by).map(Some)
    }

    fn begin_path_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_waiting_save(app, path, asked_by, None)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        refuse_tab_save(app, path)?;
        // The tab's own path keys the diagram, not the path of its file.
        let diagram = match tab {
            TabKind::BlockDiagram(held) => held.as_path(),
            _ => path,
        };
        self.begin_path_save(app, diagram, asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        Some(begin_waiting_save)
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        None
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        None
    }

    fn ask_save_as(&self) -> Option<AskSaveAs> {
        None
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        if !self.holds(app, path) {
            return None;
        }
        log_overwriting(path);
        app.overwrite_block_diagram_at(path)
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&BlockDiagramKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_diagram)
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        Some(open_diagram)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        None
    }

    fn show_parked(&self, _app: &mut Signex, _path: &Path, _title: &str, _front: bool) -> bool {
        false
    }

    fn superseded_title<'a>(&self, _read: &'a LoadedDocument) -> Option<&'a str> {
        None
    }

    fn group_steps(&self) -> Option<&'static dyn GroupSteps> {
        None
    }

    /// None: `revert` acts on a sheet or a board.
    fn agent_steps(&self, _app: &Signex, _path: &Path) -> Option<&'static dyn AgentSteps> {
        None
    }

    fn kept_revisions(&self) -> Option<&'static dyn KeptRevisions> {
        Some(&BlockDiagramKind)
    }

    /// Not guarded: two spellings of one diagram are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    /// None: its slice compares the diagram with what was written.
    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        None
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        None
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
    }

    fn mark_unsaved(
        &self,
        _app: &Signex,
        _unsaved: &UnsavedDocuments,
        _mark: &mut QuitWaitUnsaved,
    ) {
    }

    /// Keeps a dirty diagram however the tab is closed.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        Some(app.close_block_diagram_tab(idx, keep_session))
    }

    fn release_closing_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _tab: &TabKind,
        _park_dirty: bool,
    ) {
    }

    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// Nothing today: only the dirty mark goes, the editor stays held.
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&BlockDiagramKind)
    }

    /// A diagram already held at `new`, made while the files moved: nothing
    /// moves, so each diagram keeps its edits and its tab (#4307).
    fn rekey_refusal(&self, docs: &DocumentState, old: &Path, new: &Path) -> Option<&'static str> {
        (docs.block_diagram_path_clash(old, new))
            .then_some("a block diagram is already open there or has unsaved changes")
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_block_diagram(old, new);
        let views = &mut app.document_view.block_diagrams;
        if let Some(view) = views.remove(old) {
            views.insert(new.to_path_buf(), view);
        }
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::BlockDiagram(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }

    fn keyed_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.block_diagrams.editors.keys().cloned().collect()
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        (docs.block_diagrams.editors).retain(|path, _| !is_gone(path));
    }

    fn rekey_moves_tab(&self, _tab: &TabKind) -> bool {
        false
    }

    fn stays_behind(
        &self,
        _docs: &DocumentState,
        _new_path: NewPath<'_>,
    ) -> Vec<(PathBuf, &'static str)> {
        Vec::new()
    }

    fn sweep_with_project(&self, _docs: &mut DocumentState, _closes: PathTest<'_>) {}
}

impl KeptRevisions for BlockDiagramKind {
    /// When it was opened: every later change is a step.
    fn changed_at(&self, docs: &DocumentState, key: &DocumentKey) -> Option<u64> {
        let DocumentKey::BlockDiagram(path) = key else {
            return None;
        };
        (docs.block_diagrams.editors.get(path)).map(|editor| editor.opened_at)
    }

    fn restore(
        &self,
        docs: &mut DocumentState,
        key: &DocumentKey,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>> {
        let DocumentKey::BlockDiagram(path) = key else {
            return None;
        };
        let depth = docs.settings.undo_depth;
        let editor = docs.block_diagrams.editors.get_mut(path)?;
        Some(editor.restore_revision(revision, depth))
    }

    /// The view lets go of what the restore took away.
    fn restored(&self, app: &mut Signex, key: &DocumentKey) {
        let DocumentKey::BlockDiagram(path) = key else {
            return;
        };
        if let Some(editor) = app.document_state.block_diagrams.editors.get(path) {
            view_of(&mut app.document_view.block_diagrams, path).prune(&editor.diagram);
        }
        app.document_state.sync_block_diagram_dirty(path);
    }
}

/// #4512. The dirty mark is asked, not the editor: a discard clears the mark
/// and leaves the editor held.
impl RecoveryCopies for BlockDiagramKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        self.held_over_switch(&app.document_state)
    }

    /// A diagram of a newer format is not written, in a copy either.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.block_diagrams.editors.iter())
            .filter(|(path, editor)| !editor.is_read_only() && self.holds_edits(app, path))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// A new diagram is unsaved from the start; an untouched one holds
    /// nothing to recover.
    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        let docs = &app.document_state;
        let held = docs.block_diagrams.editors.get(path);
        held.is_some_and(|editor| !editor.is_untouched()) && docs.is_document_dirty(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        let editor = app.document_state.block_diagrams.editors.get(path)?;
        let bytes = signex_types::block_diagram::encode_block_diagram(&editor.diagram)
            .map(String::into_bytes)
            .map_err(|error| error.to_string());
        app.autosave_bytes_task(path, bytes)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_diagram(bytes).map(RestoredDocument::BlockDiagram)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::BlockDiagram(_))
            && docs.block_diagrams.editors.contains_key(path)
    }

    /// Its dirty mark stays until the save lands.
    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// New fills a diagram from the sheets at once, so one without a file is
    /// seldom empty: what New put in it is no person's edit.
    fn never_saved(&self, docs: &DocumentState, path: &Path) -> Option<NeverSaved> {
        let editor = docs.block_diagrams.editors.get(path)?;
        editor.is_new().then(|| {
            if editor.is_untouched() {
                NeverSaved::TakesCopy
            } else {
                NeverSaved::HasEdits
            }
        })
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::BlockDiagram(read) = copy
            && let Some(live) = docs.block_diagrams.editors.get(path)
        {
            read.diagram.id = live.diagram.id;
        }
    }

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::BlockDiagram(read) => {
                app.restore_block_diagram_copy(path, *read);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}

/// The diagram in `bytes`, a file's or a recovery copy's.
fn parse_diagram(bytes: &[u8]) -> Result<Box<ReadBlockDiagram>, ReadRefusal> {
    signex_types::block_diagram::parse_block_diagram(text_of(bytes)?)
        .map(Box::new)
        .map_err(ReadRefusal::malformed)
}

impl FileReader for BlockDiagramKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::BlockDiagram
    }

    fn is_stored_whole(&self) -> bool {
        true
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        parse_diagram(bytes).map(RestoreJobDocument::BlockDiagram)
    }

    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument> {
        match document {
            RestoreJobDocument::BlockDiagram(read) => {
                // Clean, with a new history, and nothing for a save to put back.
                app.install_restored_block_diagram(at.path, *read);
                Ok(LandedRead::CLEAN)
            }
            other => Err(other),
        }
    }

    fn drop_unread(
        &self,
        app: &mut Signex,
        tab: usize,
        path: &Path,
        card: String,
    ) -> Task<Message> {
        drop_unread_block_diagram(app, tab, path, card)
    }

    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp> {
        let editor = docs.block_diagrams.editors.get(path)?;
        Some(stamp_of(&editor.diagram, editor.undo.len()))
    }
}

impl StepHistory for BlockDiagramKind {
    /// A diagram from a newer minor is read-only: no step runs.
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::BlockDiagram(path) = key else {
            return None;
        };
        let editor = app.document_state.block_diagrams.editors.get(path);
        Some(
            editor
                .filter(|editor| !editor.is_read_only())
                .map_or((false, false), |editor| {
                    (!editor.undo.is_empty(), !editor.redo.is_empty())
                }),
        )
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::BlockDiagram(path) = key else {
            return None;
        };
        let moved = app.step_block_diagram(path, undo);
        if moved {
            app.refresh_panel_ctx();
        }
        Some(moved)
    }

    /// The slice answers, a diagram that is not loaded included.
    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        _name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let DocumentKey::BlockDiagram(path) = key else {
            return None;
        };
        Some(crate::app::block_diagram::step_by_command(app, path, undo))
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for editor in docs.block_diagrams.editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, _docs: &mut DocumentState) {}

    /// Of a read-only diagram too, though its window offers no step.
    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::BlockDiagram(path) = key else {
            return false;
        };
        (app.document_state.block_diagrams.editors.get(path))
            .is_some_and(|editor| editor.can_step(false))
    }
}
