//! What an edit from a Properties row or a Parameter Manager cell keeps
//! (#2326): the order its refusals are named in, one undo step for an edit
//! and for a typing run, and the person's typed text as the person's own step
//! when a command client edits the same sheet in between.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::Engine;
use signex_types::schematic::{
    ChildSheet, FillType, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind,
    Symbol,
};
use uuid::Uuid;

use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{
    AgentGatePassed, CommandArgs, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ParameterManagerMsg, Signex, TextEditTarget};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::PanelMsg;
use crate::task_driver::TaskDriver;

pub(super) const CHANNEL: &str = "is a compiled view";
pub(super) const READ_ONLY: &str = "is read-only";
const LABEL: Uuid = Uuid::from_u128(0x2326_0001);
pub(super) const PART: Uuid = Uuid::from_u128(0x2326_0002);
const CHILD: Uuid = Uuid::from_u128(0x2326_0003);

fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(0x2326),
        paper_size: "A4".into(),
        labels: vec![Label::with_id(
            LABEL,
            "A",
            Point::new(25.4, 25.4),
            LabelType::Net,
        )],
        symbols: vec![Symbol {
            uuid: PART,
            lib_id: "Device:R".into(),
            reference: "R1".into(),
            value: "10k".into(),
            position: Point::new(76.2, 76.2),
            ..Default::default()
        }],
        child_sheets: vec![ChildSheet {
            uuid: CHILD,
            name: "child".into(),
            filename: "child.snxsch".into(),
            position: Point::new(101.6, 101.6),
            size: (20.0, 15.0),
            stroke_width: 0.5,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        ..Default::default()
    }
}

pub(super) fn row(msg: PanelMsg) -> Message {
    Message::Dock(DockMessage::Panel(msg))
}

fn cell(sheet: &Path, value: &str) -> Message {
    Message::ParameterManager(ParameterManagerMsg::Edit {
        sheet: sheet.to_path_buf(),
        symbol_uuid: PART,
        key: "Tolerance".into(),
        value: value.into(),
    })
}

/// One edit of each kind of row, and what the test calls it.
fn edits(sheet: &Path) -> Vec<(&'static str, Message)> {
    vec![
        (
            "label name",
            row(PanelMsg::EditLabelText(LABEL, "B".into())),
        ),
        ("label size", row(PanelMsg::EditLabelFontSizePt(LABEL, 20))),
        (
            "part value",
            row(PanelMsg::EditSymbolValue(PART, "22k".into())),
        ),
        ("do not place", row(PanelMsg::ToggleSymbolDnp(PART))),
        ("sheet style", row(PanelMsg::ResetChildSheetStyle(CHILD))),
        ("parameter cell", cell(sheet, "1%")),
    ]
}

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bars {
    channel: bool,
    leased: bool,
    read_only: bool,
}

pub(super) const ALL: Bars = Bars {
    channel: true,
    leased: true,
    read_only: true,
};
pub(super) const LEASED_READ_ONLY: Bars = Bars {
    channel: false,
    ..ALL
};
pub(super) const ONLY_READ_ONLY: Bars = Bars {
    leased: false,
    ..LEASED_READ_ONLY
};
pub(super) const NO_BARS: Bars = Bars {
    read_only: false,
    ..ONLY_READ_ONLY
};

/// The clean sheet at `file` in view, behind `bars`.
pub(super) fn barred(file: &Path, bars: Bars) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    add_sheet_with(&mut app, file, sheet());
    app.document_state.mark_document_clean(file);
    if bars.read_only {
        let mut newer = sheet();
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = Engine::new(newer).expect("engine");
        app.document_state
            .engines
            .insert(file.to_path_buf(), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, file);
        app.set_shown_channel(file.to_path_buf(), Some(1));
    }
    if bars.leased {
        hold(&book, file);
    }
    app
}

pub(super) fn document(app: &Signex, file: &Path) -> serde_json::Value {
    let engine = &app.document_state.engines[file];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

/// One undo on the sheet itself, with nothing of the window around it.
pub(super) fn undo_on(app: &mut Signex, file: &Path) {
    let engine = app.document_state.engines.get_mut(file).expect("open");
    assert!(engine.undo().expect("it undoes").is_some());
}

/// The lines Messages took after `mark` that name one of the refusals here.
fn said_since(mark: Option<u64>) -> Vec<String> {
    let wanted = [CHANNEL, HELD_REASON, READ_ONLY, "Engine command"];
    entries_since(mark)
        .entries
        .into_iter()
        .map(|entry| entry.message)
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

/// A row: the channel view, the lease, then the read-only sheet. Messages
/// says the first of them and none behind it, and the sheet stays as it was.
#[test]
fn a_row_names_the_channel_then_the_lease_then_read_only() {
    let file = path("row-refusals.snxsch");
    for (bars, expected) in [
        (ALL, CHANNEL),
        (LEASED_READ_ONLY, HELD_REASON),
        (ONLY_READ_ONLY, READ_ONLY),
    ] {
        for (name, edit) in edits(&file) {
            let mut app = barred(&file, bars);
            let before = document(&app, &file);
            let mark = newest_entry_id();

            let _ = app.update(edit);

            let said = said_since(mark);
            assert_eq!(said.len(), 1, "{name} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{name} {bars:?}: {said:?}");
            assert_eq!(document(&app, &file), before, "{name} {bars:?}");
            assert!(!app.document_state.is_document_dirty(&file), "{name}");
        }
    }
}

/// The editor in place asks before it opens, when there is no edit yet: the
/// read-only sheet, then the lease.
#[test]
fn an_editor_in_place_names_read_only_then_the_lease_before_it_opens() {
    let file = path("editor-refusals.snxsch");
    let only_leased = Bars {
        read_only: false,
        ..LEASED_READ_ONLY
    };
    for (bars, expected) in [(LEASED_READ_ONLY, READ_ONLY), (only_leased, HELD_REASON)] {
        let mut app = barred(&file, bars);
        app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(PART, SelectedKind::Symbol)];
        let mark = newest_entry_id();

        let _ = app.request_text_edit(TextEditTarget::Value);

        let said = said_since(mark);
        assert!(!said.is_empty(), "{bars:?}");
        assert!(
            said.iter().all(|line| line.contains(expected)),
            "{bars:?}: {said:?}"
        );
        assert!(app.interaction_state.editing_text.is_none(), "{bars:?}");
    }
}

#[test]
fn a_row_edit_is_one_undo_step() {
    let file = path("row-steps.snxsch");
    for (name, edit) in edits(&file) {
        let mut app = barred(&file, NO_BARS);
        let before = document(&app, &file);

        let _ = app.update(edit);

        assert_ne!(document(&app, &file), before, "{name}");
        assert!(app.document_state.is_document_dirty(&file), "{name}");
        undo_on(&mut app, &file);
        assert_eq!(document(&app, &file), before, "{name}");
        assert!(!app.document_state.engines[&file].can_undo(), "{name}");
    }
}

fn tolerance(app: &Signex, file: &Path) -> Option<String> {
    let sheet = app.document_state.engines[file].document();
    sheet.symbols[0].fields.get("Tolerance").cloned()
}

/// Every keystroke in a cell is an edit; the run is one step.
#[test]
fn a_value_typed_in_a_parameter_cell_is_one_undo_step() {
    let file = path("cell-run.snxsch");
    let mut app = barred(&file, NO_BARS);
    for typed in ["1", "10", "10%"] {
        let _ = app.update(cell(&file, typed));
    }
    assert_eq!(tolerance(&app, &file).as_deref(), Some("10%"));

    undo_on(&mut app, &file);
    assert_eq!(tolerance(&app, &file), None);
    assert!(!app.document_state.engines[&file].can_undo());
}

/// The sheet of these tests in a project in `dir`, in view.
fn in_project(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let project = app.document_state.projects[0].id;
    let file = dir.join("main.snxsch");
    // No child sheet: its file is not in the folder.
    let sheet = SchematicSheet {
        child_sheets: Vec::new(),
        ..sheet()
    };
    add_sheet_with(&mut app, &file, sheet);
    app.document_state
        .tabs
        .last_mut()
        .expect("the tab")
        .project_id = Some(project);
    (app, file)
}

/// A command client places one junction on the sheet at `file`.
fn client_places_a_junction(app: &mut Signex, file: &Path) {
    let command = AppCommandId::new("apply_edits").expect("a catalog id");
    let edits = json!([{"id": "place_junction", "args": {"at": [50.8, 50.8]}}]);
    let revision = app.document_state.engines[file].revision();
    let operands = [
        format!("document={}", file.display()),
        format!("expect_revision={revision}"),
        format!("edits={edits}"),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let agent = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    let (outcome, task) =
        app.run_command_request(agent, subject, CommandRequest::new(command, args));
    assert!(
        !matches!(outcome, RequestOutcome::Refused { .. }),
        "{outcome:?}"
    );
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

/// The label's text and the number of junctions.
fn held(app: &Signex, file: &Path) -> (String, usize) {
    let sheet = app.document_state.engines[file].document();
    (sheet.labels[0].text.clone(), sheet.junctions.len())
}

/// A client's edit lands while the person types a label's name: the text
/// typed before it and the text typed after it are the person's own steps,
/// and the client's step takes neither with it.
#[test]
fn a_name_typed_around_a_clients_edit_stays_the_persons() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, file) = in_project(dir.path());
    // Properties shows the label: the rename is not committed yet.
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(LABEL, SelectedKind::Label)];
    app.update_selection_info();
    app.refresh_panel_ctx();
    let typed = |app: &mut Signex, text: &str| {
        let _ = app.update(row(PanelMsg::EditLabelText(LABEL, text.into())));
    };
    typed(&mut app, "AB");
    typed(&mut app, "ABC");
    client_places_a_junction(&mut app, &file);
    typed(&mut app, "ABCD");
    typed(&mut app, "ABCDE");

    for expected in [("ABCDE", 1), ("ABC", 1), ("ABC", 0)] {
        let (text, junctions) = held(&app, &file);
        assert_eq!((text.as_str(), junctions), expected);
        undo_on(&mut app, &file);
    }
    assert_eq!(held(&app, &file), ("A".to_string(), 0));
    assert!(!app.document_state.engines[&file].can_undo());
}
