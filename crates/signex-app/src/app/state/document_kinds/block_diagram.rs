//! A block diagram: held by its slice (`app/block_diagram`), which keeps the
//! editor of a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_types::block_diagram::{BLOCK_DIAGRAM_EXTENSION, SNXBLK_VERSION};
use signex_types::format_version::FormatVersion;

use super::file_reader::{FileReader, LandedRead, ReadRefusal, ReadTarget, text_of};
use super::{
    AgentSteps, DocumentStatus, GroupSteps, InstallLoaded, LibraryDrafts, NewPath,
    OpenDocumentKind, OpenFile, PathTest, RecoveryCopies, SaveAs, SaveLanded, SaveStatus,
    SettleFor, SettleScope, SpellingTwins, StepHistory, TrackedStates, WaitingSave,
};
use crate::app::block_diagram::is_block_diagram_path;
use crate::app::command::Ran;
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::handlers::document_files::{
    drop_unread_block_diagram, log_overwriting, refuse_tab_save,
};
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::{RestoreJobDocument, RestoreKind};
use crate::app::state::{DocumentState, QuitWaitUnsaved};
use crate::app::{Message, Signex, TabKind};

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
        let save = SaveStatus {
            is_running: diagrams.saving.contains(path),
            ..SaveStatus::recorded(docs, path)
        };
        Some(DocumentStatus {
            is_unsaved: editor.is_dirty(),
            save,
            is_read_only: editor.is_read_only(),
        })
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::BlockDiagram(_))
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &[BLOCK_DIAGRAM_EXTENSION]
    }

    fn changes_erc_results(&self) -> bool {
        false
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

    fn ask_save_as(&self, _app: &Signex, _tab: &TabKind, _path: &Path) -> Option<Task<Message>> {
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

    /// In any letter case, as a sheet's and unlike the other rows.
    fn opens_tree_row(&self, name: &str) -> Option<OpenFile> {
        is_block_diagram_path(Path::new(name)).then_some(open_diagram as OpenFile)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        None
    }

    fn show_parked(&self, _app: &mut Signex, _path: &Path, _title: &str, _front: bool) -> bool {
        false
    }

    fn group_steps(&self) -> Option<&'static dyn GroupSteps> {
        None
    }

    /// None: `revert` acts on a sheet or a board.
    fn agent_steps(&self, _app: &Signex, _path: &Path) -> Option<&'static dyn AgentSteps> {
        None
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

    /// None: nothing writes or reads a copy of a diagram.
    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        None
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

    fn keyed_paths(&self, _app: &Signex) -> Vec<PathBuf> {
        Vec::new()
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.block_diagrams.editors.keys().cloned().collect()
    }

    fn drop_gone(&self, _docs: &mut DocumentState, _is_gone: PathTest<'_>) {}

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

impl FileReader for BlockDiagramKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::BlockDiagram
    }

    fn is_stored_whole(&self) -> bool {
        true
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        let read = signex_types::block_diagram::parse_block_diagram(text_of(bytes)?)
            .map_err(ReadRefusal::malformed)?;
        Ok(RestoreJobDocument::BlockDiagram(Box::new(read)))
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
}
