//! What a finished restore does to the open sheet `/w/foo/a.snxsch`.

use std::path::Path;

use signex_engine::Engine;
use signex_types::schematic::SchematicSheet;

use super::{EndedRestore, RestoreEnd};
use crate::app::document_read::Finished;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::restore_job::{EditStamp, RestoreFailure};
use crate::app::state::DocumentState;
use crate::persist::{ContentHash, DiskDrift};

const SHEET: &str = "/w/foo/a.snxsch";
type Read = Result<&'static str, RestoreFailure>;

/// The sheet open with nothing unsaved, as it was read from its file: a new
/// engine alone has no save point.
fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/foo", &["a.snxsch"]).document_state;
    let engine = Engine::new(SchematicSheet::default()).expect("the sheet opens");
    docs.engines.insert(SHEET.into(), engine);
    docs.mark_installed_engine_saved(Path::new(SHEET), true);
    assert!(names_its_file(&docs) && !is_dirty(&docs));
    docs
}

/// The restore started on the sheet as it is now.
fn ended(
    docs: &DocumentState,
    finished: Finished,
    shown_at: Option<usize>,
    result: Read,
) -> EndedRestore<&'static str> {
    EndedRestore {
        finished,
        started_from: docs.edit_stamp(Path::new(SHEET)),
        shown_at,
        result,
    }
}

fn is_dirty(docs: &DocumentState) -> bool {
    docs.is_document_dirty(Path::new(SHEET))
}

fn names_its_file(docs: &DocumentState) -> bool {
    docs.engines[Path::new(SHEET)].is_at_save_point()
}

fn not_reloaded() -> RestoreFailure {
    RestoreFailure::NotReloaded {
        why: "cut short".into(),
        unreadable: false,
    }
}

#[test]
fn a_restored_version_lands_and_holds_the_document_unsaved_until_then() {
    for read in [Ok("read"), Err(not_reloaded())] {
        let mut docs = docs();
        let from = docs.edit_stamp(Path::new(SHEET));
        let ended = ended(&docs, Finished::Current, Some(2), read.clone());
        let expected = RestoreEnd::Lands {
            tab: 2,
            read_from: from,
            read,
        };
        assert_eq!(docs.restore_ended(Path::new(SHEET), ended), expected);
        assert!(is_dirty(&docs));
    }
}

#[test]
fn edits_made_while_it_ran_win() {
    let mut docs = docs();
    let mut ended = ended(&docs, Finished::Current, Some(0), Ok("read"));
    ended.started_from = EditStamp(ended.started_from.0.wrapping_add(1));
    let end = docs.restore_ended(Path::new(SHEET), ended);
    assert_eq!(end, RestoreEnd::EditsWin);
    assert!(is_dirty(&docs));
    assert!(!names_its_file(&docs), "the file is the restored version");
}

#[test]
fn a_restore_that_wrote_nothing_leaves_the_document_as_it_is() {
    for (failure, expected) in [
        (
            RestoreFailure::NotRestored("no such version".into()),
            RestoreEnd::NotRestored("no such version".into()),
        ),
        (
            RestoreFailure::DiskChanged(DiskDrift::Changed),
            RestoreEnd::DiskChanged(DiskDrift::Changed),
        ),
        (
            RestoreFailure::Unreadable {
                held: ContentHash::of(b"<<<<<<<"),
                why: "merge markers".into(),
            },
            RestoreEnd::Unreadable {
                held: ContentHash::of(b"<<<<<<<"),
                why: "merge markers".into(),
            },
        ),
    ] {
        let mut docs = docs();
        let ended = ended(&docs, Finished::Current, Some(0), Err(failure));
        assert_eq!(docs.restore_ended(Path::new(SHEET), ended), expected);
        assert!(!is_dirty(&docs));
        assert!(names_its_file(&docs));
    }
}

#[test]
fn a_restore_with_no_answer_keeps_the_document_unsaved() {
    let mut docs = docs();
    let failure = RestoreFailure::Unanswered("the store went".into());
    let ended = ended(&docs, Finished::Current, Some(0), Err(failure));
    let end = docs.restore_ended(Path::new(SHEET), ended);
    assert_eq!(end, RestoreEnd::Unanswered("the store went".into()));
    assert!(is_dirty(&docs));
    assert!(!names_its_file(&docs));
}

/// A tab reopened after the cancel shows the old version: the restored one
/// replaces it as it is now, whatever the restore started from.
#[test]
fn a_cancelled_restore_lands_in_a_tab_reopened_without_edits() {
    let mut docs = docs();
    let now = docs.edit_stamp(Path::new(SHEET));
    let mut ended = ended(&docs, Finished::Cancelled, Some(1), Ok("read"));
    ended.started_from = EditStamp(now.0.wrapping_add(1));
    let expected = RestoreEnd::Lands {
        tab: 1,
        read_from: now,
        read: Ok("read"),
    };
    assert_eq!(docs.restore_ended(Path::new(SHEET), ended), expected);
}

#[test]
fn a_restore_nothing_takes_says_whether_edits_stand_beside_it() {
    for (finished, shown_at, was_dirty, has_edits) in [
        (Finished::Current, None, false, false),
        (Finished::Current, None, true, true),
        (Finished::Cancelled, Some(0), true, true),
        (Finished::Stale, Some(0), false, true),
    ] {
        let mut docs = docs();
        if was_dirty {
            docs.mark_document_dirty(Path::new(SHEET));
        }
        let ended = ended(&docs, finished, shown_at, Ok("read"));
        let end = docs.restore_ended(Path::new(SHEET), ended);
        let expected = RestoreEnd::NotApplied {
            has_edits,
            result: Ok("read"),
        };
        assert_eq!(end, expected, "{finished:?} {shown_at:?} {was_dirty}");
        assert!(is_dirty(&docs), "the sheet held is not what the file is");
        assert!(!names_its_file(&docs));
    }
}

#[test]
fn a_cancelled_restore_that_wrote_nothing_changes_nothing() {
    let mut docs = docs();
    let failure = RestoreFailure::NotRestored("cancelled".into());
    let ended = ended(&docs, Finished::Cancelled, Some(0), Err(failure.clone()));
    let end = docs.restore_ended(Path::new(SHEET), ended);
    let expected = RestoreEnd::NotApplied {
        has_edits: false,
        result: Err(failure),
    };
    assert_eq!(end, expected);
    assert!(!is_dirty(&docs));
    assert!(names_its_file(&docs));
}
