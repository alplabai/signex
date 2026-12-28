//! An edit that is a batch even when its list holds one command (#2326): a
//! locked object is skipped and named, not refused, and the undo step is the
//! edit's own, never part of a typing run.

use std::path::Path;

use signex_engine::MultiEdit;
use signex_types::schematic::{
    HarnessConnector, HarnessDefinition, Point, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::property_row_tests::{
    ALL, CHANNEL, LEASED_READ_ONLY, NO_BARS, ONLY_READ_ONLY, PART, READ_ONLY, barred, document,
    row, undo_on,
};
use crate::app::command::queries::tests::path;
use crate::app::document_lease::tests::HELD_REASON;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ParameterManagerMsg, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::find_replace::FindReplaceMsg;
use crate::panels::{HarnessPanelMsg, MultiEditMsg, PanelMsg};

const ADDED_KEY: &str = "Rating";

/// The part's one command from each kind of batch, and what the test calls it.
type Edit = (&'static str, fn(&mut Signex));

const EDITS: [Edit; 6] = [
    ("designator", type_a_designator),
    ("value of the selection", set_the_common_value),
    ("editor in place", type_in_place),
    ("parameter column", add_a_column),
    ("replace", replace_current),
    ("replace all", replace_all),
];

fn type_a_designator(app: &mut Signex) {
    let _ = app.update(row(PanelMsg::EditSymbolDesignator(PART, "R9".into())));
}

fn set_the_common_value(app: &mut Signex) {
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(PART, SelectedKind::Symbol)];
    let picked = MultiEditMsg::Picked(MultiEdit::SymbolValue("22k".into()));
    let _ = app.update(row(PanelMsg::MultiEdit(picked)));
}

fn type_in_place(app: &mut Signex) {
    assert!(app.begin_text_edit(SelectedItem::new(PART, SelectedKind::SymbolValField)));
    let mut editor = (app.interaction_state.editing_text.take()).expect("the editor is open");
    editor.text = "22k".into();
    app.commit_text_edit(editor);
}

fn add_a_column(app: &mut Signex) {
    for msg in [
        ParameterManagerMsg::NewKeyChanged(ADDED_KEY.into()),
        ParameterManagerMsg::ColumnAdded,
    ] {
        let _ = app.update(Message::ParameterManager(msg));
    }
}

fn replace_current(app: &mut Signex) {
    replace_the_value(app, FindReplaceMsg::ReplaceCurrent);
}

fn replace_all(app: &mut Signex) {
    replace_the_value(app, FindReplaceMsg::ReplaceAll);
}

fn replace_the_value(app: &mut Signex, replace: FindReplaceMsg) {
    for msg in [
        FindReplaceMsg::QueryChanged("10k".into()),
        FindReplaceMsg::ReplacementChanged("22k".into()),
        replace,
    ] {
        let _ = app.update(Message::FindReplaceMsg(msg));
    }
}

/// Give the part a reference of its own, so its line is told from another
/// test's, and lock it.
fn name_and_lock(app: &mut Signex, file: &Path, reference: &str) {
    let engine = app.document_state.engines.get_mut(file).expect("open");
    let mut sheet = engine.document().clone();
    sheet.symbols[0].reference = reference.into();
    sheet.symbols[0].locked = true;
    engine.set_document(sheet);
    app.document_state.mark_document_clean(file);
}

fn steps(app: &Signex, file: &Path) -> usize {
    app.document_state.engines[file].undo_position()
}

/// The lines Messages took after `mark` that hold one of `wanted`.
fn lines_with(mark: Option<u64>, wanted: &[&str]) -> Vec<String> {
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

/// `edit` skips the locked object `name` with one line and changes nothing.
fn assert_skipped(app: &mut Signex, file: &Path, name: &str, edit: impl FnOnce(&mut Signex)) {
    let before = document(app, file);
    let at = steps(app, file);
    let mark = newest_entry_id();

    edit(app);

    let said = lines_with(mark, &[name]);
    assert_eq!(said.len(), 1, "{name}: {said:?}");
    assert!(said[0].contains("Skipped 1 locked object(s)"), "{said:?}");
    assert_eq!(document(app, file), before, "{name}");
    assert_eq!(steps(app, file), at, "{name}: no undo step");
    assert!(!app.document_state.is_document_dirty(file), "{name}");
}

#[test]
fn a_batch_of_one_skips_a_locked_part_and_names_it() {
    let file = path("batch-of-one-locked.snxsch");
    // A failure names the edit by its place in `EDITS`.
    for (n, (_, edit)) in EDITS.into_iter().enumerate() {
        let mut app = barred(&file, NO_BARS);
        let reference = format!("RLOCK{n}");
        name_and_lock(&mut app, &file, &reference);
        assert_skipped(&mut app, &file, &reference, edit);
    }
}

#[test]
fn a_batch_of_one_is_one_undo_step() {
    let file = path("batch-of-one-step.snxsch");
    for (name, edit) in EDITS {
        let mut app = barred(&file, NO_BARS);
        let before = document(&app, &file);
        let at = steps(&app, &file);

        edit(&mut app);

        assert_ne!(document(&app, &file), before, "{name}");
        assert!(app.document_state.is_document_dirty(&file), "{name}");
        assert_eq!(steps(&app, &file), at + 1, "{name}");
        undo_on(&mut app, &file);
        assert_eq!(document(&app, &file), before, "{name}");
    }
}

/// The added column is a step of its own: the first key typed in its cell
/// does not join it.
#[test]
fn a_value_typed_in_an_added_column_is_a_second_undo_step() {
    let file = path("batch-of-one-run.snxsch");
    let mut app = barred(&file, NO_BARS);
    let at = steps(&app, &file);
    add_a_column(&mut app);
    let _ = app.update(Message::ParameterManager(ParameterManagerMsg::Edit {
        sheet: file.clone(),
        symbol_uuid: PART,
        key: ADDED_KEY.into(),
        value: "5".into(),
    }));
    assert_eq!(steps(&app, &file), at + 2);

    undo_on(&mut app, &file);
    let sheet = app.document_state.engines[&file].document();
    let held = sheet.symbols[0].fields.get(ADDED_KEY).map(String::as_str);
    assert_eq!(held, Some(""), "the column stays, empty");
}

#[test]
fn a_batch_of_one_names_the_channel_then_the_lease_then_read_only() {
    let file = path("batch-of-one-refusals.snxsch");
    let edits: [Edit; 3] = [
        ("value of the selection", set_the_common_value),
        ("editor in place", type_in_place),
        ("replace all", replace_all),
    ];
    for (bars, expected) in [
        (ALL, CHANNEL),
        (LEASED_READ_ONLY, HELD_REASON),
        (ONLY_READ_ONLY, READ_ONLY),
    ] {
        for (name, edit) in edits {
            let mut app = barred(&file, bars);
            let before = document(&app, &file);
            let mark = newest_entry_id();

            edit(&mut app);

            let said = lines_with(mark, &[CHANNEL, HELD_REASON, READ_ONLY, "Engine command"]);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app, &file), before, "{name} {bars:?}");
        }
    }
}

const CONNECTOR: Uuid = Uuid::from_u128(0x2326_0b01);

/// A project in `dir` that defines the harness type `harness_type`, its sheet
/// in view with one connector of the type.
fn app_with_connector(dir: &Path, harness_type: &str, locked: bool) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let project = &mut app.document_state.projects[0];
    project.data.schematic_design.harness_definitions = vec![HarnessDefinition {
        name: harness_type.into(),
        description: String::new(),
        entries: Vec::new(),
    }];
    app.document_state.active_project = Some(project.id);
    let mut sheet = SchematicSheet {
        uuid: Uuid::from_u128(0x2326_0b00),
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet.harness.connectors.push(HarnessConnector {
        uuid: CONNECTOR,
        harness_type: harness_type.into(),
        position: Point::new(25.4, 25.4),
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: Vec::new(),
        locked,
    });
    let file = dir.join("main.snxsch");
    add_sheet_with(&mut app, &file, sheet);
    app.document_state.mark_document_clean(&file);
    app
}

fn rename_the_type(app: &mut Signex, name: &str) {
    let typed = HarnessPanelMsg::DefinitionNameTyped {
        index: 0,
        text: name.into(),
    };
    let _ = app.update(row(PanelMsg::Harness(typed)));
}

#[test]
fn a_harness_type_rename_skips_the_one_locked_connector_of_the_sheet_in_view() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_connector(dir.path(), "BUS_LOCKED", true);
    let file = dir.path().join("main.snxsch");
    assert_skipped(&mut app, &file, "harness connector BUS_LOCKED", |app| {
        rename_the_type(app, "BUS_NEW");
    });
}

#[test]
fn a_harness_type_rename_of_one_connector_is_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_with_connector(dir.path(), "BUS_FREE", false);
    let file = dir.path().join("main.snxsch");
    let before = document(&app, &file);
    let at = steps(&app, &file);

    rename_the_type(&mut app, "BUS_NEW");

    let connector = &app.document_state.engines[&file]
        .document()
        .harness
        .connectors[0];
    assert_eq!(connector.harness_type, "BUS_NEW");
    assert_eq!(steps(&app, &file), at + 1);
    undo_on(&mut app, &file);
    assert_eq!(document(&app, &file), before);
}
