//! #2448 step 2 (Hakan, 2026-12-06): Run ERC and live ERC read every open
//! sheet from its engine, never from the canvas render snapshot, with a
//! sheet, the board or no sheet active. The render snapshot only lags the
//! engine: the partial refresh does not copy `net_parameters`, so the
//! snapshot lags them until the next full refresh, and a net parameter edit
//! is the case where the two inputs differ.

use std::collections::BTreeSet;
use std::path::PathBuf;

use signex_types::schematic::{
    ChildSheet, FillType, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind,
    SheetPin,
};

use super::{Fixture, Origin, fixture, fixture_with, sheet};
use crate::app::{Message, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PanelMsg, PortNetParamsMsg};

fn encoded(sheet: &SchematicSheet) -> serde_json::Value {
    serde_json::to_value(sheet).expect("encode")
}

/// The paths of the schematic tabs; each is a key in `engines`.
fn schematic_tabs(fx: &Fixture, state: &str) -> BTreeSet<PathBuf> {
    let ds = &fx.app().document_state;
    let tabs: BTreeSet<PathBuf> = (ds.tabs.iter())
        .filter(|t| matches!(t.kind, TabKind::Schematic))
        .map(|t| t.path.clone())
        .collect();
    for path in &tabs {
        assert!(
            ds.engines.contains_key(path),
            "{state}: the schematic tab {} has no engine",
            path.display()
        );
    }
    tabs
}

/// A live check reads every open sheet as its engine holds it: each becomes
/// its next baseline.
fn assert_live_reads_engines(fx: &mut Fixture, state: &str) {
    assert!(fx.adapter.app.run_live_erc_blocking(), "{state}: applied");
    let app = fx.app();
    for (path, engine) in &app.document_state.engines {
        let baseline = (app.ui_state.live_erc.baselines.get(path).cloned()).flatten();
        assert_eq!(
            baseline.map(|s| encoded(&s)),
            Some(encoded(engine.document())),
            "{state}: live ERC reads {} not as its engine holds it",
            path.display()
        );
    }
}

/// Run ERC reads one sheet per schematic tab, each its engine's document, and
/// so does a live check. Returns whether the active tab's sheet is read, and
/// how many findings Run ERC filed.
fn assert_engine_input(fx: &mut Fixture, state: &str) -> (bool, usize) {
    let tabs = schematic_tabs(fx, state);
    let app = fx.app();
    let read = app.erc_run_sheets();
    let read_paths: BTreeSet<PathBuf> = read.keys().cloned().collect();
    assert_eq!(
        read_paths, tabs,
        "{state}: Run ERC reads the schematic tabs"
    );
    for (path, sheet) in &read {
        assert_eq!(
            encoded(sheet),
            encoded(app.document_state.engines[path].document()),
            "{state}: Run ERC reads {} not as its engine holds it",
            path.display()
        );
    }
    let ds = &app.document_state;
    let active = (ds.tabs.get(ds.active_tab)).is_some_and(|t| read.contains_key(&t.path));
    assert_live_reads_engines(fx, state);
    fx.adapter.app.run_erc_blocking();
    let filed = &fx.app().document_state.erc.violations_by_path;
    (active, filed.values().map(Vec::len).sum())
}

/// [`assert_engine_input`] with a sheet active: its sheet is read and the run
/// finds something, so the check is not vacuous.
fn assert_sheet_engine_input(fx: &mut Fixture, state: &str) {
    let (active, found) = assert_engine_input(fx, state);
    assert!(active, "{state}: the active sheet is read");
    assert!(found > 0, "{state}: the run has a finding");
}

/// Run command `id` on `a`.
fn run_on_a(fx: &mut Fixture, id: &str) {
    let document = format!("document={}", fx.a.display());
    fx.run(id, &[&document], Origin::Person);
}

#[test]
fn erc_input_engine_with_a_sheet_active_after_open_edit_undo_and_redo() {
    let mut fx = fixture();
    assert_sheet_engine_input(&mut fx, "fresh open");
    fx.place_text(&fx.a.clone(), Origin::Person);
    assert_eq!(fx.notes(&fx.a), 1, "the edit landed");
    assert_sheet_engine_input(&mut fx, "after an edit");
    run_on_a(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_sheet_engine_input(&mut fx, "after undo");
    run_on_a(&mut fx, "redo");
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert_sheet_engine_input(&mut fx, "after redo");
}

#[test]
fn erc_input_engine_with_a_sheet_active_after_an_edit_is_saved() {
    let mut fx = fixture();
    fx.place_text(&fx.a.clone(), Origin::Person);
    run_on_a(&mut fx, "save_document");
    let saved = std::fs::read_to_string(&fx.a).expect("read a back");
    let on_disk = signex_types::format::SnxSchematic::parse(&saved);
    assert!(
        on_disk.is_ok_and(|s| s.sheet.text_notes.len() == 1),
        "the edit was saved"
    );
    assert_sheet_engine_input(&mut fx, "after save");
}

/// `a` with a sheet symbol for `b` whose pin `SUB` no label in `b` answers.
fn parent_of_b() -> SchematicSheet {
    let mut parent = sheet(0);
    parent.child_sheets.push(ChildSheet {
        uuid: uuid::Uuid::now_v7(),
        name: "b".into(),
        filename: "b.snxsch".into(),
        position: Point::new(152.4, 50.8),
        size: (25.4, 25.4),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: uuid::Uuid::now_v7(),
            name: "SUB".into(),
            direction: "input".into(),
            position: Point::new(152.4, 55.88),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    parent
}

#[test]
fn erc_input_engine_in_a_hierarchy_with_parent_and_child_each_active() {
    let mut fx = fixture_with(parent_of_b());
    assert_sheet_engine_input(&mut fx, "parent active");
    let filed = &fx.app().document_state.erc.violations_by_path;
    assert!(
        format!("{filed:?}").contains("SUB"),
        "the unanswered sheet pin is a finding, so the hierarchy is checked"
    );
    let b = fx.b.clone();
    fx.adapter.activate(&b).expect("the child has a tab");
    assert_sheet_engine_input(&mut fx, "child active");
    fx.place_text(&b, Origin::Person);
    assert_sheet_engine_input(&mut fx, "child active after an edit");
    let a = fx.a.clone();
    fx.adapter.activate(&a).expect("the parent has a tab");
    assert_sheet_engine_input(&mut fx, "parent active after an edit to the child");
}

#[test]
fn erc_input_engine_with_the_board_active_after_an_edit_undo_and_redo() {
    let mut fx = fixture();
    fx.place_text(&fx.a.clone(), Origin::Person);
    let board = fx.board.clone();
    fx.adapter.activate(&board).expect("the board has a tab");
    let (active, found) = assert_engine_input(&mut fx, "board active after an edit to a");
    assert!(!active, "the board is no sheet ERC reads");
    assert!(found > 0, "a is still checked");
    run_on_a(&mut fx, "undo");
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_engine_input(&mut fx, "board active after undo in a");
    run_on_a(&mut fx, "redo");
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert_engine_input(&mut fx, "board active after redo in a");
}

/// `a` with a net label CLK on its wire, then a parameter added to CLK from
/// Properties: the engine holds it, the render snapshot does not (the edit
/// takes the partial refresh, which does not copy `net_parameters`,
/// `schematic_runtime/cache_copy.rs`, so the snapshot lags them until the
/// next full refresh).
fn fixture_with_a_net_parameter_added() -> Fixture {
    let mut a = sheet(0);
    let on_wire = a.wires[0].start;
    a.labels.push(Label::new("CLK", on_wire, LabelType::Net));
    let wire = a.wires[0].uuid;
    let mut fx = fixture_with(a);
    let app = &mut fx.adapter.app;
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(wire, SelectedKind::Wire)];
    app.update_selection_info();
    for event in [
        PortNetParamsMsg::AddMenuToggled,
        PortNetParamsMsg::ParameterAddChosen,
    ] {
        fx.send(Message::Dock(DockMessage::Panel(PanelMsg::PortNetParams(
            event,
        ))));
    }
    let app = fx.app();
    let engine = &app.document_state.engines[&fx.a].document().net_parameters;
    assert_eq!(engine.get("CLK").map(Vec::len), Some(1), "the edit landed");
    let render = &app
        .active_render_snapshot()
        .expect("a snapshot")
        .net_parameters;
    assert_ne!(
        render, engine,
        "precondition: the render snapshot lags the net parameters"
    );
    fx
}

/// The net parameter edit the render snapshot lags is what Run ERC reads.
#[test]
fn run_erc_reads_a_net_parameter_edit_from_the_engine() {
    let mut fx = fixture_with_a_net_parameter_added();
    let read = fx.app().erc_run_sheets();
    let engine = fx.app().document_state.engines[&fx.a].document();
    assert_eq!(
        read.get(&fx.a).map(|s| &s.net_parameters),
        Some(&engine.net_parameters),
        "Run ERC reads a's net parameters as the engine holds them"
    );
    assert_sheet_engine_input(&mut fx, "after a net parameter edit");
}

/// A live check reads the edit too, and keeps it as a's next baseline.
#[test]
fn live_erc_reads_a_net_parameter_edit_from_the_engine() {
    let mut fx = fixture_with_a_net_parameter_added();
    assert!(fx.adapter.app.run_live_erc_blocking(), "the check applied");
    let app = fx.app();
    let engine = app.document_state.engines[&fx.a].document();
    let baseline = app
        .ui_state
        .live_erc
        .baselines
        .get(&fx.a)
        .cloned()
        .flatten();
    assert_eq!(
        baseline.map(|s| s.net_parameters.clone()),
        Some(engine.net_parameters.clone()),
        "the live check read a's net parameters as the engine holds them"
    );
}

#[test]
fn erc_input_engine_with_no_sheet_open() {
    let mut fx = fixture();
    for path in [fx.a.clone(), fx.b.clone()] {
        fx.adapter.activate(&path).expect("a tab");
        fx.run("close_active_document", &[], Origin::Person);
    }
    let ds = &fx.app().document_state;
    assert_eq!(ds.tabs.len(), 1, "only the board is left");
    assert!(ds.engines.is_empty(), "no sheet engine is left");
    assert!(!assert_engine_input(&mut fx, "only the board open").0);
    fx.run("close_active_document", &[], Origin::Person);
    assert!(fx.app().document_state.tabs.is_empty(), "no tab is left");
    assert!(!assert_engine_input(&mut fx, "no tab open").0);
}
