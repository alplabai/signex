//! The two library drafts, a symbol and a footprint: held by their editors,
//! which outlive a tab closed dirty.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::{StepMark, StepProvenance};
use signex_library::{FOOTPRINT_FILE_VERSION, FootprintFile, SYMBOL_FILE_VERSION, SymbolFile};
use signex_types::format_version::FormatVersion;

use super::file_reader::{FileReader, LandedRead, ReadRefusal, ReadTarget, text_of};
use super::steps::{nothing_to_step, refuse_no_step};
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, GroupSteps, HeldState, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NewPath, OpenDocumentKind, OpenFile, PathTest,
    ReadOnly, RecoveryCopies, SaveAs, SaveLanded, SavedMarks, SettleFor, SettleScope,
    SpellingTwins, StepHistory, TrackedStates, WaitingSave, not_stepped_by_command,
};
use crate::app::command::{CommandOutcome, Ran};
use crate::app::dispatch::library::SaveCause;
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::dock::project_navigation::open_primitive_row;
use crate::app::handlers::document_files::{
    drop_unread_primitive, install_footprint, install_loaded_footprint, install_loaded_symbol,
    install_symbol, open_primitive_file, overwrite_primitive_at, refuse_tab_save,
    spawn_save_as_for_primitive,
};
use crate::app::restore_job::{EditStamp, RestoreJobDocument, RestoreKind};
use crate::app::state::sheet_stamp::stamp_of;
use crate::app::state::{DocumentState, QuitWaitUnsaved, StepLease};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct SymbolKind;

impl LibraryDrafts for SymbolKind {
    fn held(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.symbol_editors.keys().cloned().collect()
    }

    fn has_edits(&self, docs: &DocumentState, path: &Path) -> bool {
        (docs.symbol_editors.get(path)).is_some_and(|editor| editor.is_dirty())
    }

    fn mark_edited(&self, docs: &mut DocumentState, path: &Path) -> bool {
        let editor = docs.symbol_editors.get_mut(path);
        editor.map(|editor| editor.mark_dirty()).is_some()
    }
}

pub(super) struct FootprintKind;

impl LibraryDrafts for FootprintKind {
    fn held(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.footprint_editors.keys().cloned().collect()
    }

    fn has_edits(&self, docs: &DocumentState, path: &Path) -> bool {
        (docs.footprint_editors.get(path)).is_some_and(|editor| editor.is_dirty())
    }

    fn mark_edited(&self, docs: &mut DocumentState, path: &Path) -> bool {
        let editor = docs.footprint_editors.get_mut(path);
        editor.map(|editor| editor.mark_dirty()).is_some()
    }
}

/// A new draft starts at a revision no draft had, so it needs no instance.
impl TrackedStates for SymbolKind {
    fn states<'a>(
        &self,
        docs: &'a DocumentState,
    ) -> Box<dyn Iterator<Item = (&'a PathBuf, HeldState)> + 'a> {
        Box::new(
            (docs.symbol_editors.iter()).map(|(path, held)| (path, (0, held.draft.revision()))),
        )
    }

    fn state(&self, docs: &DocumentState, path: &Path) -> Option<HeldState> {
        docs.symbol_editors
            .get(path)
            .map(|held| (0, held.draft.revision()))
    }
}

impl OpenDocumentKind for SymbolKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Symbol(_)))
    }

    /// Read-only while its file was repaired as it was read and not saved.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        let is_repaired = docs.symbol_editors.get(path)?.draft.is_read_only();
        let read_only = is_repaired.then_some(ReadOnly::Repaired);
        let save_refused = docs.symbol_save_refusal(path);
        let key = DocumentKey::Symbol(path.to_path_buf());
        Some(DocumentStatus::of_held(
            docs,
            &key,
            path,
            read_only,
            save_refused,
        ))
    }

    /// The Pin table tab is a page of its symbol.
    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::SymbolEditor(_) | TabKind::PinTable)
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &["snxsym"]
    }

    fn noun(&self) -> &'static str {
        "symbol"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SYMBOL_FILE_VERSION)
    }

    /// The symbol's own tab; its Pin table follows it.
    fn reloads(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::SymbolEditor(_))
    }

    fn probes_folder(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::SymbolEditor(_))
    }

    fn follows_disk(&self) -> bool {
        false
    }

    fn held_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.symbol_editors.keys().cloned().collect()
    }

    fn leased_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// None for the Pin table: its symbol's tab offers the history.
    fn history_file<'a>(&self, tab: &'a TabKind, path: &'a Path) -> Option<&'a Path> {
        matches!(tab, TabKind::SymbolEditor(_)).then_some(path)
    }

    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        matches!(tab, TabKind::SymbolEditor(_)).then_some(RestoreKind::Symbol)
    }

    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        Some(&SymbolKind)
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
        app.save_primitive_tab_for(path, SaveCause::Other, &asked_by)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_draft_tab_save(app, path, tab.as_symbol_editor(), asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        None
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        None
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        None
    }

    fn ask_save_as(&self) -> Option<AskSaveAs> {
        Some(ask_draft_save_as)
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        self.holds(app, path)
            .then(|| overwrite_primitive_at(app, path))
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&SymbolKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_primitive_file)
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        Some(open_primitive_row)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        Some(install_loaded_symbol)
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
        Some(&SymbolKind)
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.symbol_editors.keys().cloned().collect()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        Some(&SymbolKind)
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        Some(&SymbolKind)
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        Some(&SymbolKind)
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

    /// The Pin table closes by itself and leaves its symbol as it is.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        app.close_document_page_tab(idx, TabKind::is_pin_table, keep_session)
    }

    /// The Pin table goes with its symbol's tab.
    fn release_closing_tab(&self, app: &mut Signex, _idx: usize, tab: &TabKind, park_dirty: bool) {
        let Some(symbol) = tab.as_symbol_editor() else {
            return;
        };
        release_editor(app, symbol, park_dirty);
        app.drop_pin_table_tab_of(symbol);
    }

    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.keep_owed_cascade(path);
        app.document_state.symbol_editors.remove(path);
        close_draft_tab(app, path, |tab| matches!(tab, TabKind::SymbolEditor(_)))
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&SymbolKind)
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
        app.document_state.rekey_symbol_editor(old, new);
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::SymbolEditor(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }

    fn keyed_paths(&self, app: &Signex) -> Vec<PathBuf> {
        self.held(&app.document_state)
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        self.held(docs)
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        docs.symbol_editors.retain(|path, _| !is_gone(path));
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

impl FileReader for SymbolKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::Symbol
    }

    fn is_stored_whole(&self) -> bool {
        false
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        let file = parse_symbol_file(bytes)?;
        if file.symbols.is_empty() {
            return Err(ReadRefusal::Empty("symbols"));
        }
        Ok(RestoreJobDocument::Symbol(file))
    }

    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument> {
        match document {
            RestoreJobDocument::Symbol(file) => Ok(install_symbol(app, *file, at)),
            other => Err(other),
        }
    }

    fn drop_unread(
        &self,
        app: &mut Signex,
        _tab: usize,
        path: &Path,
        card: String,
    ) -> Task<Message> {
        drop_unread_primitive(app, path, card);
        Task::none()
    }

    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp> {
        let draft = &docs.symbol_editors.get(path)?.draft;
        Some(stamp_of(&draft.file, draft.history.undo_len()))
    }
}

impl FileReader for FootprintKind {
    fn reads(&self) -> RestoreKind {
        RestoreKind::Footprint
    }

    fn is_stored_whole(&self) -> bool {
        false
    }

    fn read(&self, bytes: &[u8]) -> Result<RestoreJobDocument, ReadRefusal> {
        let file = parse_footprint_file(bytes)?;
        if file.footprints.is_empty() {
            return Err(ReadRefusal::Empty("footprints"));
        }
        Ok(RestoreJobDocument::Footprint(file))
    }

    fn install(
        &self,
        app: &mut Signex,
        document: RestoreJobDocument,
        at: ReadTarget<'_>,
    ) -> Result<LandedRead, RestoreJobDocument> {
        match document {
            RestoreJobDocument::Footprint(file) => Ok(install_footprint(app, *file, at)),
            other => Err(other),
        }
    }

    fn drop_unread(
        &self,
        app: &mut Signex,
        _tab: usize,
        path: &Path,
        card: String,
    ) -> Task<Message> {
        drop_unread_primitive(app, path, card);
        Task::none()
    }

    fn edit_stamp(&self, docs: &DocumentState, path: &Path) -> Option<EditStamp> {
        let draft = &docs.footprint_editors.get(path)?.draft;
        Some(stamp_of(&draft.file, draft.history.undo_len()))
    }
}

impl RecoveryCopies for SymbolKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.symbol_editors.keys().cloned().collect()
    }

    /// Not a draft whose save is in flight: its bytes are being written.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.symbol_editors.iter())
            .filter(|(_, editor)| editor.is_dirty())
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.symbol_editors.contains_key(path)
            && app.document_state.is_primitive_unsaved(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.autosave_primitive_snapshot_task(path)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_symbol_file(bytes).map(RestoredDocument::Symbol)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Symbol(_)) && docs.symbol_editors.contains_key(path)
    }

    fn waits_for_its_save(&self, docs: &DocumentState, path: &Path) -> bool {
        docs.symbol_editors.contains_key(path)
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::Symbol(file) = copy
            && let Some(live) = docs.symbol_editors.get(path)
        {
            file.file_uuid = live.draft.file.file_uuid;
        }
    }

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Symbol(file) => {
                app.restore_symbol_copy(path, *file);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}

/// A new draft starts at a revision no draft had, so it needs no instance.
impl TrackedStates for FootprintKind {
    fn states<'a>(
        &self,
        docs: &'a DocumentState,
    ) -> Box<dyn Iterator<Item = (&'a PathBuf, HeldState)> + 'a> {
        Box::new(
            (docs.footprint_editors.iter()).map(|(path, held)| (path, (0, held.draft.revision()))),
        )
    }

    fn state(&self, docs: &DocumentState, path: &Path) -> Option<HeldState> {
        docs.footprint_editors
            .get(path)
            .map(|held| (0, held.draft.revision()))
    }
}

impl OpenDocumentKind for FootprintKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Footprint(_)))
    }

    /// How a footprint was read never makes it read-only nor refuses its save.
    /// Its library can: the mounts are not in `docs`, so the shell asks for
    /// that (`library_save_refusal`).
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        docs.footprint_editors.get(path)?;
        let key = DocumentKey::Footprint(path.to_path_buf());
        Some(DocumentStatus::of_held(docs, &key, path, None, None))
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::FootprintEditor(_))
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &["snxfpt"]
    }

    fn noun(&self) -> &'static str {
        "footprint"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&FOOTPRINT_FILE_VERSION)
    }

    fn reloads(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    fn probes_folder(&self, tab: &TabKind) -> bool {
        self.shows(tab)
    }

    fn follows_disk(&self) -> bool {
        false
    }

    fn held_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.footprint_editors.keys().cloned().collect()
    }

    fn leased_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    fn history_file<'a>(&self, tab: &'a TabKind, path: &'a Path) -> Option<&'a Path> {
        self.shows(tab).then_some(path)
    }

    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        self.shows(tab).then_some(RestoreKind::Footprint)
    }

    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        Some(&FootprintKind)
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
        app.save_primitive_tab_for(path, SaveCause::Other, &asked_by)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_draft_tab_save(app, path, tab.as_footprint_editor(), asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        None
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        None
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        None
    }

    fn ask_save_as(&self) -> Option<AskSaveAs> {
        Some(ask_draft_save_as)
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        self.holds(app, path)
            .then(|| overwrite_primitive_at(app, path))
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&FootprintKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_primitive_file)
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        Some(open_primitive_row)
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        Some(install_loaded_footprint)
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
        Some(&FootprintKind)
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.footprint_editors.keys().cloned().collect()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        Some(&FootprintKind)
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        Some(&FootprintKind)
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        Some(&FootprintKind)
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

    fn release_closing_tab(&self, app: &mut Signex, _idx: usize, tab: &TabKind, park_dirty: bool) {
        if let Some(footprint) = tab.as_footprint_editor() {
            release_editor(app, footprint, park_dirty);
        }
    }

    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.keep_owed_cascade(path);
        app.document_state.footprint_editors.remove(path);
        close_draft_tab(app, path, |tab| matches!(tab, TabKind::FootprintEditor(_)))
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&FootprintKind)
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
        app.document_state.rekey_footprint_editor(old, new);
        app.rekey_footprint_dxf(old, new);
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::FootprintEditor(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }

    fn keyed_paths(&self, app: &Signex) -> Vec<PathBuf> {
        self.held(&app.document_state)
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        self.held(docs)
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        docs.footprint_editors.retain(|path, _| !is_gone(path));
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

impl DocumentState {
    /// Move the symbol editor at `from` to `to`. Was there one?
    pub(crate) fn rekey_symbol_editor(&mut self, from: &Path, to: &Path) -> bool {
        let Some(mut editor) = self.symbol_editors.remove(from) else {
            return false;
        };
        editor.path = to.to_path_buf();
        self.symbol_editors.insert(to.to_path_buf(), editor);
        true
    }

    /// Move the footprint editor at `from` to `to`. Was there one?
    pub(crate) fn rekey_footprint_editor(&mut self, from: &Path, to: &Path) -> bool {
        let Some(mut editor) = self.footprint_editors.remove(from) else {
            return false;
        };
        editor.path = to.to_path_buf();
        self.footprint_editors.insert(to.to_path_buf(), editor);
        true
    }
}

impl RecoveryCopies for FootprintKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.footprint_editors.keys())
            .cloned()
            .collect()
    }

    /// Not a draft whose save is in flight: its bytes are being written.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.footprint_editors.iter())
            .filter(|(_, editor)| editor.is_dirty())
            .map(|(path, _)| path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.footprint_editors.contains_key(path)
            && app.document_state.is_primitive_unsaved(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.autosave_primitive_snapshot_task(path)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_footprint_file(bytes).map(RestoredDocument::Footprint)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Footprint(_)) && docs.footprint_editors.contains_key(path)
    }

    fn waits_for_its_save(&self, docs: &DocumentState, path: &Path) -> bool {
        docs.footprint_editors.contains_key(path)
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::Footprint(file) = copy
            && let Some(live) = docs.footprint_editors.get(path)
        {
            file.file_uuid = live.draft.file.file_uuid;
        }
    }

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Footprint(file) => {
                app.restore_footprint_copy(path, *file);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}

/// The symbols in `bytes`, a file's or a recovery copy's.
fn parse_symbol_file(bytes: &[u8]) -> Result<Box<SymbolFile>, ReadRefusal> {
    SymbolFile::from_bytes(bytes)
        .map(Box::new)
        .map_err(ReadRefusal::malformed)
}

/// The footprints in `bytes`, a file's or a recovery copy's.
fn parse_footprint_file(bytes: &[u8]) -> Result<Box<FootprintFile>, ReadRefusal> {
    FootprintFile::from_toml_str(text_of(bytes)?)
        .map(Box::new)
        .map_err(ReadRefusal::malformed)
}

impl StepHistory for SymbolKind {
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Symbol(path) = key else {
            return None;
        };
        let editor = app.document_state.symbol_editors.get(path);
        Some(editor.map_or((false, false), |e| {
            (e.draft.history.can_undo(), e.draft.history.can_redo())
        }))
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Symbol(path) = key else {
            return None;
        };
        // A library being deleted refuses it too, in its own words.
        let lease = StepLease::of(app.editor_step_allowed(path, undo));
        let moved = (app.document_state).take_symbol_step(path, undo, lease);
        if moved {
            app.refresh_panel_ctx();
        }
        Some(moved)
    }

    /// #2817: the symbol file's own history, as Undo on its tab steps it;
    /// `edit_symbol_pins` is one step of it.
    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        _name: &str,
        undo: bool,
    ) -> Option<Ran> {
        if let Some(refusal) = refuse_no_step(self.availability(app, key)?, undo) {
            return Some(refusal);
        }
        Some(if self.step(app, key, undo)? {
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
        for editor in docs.symbol_editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, docs: &mut DocumentState) {
        for editor in docs.symbol_editors.values_mut() {
            editor.draft.last_edit_key = None;
        }
    }

    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::Symbol(path) = key else {
            return false;
        };
        (app.document_state.symbol_editors.get(path))
            .is_some_and(|editor| editor.draft.history.can_redo())
    }
}

/// No step either way while the Import DXF card holds the sketch, as on a
/// board (#2818).
impl StepHistory for FootprintKind {
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Footprint(path) = key else {
            return None;
        };
        let card_is_open = app.footprint_dxf_holds(path);
        let steps = app.document_state.footprint_steps(path, card_is_open);
        Some(steps.unwrap_or((false, false)))
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Footprint(path) = key else {
            return None;
        };
        let card_is_open = app.footprint_dxf_holds(path);
        let steps = app.document_state.footprint_steps(path, card_is_open);
        // A step is tried even with none recorded: it settles an owed solve.
        let moved = steps.is_some()
            && app.editor_step_allowed(path, undo)
            && (app.document_state.footprint_editors.get_mut(path))
                .is_some_and(|e| if undo { e.undo() } else { e.redo() });
        if moved {
            app.refresh_panel_ctx();
        }
        Some(moved)
    }

    /// Refused, with or without a step to take.
    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let refusal = refuse_no_step(self.availability(app, key)?, undo);
        Some(refusal.unwrap_or_else(|| not_stepped_by_command(key, name)))
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for editor in docs.footprint_editors.values_mut() {
            editor.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, docs: &mut DocumentState) {
        for editor in docs.footprint_editors.values_mut() {
            editor.clear_edit_coalescing();
        }
    }

    /// Also while the Import DXF card holds the sketch.
    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::Footprint(path) = key else {
            return false;
        };
        (app.document_state.footprint_editors.get(path))
            .is_some_and(|editor| editor.draft.history.can_redo())
    }
}

/// Ctrl+S on the tab at `tab_path`: save the draft at `editor`, or at the
/// tab's own path when the tab is a page of it (the Pin table).
fn begin_draft_tab_save(
    app: &mut Signex,
    tab_path: &Path,
    editor: Option<&PathBuf>,
    asked_by: Subject,
) -> anyhow::Result<Task<Message>> {
    refuse_tab_save(app, tab_path)?;
    let path = editor.map_or(tab_path, PathBuf::as_path).to_path_buf();
    Ok(app.save_primitive_document(path, asked_by))
}

/// The dialog of the draft's own editor tab, or of a Pin table's symbol.
fn ask_draft_save_as(app: &Signex, tab: &TabKind, path: &Path) -> Task<Message> {
    let draft = match tab {
        TabKind::SymbolEditor(path) | TabKind::FootprintEditor(path) => path.clone(),
        _ => path.to_path_buf(),
    };
    let picker = app.ui_state.io.picker.clone();
    spawn_save_as_for_primitive(picker, &app.ui_state.i18n, draft)
}

/// Drop the editor of the closing tab at `path`, unless the user asked to
/// close a dirty one: that draft is parked with its dirty marker, so Save
/// All can still write it. A dropped draft takes its marker with it: a stale
/// mark with no editor behind it would make quit's Save All fail on a file
/// nobody can save.
fn release_editor(app: &mut Signex, path: &Path, park_dirty: bool) {
    if park_dirty && app.document_state.is_document_dirty(path) {
        return;
    }
    app.keep_owed_cascade(path);
    app.document_state.symbol_editors.remove(path);
    let pending = &mut app.library.pending_symbol_delete;
    if pending.as_ref().is_some_and(|delete| delete.path == path) {
        *pending = None;
    }
    app.document_state.footprint_editors.remove(path);
    app.document_state.mark_document_clean(path);
}

/// Close the tab at `path` that `is_editor` accepts, so a discarded draft
/// cannot linger as a clean-looking editor that a later edit would re-dirty
/// and Ctrl+S would write. Such a tab can have `project_id: None` (a library
/// nested under the project), so the project-close sweep by `project_id`
/// would never reach it.
fn close_draft_tab(
    app: &mut Signex,
    path: &Path,
    is_editor: fn(&TabKind) -> bool,
) -> Task<Message> {
    let tab =
        (app.document_state.tabs.iter()).position(|tab| tab.path == path && is_editor(&tab.kind));
    match tab {
        Some(idx) => app.close_tab_now(idx),
        None => Task::none(),
    }
}
