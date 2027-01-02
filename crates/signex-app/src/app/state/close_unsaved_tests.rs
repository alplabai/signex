//! What Close Project and Close Library ask about, and what an answered
//! prompt may still do.

use std::path::{Path, PathBuf};

use super::super::sheet_refs::{CloseScan, SheetRefs, StaleRefs, UnreadableSheet};
use super::super::unsaved_work::tests::{
    CLEAN_SHEET, LIBRARY, LOOSE, PROJECT, SHEET, SYMBOL, docs, p, row, unsaved,
};
use super::super::{DocumentState, QuitWaitUnsaved, UnsavedDocuments};
use super::{
    AgreedDiscard, CloseAnswer, ConfirmedClose, LibraryAnswers, OfferedAnswer, ReadOnlyDiscard,
    RefusedAnswer, SaveableFiles, SavedClose, ShownClose, ShownLibraryClose,
};
use crate::library::state::EditorAddress;

/// A library beside the project that the project does not list.
const OTHER_LIBRARY: &str = "/w/shared/other.snxlib";

/// The sheet references as read, every sheet readable.
fn refs(docs: &DocumentState) -> SheetRefs {
    let mut refs = docs.sheet_ref_inputs().resolve(|_| true);
    refs.unreadable.clear();
    refs
}

fn library(rows: &[EditorAddress]) -> LibraryAnswers {
    LibraryAnswers {
        rows: rows.to_vec(),
        open: vec![p(LIBRARY), p(OTHER_LIBRARY)],
    }
}

fn asks(docs: &DocumentState, rows: &[EditorAddress], agreed: &[AgreedDiscard]) -> CloseScan {
    let refs = refs(docs);
    let reach = docs.reach_sets(&refs);
    docs.project_close_asks(0, &refs, &reach, &library(rows), agreed)
}

fn open_read_only(docs: &mut DocumentState) {
    docs.projects[0].data.unknown.newer_minor_source = Some("snxprj/1.99".into());
    assert!(docs.projects[0].data.is_from_newer_minor());
}

/// Close Project asks about the project's own files, draft and rows; a loose
/// sheet and another library's row are not its.
#[test]
fn a_project_close_asks_about_what_the_project_owns() {
    let docs = docs();
    let (own, other) = (row(LIBRARY), row(OTHER_LIBRARY));
    let scan = asks(&docs, &[own.clone(), other], &[]);
    assert_eq!(scan.mine, [p(PROJECT), p(SHEET), p(SYMBOL)]);
    assert_eq!(scan.mine_rows, [own]);
    assert!(scan.kept.is_empty() && scan.kept_rows.is_empty());
    assert!(scan.asks());
}

/// What is kept open is not the project's to save: it asks nothing.
#[test]
fn a_kept_document_alone_is_not_asked_about() {
    let kept = CloseScan {
        kept: vec![p(SHEET)],
        kept_rows: vec![row(LIBRARY)],
        ..CloseScan::default()
    };
    assert!(!kept.asks());
}

/// A discard agreed to covers the changes of that moment; a later one is
/// asked about, and still goes with the project when it closes unasked.
#[test]
fn an_agreed_discard_covers_the_changes_it_was_given_for() {
    let mut docs = docs();
    let agreed = [docs.agree_discard(&p(PROJECT))];
    assert_eq!(asks(&docs, &[], &agreed).mine, [p(SHEET), p(SYMBOL)]);
    assert_eq!(docs.agreed_to_go(&agreed), [p(PROJECT)]);

    let before = docs.document_revision(&p(PROJECT));
    docs.mark_document_dirty(&p(PROJECT));
    assert_ne!(docs.document_revision(&p(PROJECT)), before);
    assert!(asks(&docs, &[], &agreed).mine.contains(&p(PROJECT)));
    assert_eq!(docs.agreed_to_go(&agreed), [p(PROJECT)]);

    docs.mark_document_clean(&p(PROJECT));
    assert!(docs.agreed_to_go(&agreed).is_empty());
}

/// The mark of `files` as they are now.
fn mark(docs: &DocumentState, files: &[PathBuf]) -> QuitWaitUnsaved {
    let listed = UnsavedDocuments {
        files: files.to_vec(),
        rows: Vec::new(),
    };
    docs.unsaved_mark(&listed, false)
}

/// The answer to a prompt whose work nobody edited since.
fn confirmed(
    docs: &DocumentState,
    answer: CloseAnswer,
    shown: &CloseScan,
    refs: &SheetRefs,
    rows: &[EditorAddress],
) -> ConfirmedClose {
    let work = mark(docs, &shown.mine);
    confirmed_over(docs, answer, shown, &work, refs, rows)
}

/// The answer to a prompt that marked `work` when it was shown.
fn confirmed_over(
    docs: &DocumentState,
    answer: CloseAnswer,
    shown: &CloseScan,
    work: &QuitWaitUnsaved,
    refs: &SheetRefs,
    rows: &[EditorAddress],
) -> ConfirmedClose {
    let shown = ShownClose {
        files: &shown.mine,
        rows: &shown.mine_rows,
        kept: &shown.kept,
        work,
        work_now: &mark(docs, &shown.mine),
    };
    docs.confirmed_close(0, answer, &shown, refs, &library(rows), &[])
}

/// A listed sheet edited again behind the prompt leaves the lists as they
/// were: a discard asks again, a save writes the edit, and the discard of a
/// read-only project's settings does not drop it (#4561).
#[test]
fn a_listed_sheet_edited_behind_the_prompt_asks_again_only_for_a_discard() {
    let mut docs = docs();
    open_read_only(&mut docs);
    let (refs, shown) = (refs(&docs), asks(&docs, &[], &[]));
    let work = mark(&docs, &shown.mine);
    let now =
        |docs: &DocumentState, answer| confirmed_over(docs, answer, &shown, &work, &refs, &[]);
    assert_eq!(now(&docs, CloseAnswer::Discards), ConfirmedClose::GoesOn);

    docs.mark_document_dirty(&p(SHEET));

    assert_eq!(asks(&docs, &[], &[]).mine, shown.mine, "the same list");
    assert_eq!(now(&docs, CloseAnswer::Discards), ConfirmedClose::AsksAgain);
    assert_eq!(now(&docs, CloseAnswer::SavesAll), ConfirmedClose::GoesOn);
    let read_only = CloseAnswer::DiscardsReadOnly;
    assert_eq!(now(&docs, read_only), ConfirmedClose::GoesOn);

    docs.mark_document_dirty(&p(PROJECT));
    assert_eq!(now(&docs, read_only), ConfirmedClose::AsksAgain);
}

/// A prompt with no mark of what it showed never says that nothing changed.
#[test]
fn a_discard_with_no_mark_asks_again() {
    let mut docs = docs();
    open_read_only(&mut docs);
    let (refs, shown) = (refs(&docs), asks(&docs, &[], &[]));
    let none = QuitWaitUnsaved::default();
    for answer in [CloseAnswer::Discards, CloseAnswer::DiscardsReadOnly] {
        let confirmed = confirmed_over(&docs, answer, &shown, &none, &refs, &[]);
        assert_eq!(confirmed, ConfirmedClose::AsksAgain);
    }
}

/// Close Library's Discard All asks again for a listed draft edited since,
/// and with no mark; not for one that was saved since (#4561).
#[test]
fn a_library_discard_asks_again_for_a_listed_draft_edited_since() {
    let mut docs = docs();
    let asked = |docs: &DocumentState| docs.library_close_asks(&p(LIBRARY), &library(&[]));
    let files = [p(SYMBOL)];
    assert_eq!(asked(&docs).files, files);
    let asks_again = |docs: &DocumentState, work: &QuitWaitUnsaved| {
        let (unsaved, shown) = (
            asked(docs),
            ShownLibraryClose {
                files: &files,
                rows: &[],
                work,
            },
        );
        shown.asks_again(&unsaved, &mark(docs, &unsaved.files))
    };
    let work = mark(&docs, &files);
    assert!(!asks_again(&docs, &work));
    assert!(asks_again(&docs, &QuitWaitUnsaved::default()));

    docs.mark_document_dirty(&p(SYMBOL));
    assert!(asks_again(&docs, &work));
}

/// Close Project acts on exactly the lists it showed: one file or row more,
/// or one less, asks again.
#[test]
fn a_project_close_acts_only_on_the_lists_it_showed() {
    let mut docs = docs();
    let rows = [row(LIBRARY)];
    let (refs, shown) = (refs(&docs), asks(&docs, &rows, &[]));
    let answer = CloseAnswer::SavesAll;
    let now =
        |docs: &DocumentState, rows: &[EditorAddress]| confirmed(docs, answer, &shown, &refs, rows);
    assert_eq!(now(&docs, &rows), ConfirmedClose::GoesOn);
    assert_eq!(now(&docs, &[]), ConfirmedClose::AsksAgain);
    docs.mark_document_clean(&p(SHEET));
    assert!(!docs.is_document_dirty(&p(SHEET)));
    assert_eq!(now(&docs, &rows), ConfirmedClose::AsksAgain);
}

/// A document the references never saw is read first, before the changed
/// lists are asked about.
#[test]
fn stale_references_are_read_again_first() {
    let mut docs = docs();
    let (refs, shown) = (refs(&docs), asks(&docs, &[], &[]));
    let unseen = p("/w/p/c.snxsch");
    docs.mark_document_dirty(&unseen);
    assert!(docs.is_document_dirty(&unseen));
    for answer in [CloseAnswer::SavesAll, CloseAnswer::Discards] {
        assert_eq!(
            confirmed(&docs, answer, &shown, &refs, &[]),
            ConfirmedClose::ReadsAgain(vec![StaleRefs::NewDirtyDocument])
        );
    }
}

/// An unreadable sheet stops a discard of everything, not a save, and not
/// the discard of a read-only project's settings.
#[test]
fn an_unreadable_sheet_stops_only_discard_all() {
    let docs = docs();
    let mut refs = refs(&docs);
    refs.unreadable.push(UnreadableSheet {
        path: p(CLEAN_SHEET),
        reason: "is not a regular file".into(),
        whole_path: false,
    });
    assert!(refs.discard_blocked_reason().is_some());
    let shown = asks(&docs, &[], &[]);
    let now = |answer| confirmed(&docs, answer, &shown, &refs, &[]);
    assert!(matches!(
        now(CloseAnswer::Discards),
        ConfirmedClose::DiscardRefused(_)
    ));
    assert_eq!(now(CloseAnswer::SavesAll), ConfirmedClose::GoesOn);
    assert_eq!(now(CloseAnswer::DiscardsReadOnly), ConfirmedClose::GoesOn);
}

#[test]
fn only_a_save_lands_what_was_typed_behind_the_prompt() {
    assert!(CloseAnswer::SavesAll.lands_typed_values());
    assert!(!CloseAnswer::Discards.lands_typed_values());
    assert!(!CloseAnswer::DiscardsReadOnly.lands_typed_values());
}

/// Close Library asks about its rows and drafts alone, no sheet or project
/// file among them.
#[test]
fn a_library_close_asks_about_its_rows_and_drafts() {
    let docs = docs();
    let (own, other) = (row(LIBRARY), row(OTHER_LIBRARY));
    let answers = library(&[own.clone(), other.clone()]);
    let asked = docs.library_close_asks(&p(LIBRARY), &answers);
    assert_eq!((asked.files, asked.rows), (vec![p(SYMBOL)], vec![own]));
    let asked = docs.library_close_asks(&p(OTHER_LIBRARY), &answers);
    assert_eq!((asked.files, asked.rows), (vec![], vec![other]));
}

/// Close Library and Exit ask again only for work they did not show; what was
/// saved since is no reason.
#[test]
fn only_work_a_prompt_did_not_show_is_unseen() {
    let docs = docs();
    let (shown, new) = (row(LIBRARY), row(LIBRARY));
    let unseen = |files: &[&str], rows: &[EditorAddress]| {
        let now = docs.library_close_asks(&p(LIBRARY), &library(rows));
        assert_eq!(now.files, [p(SYMBOL)]);
        let files: Vec<_> = files.iter().copied().map(p).collect();
        now.has_unseen(&files, std::slice::from_ref(&shown))
    };
    let same = std::slice::from_ref(&shown);
    assert!(!unseen(&[SYMBOL], same));
    assert!(!unseen(&[SYMBOL, SHEET], &[]));
    assert!(unseen(&[SHEET], same));
    assert!(unseen(&[SYMBOL], &[shown.clone(), new]));
}

/// A library that a project lists but nobody mounted does not take a draft
/// from the one that closes; it can own one in the Close Project prompt.
#[test]
fn an_unmounted_library_competes_only_for_a_project() {
    let docs = docs();
    let other = p(OTHER_LIBRARY);
    let open = [other.clone()];
    assert_eq!(docs.draft_libraries(&open), [p(LIBRARY), other]);
    let drafts = |root: &str| docs.unsaved_drafts_of_library(Path::new(root), &open);
    assert_eq!(drafts(LIBRARY), [p(SYMBOL)], "the one closing counts");
    assert!(drafts(OTHER_LIBRARY).is_empty());
    let folds = docs.unsaved_draft_folds();
    assert_eq!(folds.into_keys().collect::<Vec<_>>(), [p(SYMBOL)]);
}

/// Save All writes every shown file but a read-only project's own.
#[test]
fn a_read_only_project_is_left_out_of_a_save() {
    let mut docs = docs();
    let all = SaveableFiles {
        files: unsaved(),
        skipped: Vec::new(),
    };
    assert_eq!(docs.saveable_of(&unsaved()), all);
    open_read_only(&mut docs);
    let rest = SaveableFiles {
        files: vec![p(LOOSE), p(SHEET), p(SYMBOL)],
        skipped: vec!["ProjectA".to_string()],
    };
    assert_eq!(docs.saveable_of(&unsaved()), rest);
    assert!(docs.saveable_of(&[p(CLEAN_SHEET)]).skipped.is_empty());
}

#[test]
fn a_read_only_discard_says_whether_anything_else_was_shown() {
    let mut docs = docs();
    assert!(docs.read_only_discard(&[p(PROJECT)], 0).files.is_empty());
    open_read_only(&mut docs);
    let discard = |is_everything| ReadOnlyDiscard {
        files: vec![p(PROJECT)],
        is_everything,
    };
    assert_eq!(docs.read_only_discard(&[p(PROJECT)], 0), discard(true));
    assert_eq!(docs.read_only_discard(&[p(PROJECT)], 1), discard(false));
    assert_eq!(docs.read_only_discard(&unsaved(), 0), discard(false));
}

/// What a Close Project comes to after its Save All, for a prompt that said
/// it keeps `kept` open.
fn saved(docs: &DocumentState, kept: &[PathBuf], rows: &[EditorAddress]) -> SavedClose {
    let id = docs.projects[0].id;
    docs.saved_close(id, &refs(docs), kept, &library(rows), &[])
}

const ASKS_AGAIN: SavedClose = SavedClose::AsksAgain {
    are_settings_left: false,
};

/// The project closes once nothing of it is unsaved; the loose sheet, which
/// is not its, does not hold it. A row, a draft or a sheet does.
#[test]
fn a_saved_project_closes_only_with_nothing_of_it_unsaved() {
    let mut docs = docs();
    for path in [PROJECT, SHEET] {
        assert_eq!(saved(&docs, &[], &[]), ASKS_AGAIN);
        docs.mark_document_clean(&p(path));
    }
    assert_eq!(docs.unsaved_files(), [p(LOOSE), p(SYMBOL)]);
    assert_eq!(saved(&docs, &[], &[]), ASKS_AGAIN, "the draft is left");
    docs.mark_document_clean(&p(SYMBOL));
    assert_eq!(saved(&docs, &[], &[row(OTHER_LIBRARY)]), SavedClose::Closes);
    assert_eq!(saved(&docs, &[], &[row(LIBRARY)]), ASKS_AGAIN);
}

/// What stays open must be what the prompt said, in any order.
#[test]
fn a_saved_project_closes_only_with_the_kept_files_it_showed() {
    let mut docs = docs();
    for path in [PROJECT, SHEET, SYMBOL] {
        docs.mark_document_clean(&p(path));
    }
    let (first, second) = (p("/w/p/unlisted_a.snxsch"), p("/w/p/unlisted_b.snxsch"));
    docs.mark_document_dirty(&first);
    docs.mark_document_dirty(&second);
    let scan = asks(&docs, &[], &[]);
    assert!(!scan.asks());
    assert_eq!(scan.kept, [first.clone(), second.clone()]);

    let turned = [second, first.clone()];
    assert_eq!(saved(&docs, &turned, &[]), SavedClose::Closes);
    // As many files, one of them another.
    let other = [first.clone(), p("/w/p/unlisted_c.snxsch")];
    assert_eq!(saved(&docs, &other, &[]), ASKS_AGAIN);
    assert_eq!(saved(&docs, &[first], &[]), ASKS_AGAIN);
    assert_eq!(saved(&docs, &[], &[]), ASKS_AGAIN);
}

/// References that no longer describe the workspace, or a project that is no
/// longer open, close nothing.
#[test]
fn a_saved_project_does_not_close_on_stale_references() {
    let mut docs = docs();
    for path in [PROJECT, SHEET, SYMBOL] {
        docs.mark_document_clean(&p(path));
    }
    let (id, refs) = (docs.projects[0].id, refs(&docs));
    let now = |docs: &DocumentState| docs.saved_close(id, &refs, &[], &library(&[]), &[]);
    assert_eq!(now(&docs), SavedClose::Closes);
    docs.mark_document_dirty(&p("/w/elsewhere/new.snxsch"));
    assert_eq!(now(&docs), ASKS_AGAIN);

    docs.projects.clear();
    assert_eq!(now(&docs), ASKS_AGAIN);
}

/// A read-only project's settings stay unsaved after a Save All: they are
/// named, unless their discard was agreed to, which lets the project close.
#[test]
fn a_saved_read_only_project_asks_about_its_settings() {
    let mut docs = docs();
    open_read_only(&mut docs);
    for path in [SHEET, SYMBOL] {
        docs.mark_document_clean(&p(path));
    }
    let agreed = [docs.agree_discard(&p(PROJECT))];
    let now = |docs: &DocumentState, agreed: &[AgreedDiscard]| {
        let id = docs.projects[0].id;
        docs.saved_close(id, &refs(docs), &[], &library(&[]), agreed)
    };
    let settings_left = SavedClose::AsksAgain {
        are_settings_left: true,
    };
    assert_eq!(now(&docs, &[]), settings_left);
    assert_eq!(now(&docs, &agreed), SavedClose::Closes);

    docs.mark_document_dirty(&p(SHEET));
    assert_eq!(now(&docs, &agreed), ASKS_AGAIN, "the sheet, not them");
    docs.mark_document_dirty(&p(PROJECT));
    assert_eq!(now(&docs, &agreed), settings_left, "edited since");
}

/// A deferred Close Library goes through only when neither a row nor a draft
/// of it is unsaved; another library's row does not hold it.
#[test]
fn a_library_close_has_nothing_to_ask_once_its_work_is_saved() {
    let mut docs = docs();
    let asks = |docs: &DocumentState, rows: &[EditorAddress]| {
        let asked = docs.library_close_asks(&p(LIBRARY), &library(rows));
        !asked.is_empty()
    };
    assert!(asks(&docs, &[]), "the draft");
    docs.mark_document_clean(&p(SYMBOL));
    assert!(!asks(&docs, &[row(OTHER_LIBRARY)]));
    assert!(asks(&docs, &[row(LIBRARY)]));
}

/// With a read-only project's settings listed, Discard All is refused, and
/// Save All too when nothing else is listed; their own discard and Save
/// Project As are refused when none are.
#[test]
fn a_prompt_refuses_the_answers_it_does_not_offer() {
    let mut docs = docs();
    let refused = |docs: &DocumentState, files: &[PathBuf], rows| {
        [
            OfferedAnswer::SaveAll,
            OfferedAnswer::DiscardAll,
            OfferedAnswer::DiscardReadOnly,
            OfferedAnswer::SaveProjectAs,
        ]
        .map(|answer| docs.refused_answer(answer, files, rows))
    };
    let writable = || {
        let nothing = Some(RefusedAnswer::NothingToDiscard);
        [None, None, nothing, Some(RefusedAnswer::NothingToSaveAs)]
    };
    assert_eq!(refused(&docs, &unsaved(), 0), writable());

    open_read_only(&mut docs);
    let names = || vec!["ProjectA".to_string()];
    let discards_more = || Some(RefusedAnswer::DiscardsMore(names()));
    let alone = [
        Some(RefusedAnswer::NothingSaves(names())),
        discards_more(),
        None,
        None,
    ];
    assert_eq!(refused(&docs, &[p(PROJECT)], 0), alone);
    let with_more = || [None, discards_more(), None, None];
    assert_eq!(refused(&docs, &[p(PROJECT)], 1), with_more());
    assert_eq!(refused(&docs, &unsaved(), 0), with_more());
    assert_eq!(refused(&docs, &[p(SHEET)], 0), writable());
}

/// The shared part of a discard: the sheet and its mark go, the others stay.
#[test]
fn a_discarded_sheet_goes_with_its_mark() {
    let mut docs = docs();
    assert!(docs.engines.contains_key(&p(SHEET)));
    docs.discard_document(&p(SHEET));
    assert!(!docs.engines.contains_key(&p(SHEET)));
    assert_eq!(docs.unsaved_files(), [p(LOOSE), p(PROJECT), p(SYMBOL)]);
}
