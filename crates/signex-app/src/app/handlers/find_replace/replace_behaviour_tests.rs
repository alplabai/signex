//! What Replace does on sheets, driven through the dialog's messages: the
//! new text, the designator's placement, locked objects and held sheets.

use std::path::{Path, PathBuf};

use signex_engine::{Command, MatchOptions};
use signex_types::schematic::{InstancePath, SelectedItem, SelectedKind, Symbol};
use uuid::Uuid;

use crate::app::command::queries::tests::{app_with, path};
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::current_placement::{
    PLACEMENT_B, placed_twice_on_disk,
};
use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::runtime::designators_tests::placed_once_with_an_entry;
use crate::app::{EditMsg, Message, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::find_replace::{FindReplaceMsg, FindScope};

const REGEX: MatchOptions = MatchOptions {
    regex: true,
    ..MatchOptions::WHOLE_WORD
};

fn send(app: &mut Signex, msg: FindReplaceMsg) {
    let _ = app.update(Message::FindReplaceMsg(msg));
}

/// Click the option toggles that differ from `options`.
fn choose_options(app: &mut Signex, options: MatchOptions) {
    let now = app.ui_state.find_replace.options;
    let toggles = [
        (
            now.match_case != options.match_case,
            FindReplaceMsg::MatchCaseToggled,
        ),
        (
            now.whole_word != options.whole_word,
            FindReplaceMsg::WholeWordToggled,
        ),
        (now.regex != options.regex, FindReplaceMsg::RegexToggled),
    ];
    for (differs, toggle) in toggles {
        if differs {
            send(app, toggle);
        }
    }
}

/// Search the sheet in view for `query`, with `text` as the new text.
fn search(app: &mut Signex, options: MatchOptions, query: &str, text: &str) {
    choose_options(app, options);
    send(app, FindReplaceMsg::QueryChanged(query.into()));
    send(app, FindReplaceMsg::ReplacementChanged(text.into()));
}

/// Replace All over the project, its reads done on this thread.
fn replace_in_project(app: &mut Signex, options: MatchOptions, query: &str, text: &str) {
    send(app, FindReplaceMsg::ScopeChanged(FindScope::Project));
    search(app, options, query, text);
    app.run_project_scan_blocking();
    let matches = app.ui_state.find_replace.included_matches();
    app.run_project_replace_blocking(matches);
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

fn first_label(app: &Signex, sheet: &Path) -> String {
    let document = app.document_state.engines[sheet].document();
    document.labels[0].text.clone()
}

fn first_symbol(app: &Signex, sheet: &Path) -> Symbol {
    let document = app.document_state.engines[sheet].document();
    document.symbols[0].clone()
}

fn steps(app: &Signex, sheet: &Path) -> usize {
    app.document_state.engines[sheet].undo_position()
}

/// Whether Messages took a line holding `fragment` after `mark`.
fn said(mark: Option<u64>, fragment: &str) -> bool {
    let lines = entries_since(mark).entries;
    lines.iter().any(|line| line.message.contains(fragment))
}

/// Bring the closed sheet `child` in view, its placements known.
fn open_child(app: &mut Signex, child: &Path) {
    app.open_or_focus_sheet_path(child.to_path_buf());
    app.refresh_panel_ctx();
    app.settle_navigator();
}

#[test]
fn a_regex_replace_expands_its_groups_on_a_sheet_and_across_the_project() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    search(&mut app, REGEX, r"(\w+)_NET", "NET_$1");
    send(&mut app, FindReplaceMsg::ReplaceAll);
    assert_eq!(first_label(&app, &top), "NET_TOP");

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    replace_in_project(&mut app, REGEX, r"(\w+)_NET", "NET_$1");
    assert_eq!(first_label(&app, &top), "NET_TOP");
    assert_eq!(first_label(&app, &child), "NET_CHILD");
}

#[test]
fn an_empty_new_text_deletes_the_match() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    search(&mut app, MatchOptions::SUBSTRING, "_NET", "");
    send(&mut app, FindReplaceMsg::ReplaceAll);
    assert_eq!(first_label(&app, &top), "TOP");
    undo(&mut app);
    assert_eq!(first_label(&app, &top), "TOP_NET");

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, child) = placed_twice_on_disk(&dir);
    replace_in_project(&mut app, MatchOptions::SUBSTRING, "_NET", "");
    assert_eq!(first_label(&app, &top), "TOP");
    assert_eq!(first_label(&app, &child), "CHILD");
}

#[test]
fn replace_current_changes_the_selected_result_alone_as_its_own_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    search(&mut app, MatchOptions::SUBSTRING, "TOP", "X");
    assert_eq!(
        app.ui_state.find_replace.matches.len(),
        2,
        "the label, then the designator"
    );
    let at = steps(&app, &top);

    send(&mut app, FindReplaceMsg::ReplaceCurrent);
    assert_eq!(first_label(&app, &top), "X_NET");
    assert_eq!(first_symbol(&app, &top).reference, "R_TOP");
    assert_eq!(steps(&app, &top), at + 1);

    send(&mut app, FindReplaceMsg::ReplaceCurrent);
    assert_eq!(first_symbol(&app, &top).reference, "R_X");
    assert_eq!(steps(&app, &top), at + 2);
}

/// A sheet in no project is replaced on at once, its designators too.
#[test]
fn a_sheet_in_no_project_is_replaced_in_the_same_update() {
    let mut app = app_with(&[]);
    let sheet: PathBuf = path("replace-loose.snxsch");
    add_sheet_with(&mut app, &sheet, sheet_with_net("R1", "NET", &[]));

    search(&mut app, MatchOptions::default(), "R1", "R9");
    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(first_symbol(&app, &sheet).reference, "R9");
}

/// #1200: the only placement of a sheet takes the reference and drops its
/// own entry, in one undo step.
#[test]
fn a_sheet_scope_designator_of_the_only_placement_writes_the_reference() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _top, child) = placed_once_with_an_entry(&dir);
    open_child(&mut app, &child);
    let before = first_symbol(&app, &child);
    assert_eq!(before.instances.len(), 1, "the entry R7");

    search(&mut app, MatchOptions::default(), "R7", "R9");
    send(&mut app, FindReplaceMsg::ReplaceAll);

    let after = first_symbol(&app, &child);
    assert_eq!(after.reference, "R9");
    assert!(after.instances.is_empty(), "the entry is dropped");
    undo(&mut app);
    let undone = first_symbol(&app, &child);
    assert_eq!(undone.reference, before.reference);
    assert_eq!(undone.instances.len(), 1, "one step takes both back");
}

/// #2021: while it is not known which placement is in view, a designator is
/// left out of the replace and Messages says why; other texts are replaced.
#[test]
fn a_designator_of_an_unknown_placement_stays_and_the_reason_is_said() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (_, top, child) = placed_twice_on_disk(&dir);
    // The same project just opened: its hierarchy is not read yet. The open
    // parent is what makes the unlisted child the project's.
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    app.open_or_focus_sheet_path(top);
    app.open_or_focus_sheet_path(child.clone());
    assert!(
        app.designator_write_refusal(&child).is_some(),
        "the placement in view is unknown"
    );
    let mark = newest_entry_id();

    search(&mut app, REGEX, "R1|CHILD_NET", "X");
    send(&mut app, FindReplaceMsg::ReplaceAll);

    assert_eq!(first_label(&app, &child), "X");
    let symbol = first_symbol(&app, &child);
    assert_eq!(symbol.reference, "R1");
    let b = InstancePath::from_chain(vec![Uuid::from_u128(PLACEMENT_B)]);
    assert_eq!(symbol.designator_in(&b), "R101");
    assert!(said(
        mark,
        "skipped this sheet's designators: the sheet's project is still being read"
    ));
}

#[test]
fn a_project_replace_of_only_locked_results_changes_nothing_and_names_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, top, _child) = placed_twice_on_disk(&dir);
    let engine = app.document_state.engines.get_mut(&top).expect("open");
    let label = engine.document().labels[0].uuid;
    engine
        .execute(Command::SetItemLocked {
            item: SelectedItem::new(label, SelectedKind::Label),
            locked: true,
        })
        .expect("the label locks");
    let at = steps(&app, &top);
    let mark = newest_entry_id();

    replace_in_project(&mut app, MatchOptions::default(), "TOP_NET", "X");

    assert_eq!(first_label(&app, &top), "TOP_NET");
    assert_eq!(steps(&app, &top), at, "no undo step");
    assert!(said(mark, "Skipped 1 locked object(s): label TOP_NET"));
    assert!(said(mark, "Replaced 0 on 0 sheets"));
    assert!(!said(mark, "changed since the search"));
}

/// #3076: only the sheets with a result are asked for their lease.
#[test]
fn a_held_sheet_without_a_result_does_not_stop_a_project_replace() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, top, child) = placed_twice_on_disk(&dir);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &child);

    replace_in_project(&mut app, MatchOptions::default(), "TOP_NET", "X");

    assert_eq!(first_label(&app, &top), "X");
}
