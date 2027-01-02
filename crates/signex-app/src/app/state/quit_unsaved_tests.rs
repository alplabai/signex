//! What Exit asks about, when its Discard All asks again, and what it counts
//! as edited while it waited.

use std::collections::HashMap;

use super::super::quit_wait_unsaved::QuitWaitUnsaved;
use super::super::unsaved_work::tests::{
    BOARD, LIBRARY, LOOSE, PROJECT, SHEET, SYMBOL, docs, p, row,
};
use super::super::{DocumentState, UnsavedDocuments};
use super::{QuitHolds, QuitUnsaved, ShownQuit};
use crate::library::state::EditorAddress;

/// What the interface holds: a sketch the board owes, and `rows`.
fn elsewhere(rows: &[EditorAddress]) -> UnsavedDocuments {
    UnsavedDocuments {
        files: vec![p(BOARD)],
        rows: rows.to_vec(),
    }
}

/// Exit asks about everything: the sketch and the rows too, which an Exclude
/// and a branch switch leave out, and the loose sheet, which a Close Project
/// leaves out.
#[test]
fn an_exit_asks_about_all_unsaved_work() {
    let docs = docs();
    assert!(!docs.is_document_dirty(&p(BOARD)));
    let rows = [row(LIBRARY)];
    let asked = docs.quit_asks(elsewhere(&rows), false, &[]);
    let files = [LOOSE, PROJECT, SHEET, BOARD, SYMBOL].map(p);
    assert_eq!(asked.documents.files, files);
    assert_eq!(asked.documents.rows, rows);
}

/// An agreement takes out its own file only, and only as it was.
#[test]
fn an_exit_leaves_out_what_was_agreed_to_go() {
    let mut docs = docs();
    let agreed = [docs.agree_discard(&p(PROJECT))];
    let asked = |docs: &DocumentState| {
        let asked = docs.quit_asks(elsewhere(&[]), false, &agreed);
        asked.documents.files
    };
    assert_eq!(asked(&docs), [LOOSE, SHEET, BOARD, SYMBOL].map(p));
    docs.mark_document_dirty(&p(PROJECT));
    assert!(asked(&docs).contains(&p(PROJECT)));
}

#[test]
fn a_kept_shortcuts_draft_alone_holds_an_exit() {
    let only = |keymap_draft| QuitUnsaved {
        documents: UnsavedDocuments::default(),
        keymap_draft,
    };
    assert!(only(false).is_empty());
    assert!(!only(true).is_empty());
}

/// Discard All goes on when the work is what was shown, or less; anything
/// more asks again.
#[test]
fn an_exit_discards_only_what_it_showed() {
    let docs = docs();
    let rows = [row(LIBRARY)];
    let now = |keymap| docs.quit_asks(elsewhere(&rows), keymap, &[]);
    let files = now(false).documents.files;
    let shown = |files, rows, keymap_draft| ShownQuit {
        files,
        rows,
        keymap_draft,
    };
    let all = shown(&files, &rows, true);
    assert!(!now(true).asks_again(&all, false));
    assert!(!now(false).asks_again(&all, false), "the draft went");
    assert!(now(true).asks_again(&all, true), "edited behind it");
    assert!(now(true).asks_again(&shown(&files[1..], &rows, true), false));
    assert!(now(true).asks_again(&shown(&files, &[], true), false));
    assert!(now(true).asks_again(&shown(&files, &rows, false), false));

    let less = docs.quit_asks(UnsavedDocuments::default(), false, &[]);
    assert!(!less.asks_again(&all, false), "the sketch and the row went");
}

const NO_HOLDS: QuitHolds = QuitHolds {
    unreviewed: false,
    profile_writes: false,
};

/// Work saved behind the prompt leaves its lists, in the order it showed;
/// work that became unsaved since is not added.
#[test]
fn an_exit_prompt_drops_only_what_was_saved_behind_it() {
    let mut docs = docs();
    let (kept, saved_row) = (row(LIBRARY), row(LIBRARY));
    let (files, rows) = ([SYMBOL, SHEET, BOARD].map(p), [saved_row, kept.clone()]);
    let shown = ShownQuit {
        files: &files,
        rows: &rows,
        keymap_draft: true,
    };
    docs.mark_document_clean(&p(SHEET));
    let now = elsewhere(&[kept.clone(), row(LIBRARY)]);
    let left = docs.quit_still_lists(&shown, now, false, NO_HOLDS);
    let left = left.expect("work is left");
    assert_eq!(left.documents.files, [SYMBOL, BOARD].map(p));
    assert_eq!(left.documents.rows, [kept]);
    assert!(!left.keymap_draft);
}

/// The prompt closes when all it listed is saved, whatever else is unsaved;
/// an unreviewed extension or an unsaved rule profile holds it up, empty.
#[test]
fn an_exit_prompt_closes_once_nothing_holds_it() {
    let mut docs = docs();
    let files = [p(SHEET)];
    let left = |docs: &DocumentState, shown_draft, draft, holds| {
        let shown = ShownQuit {
            files: &files,
            rows: &[],
            keymap_draft: shown_draft,
        };
        docs.quit_still_lists(&shown, UnsavedDocuments::default(), draft, holds)
    };
    assert!(left(&docs, false, false, NO_HOLDS).is_some());
    docs.mark_document_clean(&p(SHEET));
    assert!(docs.is_document_dirty(&p(LOOSE)));
    assert_eq!(left(&docs, false, false, NO_HOLDS), None);
    assert_eq!(left(&docs, false, true, NO_HOLDS), None, "not listed");
    assert!(left(&docs, true, true, NO_HOLDS).is_some());

    let unreviewed = QuitHolds {
        unreviewed: true,
        ..NO_HOLDS
    };
    let profile_writes = QuitHolds {
        profile_writes: true,
        ..NO_HOLDS
    };
    for holds in [unreviewed, profile_writes] {
        let left = left(&docs, false, false, holds).expect("it is held up");
        assert!(left.is_empty());
    }
}

/// The mark holds each file at its revision, so a further edit of a file
/// already listed counts.
#[test]
fn a_further_edit_of_a_marked_file_is_noticed() {
    let mut docs = docs();
    let mark_of = |docs: &DocumentState| {
        let unsaved = docs.unsaved_work(UnsavedDocuments::default());
        docs.unsaved_mark(&unsaved, false)
    };
    let mark = mark_of(&docs);
    let revision = docs.document_revision(&p(SHEET));
    assert!(revision.is_some());
    assert_eq!(mark.files.get(&p(SHEET)), Some(&revision));
    assert!(!mark.changed_by(&mark_of(&docs)));
    docs.mark_document_dirty(&p(SHEET));
    assert!(mark.changed_by(&mark_of(&docs)));
}

/// Without a mark the wait asks over any unsaved work, and the prompt leaves
/// it to the lists it showed.
#[test]
fn a_missing_mark_asks_after_a_wait_and_not_behind_a_prompt() {
    let unsaved = || QuitWaitUnsaved {
        files: HashMap::from([(p(SHEET), Some(3))]),
        ..QuitWaitUnsaved::default()
    };
    let nothing = QuitWaitUnsaved::default;
    assert!(QuitWaitUnsaved::is_edited_in_wait(None, &unsaved()));
    assert!(!QuitWaitUnsaved::is_edited_in_wait(None, &nothing()));
    assert!(!QuitWaitUnsaved::is_edited_in_wait(
        Some(unsaved()),
        &unsaved()
    ));
    assert!(QuitWaitUnsaved::is_edited_in_wait(
        Some(nothing()),
        &unsaved()
    ));

    let behind = |mark| QuitWaitUnsaved::is_edited_behind_prompt(mark, unsaved);
    assert!(!behind(None));
    assert!(!behind(Some(unsaved())));
    assert!(behind(Some(nothing())));
}
