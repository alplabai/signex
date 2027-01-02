//! A save of a file open under two spellings, before and after its folder
//! said whether they are one file.

use std::path::{Path, PathBuf};

use signex_types::schematic::SchematicSheet;

use super::{SpellingGuard, WaitedSave, waited_save};
use crate::app::core::case_probe::CaseProbeOutcome;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::DocumentState;

const DIR: &str = "/loose/spellings";

fn upper() -> PathBuf {
    Path::new(DIR).join("Lib.snxsch")
}

/// `Lib.snxsch`, and `lib.snxsch` with a sheet of the size `second`.
fn docs(second: Option<&str>) -> DocumentState {
    let mut docs = app_workspace("/w/p", &[]).document_state;
    let sheets = [("Lib.snxsch", Some("A4")), ("lib.snxsch", second)];
    for (name, paper) in sheets {
        let Some(paper) = paper else { continue };
        let sheet = SchematicSheet {
            paper_size: paper.to_string(),
            ..Default::default()
        };
        open_with(&mut docs, &Path::new(DIR).join(name), sheet);
    }
    docs
}

fn answer(docs: &mut DocumentState, answer: CaseProbeOutcome) {
    assert!(docs.dir_case.record(Path::new(DIR), answer));
}

fn guard(docs: &DocumentState) -> Option<SpellingGuard> {
    docs.spelling_guard(&upper()).ok()
}

#[test]
fn one_spelling_is_saved_without_asking_the_folder() {
    assert_eq!(guard(&docs(None)), Some(SpellingGuard::Clear));
}

#[test]
fn two_spellings_wait_until_the_folder_is_known() {
    let mut docs = docs(Some("A3"));
    assert_eq!(guard(&docs), Some(SpellingGuard::AskTheFolder));
    answer(&mut docs, CaseProbeOutcome::Decided(false));
    assert_eq!(guard(&docs), Some(SpellingGuard::Clear), "two files");
}

#[test]
fn two_spellings_of_one_file_are_refused_while_they_differ() {
    for known in [CaseProbeOutcome::Decided(true), CaseProbeOutcome::Undecided] {
        let mut differ = docs(Some("A3"));
        answer(&mut differ, known.clone());
        let refused = differ.spelling_guard(&upper()).expect_err("they differ");
        assert!(refused.to_string().starts_with("Nothing was saved"));
    }
}

#[test]
fn a_waited_save_asks_for_a_restore_before_the_spellings() {
    let mut docs = docs(Some("A3"));
    answer(&mut docs, CaseProbeOutcome::Decided(true));
    let spellings = docs.waited_save_guard(&upper()).expect_err("they differ");
    assert!(spellings.to_string().starts_with("Nothing was saved"));

    let _generation = docs.pending_restores.begin(upper());
    let restoring = docs
        .waited_save_guard(&upper())
        .expect_err("it is restored");
    assert!(restoring.to_string().contains("History restore"));
}

#[test]
fn a_waited_save_goes_on_only_where_its_sheet_is_in_front() {
    let (path, other) = (upper(), Path::new("/w/p/a.snxsch"));
    let in_front = waited_save(&path, Some(&path), Some(1));
    assert_eq!(in_front, WaitedSave::InFront, "the main window first");
    let in_window = waited_save(&path, Some(other), Some(1));
    assert_eq!(in_window, WaitedSave::InWindow(1));
    assert_eq!(waited_save::<u8>(&path, None, None), WaitedSave::Skipped);
    let moved_on = waited_save::<u8>(&path, Some(other), None);
    assert_eq!(moved_on, WaitedSave::Skipped);
}
