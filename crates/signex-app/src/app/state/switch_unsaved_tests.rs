//! What holds a branch switch back, and what keeps a project open on its old
//! file after one.

use std::collections::HashMap;
use std::path::Path;

use super::super::DocumentState;
use super::super::sheet_refs::CloseScan;
use super::super::unsaved_work::tests::{
    CLEAN_SHEET, LIBRARY, LOOSE, PROJECT, SHEET, SYMBOL, docs, p, row, unsaved,
};
use super::SwitchHold;
use crate::app::handlers::menu::export::tests::{open_with, sheet_with_net};
use crate::library::state::EditorAddress;

const ROOT: &str = "/w/p";

fn saved(docs: &mut DocumentState, paths: &[&str]) {
    for path in paths {
        docs.mark_document_clean(&p(path));
        assert!(!docs.is_document_dirty(&p(path)), "{path}");
    }
}

/// The repository's own unsaved files, the project file and the drafts among
/// them, unlike an Exclude; a loose sheet elsewhere is not at risk.
#[test]
fn a_switch_risks_every_unsaved_file_of_its_repository() {
    let docs = docs();
    let at_risk = docs.unsaved_for_switch(Path::new(ROOT));
    assert_eq!(at_risk, [p(PROJECT), p(SHEET), p(SYMBOL)]);
    assert_eq!(docs.unsaved_for_switch(Path::new("/w")), unsaved());
    assert!(docs.unsaved_for_switch(Path::new("/w/none")).is_empty());
}

/// A sheet outside the repository that a project in it places is closed by
/// the reopen, so it is at risk as well.
#[test]
fn a_switch_risks_an_outside_sheet_its_project_places() {
    let mut docs = docs();
    let parent = sheet_with_net("R1", "N", &["../other/x.snxsch"]);
    open_with(&mut docs, &p(CLEAN_SHEET), parent);
    assert!(!docs.is_document_dirty(&p(CLEAN_SHEET)));
    assert_eq!(docs.unsaved_for_switch(Path::new(ROOT)), unsaved());
}

#[test]
fn unsaved_work_is_named_before_running_work() {
    let mut docs = docs();
    let hold = |docs: &DocumentState, writes| docs.switch_hold(Path::new(ROOT), writes);
    let project = Some(SwitchHold::Unsaved(p(PROJECT)));
    assert_eq!(hold(&docs, false), project);
    assert_eq!(hold(&docs, true), project);

    saved(&mut docs, &[PROJECT, SHEET, SYMBOL]);
    assert_eq!(hold(&docs, true), Some(SwitchHold::WorkRunning));
    assert_eq!(hold(&docs, false), None, "the loose sheet holds nothing");

    let id = docs.projects[0].id;
    docs.version_queue
        .note_running(id, Path::new(ROOT), "a.snxsch");
    assert_eq!(hold(&docs, false), Some(SwitchHold::WorkRunning));
}

#[test]
fn a_write_of_the_core_or_one_it_is_told_of_is_running() {
    let mut docs = docs();
    assert!(!docs.a_write_is_running(false));
    assert!(docs.a_write_is_running(true));
    docs.begin_save_all_probe();
    assert!(docs.a_write_is_running(false));
}

fn scan(docs: &DocumentState, rows: &[EditorAddress]) -> CloseScan {
    let refs = docs.sheet_ref_inputs().resolve(|_| true);
    docs.close_scan(&refs, 0, rows, &[p(LIBRARY)], &HashMap::new())
}

/// The project file first, then a file only the project holds, then a row,
/// named by its library.
#[test]
fn a_project_stays_open_over_its_first_unsaved_work() {
    let mut docs = docs();
    let rows = [row(LIBRARY)];
    let held = |docs: &DocumentState, is_leased: bool, rows: &[EditorAddress]| {
        docs.holds_reopen(&p(PROJECT), is_leased, &scan(docs, rows))
    };
    assert_eq!(held(&docs, false, &rows), Some(p(PROJECT)));
    saved(&mut docs, &[PROJECT]);
    assert_eq!(held(&docs, true, &rows), Some(p(PROJECT)), "leased");
    assert_eq!(held(&docs, false, &rows), Some(p(SHEET)));
    saved(&mut docs, &[SHEET]);
    assert_eq!(held(&docs, false, &rows), Some(p(SYMBOL)));
    saved(&mut docs, &[SYMBOL]);
    assert_eq!(held(&docs, false, &rows), Some(p(LIBRARY)));
    assert!(docs.is_document_dirty(&p(LOOSE)));
    assert_eq!(held(&docs, false, &[]), None);
}
