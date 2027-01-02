//! What each kind of document does at the boundaries of the app (ADR-0006,
//! "Stage C", slice 6). Open, from the menu, the project tree or behind the
//! tab in front, status, settle, save, a save that waited, a write that
//! landed, the dirty marks, two spellings of one file, Save As, close, a quit
//! that waits, discard, recovery copies, re-key, a rename of a library's or a
//! project's folder, a delete, an exclusion, undo, the undo of a group,
//! `revert`, `restore_revisions`, the stamp of a step and of an edit, the
//! revision tracker, the extensions and the format token a kind claims, which
//! tabs a reload, the folder probe, the bind of a loose folder, the History
//! panel and a restore act on, the install of a first load, the parser of a
//! file read back and its install, the parser of a recovery copy and its
//! install, the route a restore writes by, Overwrite of a file changed on
//! disk, the disk poll and a branch switch ask [`document_kinds`]; for these a
//! new kind is one line in [`KINDS`] and one [`OpenDocumentKind`]. It still
//! needs its `TabKind` and `DocumentKey` arms and what matches on them (the
//! refusals of `restore_revisions`, the document list, the step list), a
//! `DocumentRef` arm and a public `document_ids::DocumentKind`, a `ReadJob`
//! and a `LoadedDocument` variant for its first load, a `RestoreKind` and a
//! `RestoreJobDocument` variant when it is read back (`restore_job.rs`), a
//! `RestoredDocument` variant when it has recovery copies, its icon in
//! `tree_row_opens`, and its extension in `state/dirty.rs` when an edit of it
//! can change an ERC finding.
//! Extensions cannot add a kind yet: [`KINDS`] is fixed.
//!
//! The trait has no default methods: a kind that skips a boundary says so in
//! its own file. The hooks that start IO still take the whole app and answer
//! iced tasks, as the handlers they call do; they lift into the core with
//! `DocumentState`, once those handlers answer effects.
//!
//! Not to be confused with `document_ids::DocumentKind`, the extension API's
//! list of file kinds.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_types::format_version::FormatVersion;
use signex_types::schematic::SchematicSheet;

use super::{DocumentState, ProjectId, QuitWaitUnsaved};
use crate::app::document::UnsavedDocuments;
use crate::app::document_read::LoadedDocument;
use crate::app::file_extension::has_extension;
use crate::app::restore_job::RestoreKind;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::autosave::RestoredDocument;

mod block_diagram;
mod board;
mod draft_marks;
mod file_reader;
mod group_steps;
mod kept_revisions;
mod library_drafts;
mod output_job;
mod primitives;
mod project;
mod project_pages;
mod row;
mod save_as;
mod saved_marks;
mod saves;
mod settle;
mod sheet;
mod sheet_names;
mod spellings;
mod status;
mod steps;
mod tracked;

pub(crate) use file_reader::{
    FileReader, LandedRead, ReadAs, ReadRefusal, ReadTarget, install_read,
};
pub(crate) use group_steps::{
    GroupMove, GroupSteps, MemberPlace, SteppedMembers, group_steppers, recorded_members,
};
pub(crate) use kept_revisions::{KeptRevisions, kept_revisions};
pub(crate) use library_drafts::{LibraryDrafts, draft_kinds};
pub(crate) use save_as::{
    AskSaveAs, LandedSaveAs, SaveAs, claimed_save_as, save_as_from, save_as_of,
};
pub(crate) use saved_marks::{SavedMarks, saved_marks};
pub(crate) use saves::{SaveLanded, WaitingSave, resumed_save_of, save_landed_of};
pub(crate) use settle::{
    SettleFor, SettleScope, settle_open_documents, settle_open_modes, settle_typed_drafts,
};
#[cfg(test)]
pub(crate) use sheet_names::names_of_other_kinds;
pub(crate) use sheet_names::{has_sheet_extension, refuse_other_kinds_name};
pub(crate) use spellings::{SpellingTwins, spelling_revision, spellings_agree};
pub(crate) use status::{DocumentStatus, ReadOnly, SaveStatus, document_status};
pub(crate) use steps::{
    AgentSteps, StepHistory, agent_steps_at, not_stepped_by_command, step_histories,
};
pub(crate) use tracked::{HeldState, TrackedStates, tracked_kinds};

/// Open the document in the file at a path, for who asked.
pub(crate) type OpenFile = fn(&mut Signex, PathBuf, &Subject) -> anyhow::Result<Task<Message>>;

/// Put a document just read into a tab. `Err` gives back a document of another
/// kind, untouched.
pub(crate) type InstallLoaded =
    fn(&mut Signex, &Path, Box<LoadedDocument>) -> Result<Task<Message>, Box<LoadedDocument>>;

/// Which files a path operation reaches.
pub(crate) type PathTest<'a> = &'a dyn Fn(&Path) -> bool;

/// Where a rename puts a file.
pub(crate) type NewPath<'a> = &'a dyn Fn(&Path) -> Option<PathBuf>;

/// One kind of document, at each boundary.
pub(crate) trait OpenDocumentKind: Sync {
    /// Is the document at `path` held, open or parked, as this kind? At most
    /// one kind answers yes, so the order of the kinds does not matter.
    fn holds(&self, app: &Signex, path: &Path) -> bool;

    /// How the document at `path` stands against its file; `None` when this
    /// kind holds none there. At most one kind answers.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus>;

    /// Does a tab of `tab`'s kind show a document of this kind, itself or as
    /// one of its pages?
    fn shows(&self, tab: &TabKind) -> bool;

    /// The extensions this kind claims, in lower case and without the dot.
    /// Of the kinds that claim one, at most one has a [`Self::file_reader`].
    /// Empty for a kind with no file of its own.
    fn file_extensions(&self) -> &'static [&'static str];

    /// What a refusal calls a document of this kind. Kinds that claim one
    /// extension have one name: a file name alone cannot tell them apart.
    fn noun(&self) -> &'static str;

    /// The version policy of this kind's files, with the format token it
    /// claims. `None` for a kind with no file of its own. The parsers check
    /// a file's token themselves.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "part of the contract (ADR-0006); only a test asks it today"
        )
    )]
    fn format(&self) -> Option<&'static FormatVersion>;

    /// Does a Reload read back from disk land in `tab`, one this kind shows?
    /// This and the other questions about where a tab leads take the tab: a
    /// page shares its document's path and answers for itself.
    fn reloads(&self, tab: &TabKind) -> bool;

    /// Is the folder of `tab`, one this kind shows, probed ahead for whether
    /// it ignores case?
    fn probes_folder(&self, tab: &TabKind) -> bool;

    /// May the file change under the open document? The disk poll then
    /// watches it for a tab this kind [`Self::reloads`], and a branch switch
    /// may change it. The file behind any other tab is held: a switch that
    /// would change it is refused.
    fn follows_disk(&self) -> bool;

    /// The files of this kind a branch switch may not change, whether or not
    /// a tab shows them: held in memory with no check against the disk.
    fn held_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// The open documents of this kind whose lease a branch switch asks for:
    /// it may not change one an extension holds (#3076). Empty for a kind it
    /// never asks about, whose files [`Self::held_over_switch`] or their tab
    /// hold anyway.
    fn leased_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// A branch switch landed and changed the file at `path`, whose document
    /// has no unsaved edits and no open tab that [`follows_disk`] (the switch
    /// reloads such a tab itself): bring what this kind holds there up to
    /// date. `None` when it holds nothing there. At most one kind takes a path.
    fn reread_after_switch(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>>;

    /// Is a person who sees `tab`, one this kind shows and no open project
    /// owns, granting the folder it lies in, so that it is bound for saves
    /// (`loose_binding.rs`)? A sheet and a board only: which kinds do is a
    /// maintainer decision (docs/DECISIONS.md, 2026-12-24), not the kind's.
    fn grants_loose_folder(&self, tab: &TabKind) -> bool;

    /// The file whose commits the History panel lists for `tab`, one this
    /// kind shows, at `path`; `None` for a tab it lists none for.
    fn history_file<'a>(&self, tab: &'a TabKind, path: &'a Path) -> Option<&'a Path>;

    /// What a History restore reads the file of `tab`, one this kind shows,
    /// back as; `None` for a tab it never restores.
    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind>;

    /// The reader of this kind's files, for a Reload and a History restore
    /// alike; `None` for a kind neither reads back.
    fn file_reader(&self) -> Option<&'static dyn FileReader>;

    /// Put what is held apart from the document at `path`, by a mode or a
    /// typed draft, into it. `Err` says why the save or close must wait; the
    /// window has been told.
    fn settle(&self, app: &mut Signex, path: &Path, why: SettleFor) -> Result<(), String>;

    /// Before a quit, a project close, Save All or a branch switch reads what
    /// is unsaved: land the typed drafts of the open documents in `scope`.
    fn settle_drafts(&self, app: &mut Signex, scope: SettleScope);

    /// Then put what a mode holds apart into its document. `false`: refused
    /// and kept, the window has been told, and the caller holds.
    fn settle_mode(&self, app: &mut Signex, scope: SettleScope) -> bool;

    /// Save All, and every save before a close or quit: start the write of
    /// the document held at `path`. `None` when there is nothing to start.
    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>>;

    /// `save_document` on a path.
    fn begin_path_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>>;

    /// Ctrl+S on a tab this kind shows, whose path is `path`. The kind
    /// refuses it while a rename or a restore of the file runs.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>>;

    /// How a save of this kind's file goes on after it waited; `None` for a
    /// kind whose saves never wait in that queue.
    fn waiting_save(&self) -> Option<WaitingSave>;

    /// What a finished write leaves behind, for a kind saved the way a sheet
    /// is; `None` for one whose own slice takes the answer of its write.
    fn save_landed(&self) -> Option<SaveLanded>;

    /// The Save As of a kind saved the way a sheet is; `None` for any other.
    fn save_as(&self) -> Option<&'static SaveAs>;

    /// What File ▸ Save As does on a tab this kind shows. `None` for a kind
    /// the menu has no Save As for.
    fn ask_save_as(&self) -> Option<AskSaveAs>;

    /// Overwrite on the File Changed on Disk card: save the document over
    /// the file at `path`, and say why when the save cannot begin. `None`
    /// for a file this kind does not take. At most one kind takes a path.
    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>>;

    /// The Undo and Redo of this kind; `None` for a kind no Undo steps.
    fn step_history(&self) -> Option<&'static dyn StepHistory>;

    /// How Open opens a file this kind claims; `None` for a kind Open does
    /// not take. Of the kinds that claim one extension, at most one has it.
    fn opens(&self) -> Option<OpenFile>;

    /// How a row of the project tree opens a file this kind claims; `None`
    /// for a kind the tree does not open, a project among them. Of the kinds
    /// that claim one extension, at most one has it.
    fn opens_tree_row(&self) -> Option<OpenFile>;

    /// How a document the project tree, a library or a link just read goes
    /// into its first tab; `None` for a kind that is not read on that route.
    /// A document is taken by one kind.
    fn installs_loaded(&self) -> Option<InstallLoaded>;

    /// An open that meets the document parked at `path` with unsaved edits:
    /// show it in a tab named `title`, brought to the `front` or added behind
    /// the tab there, reading nothing. `false` when this kind parks none.
    fn show_parked(&self, app: &mut Signex, path: &Path, title: &str, front: bool) -> bool;

    /// A read of the file ended as `read` and met the document open or parked
    /// at its path, which stays: the title of the tab to bring to the front.
    /// `None` leaves the tabs as they are. At most one kind takes a read.
    fn superseded_title<'a>(&self, read: &'a LoadedDocument) -> Option<&'a str>;

    /// The undo and redo of a group on this kind's members; `None` for a
    /// kind whose steps carry none.
    fn group_steps(&self) -> Option<&'static dyn GroupSteps>;

    /// How `revert` takes a step back on the document held at `path`;
    /// `None` for a kind it does not act on, or a document not loaded.
    fn agent_steps(&self, app: &Signex, path: &Path) -> Option<&'static dyn AgentSteps>;

    /// How `restore_revisions` puts a document of this kind back by its own
    /// history; `None` for a kind it refuses, or puts back another way.
    fn kept_revisions(&self) -> Option<&'static dyn KeptRevisions>;

    /// The held paths another spelling of which is the same file on a volume
    /// that ignores case, so that one save never overwrites the other's edits.
    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// How one write can stand for two of those spellings; `None` for a kind
    /// that is refused then, for its contents are not compared.
    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins>;

    /// The library drafts of this kind, whose editors keep the unsaved flag
    /// themselves beside the stored dirty marks; `None` for a kind without.
    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts>;

    /// What this kind keeps, beside the stored dirty marks, of the state its
    /// file holds; `None` for a kind that keeps nothing there.
    fn saved_marks(&self) -> Option<&'static dyn SavedMarks>;

    /// The states the revision tracker compares after every update, for a
    /// kind that does not report its changes itself; `None` for one that does.
    fn tracked_states(&self) -> Option<&'static dyn TrackedStates>;

    /// Unsaved work neither a mark nor a draft names. Every prompt asks
    /// about it.
    fn unsaved_elsewhere(&self, app: &Signex) -> UnsavedDocuments;

    /// Add to `mark`, what a waiting quit remembers of the `unsaved` work, all
    /// that a file's revision does not tell: the quit asks again only for
    /// work that changed since (#3991).
    fn mark_unsaved(&self, app: &Signex, unsaved: &UnsavedDocuments, mark: &mut QuitWaitUnsaved);

    /// Close the tab at `idx` whole, for a kind whose slice does it, or for a
    /// page of the document, which stays as it is; `None` takes the close
    /// every other tab shares. With `park_dirty` unsaved work outlives the
    /// tab; `keep_session` leaves the active document be.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>>;

    /// In the shared close, just before the tab at `idx` goes: release what
    /// the kind holds for it, or park it.
    fn release_closing_tab(&self, app: &mut Signex, idx: usize, tab: &TabKind, park_dirty: bool);

    /// Earlier in the same close: release, or park, what is held by `path`
    /// alone. Every kind is asked, whatever kind of tab closes there.
    fn release_closed(&self, docs: &mut DocumentState, path: &Path);

    /// With the last tab at `path` gone: is a document of this kind still
    /// held there whose next save compares the file with what was read?
    fn keeps_disk_records(&self, docs: &DocumentState, path: &Path) -> bool;

    /// Discard All dropped the save records, the engine and the dirty mark
    /// of `path`: drop what this kind still holds there.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message>;

    /// The recovery copies autosave keeps of this kind; `None` for a kind
    /// that keeps none, whose unsaved work a crash loses.
    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies>;

    /// Why the document at `old` cannot be moved to `new`, for the log;
    /// `None` lets it. Every kind is asked before anything moves.
    fn rekey_refusal(&self, docs: &DocumentState, old: &Path, new: &Path) -> Option<&'static str>;

    /// The file at `old` is now at `new`: move what this kind keeps by path.
    /// The gate (`handlers/document_identity`) moves the tab, the dirty mark
    /// and the records every kind shares.
    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path);

    /// The paths this kind keeps what it holds by, with or without a tab: a
    /// library folder's rename re-keys those inside it. Empty for a kind it
    /// moves only by what every kind shares (tab, dirty mark, save records).
    fn keyed_paths(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// [`Self::keyed_paths`] for the rename of a project's folder, whose list
    /// is another one: it takes the diagrams too. What a kind holds with no
    /// tab and no unsaved mark follows the folder only when named here.
    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf>;

    /// The files `is_gone` names were deleted, or excluded with their edits
    /// discarded, and their tabs are closed: drop what is still held for
    /// them, so the next open reads the file. The caller clears the dirty
    /// marks, and a parked board goes with its mark.
    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>);

    /// In a library folder's rename: does [`Self::rekey`] have to move `tab`,
    /// one this kind shows, together with its document? Any other tab moves
    /// before the documents do.
    fn rekey_moves_tab(&self, tab: &TabKind) -> bool;

    /// The open documents a library folder's rename leaves where they are,
    /// tabs and dirty marks included (#2971), and why. `new_path` answers
    /// where the rename puts a path; `None` outside the library.
    fn stays_behind(
        &self,
        docs: &DocumentState,
        new_path: NewPath<'_>,
    ) -> Vec<(PathBuf, &'static str)>;

    /// A project closes after its unsaved work was saved, discarded or kept:
    /// drop what is held with no tab for the files `closes` names. Only a
    /// sheet is: a clean one can be held for another sheet's sake.
    fn sweep_with_project(&self, docs: &mut DocumentState, closes: PathTest<'_>);
}

/// Autosave's side of a kind that keeps recovery copies.
pub(crate) trait RecoveryCopies: OpenDocumentKind {
    /// The paths of every held document, open or parked: an earlier run's
    /// copy of any of them stays on offer.
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf>;

    /// The documents a tick writes a copy of.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf>;

    /// Does the document at `path` hold edits a copy protects? A copy of
    /// any other document is removed.
    fn holds_edits(&self, app: &Signex, path: &Path) -> bool;

    /// Start the write of `path`'s copy. `None` when the copy
    /// there is up to date, or nothing can be encoded.
    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>>;

    /// Is the document at `path`, held or not, one of this kind? At most one
    /// kind answers yes; for a path none does, see [`copy_kind`].
    fn reads_copy_of(&self, path: &Path) -> bool;

    /// The document the `bytes` of a copy hold. It is given the bytes and
    /// touches no file: a sheet that names its library symbol bodies in its
    /// project file still waits for them. A library file that holds nothing
    /// is read, where a [`FileReader`] refuses it.
    fn read_copy(
        &self,
        bytes: &[u8],
        document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal>;

    /// The path a lease holds the open document at `path` under. `None` when
    /// nothing can hold it.
    fn leased_path(&self, app: &Signex, path: &Path) -> Option<PathBuf>;

    /// Is the tab of a document brought forward before its copy goes in?
    fn shows_restored_copy(&self) -> bool;

    /// Is the document at `path` open as this kind, and `copy` one of it? At
    /// most one kind answers yes.
    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool;

    /// Does a save in flight of the document held at `path` keep a copy out,
    /// as unsaved edits do? If the save fails, they are unsaved again.
    fn waits_for_its_save(&self, docs: &DocumentState, path: &Path) -> bool;

    /// What the document held at `path` means for a copy when no file of it
    /// was ever read or saved; `None` for every other document.
    fn never_saved(&self, docs: &DocumentState, path: &Path) -> Option<NeverSaved>;

    /// Give `copy`, when it is of this kind, the id the open document at
    /// `path` holds.
    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument);

    /// Put `copy` in the place of the open document at `path`, as unsaved
    /// edits. `Err` gives back a copy of another kind, untouched.
    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument>;
}

/// A document New made that has no file yet. It is unsaved from the start, so
/// its dirty mark does not say that a person put something in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeverSaved {
    /// A copy may go in: nothing a person made is lost by it.
    TakesCopy,
    /// It holds edits a copy would drop.
    HasEdits,
}

/// What [`RecoveryCopies::install_copy`] did.
#[derive(Debug)]
pub(crate) enum InstalledCopy {
    /// The copy is in.
    Done,
    /// A sheet, which the load wrapper of a restore puts in the tab in view.
    SheetInView(Box<SchematicSheet>),
    /// The text of this project's notebook, which its tab is to show.
    NotebookText(ProjectId),
}

/// The document a recovery copy is of.
#[derive(Clone, Copy)]
pub(crate) struct CopiedDocument<'a> {
    pub(crate) path: &'a Path,
    /// Is there a file of this name in the document's folder?
    pub(crate) file_exists: &'a dyn Fn(&str) -> bool,
}

/// The registry: one line per kind.
static KINDS: [&dyn OpenDocumentKind; 10] = [
    &output_job::OutputJobKind,
    &project_pages::NotebookKind,
    &project_pages::DesignReportKind,
    &sheet::SheetKind,
    &board::BoardKind,
    &primitives::SymbolKind,
    &primitives::FootprintKind,
    &block_diagram::BlockDiagramKind,
    &project::ProjectKind,
    &row::RowKind,
];

/// Every kind of document.
#[cfg(not(test))]
pub(crate) fn document_kinds() -> [&'static dyn OpenDocumentKind; 10] {
    KINDS
}

/// Every kind of document, in the order [`in_reverse_order`] asked for.
#[cfg(test)]
pub(crate) fn document_kinds() -> [&'static dyn OpenDocumentKind; 10] {
    let mut kinds = KINDS;
    if REVERSED.get() {
        kinds.reverse();
    }
    kinds
}

#[cfg(test)]
thread_local! {
    static REVERSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `check` with the kinds registered the other way round.
#[cfg(test)]
pub(crate) fn in_reverse_order(check: impl FnOnce()) {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            REVERSED.set(false);
        }
    }
    let _restore = Restore;
    REVERSED.set(true);
    check();
}

/// The kind that holds the document at `path`.
pub(crate) fn document_kind_at(app: &Signex, path: &Path) -> Option<&'static dyn OpenDocumentKind> {
    document_kinds()
        .into_iter()
        .find(|kind| kind.holds(app, path))
}

/// [`OpenDocumentKind::show_parked`] of the kind that parks a document at
/// `path`; `false` when none does.
pub(crate) fn show_parked_document(
    app: &mut Signex,
    path: &Path,
    title: &str,
    front: bool,
) -> bool {
    (document_kinds().into_iter()).any(|kind| kind.show_parked(app, path, title, front))
}

/// The kind a tab of `tab`'s kind shows; `None` for a Library Browser and a
/// Gerber Viewer, which show no document.
pub(crate) fn document_kind_shown(tab: &TabKind) -> Option<&'static dyn OpenDocumentKind> {
    document_kinds().into_iter().find(|kind| kind.shows(tab))
}

/// The file the History panel lists for `tab`: what its kind names, or the
/// library a Library Browser shows, unless `is_on_server`, which keeps no git
/// history. No kind shows a Gerber Viewer: its files are read, never written,
/// so there is nothing to restore.
pub(crate) fn history_file_of(
    tab: &TabInfo,
    is_on_server: impl FnOnce(&Path) -> bool,
) -> Option<PathBuf> {
    if let TabKind::LibraryBrowser(library) = &tab.kind {
        return (!is_on_server(library)).then(|| library.clone());
    }
    document_kind_shown(&tab.kind)?
        .history_file(&tab.kind, &tab.path)
        .map(Path::to_path_buf)
}

/// Does `tab` show a document that follows its file on disk, itself or as one
/// of its pages?
pub(crate) fn shows_disk_follower(tab: &TabKind) -> bool {
    document_kind_shown(tab).is_some_and(OpenDocumentKind::follows_disk)
}

/// Is `tab` the own tab of a document that follows its file on disk?
pub(crate) fn follows_disk(tab: &TabKind) -> bool {
    document_kind_shown(tab).is_some_and(|kind| kind.follows_disk() && kind.reloads(tab))
}

/// Does `kind` claim the extension of `path`, in any letter case?
fn claims(kind: &dyn OpenDocumentKind, path: &Path) -> bool {
    let mut claimed = kind.file_extensions().iter();
    claimed.any(|extension| has_extension(path, extension))
}

/// The kinds that claim the extension of `path`.
pub(crate) fn kinds_claiming(path: &Path) -> impl Iterator<Item = &'static dyn OpenDocumentKind> {
    document_kinds()
        .into_iter()
        .filter(move |kind| claims(*kind, path))
}

/// The reader of the kind that claims `path`; `None` when no kind claims it,
/// or none that does reads a file back.
pub(crate) fn claimed_reader(path: &Path) -> Option<&'static dyn FileReader> {
    kinds_claiming(path).find_map(|kind| kind.file_reader())
}

/// The kinds that keep recovery copies, in the order a tick writes them.
pub(crate) fn recovery_kinds() -> impl Iterator<Item = &'static dyn RecoveryCopies> {
    document_kinds()
        .into_iter()
        .filter_map(|kind| kind.recovery_copies())
}

/// The kind that reads the recovery copy of the document at `path`. A name no
/// kind claims is a sheet's.
pub(crate) fn copy_kind(path: &Path) -> &'static dyn RecoveryCopies {
    recovery_kinds()
        .find(|kind| kind.reads_copy_of(path))
        .unwrap_or(&sheet::SheetKind)
}

/// Save All's refusal of a file it cannot write.
pub(crate) fn not_saved_automatically() -> anyhow::Error {
    anyhow::anyhow!(
        "no open editor, engine, or project backs this file — it can't be saved automatically"
    )
}

/// The refusal of a save by path.
pub(crate) fn not_saved_by_path() -> anyhow::Error {
    anyhow::anyhow!("no open editor, engine or project backs this file, so it cannot be saved")
}
