//! What Close Project and Close Library ask about and act on, as core
//! operations of [`DocumentState`] (ADR-0006): the unsaved work each of them
//! covers, what was agreed to be discarded at an earlier prompt, what an
//! answer given to a prompt may still do, and what of a read-only project can
//! be saved. The prompts and what the library panel holds are the app's; it
//! says what they showed and hands over the rows.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::scope::{CaseFold, ReachSets, owning_libraries, path_key_with};
use super::sheet_refs::{CloseScan, SheetRefs, StaleRefs};
use super::unsaved_work::UnsavedDocuments;
use super::{DocumentState, LoadedProject, ProjectId, QuitWaitUnsaved};
use crate::library::state::EditorAddress;

/// What the app says of the open libraries.
pub(crate) struct LibraryAnswers {
    /// Every Component row with unsaved work, half-typed values included.
    pub(crate) rows: Vec<EditorAddress>,
    /// The `.snxlib` files that are open.
    pub(crate) open: Vec<PathBuf>,
}

/// One file's unsaved changes, as they were when their discard was agreed.
#[derive(Debug, Clone)]
pub(crate) struct AgreedDiscard {
    pub(crate) path: PathBuf,
    /// The document's revision then: a later change is asked about again.
    revision: Option<u64>,
}

/// The answer to a Close Project prompt that goes on with the close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseAnswer {
    SavesAll,
    Discards,
    /// Only the unsaved settings of read-only projects go.
    DiscardsReadOnly,
}

impl CloseAnswer {
    /// Whether a value typed while the prompt was up becomes an edit first.
    /// Only for a save, which then writes it. A refused discard leaves the
    /// prompt up, and the value would already be an edit by then.
    pub(crate) fn lands_typed_values(self) -> bool {
        self == Self::SavesAll
    }
}

/// What a Close Project prompt showed.
pub(crate) struct ShownClose<'a> {
    pub(crate) files: &'a [PathBuf],
    pub(crate) rows: &'a [EditorAddress],
    pub(crate) kept: &'a [PathBuf],
    /// The listed work as it was when the prompt was shown (#4561).
    pub(crate) work: &'a QuitWaitUnsaved,
    /// The same work as it is now.
    pub(crate) work_now: &'a QuitWaitUnsaved,
}

impl ShownClose<'_> {
    /// Whether work `answer` would discard was edited behind the prompt. A
    /// save writes the edit too, and work no mark holds counts as edited.
    fn is_edited_behind(&self, answer: CloseAnswer, docs: &DocumentState) -> bool {
        match answer {
            CloseAnswer::SavesAll => false,
            CloseAnswer::Discards => self.work.changed_by(self.work_now),
            CloseAnswer::DiscardsReadOnly => (docs.read_only_unsaved(self.files).iter())
                .any(|project| self.work.file_changed_by(self.work_now, &project.path)),
        }
    }
}

/// What a Close Library prompt showed.
pub(crate) struct ShownLibraryClose<'a> {
    pub(crate) files: &'a [PathBuf],
    pub(crate) rows: &'a [EditorAddress],
    /// The listed work as it was when the prompt was shown (#4561).
    pub(crate) work: &'a QuitWaitUnsaved,
}

impl ShownLibraryClose<'_> {
    /// Whether Discard All asks again: `unsaved`, the library's work now,
    /// holds what was not shown, or `work_now`, its mark, says that what was
    /// shown was edited since. Work that was saved since is no reason.
    pub(crate) fn asks_again(
        &self,
        unsaved: &UnsavedDocuments,
        work_now: &QuitWaitUnsaved,
    ) -> bool {
        unsaved.has_unseen(self.files, self.rows) || self.work.changed_by(work_now)
    }
}

/// What an answered Close Project prompt comes to.
#[derive(Debug, PartialEq)]
pub(crate) enum ConfirmedClose {
    /// The child sheets are read again and the person asked again.
    ReadsAgain(Vec<StaleRefs>),
    /// What is unsaved is no longer what was shown.
    AsksAgain,
    /// Nothing is discarded while a sheet could not be read.
    DiscardRefused(String),
    GoesOn,
}

/// The files of a prompt a Save All writes.
#[derive(Debug, PartialEq)]
pub(crate) struct SaveableFiles {
    pub(crate) files: Vec<PathBuf>,
    /// The read-only projects whose settings stay unsaved, by name.
    pub(crate) skipped: Vec<String>,
}

/// The discard of the read-only projects' settings a prompt listed.
#[derive(Debug, PartialEq)]
pub(crate) struct ReadOnlyDiscard {
    pub(crate) files: Vec<PathBuf>,
    /// The prompt listed nothing else.
    pub(crate) is_everything: bool,
}

/// What the close and quit prompts offer while read-only projects have
/// unsaved settings: the discard names those projects and drops only their
/// settings, and Save All is offered while anything else can be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadOnlyOffer {
    /// The read-only projects with unsaved settings, in project order.
    pub projects: Vec<String>,
    /// Some other file or row of the prompt is unsaved, so Save All saves it.
    pub saveable: bool,
}

/// An answer that not every close or quit prompt offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OfferedAnswer {
    SaveAll,
    DiscardAll,
    /// Discard only the settings of the read-only projects.
    DiscardReadOnly,
    /// Copy the first read-only project instead.
    SaveProjectAs,
}

/// Why an answer is refused: the prompt did not offer it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RefusedAnswer {
    /// No read-only project's settings are listed to discard.
    NothingToDiscard,
    /// No read-only project's settings are listed to copy.
    NothingToSaveAs,
    /// Discard All, while the settings of these projects are listed: they
    /// have their own discard.
    DiscardsMore(Vec<String>),
    /// Save All, while only the settings of these projects are listed, which
    /// are never written.
    NothingSaves(Vec<String>),
}

/// What a Close Project comes to once its Save All ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SavedClose {
    /// Nothing of the project is unsaved and it keeps open what was shown.
    Closes,
    /// The person is asked again.
    AsksAgain {
        /// The project's own settings are still unsaved: it opens read-only,
        /// and no save writes them (#2904).
        are_settings_left: bool,
    },
}

impl CloseScan {
    /// Whether the project owns unsaved work to ask about. What it keeps
    /// open is not its to save or discard.
    pub(crate) fn asks(&self) -> bool {
        !self.mine.is_empty() || !self.mine_rows.is_empty()
    }
}

impl DocumentState {
    /// The unsaved changes the document at `path` holds now go with a close.
    pub(crate) fn agree_discard(&self, path: &Path) -> AgreedDiscard {
        AgreedDiscard {
            path: path.to_path_buf(),
            revision: self.document_revision(path),
        }
    }

    /// `unsaved` without the changes `agreed` to go: what is still asked
    /// about.
    pub(crate) fn still_asked(
        &self,
        mut unsaved: Vec<PathBuf>,
        agreed: &[AgreedDiscard],
    ) -> Vec<PathBuf> {
        unsaved.retain(|path| {
            let revision = self.document_revision(path);
            !(agreed.iter()).any(|old| old.path == *path && old.revision == revision)
        });
        unsaved
    }

    /// The files of `agreed` that are still unsaved as the close happens.
    pub(crate) fn agreed_to_go(&self, agreed: &[AgreedDiscard]) -> Vec<PathBuf> {
        (agreed.iter())
            .filter(|old| self.is_document_dirty(&old.path))
            .map(|old| old.path.clone())
            .collect()
    }

    /// Every `.snxlib` a symbol or footprint draft can belong to: the `open`
    /// ones and those the open projects list.
    pub(crate) fn draft_libraries(&self, open: &[PathBuf]) -> Vec<PathBuf> {
        let listed = self.projects.iter().flat_map(|project| {
            (project.data.libraries.iter()).map(|entry| project.data.resolve_library_path(entry))
        });
        let mut libraries: Vec<PathBuf> = open.iter().cloned().chain(listed).collect();
        libraries.sort();
        libraries.dedup();
        libraries
    }

    /// For each unsaved draft, the case rule that decides which library owns
    /// it.
    pub(crate) fn unsaved_draft_folds(&self) -> HashMap<PathBuf, CaseFold> {
        (self.unsaved_drafts().into_iter())
            .map(|path| {
                let fold = self.identity_decision(&path).fold;
                (path, fold)
            })
            .collect()
    }

    /// The unsaved work of the project at `closing` in the list, split by
    /// what is provably its own: its files and drafts, and the rows of its
    /// own libraries. `reach` is the walk of `sheet_refs`. A board's
    /// unapplied sketch is not among it: a close settles that first.
    pub(crate) fn project_close_scan(
        &self,
        closing: usize,
        sheet_refs: &SheetRefs,
        reach: &ReachSets,
        library: &LibraryAnswers,
    ) -> CloseScan {
        self.close_scan_with(
            sheet_refs,
            reach,
            closing,
            &library.rows,
            &self.draft_libraries(&library.open),
            &self.unsaved_draft_folds(),
        )
    }

    /// [`Self::project_close_scan`] without what was `agreed` to go at an
    /// earlier prompt of this close: what the next prompt shows.
    pub(crate) fn project_close_asks(
        &self,
        closing: usize,
        sheet_refs: &SheetRefs,
        reach: &ReachSets,
        library: &LibraryAnswers,
        agreed: &[AgreedDiscard],
    ) -> CloseScan {
        let scan = self.project_close_scan(closing, sheet_refs, reach, library);
        CloseScan {
            mine: self.still_asked(scan.mine, agreed),
            ..scan
        }
    }

    /// What `answer` to the prompt of the project at `closing` may do. In
    /// this order: a project opened since the references were read has
    /// children nobody resolved, so they are read again; an edit since the
    /// prompt can move a document between what is saved and what is kept, so
    /// other lists than the `shown` ones are asked about again, and so is
    /// shown work a discard would drop that was edited since; and a discard
    /// needs every sheet read.
    pub(crate) fn confirmed_close(
        &self,
        closing: usize,
        answer: CloseAnswer,
        shown: &ShownClose<'_>,
        sheet_refs: &SheetRefs,
        library: &LibraryAnswers,
        agreed: &[AgreedDiscard],
    ) -> ConfirmedClose {
        // One walk serves the staleness check and the scan.
        let reach = self.reach_sets(sheet_refs);
        let stale = self.stale_causes_with(sheet_refs, &reach);
        if !stale.is_empty() {
            return ConfirmedClose::ReadsAgain(stale);
        }
        let now = self.project_close_asks(closing, sheet_refs, &reach, library, agreed);
        let is_listed =
            now.mine == shown.files && now.kept == shown.kept && now.mine_rows == shown.rows;
        if !is_listed || shown.is_edited_behind(answer, self) {
            return ConfirmedClose::AsksAgain;
        }
        match sheet_refs.discard_blocked_reason() {
            Some(reason) if answer == CloseAnswer::Discards => {
                ConfirmedClose::DiscardRefused(reason)
            }
            _ => ConfirmedClose::GoesOn,
        }
    }

    /// Whether the project `closing` closes now that the Save All of its
    /// prompt ended, which said it keeps `shown_kept` open. Not with stale
    /// references, with work of its own still unsaved or edited meanwhile, or
    /// when it is no longer open. The kept files are compared without their
    /// order, unlike in [`Self::confirmed_close`].
    pub(crate) fn saved_close(
        &self,
        closing: ProjectId,
        sheet_refs: &SheetRefs,
        shown_kept: &[PathBuf],
        library: &LibraryAnswers,
        agreed: &[AgreedDiscard],
    ) -> SavedClose {
        // One walk serves the staleness check and the scan.
        let reach = self.reach_sets(sheet_refs);
        let position = self.projects.iter().position(|p| p.id == closing);
        let closes = self.stale_causes_with(sheet_refs, &reach).is_empty()
            && position.is_some_and(|idx| {
                let now = self.project_close_asks(idx, sheet_refs, &reach, library, agreed);
                !now.asks() && are_same_paths(&now.kept, shown_kept)
            });
        if closes {
            return SavedClose::Closes;
        }
        let are_settings_left = self.project_by_id(closing).is_some_and(|project| {
            let path = &project.path;
            project.data.is_from_newer_minor()
                && self.is_document_dirty(path)
                && !self.still_asked(vec![path.clone()], agreed).is_empty()
        });
        SavedClose::AsksAgain { are_settings_left }
    }

    /// The unsaved work of the library at `root`: its rows, and the drafts it
    /// could own.
    pub(crate) fn library_close_asks(
        &self,
        root: &Path,
        library: &LibraryAnswers,
    ) -> UnsavedDocuments {
        let rows = (library.rows.iter()).filter(|row| row.library_path == root);
        UnsavedDocuments {
            files: self.unsaved_drafts_of_library(root, &library.open),
            rows: rows.cloned().collect(),
        }
    }

    /// The unsaved symbol and footprint drafts the library at `root` could
    /// own, sorted. Only the `open` libraries (and `root`) compete: one an
    /// open project lists but nobody mounted must not take a draft away from
    /// the one being closed. A draft tied between libraries of one folder is
    /// listed for each of them.
    pub(crate) fn unsaved_drafts_of_library(&self, root: &Path, open: &[PathBuf]) -> Vec<PathBuf> {
        let mut libraries = open.to_vec();
        libraries.push(root.to_path_buf());
        libraries.sort();
        libraries.dedup();
        let mut drafts = self.unsaved_drafts();
        drafts.retain(|path| {
            let fold = self.identity_decision(path).fold;
            let root_key = path_key_with(root, fold);
            (owning_libraries(path, &libraries, fold).into_iter())
                .any(|owner| path_key_with(owner, fold) == root_key)
        });
        drafts
    }

    /// The read-only projects whose unsaved `.snxprj` is in `files`, in
    /// project order: no save writes them.
    pub(crate) fn read_only_unsaved(&self, files: &[PathBuf]) -> Vec<&LoadedProject> {
        (self.projects.iter())
            .filter(|project| project.data.is_from_newer_minor() && files.contains(&project.path))
            .collect()
    }

    /// The files of a prompt listing `files` a Save All writes: all but the
    /// read-only projects' own.
    pub(crate) fn saveable_of(&self, files: &[PathBuf]) -> SaveableFiles {
        let read_only = self.read_only_unsaved(files);
        let is_skipped = |file: &&PathBuf| (read_only.iter()).any(|project| project.path == **file);
        SaveableFiles {
            files: (files.iter().filter(|file| !is_skipped(file)))
                .cloned()
                .collect(),
            skipped: (read_only.iter())
                .map(|project| project.data.name.clone())
                .collect(),
        }
    }

    /// What goes when the read-only projects' settings are discarded at a
    /// prompt that listed `files` and as many `rows`.
    pub(crate) fn read_only_discard(&self, files: &[PathBuf], rows: usize) -> ReadOnlyDiscard {
        let dropped: Vec<PathBuf> = (self.read_only_unsaved(files).into_iter())
            .map(|project| project.path.clone())
            .collect();
        ReadOnlyDiscard {
            is_everything: rows == 0 && files.iter().all(|file| dropped.contains(file)),
            files: dropped,
        }
    }

    /// What a prompt that lists `files` and as many `rows` offers for its
    /// read-only projects; `None` when it lists none.
    pub(crate) fn read_only_offer(&self, files: &[PathBuf], rows: usize) -> Option<ReadOnlyOffer> {
        let discard = self.read_only_discard(files, rows);
        if discard.files.is_empty() {
            return None;
        }
        Some(ReadOnlyOffer {
            projects: self.saveable_of(files).skipped,
            saveable: !discard.is_everything,
        })
    }

    /// Why `answer` to a prompt that lists `files` and as many `rows` is
    /// refused; `None` when it goes ahead.
    pub(crate) fn refused_answer(
        &self,
        answer: OfferedAnswer,
        files: &[PathBuf],
        rows: usize,
    ) -> Option<RefusedAnswer> {
        let Some(offer) = self.read_only_offer(files, rows) else {
            // Nothing read-only to discard or copy.
            return match answer {
                OfferedAnswer::DiscardReadOnly => Some(RefusedAnswer::NothingToDiscard),
                OfferedAnswer::SaveProjectAs => Some(RefusedAnswer::NothingToSaveAs),
                OfferedAnswer::SaveAll | OfferedAnswer::DiscardAll => None,
            };
        };
        match answer {
            OfferedAnswer::DiscardAll => Some(RefusedAnswer::DiscardsMore(offer.projects)),
            OfferedAnswer::SaveAll if !offer.saveable => {
                Some(RefusedAnswer::NothingSaves(offer.projects))
            }
            _ => None,
        }
    }
}

/// Whether two path lists hold the same paths, whatever their order.
fn are_same_paths(a: &[PathBuf], b: &[PathBuf]) -> bool {
    a.iter().collect::<HashSet<_>>() == b.iter().collect::<HashSet<_>>()
}

#[cfg(test)]
#[path = "close_unsaved_tests.rs"]
mod tests;
