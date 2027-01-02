//! A schematic sheet: held by its engine, which outlives a tab closed dirty.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::{Engine, StepMark, StepProvenance, UndoGroupId};
use signex_i18n::ids;
use signex_types::format::{SNXSCH_VERSION, SnxSchematic};
use signex_types::format_version::FormatVersion;
use signex_types::schematic::SchematicSheet;

use super::file_reader::{FileReader, LandedRead, ReadRefusal, ReadTarget, text_of};
use super::steps::{nothing_to_step, refuse_no_step};
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, GroupMove, GroupSteps, HeldState,
    InstallLoaded, InstalledCopy, KeptRevisions, LibraryDrafts, MemberPlace, NewPath,
    OpenDocumentKind, OpenFile, PathTest, ReadOnly, RecoveryCopies, SaveAs, SaveLanded, SavedMarks,
    SettleFor, SettleScope, SpellingTwins, StepHistory, SteppedMembers, TrackedStates, WaitingSave,
};
use crate::app::command::{
    CommandOutcome, Ran, TakenBack, refused, sheet_step_refusal, take_back_on_sheet,
};
use crate::app::core::undo_groups::UndoGroupSheets;
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::dock::project_navigation::open_sheet_row;
use crate::app::handlers::document_files::{
    apply_sheet_saved_as, begin_schematic_save_checked, begin_sheet_path_save, drop_unread_sheet,
    install_loaded_sheet, install_sheet, open_schematic_file, overwrite_sheet_at,
    save_sheet_and_project,
};
use crate::app::handlers::menu::save_as_dialog;
use crate::app::path_ops::PathOpId;
use crate::app::project_git::drop_parked_sheet;
use crate::app::restore_job::{EditStamp, RestoreJobDocument, RestoreKind};
use crate::app::sheet_repairs::take_and_log;
use crate::app::state::{DocumentState, QuitWaitUnsaved};
use crate::app::undo_groups::step_group_sheets;
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct SheetKind;

impl SpellingTwins for SheetKind {
    fn revision(&self, docs: &DocumentState, path: &Path) -> Option<u64> {
        docs.engines.get(path).map(|engine| engine.revision())
    }

    fn text(&self, docs: &DocumentState, path: &Path) -> Option<String> {
        let sheet = docs.engines.get(path)?.document().clone();
        SnxSchematic::new(sheet).write_string().ok()
    }
}

pub(super) static SHEET_SAVE_AS: SaveAs = SaveAs {
    noun: "schematic",
    extension: "snxsch",
    dialog_title: ids::FILE_DIALOG_SAVE_SCHEMATIC_AS,
    dialog_filter: ids::FILE_FILTER_SCHEMATIC,
    key: DocumentKey::Schematic,
    sets_active_path: true,
    begin: begin_schematic_save_checked,
    landed: apply_sheet_saved_as,
};

fn ask_sheet_save_as(app: &Signex, _tab: &TabKind, path: &Path) -> Task<Message> {
    save_as_dialog(app, path.to_path_buf())
}

impl TrackedStates for SheetKind {
    fn states<'a>(
        &self,
        docs: &'a DocumentState,
    ) -> Box<dyn Iterator<Item = (&'a PathBuf, HeldState)> + 'a> {
        Box::new(
            (docs.engines.iter()).map(|(path, held)| (path, (held.instance_id(), held.revision()))),
        )
    }

    fn state(&self, docs: &DocumentState, path: &Path) -> Option<HeldState> {
        docs.engines
            .get(path)
            .map(|held| (held.instance_id(), held.revision()))
    }
}

impl OpenDocumentKind for SheetKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Schematic(_)))
    }

    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        docs.engines.get(path)?;
        let key = DocumentKey::Schematic(path.to_path_buf());
        let read_only = docs.sheet_read_only_at(path).map(ReadOnly::of_sheet);
        let save_refused = docs.sheet_save_refusal(path);
        Some(DocumentStatus::of_held(
            docs,
            &key,
            path,
            read_only,
            save_refused,
        ))
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Schematic)
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &["snxsch"]
    }

    fn noun(&self) -> &'static str {
        "schematic"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SNXSCH_VERSION)
    }

    fn reloads(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    fn probes_folder(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    fn follows_disk(&self) -> bool {
        true
    }

    fn held_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn leased_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.engines.keys().cloned().collect()
    }

    /// A clean sheet without a tab is dropped: the next open reads its file.
    fn reread_after_switch(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        drop_parked_sheet(app, path).then(Task::none)
    }

    fn grants_loose_folder(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    fn history_file<'a>(&self, tab: &'a TabKind, path: &'a Path) -> Option<&'a Path> {
        self.shows(tab).then_some(path)
    }

    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        self.shows(tab).then_some(RestoreKind::Schematic)
    }

    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        Some(&SheetKind)
    }

    /// The person's own close takes this sheet's typed drafts, so it parks
    /// dirty like any other edit; another sheet's stay pending. A save takes
    /// nothing: Ctrl+S lands the active sheet's drafts itself, and a client's
    /// save writes the sheet as it is (#2172).
    fn settle(&self, app: &mut Signex, path: &Path, why: SettleFor) -> Result<(), String> {
        if let SettleFor::Close {
            keep_session: false,
        } = why
        {
            app.commit_title_block_drafts_where(|sheet| sheet == path);
        }
        Ok(())
    }

    fn settle_drafts(&self, app: &mut Signex, scope: SettleScope) {
        match scope {
            SettleScope::All => app.commit_pending_title_block_drafts(),
            SettleScope::Project(id) => app.commit_drafts_of_project(id),
        }
    }

    fn settle_mode(&self, _app: &mut Signex, _scope: SettleScope) -> bool {
        true
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_schematic_save_asked(path.to_path_buf(), asked_by)
            .map(Some)
    }

    fn begin_path_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_sheet_path_save(app, path, asked_by)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, None, asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        Some(begin_waiting_save)
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        Some(DocumentState::sheet_save_landed)
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        Some(&SHEET_SAVE_AS)
    }

    fn ask_save_as(&self) -> Option<AskSaveAs> {
        Some(ask_sheet_save_as)
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        super::claims(self, path).then(|| overwrite_sheet_at(app, path))
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&SheetKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_schematic_file)
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        Some(open_sheet_row)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        Some(install_loaded_sheet)
    }

    /// Only with unsaved edits: a clean one is read from its file.
    fn show_parked(&self, app: &mut Signex, path: &Path, title: &str, front: bool) -> bool {
        let docs = &app.document_state;
        if !(docs.engines.contains_key(path) && docs.is_document_dirty(path)) {
            return false;
        }
        let (path, title) = (path.to_path_buf(), title.to_string());
        if front {
            app.attach_parked_schematic_tab(path, title);
        } else {
            app.attach_parked_schematic_tab_behind(path, title);
        }
        true
    }

    fn superseded_title<'a>(&self, read: &'a LoadedDocument) -> Option<&'a str> {
        match read {
            LoadedDocument::Schematic { title, .. } => Some(title),
            _ => None,
        }
    }

    fn group_steps(&self) -> Option<&'static dyn GroupSteps> {
        Some(&SheetKind)
    }

    fn agent_steps(&self, app: &Signex, path: &Path) -> Option<&'static dyn AgentSteps> {
        (app.document_state.engines.get(path)).map(|_| &SheetKind as &dyn AgentSteps)
    }

    fn kept_revisions(&self) -> Option<&'static dyn KeptRevisions> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.engines.keys().cloned().collect()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        Some(&SheetKind)
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        Some(&SheetKind)
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        Some(&SheetKind)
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

    fn close_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _park_dirty: bool,
        _keep_session: bool,
    ) -> Option<Task<Message>> {
        None
    }

    /// Nothing: the shared close parks or drops the engine, by the dirty mark.
    fn release_closing_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _tab: &TabKind,
        _park_dirty: bool,
    ) {
    }

    fn release_closed(&self, docs: &mut DocumentState, path: &Path) {
        docs.release_closed_sheet(path);
    }

    /// A parked draft keeps its baseline (#1865).
    fn keeps_disk_records(&self, docs: &DocumentState, path: &Path) -> bool {
        docs.engines.contains_key(path)
    }

    /// What was typed while the prompt was up goes with the edits.
    fn discard(&self, app: &mut Signex, _path: &Path) -> Task<Message> {
        app.drop_drafts_of_closed_sheets();
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&SheetKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        // Pending drafts belong to the sheet, not to the name it had.
        app.document_view.drafts.rekey(old, new);
        app.rekey_zone_drafts(old, new);
        app.rekey_note_drafts(old, new);
        // The channel the sheet shows goes with it (#2737).
        app.document_state.rekey_channel_view(old, new);
        app.rekey_timing_drafts(old, new);
        // So do a power rail rename waiting on its reads and a drawing value
        // still being typed: left at the old path, the rename would be refused
        // and the typed value would not be committed on the sheet (#3320).
        app.document_state.rekey_rail_renames(old, new);
        if let Some(live) = app.document_view.live_drawing_edit.as_mut()
            && live.path == old
        {
            live.path = new.to_path_buf();
        }
        // Before the engine moves: dropping it at the old path drops its preview.
        app.document_state.rekey_preview(old, new);
        if let Some(mut engine) = app.document_state.remove_engine(old) {
            // `Engine::save` writes to its own path; leaving the old one
            // would write the renamed sheet back under its old filename.
            engine.set_path(Some(new.to_path_buf()));
            app.document_state.insert_engine(new.to_path_buf(), engine);
        }
    }

    fn keyed_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.engines.keys().cloned().collect()
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.engines.keys().cloned().collect()
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        docs.engines.retain(|path, _| !is_gone(path));
        docs.forget_previews_where(is_gone);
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

    fn sweep_with_project(&self, docs: &mut DocumentState, closes: PathTest<'_>) {
        let sweep: Vec<PathBuf> = (docs.engines.keys())
            .filter(|path| closes(path))
            .cloned()
            .collect();
        for path in sweep {
            docs.remove_engine(&path);
            docs.document_saves.forget_disk_records(&path);
        }
    }
}

impl SavedMarks for SheetKind {
    fn is_at_save_point(&self, docs: &DocumentState, path: &Path) -> Option<bool> {
        (docs.engines.get(path)).map(|engine| engine.is_at_save_point())
    }

    fn mark_saved(&self, docs: &mut DocumentState, path: &Path) {
        if let Some(engine) = docs.engines.get_mut(path) {
            engine.mark_saved();
        }
    }

    fn clear_marks(&self, _docs: &mut DocumentState, _path: &Path) {}
}

impl FileReader for SheetKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::Schematic
    }

    fn is_stored_whole(&self) -> bool {
        true
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        parse_sheet(bytes).map(RestoreJobDocument::Schematic)
    }

    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument> {
        match document {
            RestoreJobDocument::Schematic(sheet) => Ok(install_sheet(app, *sheet, at)),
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
        drop_unread_sheet(app, tab, path, card);
        Task::none()
    }

    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp> {
        (docs.engines.contains_key(path)).then(|| docs.sheet_stamp(path))
    }
}

impl StepHistory for SheetKind {
    /// One timeline, whose steps are edits, net colours and net-class picks.
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Schematic(path) = key else {
            return None;
        };
        Some((
            app.sheet_has_step(path, true),
            app.sheet_has_step(path, false),
        ))
    }

    /// Through the active sheet: a window that shows one is made the active
    /// one first (`run_in_window`).
    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Schematic(_) = key else {
            return None;
        };
        Some(if undo {
            app.undo_active_sheet()
        } else {
            app.redo_active_sheet()
        })
    }

    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        _name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let DocumentKey::Schematic(path) = key else {
            return None;
        };
        if let Some(refusal) = refuse_no_step(self.availability(app, key)?, undo) {
            return Some(refusal);
        }
        // What the person draws, types into or has armed on the sheet, in any
        // window, is anchored to what is there; stepping the sheet under it
        // would leave it on an undone segment (#1831). It is not the caller's
        // to cancel; `revert` waits on the same check (#2548).
        if let Some(busy) = app.person_busy_on(path) {
            return Some(refused(busy));
        }
        Some(match app.step_sheet_on(path, undo) {
            Ok(true) => (CommandOutcome::Ran, Task::none()),
            Ok(false) => nothing_to_step(undo),
            Err(reason) => refused(reason),
        })
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for engine in docs.engines.values_mut() {
            engine.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, docs: &mut DocumentState) {
        for engine in docs.engines.values_mut() {
            engine.end_field_edit_run();
        }
    }

    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::Schematic(path) = key else {
            return false;
        };
        (app.document_state.engines.get(path)).is_some_and(Engine::can_redo)
    }
}

impl GroupSteps for SheetKind {
    fn turn(&self) -> u8 {
        0
    }

    fn members<'a>(&self, recorded: &'a UndoGroupSheets) -> &'a [PathBuf] {
        &recorded.live
    }

    fn members_mut<'a>(&self, recorded: &'a mut UndoGroupSheets) -> &'a mut Vec<PathBuf> {
        &mut recorded.live
    }

    fn group_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        group: UndoGroupId,
    ) -> Vec<PathBuf> {
        (docs.engines.iter_mut())
            .filter_map(|(path, engine)| {
                (engine.group_steps_after(mark, group) > 0).then(|| path.clone())
            })
            .collect()
    }

    fn holders(&self, docs: &DocumentState, group: UndoGroupId) -> Vec<PathBuf> {
        (docs.engines.iter())
            .filter(|(_, engine)| engine.has_undo_group(group))
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn history_holds(&self, docs: &DocumentState, group: UndoGroupId) -> bool {
        (docs.engines.values()).any(|engine| engine.holds_group(group))
    }

    fn steps_alone(&self) -> bool {
        true
    }

    fn place(&self, docs: &DocumentState, path: &Path, step: GroupMove, owed: bool) -> MemberPlace {
        docs.sheet_place(path, step, owed)
    }

    fn step(&self, app: &mut Signex, members: &[PathBuf], step: GroupMove) -> SteppedMembers {
        step_group_sheets(app, members, step)
    }
}

impl AgentSteps for SheetKind {
    fn refusal(&self, app: &Signex, path: &Path, group: UndoGroupId) -> Option<String> {
        sheet_step_refusal(app, path, group)
    }

    fn is_older(&self, app: &Signex, path: &Path, group: UndoGroupId) -> bool {
        (app.document_state.engines.get(path)).is_some_and(|engine| {
            engine.next_undo_group() != Some(group) && engine.has_undo_group(group)
        })
    }

    /// A step nothing later depends on (#3895), chosen edits of one (#4132)
    /// and several together (#3918).
    fn takes_back_as_new_step(&self) -> bool {
        true
    }

    fn noun(&self) -> &'static str {
        "sheet"
    }

    fn take_back(
        &self,
        app: &mut Signex,
        path: &Path,
        group: UndoGroupId,
    ) -> (Option<TakenBack>, Option<String>) {
        take_back_on_sheet(app, path, group)
    }
}

impl RecoveryCopies for SheetKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.engines.keys().cloned().collect()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.engines.keys())
            .filter(|path| self.holds_edits(app, path))
            .cloned()
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.engines.contains_key(path) && app.document_state.is_document_dirty(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.autosave_snapshot_task(path)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_sheet(bytes).map(RestoredDocument::Schematic)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Schematic(_)) && docs.engines.contains_key(path)
    }

    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::Schematic(sheet) = copy
            && let Some(live) = docs.engines.get(path)
        {
            sheet.uuid = live.document().uuid;
        }
    }

    fn install_copy(
        &self,
        _app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Schematic(mut sheet) => {
                take_and_log(path, &mut sheet);
                Ok(InstalledCopy::SheetInView(sheet))
            }
            other => Err(other),
        }
    }
}

/// Also the save of a name no kind claims.
pub(super) fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    let target = path.to_path_buf();
    match queued_before {
        // Closed, and saved by the write it waited for: nothing to write.
        Some(_) if !app.document_state.engines.contains_key(path) => Ok(Task::none()),
        Some(before) => app.begin_schematic_save_queued(target, asked_by, before),
        None => app.begin_schematic_save_asked(target, asked_by),
    }
}

/// The sheet in `bytes`, a file's or a recovery copy's.
fn parse_sheet(bytes: &[u8]) -> Result<Box<SchematicSheet>, ReadRefusal> {
    let parsed = signex_types::format::SnxSchematic::parse(text_of(bytes)?)
        .map_err(ReadRefusal::malformed)?;
    Ok(Box::new(parsed.sheet))
}
