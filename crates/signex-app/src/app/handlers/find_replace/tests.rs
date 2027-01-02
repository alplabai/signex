//! Project-scope Find/Replace (#1268).

use std::sync::Arc;

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::current_placement::{
    PLACEMENT_A, PLACEMENT_B, placed_twice_on_disk,
};
use crate::app::state::commands::replace_text::SheetReplace;
use crate::find_replace::{FindMatch, FindReplaceMsg, FindScope, ProjectScan, ReplacePrep};
use crate::test_scope::OwnLines;
use std::path::{Path, PathBuf};

fn send(app: &mut Signex, msg: FindReplaceMsg) {
    let _ = app.update(crate::app::Message::FindReplaceMsg(msg));
}

/// [`send`], finishing the sheet read the message starts.
fn send_opening(app: &mut Signex, msg: FindReplaceMsg) {
    let task = app.update(crate::app::Message::FindReplaceMsg(msg));
    crate::app::handlers::canvas::sheet_open_tests::finish_read(app, task);
}

/// Match as Find did before #2525, a substring in any case: these tests
/// pin the scan and replace mechanics (`net` in `TOP_NET`), not the options.
fn substring_search(app: &mut Signex) {
    app.ui_state.find_replace.options = signex_engine::MatchOptions::SUBSTRING;
}

fn substring(needle: &str) -> signex_engine::FindQuery {
    signex_engine::FindQuery::new(needle, signex_engine::MatchOptions::SUBSTRING).unwrap()
}

fn project_search(app: &mut Signex, query: &str) {
    substring_search(app);
    send(app, FindReplaceMsg::ScopeChanged(FindScope::Project));
    send(app, FindReplaceMsg::QueryChanged(query.into()));
    app.run_project_scan_blocking();
}

fn sheet_names(app: &Signex) -> Vec<String> {
    app.ui_state
        .find_replace
        .matches
        .iter()
        .map(|m| {
            m.sheet
                .as_deref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect()
}

#[test]
fn project_scope_finds_a_label_on_a_closed_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the child has no engine"
    );

    project_search(&mut app, "child_net");

    assert_eq!(sheet_names(&app), ["child.snxsch"]);
    assert!(
        !app.document_state.engines.contains_key(&child),
        "searching opens nothing"
    );
}

#[test]
fn a_stale_scan_generation_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, _child) = placed_twice_on_disk(&dir);
    send(&mut app, FindReplaceMsg::ScopeChanged(FindScope::Project));
    send(&mut app, FindReplaceMsg::QueryChanged("child_net".into()));
    let stale = app.ui_state.find_replace.scan_generation;
    send(&mut app, FindReplaceMsg::QueryChanged("top_net".into()));
    assert!(app.ui_state.find_replace.scan_generation > stale);

    let bogus = FindMatch {
        sheet: Some(dir.path().join("child.snxsch")),
        hit: signex_engine::FindHit {
            kind: signex_engine::FindKind::NetLabel,
            item: signex_types::schematic::SelectedItem::new(
                uuid::Uuid::nil(),
                signex_types::schematic::SelectedKind::Label,
            ),
            target: signex_engine::TextTarget::Label(uuid::Uuid::nil()),
            text: "STALE".into(),
            placement: None,
            single: false,
            position: signex_types::schematic::Point::new(0.0, 0.0),
        },
        placement_label: None,
    };
    send(
        &mut app,
        FindReplaceMsg::ProjectScanFinished {
            generation: stale,
            result: Arc::new(Ok(ProjectScan {
                matches: vec![bogus],
                ..ProjectScan::default()
            })),
        },
    );

    assert!(app.ui_state.find_replace.matches.is_empty());
    assert!(
        app.ui_state.find_replace.scanning,
        "the newer scan is awaited"
    );
}

fn replace_in_project(app: &mut Signex, query: &str, replacement: &str) {
    project_search(app, query);
    send(app, FindReplaceMsg::ReplacementChanged(replacement.into()));
    let matches = app.ui_state.find_replace.matches.clone();
    app.run_project_replace_blocking(matches);
}

fn first_label(app: &Signex, path: &Path) -> String {
    app.document_state.engines[path].document().labels[0]
        .text
        .clone()
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

/// A project where the replace has run: `top` (open) and `child` (closed
/// beforehand, now a tabless engine) both carry a `NET` label.
fn after_replace() -> (Signex, tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    replace_in_project(&mut app, "net", "X");
    (app, dir, top, child)
}

#[test]
fn project_replace_all_is_one_undo_step_across_sheets() {
    let (mut app, _dir, top, child) = after_replace();
    assert_eq!(first_label(&app, &top), "TOP_X");
    assert_eq!(first_label(&app, &child), "CHILD_X");
    undo(&mut app);
    assert_eq!(first_label(&app, &top), "TOP_NET");
    assert_parked_child_back_on_disk(&app, &child);

    // The same step, undone from the other sheet.
    let (mut app, _dir, top, child) = after_replace();
    assert!(app.open_or_focus_sheet_path(child.clone()));
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(child.as_path())
    );
    undo(&mut app);
    assert_eq!(first_label(&app, &child), "CHILD_NET");
    assert_eq!(first_label(&app, &top), "TOP_NET");
}

/// An undone replace hands a parked closed sheet back to the disk: no engine
/// holds it, and the file still has the label the replace changed.
fn assert_parked_child_back_on_disk(app: &Signex, child: &Path) {
    assert!(
        !app.document_state.engines.contains_key(child),
        "the clean parked engine is dropped"
    );
    assert!(!app.document_state.is_document_dirty(child));
    assert!(
        std::fs::read_to_string(child)
            .unwrap()
            .contains("CHILD_NET")
    );
}

#[test]
fn project_replace_leaves_closed_sheets_dirty_and_unwritten() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    let before = std::fs::read(&child).unwrap();

    let caught = OwnLines::begin();
    replace_in_project(&mut app, "child_net", "X");

    assert_eq!(first_label(&app, &child), "X");
    assert!(app.document_state.is_document_dirty(&child));
    assert_eq!(std::fs::read(&child).unwrap(), before, "disk is untouched");
    assert!(caught.said("Replaced 1 on 1 sheet: child.snxsch"));
}

#[test]
fn project_replace_recomputes_from_the_live_document_not_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "top_net");
    let label = app.document_state.engines[&top].document().labels[0].uuid;
    assert_eq!(app.ui_state.find_replace.matches[0].hit.text, "TOP_NET");

    // An edit lands after the scan.
    assert!(app.apply_engine_command(
        signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "TOP_NET_LIVE".into(),
        },
        true,
        true,
    ));
    send(&mut app, FindReplaceMsg::ReplacementChanged("X".into()));
    let matches = app.ui_state.find_replace.matches.clone();
    app.run_project_replace_blocking(matches);

    // A stale scan text ("TOP_NET") would have written plain "X".
    assert_eq!(first_label(&app, &top), "X_LIVE");
}

#[test]
fn project_replace_never_shadows_an_open_tab_under_another_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    app.document_state.projects[0].case_fold = crate::app::state::scope::CaseFold::from_probe(true);
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let label = app.document_state.engines[&child].document().labels[0].uuid;
    let hit = signex_engine::scan_sheet(
        app.document_state.engines[&child].document(),
        &substring("child_net"),
        &signex_engine::DesignatorScope::default(),
    )
    .remove(0);
    assert_eq!(hit.item.uuid, label);
    let other_spelling = dir.path().join("CHILD.snxsch");
    send(&mut app, FindReplaceMsg::QueryChanged("child_net".into()));
    send(&mut app, FindReplaceMsg::ReplacementChanged("X".into()));

    app.run_project_replace_blocking(vec![FindMatch {
        sheet: Some(other_spelling.clone()),
        hit,
        placement_label: None,
    }]);

    assert!(!app.document_state.engines.contains_key(&other_spelling));
    assert_eq!(
        first_label(&app, &child),
        "X",
        "the open tab's engine took it"
    );
    assert_eq!(app.document_state.engines.len(), 2, "top and child only");
}

#[test]
fn grouped_replace_undo_refused_after_a_later_edit_names_replace() {
    let (mut app, _dir, top, child) = after_replace();
    let label = app.document_state.engines[&child].document().labels[0].uuid;
    app.document_state
        .engines
        .get_mut(&child)
        .unwrap()
        .execute(signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "CHILD_Y".into(),
        })
        .unwrap();

    let caught = OwnLines::begin();
    undo(&mut app);

    assert_eq!(first_label(&app, &top), "TOP_X", "nothing moved");
    assert_eq!(first_label(&app, &child), "CHILD_Y");
    assert!(caught.said("Cannot undo the project-wide replace"));
}

#[test]
fn designator_replace_in_a_twice_placed_sheet_changes_only_that_placement() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);

    replace_in_project(&mut app, "R101", "R300");

    let chain =
        |n: u128| signex_types::schematic::InstancePath::from_chain(vec![uuid::Uuid::from_u128(n)]);
    let symbol = &app.document_state.engines[&child].document().symbols[0];
    assert_eq!(symbol.designator_in(&chain(PLACEMENT_B)), "R300");
    assert_eq!(symbol.designator_in(&chain(PLACEMENT_A)), "R1");
    assert_eq!(symbol.reference, "R1");
}

#[test]
fn selecting_a_result_on_a_closed_sheet_opens_it_and_zooms() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(top.as_path())
    );

    let task = app.update(crate::app::Message::FindReplaceMsg(
        FindReplaceMsg::SelectResult(0),
    ));
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(top.as_path()),
        "update reads nothing: the closed sheet is read on a worker"
    );
    crate::app::path_ops::settle_task(&mut app, task);

    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(child.as_path())
    );
    assert!(app.interaction_state.canvas.pending_fit.get().is_some());
    assert_eq!(app.interaction_state.active_canvas().selected.len(), 1);
}

#[test]
fn find_next_and_previous_step_through_the_results_and_wrap() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "net");
    assert_eq!(app.ui_state.find_replace.matches.len(), 2);
    let active = |app: &Signex| app.document_state.active_path.clone();

    send_opening(&mut app, FindReplaceMsg::NextRequested);
    let first = active(&app);
    send_opening(&mut app, FindReplaceMsg::NextRequested);
    let second = active(&app);
    assert_ne!(first, second);
    assert!(
        [&top, &child]
            .iter()
            .all(|p| [&first, &second].contains(&&Some((*p).clone())))
    );
    send_opening(&mut app, FindReplaceMsg::PreviousRequested);
    assert_eq!(active(&app), first);
}

fn deliver(app: &mut Signex, generation: u64, prep: ReplacePrep) {
    send(
        app,
        FindReplaceMsg::ProjectReplacePrepared {
            generation,
            result: Arc::new(Ok(prep)),
        },
    );
}

fn set_replacement(app: &mut Signex, text: &str) {
    send(app, FindReplaceMsg::ReplacementChanged(text.into()));
}

fn make_newer_minor(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap();
    let newer = text.replacen("format = \"snxsch/1.1\"", "format = \"snxsch/1.99\"", 1);
    assert_ne!(text, newer, "the header was rewritten");
    std::fs::write(path, newer).unwrap();
}

#[test]
fn a_document_opened_mid_flight_refuses_the_whole_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    let (generation, prep) = app.prepare_project_replace_blocking(matches).unwrap();

    // The child is opened and edited while the disk was being read.
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let label = app.document_state.engines[&child].document().labels[0].uuid;
    assert!(app.apply_engine_command(
        signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "EDITED".into(),
        },
        true,
        true,
    ));
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert_eq!(
        first_label(&app, &child),
        "EDITED",
        "the edit was not overwritten"
    );
    assert!(
        app.document_state.undo_groups.is_empty(),
        "no group was made"
    );
    assert!(caught.said("Replace cancelled: a document changed"));
    assert!(app.ui_state.find_replace.replace_job.is_none());
}

#[test]
fn closing_the_project_mid_flight_cancels_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    let (generation, prep) = app.prepare_project_replace_blocking(matches).unwrap();
    assert!(app.ui_state.find_replace.is_busy());

    let project_id = app.document_state.projects[0].id;
    let result = app.resolve_sheet_refs_blocking();
    let caught = OwnLines::begin();
    let _ = app.update(crate::app::Message::Project(
        crate::app::ProjectMsg::CloseRefsResolved { project_id, result },
    ));
    assert!(app.document_state.projects.is_empty(), "the project closed");
    assert!(
        !app.ui_state.find_replace.is_busy(),
        "the job was cancelled"
    );
    assert!(caught.said("Replace cancelled: the project was closed"));

    deliver(&mut app, generation, prep);
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(app.document_state.undo_groups.is_empty());
}

#[test]
fn a_double_replace_all_replaces_once_and_a_stale_prepared_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");
    send(&mut app, FindReplaceMsg::ReplaceAll);
    let live = app
        .ui_state
        .find_replace
        .replace_job
        .clone()
        .expect("a job");
    send(&mut app, FindReplaceMsg::ReplaceAll);
    assert_eq!(
        app.ui_state
            .find_replace
            .replace_job
            .as_ref()
            .map(|j| j.generation),
        Some(live.generation),
        "the second click did not start another job"
    );

    // An answer to some older job does not steal the live one.
    deliver(
        &mut app,
        live.generation - 1,
        ReplacePrep {
            hierarchy: None,
            loaded: Default::default(),
            unreadable: Vec::new(),
        },
    );
    assert!(app.ui_state.find_replace.replace_job.is_some());

    let matches = app
        .ui_state
        .find_replace
        .replace_job
        .take()
        .unwrap()
        .matches;
    app.run_project_replace_blocking(matches);
    assert_eq!(first_label(&app, &child), "X");
    assert_eq!(
        app.document_state.undo_groups.len(),
        1,
        "one group, replaced once"
    );
}

#[test]
fn undo_of_a_replace_that_parked_a_closed_sheet_refuses_the_redo() {
    let (mut app, _dir, top, child) = after_replace();
    assert!(app.document_state.is_document_dirty(&child));

    undo(&mut app);
    assert_parked_child_back_on_disk(&app, &child);
    assert_eq!(first_label(&app, &top), "TOP_NET");

    // The parked sheet's history went with its engine, so the group cannot be
    // redone whole; nothing moves and the user is told.
    let caught = OwnLines::begin();
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Redo));
    assert_eq!(first_label(&app, &top), "TOP_NET");
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(caught.said("Cannot redo the project-wide replace"));
}

#[test]
fn a_result_added_after_the_scan_is_left_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "top_net");
    let mut extra = app.document_state.engines[&top].document().labels[0].clone();
    extra.uuid = uuid::Uuid::now_v7();
    extra.text = "EXTRA_TOP_NET".into();
    assert!(app.apply_engine_command(
        signex_engine::Command::PlaceLabel { label: extra },
        true,
        true,
    ));
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    app.run_project_replace_blocking(matches);

    let texts: Vec<String> = app.document_state.engines[&top]
        .document()
        .labels
        .iter()
        .map(|l| l.text.clone())
        .collect();
    assert!(texts.contains(&"X".to_string()), "{texts:?}");
    assert!(texts.contains(&"EXTRA_TOP_NET".to_string()), "{texts:?}");
}

#[test]
fn a_shown_result_that_changed_since_the_search_is_reported_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "top_net");
    let label = app.document_state.engines[&top].document().labels[0].uuid;
    assert!(app.apply_engine_command(
        signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "VCC".into(),
        },
        true,
        true,
    ));
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    let caught = OwnLines::begin();
    app.run_project_replace_blocking(matches);

    assert_eq!(first_label(&app, &top), "VCC");
    assert!(caught.said("1 result changed since the search and was left alone"));
}

#[test]
fn a_shown_result_whose_rewrite_is_a_no_op_is_not_reported_as_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "top_net");
    // The label already spells the replacement: shown, still there, nothing to do.
    set_replacement(&mut app, "TOP_NET");
    let matches = app.ui_state.find_replace.matches.clone();
    let (_generation, prep) = app
        .prepare_project_replace_blocking(matches)
        .expect("a prepared replace");
    let job = app
        .ui_state
        .find_replace
        .replace_job
        .clone()
        .expect("a job");
    let listed = job.matches[0].sheet.clone().expect("a project hit");

    let SheetReplace {
        commands,
        replaced: hits,
        left_alone,
        ..
    } = super::project_replace::live_replacement(
        &app.document_state.engines[&top],
        &job,
        &prep,
        &top,
        &listed,
    );

    assert!(commands.is_empty() && hits == 0, "nothing to rewrite");
    assert_eq!(left_alone, 0, "a no-op rewrite is not a stale result");
}

#[test]
fn read_only_and_unreadable_sheets_are_skipped_by_the_scan_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    make_newer_minor(&child);
    let caught = OwnLines::begin();
    project_search(&mut app, "child_net");
    assert!(app.ui_state.find_replace.matches.is_empty());
    assert!(
        app.ui_state
            .find_replace
            .skipped_note
            .as_deref()
            .is_some_and(|n| n.contains("child.snxsch") && n.contains("read-only"))
    );
    assert!(caught.said("Find: not searched, read-only"));

    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    std::fs::write(&child, "not a sheet").unwrap();
    project_search(&mut app, "child_net");
    assert!(app.ui_state.find_replace.matches.is_empty());
    assert!(caught.said("Find: not searched, could not be parsed"));
}

#[test]
fn read_only_and_unreadable_sheets_are_skipped_by_the_replace_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    make_newer_minor(&child);
    let caught = OwnLines::begin();
    app.run_project_replace_blocking(matches);
    assert!(
        !app.document_state.engines.contains_key(&child),
        "no engine left behind"
    );
    assert!(caught.said("Replace: left unchanged, read-only"));

    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    std::fs::write(&child, "not a sheet").unwrap();
    app.run_project_replace_blocking(matches);
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(caught.said("Replace: skipped, could not be parsed"));
}

#[test]
fn a_root_sheet_designator_replace_writes_the_reference() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);

    replace_in_project(&mut app, "r_top", "R_NEW");

    let symbol = &app.document_state.engines[&top].document().symbols[0];
    assert_eq!(symbol.reference, "R_NEW");
    assert!(
        symbol.instances.is_empty(),
        "the root chain carries no entries"
    );
}

#[test]
fn a_singly_placed_sheet_designator_replace_writes_reference_and_drops_the_entry() {
    use crate::app::runtime::designators_tests::placed_once_with_an_entry;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _top, child) = placed_once_with_an_entry(&dir);

    replace_in_project(&mut app, "R7", "R9");

    let symbol = &app.document_state.engines[&child].document().symbols[0];
    assert_eq!(symbol.reference, "R9");
    assert!(
        symbol.instances.is_empty(),
        "the placement's entry is dropped"
    );
}

#[test]
fn sheet_scope_replace_only_touches_the_active_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    substring_search(&mut app);
    send(&mut app, FindReplaceMsg::QueryChanged("net".into()));
    send(&mut app, FindReplaceMsg::ReplacementChanged("X".into()));
    assert_eq!(
        app.ui_state.find_replace.matches.len(),
        1,
        "the active sheet only"
    );

    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(first_label(&app, &top), "TOP_X");
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(
        app.document_state.undo_groups.is_empty(),
        "sheet scope is no group"
    );
    undo(&mut app);
    assert_eq!(first_label(&app, &top), "TOP_NET");
}

#[test]
fn sheet_scope_replace_ignores_results_left_over_from_another_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "net");
    // Back to sheet scope without a refresh: the list still names the child.
    app.ui_state.find_replace.scope = FindScope::Sheet;
    app.ui_state.find_replace.replacement = "X".into();
    app.ui_state
        .find_replace
        .matches
        .retain(|m| m.sheet.as_deref() == Some(child.as_path()));

    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(first_label(&app, &top), "TOP_NET");
    assert!(!app.document_state.engines.contains_key(&child));
}

#[test]
fn f3_and_shift_f3_resolve_to_next_and_previous() {
    use crate::app::command::bridge::core_to_message as resolve;
    let command = |id: &str| crate::keymap::AppCommandId::new(id).expect("a catalog id");
    assert!(matches!(
        resolve(
            &command("find_next"),
            &crate::app::command::CommandArgs::none()
        ),
        Some(crate::app::Message::FindReplaceMsg(
            FindReplaceMsg::NextRequested
        ))
    ));
    assert!(matches!(
        resolve(
            &command("find_previous"),
            &crate::app::command::CommandArgs::none()
        ),
        Some(crate::app::Message::FindReplaceMsg(
            FindReplaceMsg::PreviousRequested
        ))
    ));
}

/// A prepared replace of the closed child's label, ready to deliver.
fn prepared_child_replace(app: &mut Signex) -> (u64, ReplacePrep) {
    project_search(app, "child_net");
    set_replacement(app, "X");
    let matches = app.ui_state.find_replace.matches.clone();
    app.prepare_project_replace_blocking(matches)
        .expect("a prepared replace")
}

#[test]
fn open_edit_save_close_mid_flight_refuses_the_replace_and_keeps_the_saved_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    let (generation, prep) = prepared_child_replace(&mut app);

    // While the disk was being read: the child is opened, edited, saved and
    // closed again, so no engine holds it and the disk has the user's edit.
    assert!(app.open_or_focus_sheet_path(child.clone()));
    let label = app.document_state.engines[&child].document().labels[0].uuid;
    assert!(app.apply_engine_command(
        signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "USER_SAVED_EDIT".into(),
        },
        true,
        true,
    ));
    let revision = {
        let engine = app.document_state.engines.get_mut(&child).unwrap();
        engine.save().expect("save");
        engine.revision()
    };
    let saved_bytes = crate::app::state::CommitBytes {
        bytes: std::sync::Arc::new(std::fs::read(&child).unwrap()),
        sequence: 1,
        asked_by: None,
    };
    app.mark_saved(&child, revision, saved_bytes);
    let idx = app
        .document_state
        .tabs
        .iter()
        .position(|t| t.path == child)
        .expect("the child's tab");
    let _ = app.close_tab_now(idx);
    assert!(!app.document_state.engines.contains_key(&child), "closed");
    let saved = std::fs::read(&child).unwrap();

    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a document changed"));
    assert!(
        !app.document_state.engines.contains_key(&child),
        "nothing installed"
    );
    assert!(app.document_state.undo_groups.is_empty());
    assert_eq!(
        std::fs::read(&child).unwrap(),
        saved,
        "the user's edit is on disk"
    );
    assert!(
        String::from_utf8_lossy(&saved).contains("USER_SAVED_EDIT"),
        "and it is the edit"
    );
}

/// The child with an unannotated symbol, so Annotate parks it numbered.
fn child_annotate_will_number(child: &Path) -> String {
    let mut sheet =
        crate::app::handlers::menu::export::tests::sheet_with_net("R?", "CHILD_NET", &[]);
    sheet.labels[0].label_type = signex_types::schematic::LabelType::Net;
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .unwrap();
    std::fs::write(child, &text).unwrap();
    text
}

fn child_reference(app: &Signex, child: &Path) -> String {
    app.document_state.engines[child].document().symbols[0]
        .reference
        .clone()
}

#[test]
fn an_annotate_that_parks_the_sheet_refuses_a_replace_prepared_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    let text = child_annotate_will_number(&child);
    let (generation, prep) = prepared_child_replace(&mut app);

    let task = app.handle_annotate(signex_engine::AnnotateMode::Incremental);
    crate::app::path_ops::settle_task(&mut app, task);
    let numbered = child_reference(&app, &child);
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a document changed"));
    assert!(!numbered.ends_with('?'), "{numbered}");
    assert_eq!(
        child_reference(&app, &child),
        numbered,
        "the parked numbering stays"
    );
    assert_eq!(
        std::fs::read(&child).unwrap(),
        text.as_bytes(),
        "Annotate leaves the file for the user's save"
    );
}

#[test]
fn parking_an_annotated_sheet_moves_the_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    child_annotate_will_number(&child);
    let read = app.handle_annotate(signex_engine::AnnotateMode::Incremental);
    let message = crate::persist::run_task::outputs(read).remove(0);
    let before = app.document_state.documents_epoch;

    let _refresh = app.update(message);

    assert_ne!(
        app.document_state.documents_epoch, before,
        "a read in flight must be out of date once the sheet is parked"
    );
}

#[test]
fn a_replace_never_overwrites_a_sheet_annotate_parked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    child_annotate_will_number(&child);
    let (generation, prep) = prepared_child_replace(&mut app);
    let task = app.handle_annotate(signex_engine::AnnotateMode::Incremental);
    crate::app::path_ops::settle_task(&mut app, task);
    let numbered = child_reference(&app, &child);
    // Leave only the sheet-held check standing: the epoch alone would cancel.
    let epoch = app.document_state.documents_epoch;
    app.ui_state
        .find_replace
        .replace_job
        .as_mut()
        .expect("replace in flight")
        .epoch = epoch;

    deliver(&mut app, generation, prep);

    assert_eq!(
        child_reference(&app, &child),
        numbered,
        "an engine from pre-Annotate bytes would replace the numbering"
    );
}

#[test]
fn deleting_a_sheet_mid_flight_refuses_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    let (generation, prep) = prepared_child_replace(&mut app);

    // Removed behind the replace's back (the Remove dialog itself now refuses
    // a sheet that another sheet places, #1618).
    let epoch = app.document_state.documents_epoch;
    std::fs::remove_file(&child).unwrap();
    // The tail of a confirmed Delete: forget the held documents, which must
    // also mark the epoch the in-flight replace compares against.
    let fold = crate::app::state::scope::CaseFold::host_default();
    let _ = app.drop_deleted_documents(&child, fold);
    assert_ne!(app.document_state.documents_epoch, epoch, "the epoch moved");
    assert!(!child.exists(), "the file was deleted");
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a document changed"));
    assert!(
        !app.document_state.engines.contains_key(&child),
        "not resurrected"
    );
    assert!(!child.exists());
}

#[test]
fn renaming_a_closed_sheet_mid_flight_refuses_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, child) = placed_twice_on_disk(&dir);
    let (generation, prep) = prepared_child_replace(&mut app);

    app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
        project_id: None,
        target_path: child.clone(),
        tree_path: vec![0, 0],
        buffer: "power.snxsch".into(),
        error: None,
        is_project_rename: false,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));

    crate::test_adapter::saves_to_disk(&mut app);
    let before = app.document_state.documents_epoch;
    let rename = app.update(crate::app::Message::Rename(crate::app::RenameMsg::Submit));
    assert_ne!(
        app.document_state.documents_epoch, before,
        "a rename invalidates in-flight reads as it starts"
    );
    // The move runs on a worker (#859); its completion lands next.
    for message in crate::persist::run_task::outputs(rename) {
        let _follow_up = app.update(message);
    }
    let renamed = dir.path().join("power.snxsch");
    assert!(renamed.exists() && !child.exists(), "the file moved");
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a document changed"));
    assert!(
        !app.document_state.engines.contains_key(&child),
        "no engine at the old path"
    );
    assert!(!child.exists(), "the old file is not recreated");
}

#[test]
fn a_rolled_back_replace_restores_both_sheets_and_leaves_no_redo() {
    use super::project_replace::REPLACE_RULES;
    use crate::app::state::sheet_group::SheetGroupRun;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, root_sheet, child) = placed_twice_on_disk(&dir);
    let sheet =
        signex_types::format::SnxSchematic::parse(&std::fs::read_to_string(&child).unwrap())
            .unwrap()
            .sheet;
    app.document_state.insert_engine(
        child.clone(),
        signex_engine::Engine::new_with_path(sheet, Some(child.clone())).unwrap(),
    );
    let mut run = SheetGroupRun::new(app.mint_undo_group(), REPLACE_RULES);
    for (path, tabless) in [(&root_sheet, false), (&child, true)] {
        let label = app.document_state.engines[path].document().labels[0].uuid;
        let commands = vec![signex_engine::Command::UpdateText {
            target: signex_engine::TextTarget::Label(label),
            value: "REPLACED".into(),
        }];
        let ran = app.run_group_sheet(&mut run, "Replace", path, tabless, commands);
        assert_eq!(ran, Ok(true));
        assert_eq!(first_label(&app, path), "REPLACED");
    }

    app.put_group_back(run, "Replace");

    assert_eq!(first_label(&app, &root_sheet), "TOP_NET");
    assert_eq!(
        app.document_state.engines[&root_sheet].next_redo_group(),
        None
    );
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the tabless engine is gone"
    );
}

/// `top` places `child` once (the second placement of the fixture is deleted),
/// then a designator Replace of the child's `R1` is prepared. Returns the
/// removed second placement so a test can put it back.
fn prepared_single_instance_replace(
    app: &mut Signex,
    top: &Path,
) -> (u64, ReplacePrep, signex_types::schematic::ChildSheet) {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let second = app.document_state.engines[top]
        .document()
        .child_sheets
        .iter()
        .find(|cs| cs.uuid == uuid::Uuid::from_u128(PLACEMENT_B))
        .cloned()
        .expect("the second placement");
    assert!(app.apply_engine_command(
        signex_engine::Command::DeleteSelection {
            items: vec![SelectedItem::new(second.uuid, SelectedKind::ChildSheet)],
        },
        true,
        true,
    ));
    project_search(app, "R1");
    set_replacement(app, "R7");
    let matches = app.ui_state.find_replace.matches.clone();
    let (generation, prep) = app.prepare_project_replace_blocking(matches).unwrap();
    (generation, prep, second)
}

#[test]
fn a_second_instance_placed_mid_flight_refuses_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let (generation, prep, second) = prepared_single_instance_replace(&mut app, &top);
    let before = app.document_state.documents_epoch;

    // While the unopened child was being read, its second placement returns,
    // by a route that leaves the epoch alone (an edit made straight on the
    // open parent's engine; the session round trip of a gateway edit bumps it).
    app.document_state
        .engines
        .get_mut(&top)
        .unwrap()
        .execute(signex_engine::Command::PlaceChildSheet {
            child_sheet: second,
        })
        .unwrap();
    assert_eq!(
        app.document_state.documents_epoch, before,
        "placing a sheet symbol does not move the epoch"
    );
    let on_disk = std::fs::read(&child).unwrap();
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a sheet symbol was placed"));
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(app.document_state.undo_groups.is_empty());
    assert_eq!(std::fs::read(&child).unwrap(), on_disk);
}

#[test]
fn renaming_a_sheet_symbol_mid_flight_refuses_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let (generation, prep, _second) = prepared_single_instance_replace(&mut app, &top);

    app.document_state
        .engines
        .get_mut(&top)
        .unwrap()
        .execute(signex_engine::Command::ModifyChildSheet {
            sheet_id: uuid::Uuid::from_u128(PLACEMENT_A),
            name: Some("Renamed".into()),
            filename: None,
        })
        .unwrap();
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said("Replace cancelled: a sheet symbol was placed"));
    assert!(!app.document_state.engines.contains_key(&child));
    assert!(app.document_state.undo_groups.is_empty());
}

#[test]
fn the_sheet_symbol_warning_has_no_runs_of_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    let (generation, prep, _second) = prepared_single_instance_replace(&mut app, &top);

    app.document_state
        .engines
        .get_mut(&top)
        .unwrap()
        .execute(signex_engine::Command::ModifyChildSheet {
            sheet_id: uuid::Uuid::from_u128(PLACEMENT_A),
            name: Some("Renamed".into()),
            filename: None,
        })
        .unwrap();
    let caught = OwnLines::begin();
    deliver(&mut app, generation, prep);

    assert!(caught.said(
        "while the sheets were being read, so the designators' instances may differ. Nothing was changed"
    ));
}

#[test]
fn an_unchanged_hierarchy_still_applies_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let (generation, prep, _second) = prepared_single_instance_replace(&mut app, &top);

    deliver(&mut app, generation, prep);

    assert!(app.document_state.engines.contains_key(&child), "applied");
    assert!(!app.document_state.undo_groups.is_empty());
}

/// A rename of a sheet open in another project holds nothing this Replace
/// reads, so it does not refuse it (#859 review).
#[test]
fn a_rename_of_another_projects_open_sheet_does_not_refuse_the_replace() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _root, _child) = placed_twice_on_disk(&dir);
    let other = tempfile::tempdir().unwrap();
    let elsewhere = other.path().join("other.snxsch");
    app.document_state.insert_engine(
        elsewhere.clone(),
        signex_engine::Engine::new_with_path(Default::default(), Some(elsewhere.clone())).unwrap(),
    );
    app.document_state.pending_path_ops.begin(
        crate::app::path_ops::PathOpKind::Rename,
        vec![elsewhere, other.path().join("moved.snxsch")],
        crate::app::state::scope::CaseFold::PRESERVE,
    );
    project_search(&mut app, "child_net");
    set_replacement(&mut app, "X");

    let _read = app.update(crate::app::Message::FindReplaceMsg(
        FindReplaceMsg::ReplaceAll,
    ));

    assert!(
        app.document_view.error_notice.is_none(),
        "refused: {:?}",
        app.document_view.error_notice
    );
    assert!(
        app.ui_state.find_replace.is_busy(),
        "the replace read started"
    );
}

/// A locked label is skipped and named; the rest of the project is replaced
/// (it used to abort the whole run).
#[test]
fn project_replace_skips_a_locked_label_and_replaces_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, parent, child) = placed_twice_on_disk(&dir);
    let label = app.document_state.engines[&parent].document().labels[0].uuid;
    app.document_state
        .engines
        .get_mut(&parent)
        .unwrap()
        .execute(signex_engine::Command::SetItemLocked {
            item: signex_types::schematic::SelectedItem::new(
                label,
                signex_types::schematic::SelectedKind::Label,
            ),
            locked: true,
        })
        .unwrap();

    let caught = OwnLines::begin();
    replace_in_project(&mut app, "net", "X");

    assert_eq!(
        first_label(&app, &parent),
        "TOP_NET",
        "the locked label stayed"
    );
    assert_eq!(
        first_label(&app, &child),
        "CHILD_X",
        "the other sheet changed"
    );
    assert!(caught.said("locked object(s): label TOP_NET"));
    assert!(!caught.said("Nothing was replaced"));
}

#[test]
fn project_replace_leaves_the_erc_results_stale() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    app.document_state.erc.violations_by_path.insert(
        top,
        vec![signex_erc::Violation::new(
            signex_erc::RuleId::builtin(signex_erc::RuleKind::UnusedPin),
            signex_erc::RuleKind::UnusedPin,
            signex_erc::Severity::Warning,
            "Unused pin",
            signex_types::schematic::Point::new(0.0, 0.0),
        )],
    );
    app.document_state.erc.epoch = app.document_state.sheet_edit_epoch;
    assert!(!app.erc_results_stale());
    replace_in_project(&mut app, "net", "X");
    assert!(app.erc_results_stale());
}

/// `top` is open and `child` is a saved, cached engine whose label is the
/// only one holding `CHILD`.
fn with_saved_cached_child() -> (Signex, tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    let sheet =
        signex_types::format::SnxSchematic::parse(&std::fs::read_to_string(&child).unwrap())
            .unwrap()
            .sheet;
    let mut engine = signex_engine::Engine::new_with_path(sheet, Some(child.clone())).unwrap();
    engine.mark_saved();
    app.document_state.insert_engine(child.clone(), engine);
    (app, dir, top, child)
}

#[test]
fn a_replace_on_a_non_active_sheet_marks_the_erc_results_stale() {
    let (mut app, _dir, top, child) = with_saved_cached_child();
    app.document_state.erc.violations_by_path.insert(
        top,
        vec![signex_erc::Violation::new(
            signex_erc::RuleId::builtin(signex_erc::RuleKind::UnusedPin),
            signex_erc::RuleKind::UnusedPin,
            signex_erc::Severity::Warning,
            "Unused pin",
            signex_types::schematic::Point::new(0.0, 0.0),
        )],
    );
    app.document_state.erc.epoch = app.document_state.sheet_edit_epoch;
    assert!(!app.erc_results_stale());
    replace_in_project(&mut app, "child", "Y");
    assert_eq!(first_label(&app, &child), "Y_NET");
    assert!(app.erc_results_stale());
}

#[test]
fn undoing_a_replace_on_a_cached_sheet_makes_it_clean_again() {
    let (mut app, _dir, _top, child) = with_saved_cached_child();
    replace_in_project(&mut app, "child", "Y");
    assert!(app.document_state.is_document_dirty(&child));
    assert!(app.open_or_focus_sheet_path(child.clone()));
    undo(&mut app);
    assert_eq!(first_label(&app, &child), "CHILD_NET");
    assert!(
        !app.document_state.is_document_dirty(&child),
        "back at the save point"
    );
}

// ---- #2525: match options and the include boxes ----

/// `placed_twice_on_disk` with net labels `texts` added to the open top
/// sheet; returns their ids in order.
fn top_with_labels(texts: &[&str]) -> (Signex, tempfile::TempDir, PathBuf, Vec<uuid::Uuid>) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    let engine = app.document_state.engines.get_mut(&top).unwrap();
    let mut sheet = engine.document().clone();
    let mut ids = Vec::new();
    for (n, text) in texts.iter().enumerate() {
        let label = signex_types::schematic::Label::new(
            *text,
            signex_types::schematic::Point::new(10.0 * (n as f64 + 1.0), 40.0),
            signex_types::schematic::LabelType::Net,
        );
        ids.push(label.uuid);
        sheet.labels.push(label);
    }
    engine.set_document(sheet);
    (app, dir, top, ids)
}

fn label_text(app: &Signex, path: &Path, id: uuid::Uuid) -> String {
    app.document_state.engines[path]
        .document()
        .labels
        .iter()
        .find(|l| l.uuid == id)
        .map(|l| l.text.clone())
        .unwrap()
}

/// The include-box click on result `index`, as the view sends it.
fn include_toggled(app: &Signex, index: usize) -> FindReplaceMsg {
    FindReplaceMsg::ResultIncludeToggled(app.ui_state.find_replace.matches[index].key())
}

/// The index of the result on label `id`.
fn result_of(app: &Signex, id: uuid::Uuid) -> usize {
    app.ui_state
        .find_replace
        .matches
        .iter()
        .position(|m| m.hit.item.uuid == id)
        .expect("the label is a result")
}

#[test]
fn whole_word_is_on_when_the_dialog_opens() {
    let (mut app, _dir, _top, ids) = top_with_labels(&["VOUT", "VOUT_3V3", "VOUT_SENSE"]);
    assert!(app.ui_state.find_replace.options.whole_word);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT".into()));
    let found: Vec<_> = app
        .ui_state
        .find_replace
        .matches
        .iter()
        .map(|m| m.hit.item.uuid)
        .collect();
    assert_eq!(found, [ids[0]]);

    send(&mut app, FindReplaceMsg::WholeWordToggled);
    assert_eq!(app.ui_state.find_replace.matches.len(), 3);
    send(&mut app, FindReplaceMsg::MatchCaseToggled);
    send(&mut app, FindReplaceMsg::QueryChanged("vout".into()));
    assert!(app.ui_state.find_replace.matches.is_empty(), "case matters");
}

#[test]
fn an_invalid_regex_lists_nothing_and_replaces_nothing() {
    let (mut app, _dir, top, ids) = top_with_labels(&["VOUT"]);
    send(&mut app, FindReplaceMsg::RegexToggled);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT(".into()));
    assert!(app.ui_state.find_replace.find_query().is_err());
    assert!(app.ui_state.find_replace.matches.is_empty());
    send(&mut app, FindReplaceMsg::ReplacementChanged("X".into()));
    send(&mut app, FindReplaceMsg::ReplaceAll);
    assert_eq!(label_text(&app, &top, ids[0]), "VOUT");
}

#[test]
fn an_excluded_row_survives_replace_all() {
    let (mut app, _dir, top, ids) = top_with_labels(&["VOUT", "VOUT", "VOUT_3V3"]);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT".into()));
    send(
        &mut app,
        FindReplaceMsg::ReplacementChanged("VOUT_A".into()),
    );
    assert_eq!(app.ui_state.find_replace.matches.len(), 2);
    let kept = result_of(&app, ids[1]);
    let toggled = include_toggled(&app, kept);
    send(&mut app, toggled);
    assert!(!app.ui_state.find_replace.is_included(kept));
    assert_eq!(app.ui_state.find_replace.included_count(), 1);

    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(label_text(&app, &top, ids[0]), "VOUT_A");
    assert_eq!(label_text(&app, &top, ids[1]), "VOUT", "the excluded row");
    assert_eq!(
        label_text(&app, &top, ids[2]),
        "VOUT_3V3",
        "not a whole word"
    );
    // The refreshed list still holds the excluded row, still cleared.
    let kept = result_of(&app, ids[1]);
    assert!(!app.ui_state.find_replace.is_included(kept));
}

/// A rescan between the draw and the click moves the rows; the click still
/// clears the row the user saw, and Replace All leaves that row alone.
#[test]
fn an_include_click_after_a_rescan_clears_the_row_it_was_drawn_for() {
    let (mut app, _dir, top, ids) = top_with_labels(&["VOUT", "VOUT", "VOUT"]);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT".into()));
    send(
        &mut app,
        FindReplaceMsg::ReplacementChanged("VOUT_A".into()),
    );
    let drawn_at = result_of(&app, ids[1]);
    // The view built the box's message from the list it drew.
    let click = include_toggled(&app, drawn_at);

    // A new hit lands ahead of it and the list is read again.
    let engine = app.document_state.engines.get_mut(&top).unwrap();
    let mut sheet = engine.document().clone();
    let added = signex_types::schematic::Label::new(
        "VOUT",
        signex_types::schematic::Point::new(1.0, 1.0),
        signex_types::schematic::LabelType::Net,
    );
    let added_id = added.uuid;
    sheet.labels.insert(0, added);
    engine.set_document(sheet);
    app.refresh_find_matches_now();
    assert_ne!(
        result_of(&app, ids[1]),
        drawn_at,
        "the rescan moved the row the box was drawn for"
    );

    send(&mut app, click);
    assert!(
        !app.ui_state
            .find_replace
            .is_included(result_of(&app, ids[1]))
    );
    assert_eq!(app.ui_state.find_replace.included_count(), 3);

    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(label_text(&app, &top, ids[1]), "VOUT", "the cleared row");
    for id in [added_id, ids[0], ids[2]] {
        assert_eq!(label_text(&app, &top, id), "VOUT_A");
    }
}

#[test]
fn replace_all_with_exclusions_is_one_undo_step() {
    let (mut app, _dir, top, ids) = top_with_labels(&["VOUT", "VOUT", "VOUT", "VOUT_3V3"]);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT".into()));
    send(
        &mut app,
        FindReplaceMsg::ReplacementChanged("VOUT_A".into()),
    );
    let kept = result_of(&app, ids[1]);
    let toggled = include_toggled(&app, kept);
    send(&mut app, toggled);
    send(&mut app, FindReplaceMsg::ReplaceAll);
    let texts =
        |app: &Signex| -> Vec<String> { ids.iter().map(|id| label_text(app, &top, *id)).collect() };
    assert_eq!(texts(&app), ["VOUT_A", "VOUT", "VOUT_A", "VOUT_3V3"]);

    undo(&mut app);

    assert_eq!(
        texts(&app),
        ["VOUT", "VOUT", "VOUT", "VOUT_3V3"],
        "one undo puts back every replaced row"
    );
}

#[test]
fn the_include_set_resets_when_the_query_options_or_scope_change() {
    let (mut app, _dir, _top, ids) = top_with_labels(&["VOUT", "VOUT"]);
    let clear_first = |app: &mut Signex| {
        send(app, FindReplaceMsg::QueryChanged("VOUT".into()));
        let index = result_of(app, ids[0]);
        let toggled = include_toggled(app, index);
        send(app, toggled);
        assert_eq!(app.ui_state.find_replace.included_count(), 1);
    };

    clear_first(&mut app);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT ".into()));
    assert!(app.ui_state.find_replace.excluded.is_empty(), "query");
    assert_eq!(app.ui_state.find_replace.included_count(), 2);

    for change in [
        FindReplaceMsg::MatchCaseToggled,
        FindReplaceMsg::WholeWordToggled,
        FindReplaceMsg::RegexToggled,
    ] {
        clear_first(&mut app);
        send(&mut app, change.clone());
        assert!(app.ui_state.find_replace.excluded.is_empty(), "{change:?}");
        send(&mut app, change);
    }

    clear_first(&mut app);
    send(&mut app, FindReplaceMsg::ScopeChanged(FindScope::Project));
    assert!(app.ui_state.find_replace.excluded.is_empty(), "scope");

    // A second click on the box puts the row back.
    send(&mut app, FindReplaceMsg::ScopeChanged(FindScope::Sheet));
    clear_first(&mut app);
    let index = result_of(&app, ids[0]);
    let toggled = include_toggled(&app, index);
    send(&mut app, toggled);
    assert_eq!(app.ui_state.find_replace.included_count(), 2);
}

#[test]
fn a_project_replace_job_holds_only_the_included_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    project_search(&mut app, "net");
    send(&mut app, FindReplaceMsg::ReplacementChanged("X".into()));
    let on_child = app
        .ui_state
        .find_replace
        .matches
        .iter()
        .position(|m| m.sheet.as_deref() == Some(child.as_path()))
        .expect("a child result");
    let toggled = include_toggled(&app, on_child);
    send(&mut app, toggled);

    send(&mut app, FindReplaceMsg::ReplaceAll);

    let job = app
        .ui_state
        .find_replace
        .replace_job
        .clone()
        .expect("the replace waits on the disk");
    assert!(
        job.matches
            .iter()
            .all(|m| m.sheet.as_deref() != Some(child.as_path())),
        "the excluded child row is not in the job"
    );
    let included = app.ui_state.find_replace.included_matches();
    app.ui_state.find_replace.replace_job = None;
    app.run_project_replace_blocking(included);
    assert_eq!(first_label(&app, &top), "TOP_X");
    assert!(
        !app.document_state.engines.contains_key(&child),
        "the excluded closed sheet is not touched"
    );
}

#[test]
fn the_mode_switch_changes_the_mode_in_place() {
    let (mut app, _dir, _top, _ids) = top_with_labels(&["VOUT"]);
    send(&mut app, FindReplaceMsg::QueryChanged("VOUT".into()));
    send(&mut app, FindReplaceMsg::ModeChanged(true));
    assert!(app.ui_state.find_replace.replace_mode);
    assert_eq!(app.ui_state.find_replace.matches.len(), 1, "results kept");
    send(&mut app, FindReplaceMsg::ModeChanged(false));
    assert!(!app.ui_state.find_replace.replace_mode);
}

fn enter(modifiers: iced::keyboard::Modifiers) -> iced::keyboard::Event {
    let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter);
    iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

/// Mockup row 67: in Find mode Enter is Next and Shift+Enter is Previous,
/// the footer's two buttons; in Replace mode, or with the dialog closed,
/// Enter steps nothing.
#[test]
fn enter_and_shift_enter_step_the_find_results() {
    use iced::keyboard::Modifiers;
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = app.ui_state.main_window_id.expect("the main window");
    let step = |app: &Signex, modifiers| match app.route_key_for_test(main, &enter(modifiers)) {
        Some(crate::app::Message::FindReplaceMsg(FindReplaceMsg::NextRequested)) => Some(true),
        Some(crate::app::Message::FindReplaceMsg(FindReplaceMsg::PreviousRequested)) => Some(false),
        _ => None,
    };
    assert_eq!(step(&app, Modifiers::empty()), None, "closed: no step");
    app.ui_state.find_replace.open = true;
    assert_eq!(step(&app, Modifiers::empty()), Some(true), "Enter: Next");
    assert_eq!(
        step(&app, Modifiers::SHIFT),
        Some(false),
        "Shift+Enter: Previous"
    );
    assert_eq!(step(&app, Modifiers::CTRL), None);
    app.ui_state.find_replace.replace_mode = true;
    assert_eq!(
        step(&app, Modifiers::empty()),
        None,
        "Replace mode keeps Enter"
    );
}

/// Mockup row 67: Enter steps Find only in the window that paints the
/// dialog, and not while another dialog is painted above it there.
#[test]
fn enter_steps_find_only_where_the_dialog_is_in_front() {
    use iced::keyboard::Modifiers;
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let main = app.ui_state.main_window_id.expect("the main window");
    let tab = iced::window::Id::unique();
    app.ui_state.windows.insert(
        tab,
        crate::app::state::WindowKind::UndockedTab {
            path: PathBuf::from("/tmp/sheet.snxsch"),
            title: "sheet".to_string(),
        },
    );
    let steps = |app: &Signex, window| {
        matches!(
            app.route_key_for_test(window, &enter(Modifiers::empty())),
            Some(crate::app::Message::FindReplaceMsg(
                FindReplaceMsg::NextRequested
            ))
        )
    };
    app.ui_state.find_replace.open = true;
    assert!(steps(&app, main), "opened in the main window: steps there");
    assert!(!steps(&app, tab), "a tab window that shows no Find");
    app.ui_state.find_replace.window = Some(tab);
    assert!(steps(&app, tab), "opened in the tab window: steps there");
    assert!(!steps(&app, main), "the main window shows no Find now");
    app.ui_state.find_replace.window = None;
    app.ui_state.passive_calculator_open = true;
    assert!(!steps(&app, main), "a dialog above Find keeps Enter");
}
