//! A PCB: held by its tab's board engine, or parked once a dirty tab closed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::pcb::BoardEngine;
use signex_engine::{StepMark, StepProvenance, UndoGroupId};
use signex_i18n::ids;
use signex_types::format::SNXPCB_VERSION;
use signex_types::format_version::FormatVersion;
use signex_types::pcb::PcbBoard;

use super::file_reader::{FileReader, LandedRead, ReadRefusal, ReadTarget, text_of};
use super::steps::{nothing_to_step, refuse_no_step};
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, GroupMove, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, MemberPlace, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadOnly, RecoveryCopies, SaveAs, SaveLanded, SavedMarks, SettleFor, SettleScope,
    SpellingTwins, StepHistory, SteppedMembers, TrackedStates, WaitingSave, not_saved_by_path,
};
use crate::app::command::{
    CommandOutcome, Ran, TakenBack, board_step_refusal, refused, take_back_on_board,
};
use crate::app::core::undo_groups::{BOARDS_TURN, UndoGroupSheets};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::dock::project_navigation::open_board_row;
use crate::app::handlers::document_files::{
    apply_board_saved_as, begin_board_save_as, drop_unread_board, install_board,
    install_loaded_board, open_pcb_file, overwrite_board_at, save_sheet_and_project,
};
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::{EditStamp, RestoreJobDocument, RestoreKind};
use crate::app::sheet_repairs::take_and_log_board;
use crate::app::state::sheet_stamp::stamp_of;
use crate::app::state::{DocumentState, QuitWaitUnsaved};
use crate::app::undo_groups::step_group_boards;
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct BoardKind;

/// Reached only from the card of a save its folder refused (#4025).
static BOARD_SAVE_AS: SaveAs = SaveAs {
    noun: "PCB",
    extension: "snxpcb",
    dialog_title: ids::FILE_DIALOG_SAVE_PCB_AS,
    dialog_filter: ids::FILE_FILTER_PCB,
    key: DocumentKey::Pcb,
    sets_active_path: false,
    begin: begin_board_save_as,
    landed: apply_board_saved_as,
};

impl OpenDocumentKind for BoardKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Pcb(_)))
    }

    /// A tab whose board a failed History restore dropped has no board to
    /// read, and is not read-only.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        if !docs.holds_pcb(path) {
            return None;
        }
        let key = DocumentKey::Pcb(path.to_path_buf());
        let board = docs.pcb_board(path);
        let token = board.and_then(|board| board.unknown.newer_minor_source.clone());
        let read_only = token.map(ReadOnly::NewerFormat);
        let save_refused = docs.board_save_refusal(path);
        Some(DocumentStatus::of_held(
            docs,
            &key,
            path,
            read_only,
            save_refused,
        ))
    }

    /// The Layer Stack, Polygon Manager and Length Matching tabs are pages
    /// of their board.
    fn shows(&self, tab: &TabKind) -> bool {
        matches!(
            tab,
            TabKind::Pcb | TabKind::LayerStack | TabKind::PolygonManager | TabKind::LengthMatching
        )
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &["snxpcb"]
    }

    fn noun(&self) -> &'static str {
        "PCB"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SNXPCB_VERSION)
    }

    /// The board's own tab; a page follows its board.
    fn reloads(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Pcb)
    }

    fn probes_folder(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Pcb)
    }

    fn follows_disk(&self) -> bool {
        true
    }

    fn held_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn leased_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.held_pcb_paths()
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    /// The board's own tab; a page grants nothing by itself.
    fn grants_loose_folder(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Pcb)
    }

    /// None for a page: its board's tab offers the board's history.
    fn history_file<'a>(&self, tab: &'a TabKind, path: &'a Path) -> Option<&'a Path> {
        matches!(tab, TabKind::Pcb).then_some(path)
    }

    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        matches!(tab, TabKind::Pcb).then_some(RestoreKind::Pcb)
    }

    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        Some(&BoardKind)
    }

    /// A board in sketch mode takes its sketch; a refused bake holds the
    /// save, or keeps the tab open (#2234).
    fn settle(&self, app: &mut Signex, path: &Path, _why: SettleFor) -> Result<(), String> {
        if app.settle_board_sketch_of(Some(path)) {
            Ok(())
        } else {
            Err(app.board_sketch_held_reason(path))
        }
    }

    fn settle_drafts(&self, _app: &mut Signex, _scope: SettleScope) {}

    /// Its sketch; a refused bake keeps the sketch and holds (#2234).
    fn settle_mode(&self, app: &mut Signex, scope: SettleScope) -> bool {
        let Some(board) = app.board_sketch_owed() else {
            return true;
        };
        !scope.covers(&app.document_state, &board) || app.settle_board_sketch_of(Some(&board))
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_pcb_save_asked(path.to_path_buf(), asked_by)
    }

    /// Refused: a board is saved from its tab or by Save All.
    fn begin_path_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, Some(path.to_path_buf()), asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        Some(begin_waiting_save)
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        Some(DocumentState::board_save_landed)
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        Some(&BOARD_SAVE_AS)
    }

    /// None: File ▸ Save As has nothing for a board.
    fn ask_save_as(&self) -> Option<AskSaveAs> {
        None
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        super::claims(self, path).then(|| overwrite_board_at(app, path))
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&BoardKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_pcb_file)
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        Some(open_board_row)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        Some(install_loaded_board)
    }

    fn show_parked(&self, app: &mut Signex, path: &Path, title: &str, front: bool) -> bool {
        let (path, title) = (path.to_path_buf(), title.to_string());
        if front {
            app.attach_parked_pcb_tab(path, title)
        } else {
            app.attach_parked_pcb_tab_behind(path, title)
        }
    }

    fn superseded_title<'a>(&self, read: &'a LoadedDocument) -> Option<&'a str> {
        match read {
            LoadedDocument::Pcb { title, .. } => Some(title),
            _ => None,
        }
    }

    fn group_steps(&self) -> Option<&'static dyn GroupSteps> {
        Some(&BoardKind)
    }

    fn agent_steps(&self, app: &Signex, path: &Path) -> Option<&'static dyn AgentSteps> {
        (app.document_state.board_engine(path)).map(|_| &BoardKind as &dyn AgentSteps)
    }

    fn kept_revisions(&self) -> Option<&'static dyn KeptRevisions> {
        None
    }

    /// Not guarded: two spellings of one board are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        Some(&BoardKind)
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        None
    }

    /// A sketch with changes its board has not taken yet is that board's
    /// unsaved work too (#2234).
    fn unsaved_elsewhere(&self, app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments {
            files: app.board_sketch_owed().into_iter().collect(),
            rows: Vec::new(),
        }
    }

    /// The sketch a board has not taken yet.
    fn mark_unsaved(&self, app: &Signex, _unsaved: &UnsavedDocuments, mark: &mut QuitWaitUnsaved) {
        mark.owed_sketch = (app.interaction_state.board_sketch.as_ref())
            .filter(|session| session.has_changes())
            .map(|session| session.working_sketch());
    }

    /// A page closes by itself and leaves its board as it is.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        app.close_document_page_tab(idx, TabKind::is_board_page, keep_session)
    }

    /// The board's pages go with its own tab.
    fn release_closing_tab(&self, app: &mut Signex, idx: usize, tab: &TabKind, park_dirty: bool) {
        if !matches!(tab, TabKind::Pcb) {
            return;
        }
        let Some(board) = (app.document_state.tabs.get(idx)).map(|tab| tab.path.clone()) else {
            return;
        };
        app.drop_board_pages_of(&board);
        app.park_or_drop_closing_pcb(idx, park_dirty);
    }

    /// Nothing by path: its tab parked or dropped it.
    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, docs: &DocumentState, path: &Path) -> bool {
        docs.holds_pcb(path)
    }

    /// Nothing: a parked board went with its dirty mark, and an open one
    /// stays until its project closes its tab.
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&BoardKind)
    }

    /// A board already held at `new`: moving this one there would part it
    /// from its tab or lose one of the two, so nothing moves and the board
    /// stays whole at its old path (#2971).
    fn rekey_refusal(&self, docs: &DocumentState, old: &Path, new: &Path) -> Option<&'static str> {
        (docs.pcb_path_clash(old, new)).then_some("a board is already open there")
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_open_pcb_board(old, new);
        app.document_state.rekey_parked_pcb_board(old, new);
        // After the engine moved: it takes the fresh revision too (#4485).
        let moved = app.document_state.rekey_pcb_revision(old, new);
        app.rekey_board_sketch(old, new);
        app.rekey_board_3d(old, new);
        app.rekey_only_unrouted(old, new);
        (app.interaction_state.pcb_ratsnest).rekey_gaps_now(old, new);
        // A DRC check an answer waits for follows its board (#4114).
        app.rekey_copper_checks(old, new, moved);
    }

    /// Open and parked boards, their save revisions, and the two modes.
    fn keyed_paths(&self, app: &Signex) -> Vec<PathBuf> {
        let docs = &app.document_state;
        let modes = &app.interaction_state;
        let sketch = modes.board_sketch.as_ref().map(|s| &s.board_path);
        let scene = modes.board_3d.as_ref().map(|s| &s.board_path);
        (docs.boards.keys())
            .chain(docs.parked_pcb_boards.keys())
            .chain(docs.pcb_revisions.keys())
            .chain(sketch)
            .chain(scene)
            .cloned()
            .collect()
    }

    /// Every board that was ever opened: its revision outlives its tab.
    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.pcb_revisions.keys().cloned().collect()
    }

    /// Nothing: a parked board goes with its dirty mark.
    fn drop_gone(&self, _docs: &mut DocumentState, _is_gone: PathTest<'_>) {}

    /// Moved before its board, the tab would read as another board already at
    /// the new path, and the board would stay behind.
    fn rekey_moves_tab(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Pcb)
    }

    fn stays_behind(
        &self,
        docs: &DocumentState,
        new_path: NewPath<'_>,
    ) -> Vec<(PathBuf, &'static str)> {
        (docs.boards.keys())
            .filter(|from| new_path(from).is_some_and(|to| docs.pcb_path_clash(from, &to)))
            .map(|from| (from.clone(), "a board is already open at its new path"))
            .collect()
    }

    fn sweep_with_project(&self, _docs: &mut DocumentState, _closes: PathTest<'_>) {}
}

impl SavedMarks for BoardKind {
    fn is_at_save_point(&self, docs: &DocumentState, path: &Path) -> Option<bool> {
        (docs.board_engine(path)).map(|engine| engine.is_at_save_point())
    }

    fn mark_saved(&self, docs: &mut DocumentState, path: &Path) {
        docs.mark_board_saved(path);
    }

    /// A board without its tab is kept for its unsaved edits alone.
    fn clear_marks(&self, docs: &mut DocumentState, path: &Path) {
        docs.parked_pcb_boards.remove(path);
    }
}

impl FileReader for BoardKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::Pcb
    }

    fn is_stored_whole(&self) -> bool {
        true
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        parse_board(bytes).map(RestoreJobDocument::Pcb)
    }

    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument> {
        match document {
            RestoreJobDocument::Pcb(board) => Ok(install_board(app, *board, at)),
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
        drop_unread_board(app, tab, path, card);
        Task::none()
    }

    /// The board of its tab: a read has nowhere to put a parked one's. Its
    /// steps are left out, the whole board is compared.
    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp> {
        if !docs.has_pcb_tab(path) {
            return None;
        }
        Some(stamp_of(docs.board_engine(path)?.board(), 0))
    }
}

impl StepHistory for BoardKind {
    /// In sketch mode Undo steps the sketch, not the board (#2234).
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Pcb(path) = key else {
            return None;
        };
        let sketch = app.board_sketch_history(path);
        Some(sketch.unwrap_or_else(|| app.document_state.board_history_available(path)))
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Pcb(path) = key else {
            return None;
        };
        let sketch = app.step_board_sketch_history(path, undo);
        Some(sketch.unwrap_or_else(|| app.step_board_history(path, undo)))
    }

    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let DocumentKey::Pcb(path) = key else {
            return None;
        };
        if !app.document_state.has_pcb_tab(path) {
            return Some(refused(format!(
                "{name} is closed with unsaved edits kept for saving; reopen it to undo"
            )));
        }
        if let Some(refusal) = refuse_no_step(self.availability(app, key)?, undo) {
            return Some(refusal);
        }
        Some(if app.step_board_history(path, undo) {
            (CommandOutcome::Ran, Task::none())
        } else {
            nothing_to_step(undo)
        })
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for engine in docs.board_engines_mut() {
            engine.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, _docs: &mut DocumentState) {}

    /// Of a parked board too, though its window offers no step.
    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::Pcb(path) = key else {
            return false;
        };
        (app.document_state.board_engine(path)).is_some_and(BoardEngine::can_redo)
    }
}

impl GroupSteps for BoardKind {
    fn turn(&self) -> u8 {
        BOARDS_TURN
    }

    fn members<'a>(&self, recorded: &'a UndoGroupSheets) -> &'a [PathBuf] {
        recorded.others.at(self.turn())
    }

    fn members_mut<'a>(&self, recorded: &'a mut UndoGroupSheets) -> &'a mut Vec<PathBuf> {
        recorded.others.at_mut(self.turn())
    }

    fn group_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        group: UndoGroupId,
    ) -> Vec<PathBuf> {
        (docs.boards.iter_mut())
            .filter_map(|(path, board)| {
                (board.group_steps_after(mark, group) > 0).then(|| path.clone())
            })
            .collect()
    }

    fn holders(&self, docs: &DocumentState, group: UndoGroupId) -> Vec<PathBuf> {
        (docs.boards.iter())
            .filter(|(_, board)| board.has_undo_group(group))
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn history_holds(&self, docs: &DocumentState, group: UndoGroupId) -> bool {
        (docs.boards.values())
            .chain(docs.parked_pcb_boards.values())
            .any(|board| board.holds_group(group))
    }

    fn steps_alone(&self) -> bool {
        false
    }

    fn place(&self, docs: &DocumentState, path: &Path, step: GroupMove, owed: bool) -> MemberPlace {
        docs.board_place(path, step, owed)
    }

    fn step(&self, app: &mut Signex, members: &[PathBuf], step: GroupMove) -> SteppedMembers {
        step_group_boards(app, members, step)
    }
}

/// Boards are documents of a client's step too (#4075).
impl AgentSteps for BoardKind {
    fn refusal(&self, app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
        board_step_refusal(app, path, group)
    }

    fn is_older(&self, app: &Signex, path: &Path, group: UndoGroupId) -> bool {
        (app.document_state.board_engine(path)).is_some_and(|board| {
            board.next_undo_group() != Some(group) && board.has_undo_group(group)
        })
    }

    fn takes_back_as_new_step(&self) -> bool {
        false
    }

    fn noun(&self) -> &'static str {
        "board"
    }

    fn take_back(
        &self,
        app: &mut Signex,
        path: &Path,
        group: UndoGroupId,
    ) -> (Option<TakenBack>, Option<String>) {
        take_back_on_board(app, path, group)
    }
}

impl RecoveryCopies for BoardKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.open_pcb_paths()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.unsaved_board_paths()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.is_board_unsaved(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.autosave_pcb_snapshot_task(path)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_board(bytes).map(RestoredDocument::Pcb)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Pcb(_)) && docs.holds_pcb(path)
    }

    fn waits_for_its_save(&self, docs: &DocumentState, path: &Path) -> bool {
        docs.holds_pcb(path)
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::Pcb(board) = copy
            && let Some(live) = docs.pcb_board(path)
        {
            board.uuid = live.uuid;
        }
    }

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Pcb(mut board) => {
                take_and_log_board(path, &mut board);
                app.restore_pcb_copy(path, *board);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}

fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    let target = path.to_path_buf();
    let begun = match queued_before {
        // Closed, and saved by the write it waited for.
        Some(_) if !app.document_state.holds_pcb(path) => None,
        Some(before) => app.begin_pcb_save_queued(target, asked_by, before)?,
        None => app.begin_pcb_save_asked(target, asked_by)?,
    };
    // Nothing to write any more: the board is saved.
    Ok(begun.unwrap_or_else(Task::none))
}

/// The board in `bytes`, a file's or a recovery copy's.
fn parse_board(bytes: &[u8]) -> Result<Box<PcbBoard>, ReadRefusal> {
    let parsed =
        signex_types::format::SnxPcb::parse(text_of(bytes)?).map_err(ReadRefusal::malformed)?;
    Ok(Box::new(parsed.board))
}
