//! Which files of one save are begun, and the one answer the save gives.
//! Nothing is written: the store's answers are made up here.

use std::path::{Path, PathBuf};

use super::{PageEnd, is_next_page_begun};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;
use crate::persist::{ContentHash, DiskDrift, QueuedAfter, SaveOutcome};

fn ended(path: &str, result: Result<SaveOutcome, String>) -> PageEnd {
    PageEnd {
        result: Some(result),
        ..PageEnd::not_begun(path.into())
    }
}

/// The writes of `files` run in the project of `/w/foo`.
fn running(files: &[PageEnd]) -> DocumentState {
    let mut docs = app_workspace("/w/foo", &[]).document_state;
    for file in files {
        docs.document_saves.store_write_started(&file.path);
    }
    docs
}

#[test]
fn the_first_file_not_written_stops_the_rest() {
    assert!(is_next_page_begun(&[]), "the first one");
    let written = ended("/w/foo/a.snxnbk", Ok(SaveOutcome::Written));
    assert!(is_next_page_begun(std::slice::from_ref(&written)));

    let drifted = Ok(SaveOutcome::DiskChanged(DiskDrift::Changed));
    for result in [
        drifted,
        Ok(SaveOutcome::Superseded),
        Err("disk full".into()),
    ] {
        let files = [written.clone(), ended("/w/foo/b.snxnbk", result)];
        assert!(!is_next_page_begun(&files), "{files:?}");
    }
    let files = [written, PageEnd::not_begun("/w/foo/c.snxnbk".into())];
    assert!(!is_next_page_begun(&files), "nor after one not begun");
}

#[test]
fn a_save_whose_files_all_landed_is_answered_with_no_refusal() {
    let files = vec![
        ended("/w/foo/a.snxnbk", Ok(SaveOutcome::Written)),
        ended("/w/foo/b.snxnbk", Ok(SaveOutcome::Written)),
    ];
    let mut docs = running(&files);
    let end = docs.page_writes_ended(files);
    assert!(end.result.is_ok());
    assert_eq!(
        end.queued,
        [
            (PathBuf::from("/w/foo/a.snxnbk"), QueuedAfter::None),
            (PathBuf::from("/w/foo/b.snxnbk"), QueuedAfter::None),
        ]
    );
}

/// The file refused is named with those written before it, which stay; a
/// file not begun adds no reason of its own, and every write is over.
#[test]
fn the_first_refusal_is_the_answer_of_the_save() {
    let drift = DiskDrift::Changed;
    let files = vec![
        ended("/w/foo/a.snxnbk", Ok(SaveOutcome::Written)),
        ended("/w/foo/b.snxnbk", Ok(SaveOutcome::DiskChanged(drift))),
        PageEnd::not_begun("/w/foo/c.snxnbk".into()),
    ];
    let mut docs = running(&files);
    let end = docs.page_writes_ended(files);
    let refused = end.result.expect_err("refused");
    assert_eq!(refused.drift, Some(drift));
    assert_eq!(refused.why, format!("/w/foo/b.snxnbk {}", drift.describe()));
    assert!(!refused.is_lost);
    assert_eq!(refused.written, [PathBuf::from("/w/foo/a.snxnbk")]);
    assert_eq!(end.queued.len(), 3);
    for (path, _) in &end.queued {
        assert!(!docs.document_saves.is_store_writing(path), "{path:?}");
    }
}

#[test]
fn a_lost_write_is_told_as_lost() {
    let path = Path::new("/w/foo/a.snxnbk");
    let lost = PageEnd {
        lost: Some(ContentHash::of(b"lost")),
        ..ended("/w/foo/a.snxnbk", Err("no answer".into()))
    };
    let files = vec![lost];
    let mut docs = running(&files);
    let end = docs.page_writes_ended(files);
    let refused = end.result.expect_err("refused");
    assert!(refused.is_lost);
    assert_eq!(refused.why, "no answer");
    assert!(refused.written.is_empty());
    assert!(!docs.document_saves.is_store_writing(path));
}
