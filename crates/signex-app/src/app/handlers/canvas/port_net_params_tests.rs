//! The Net Parameters section on a live sheet (#3529): only a named net
//! takes parameters, a net named by a label alone is a net, a row overridden
//! by a root sheet stays this sheet's to edit, a typed name is kept on Enter,
//! blur or a canvas click away and dropped on Esc, leaving a value ends its
//! undo step, and a label typed key by key moves its parameters only when
//! the rename is committed (Enter, focus out, another pick or another tab).

use std::path::PathBuf;

use signex_types::schematic::{
    Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind, Wire,
};
use uuid::Uuid;

use super::net_directive_point;
use crate::app::restore_job::RestoreJobDocument;
use crate::app::{EditMsg, Message, Signex, TabInfo, TabKind};
use crate::dock::DockMessage;
use crate::panels::{PanelMsg, ParameterRowView, PortNetParams, PortNetParamsMsg};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Wire 1 carries the label CLK and no pin; wire 2, 20 mm below, nothing.
const CLK_WIRE: u128 = 1;
const BARE_WIRE: u128 = 2;
const CLK_LABEL: u128 = 3;

fn wire(n: u128, a: Point, b: Point) -> Wire {
    Wire {
        uuid: id(n),
        start: a,
        end: b,
        ..Default::default()
    }
}

fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    sheet
        .wires
        .push(wire(CLK_WIRE, Point::new(0.0, 0.0), Point::new(20.0, 0.0)));
    sheet.wires.push(wire(
        BARE_WIRE,
        Point::new(0.0, 20.0),
        Point::new(20.0, 20.0),
    ));
    sheet.labels.push(Label::with_id(
        id(CLK_LABEL),
        "CLK",
        Point::new(0.0, 0.0),
        LabelType::Net,
    ));
    sheet
}

fn app() -> Signex {
    app_with(sheet())
}

fn app_with(sheet: SchematicSheet) -> Signex {
    let _ = crate::diagnostics::init_logging();
    let path = PathBuf::from("nets.snxsch");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.document_state.engines.insert(
        path.clone(),
        signex_engine::Engine::new(sheet).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "nets".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    app.document_state.active_path = Some(path);
    app
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

fn select(app: &mut Signex, n: u128, kind: SelectedKind) {
    app.interaction_state.active_canvas_mut().selected = vec![SelectedItem::new(id(n), kind)];
    app.update_selection_info();
}

fn send(app: &mut Signex, event: PortNetParamsMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PortNetParams(
        event,
    ))));
}

fn section(app: &Signex) -> Option<&PortNetParams> {
    app.document_view.panel_ctx.port_net_params.as_deref()
}

/// (name, value) of every parameter `net` holds on the sheet.
fn rows(app: &Signex, net: &str) -> Vec<(String, String)> {
    doc(app)
        .net_parameters
        .get(net)
        .into_iter()
        .flatten()
        .map(|p| (p.name.clone(), p.value.clone()))
        .collect()
}

fn row(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

/// Add on the selected net through the menu, as one undo step.
fn add(app: &mut Signex) {
    send(app, PortNetParamsMsg::AddMenuToggled);
    send(app, PortNetParamsMsg::ParameterAddChosen);
}

fn typed_value(app: &mut Signex, name: &str, value: &str) {
    send(
        app,
        PortNetParamsMsg::ParameterValueTyped {
            name: name.to_string(),
            value: value.to_string(),
        },
    );
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

/// A section forced onto `net` with the listed `rows` (name, sheet).
fn forced_section(app: &mut Signex, net: &str, listed: &[(&str, &str)]) {
    app.document_view.panel_ctx.port_net_params = Some(Box::new(PortNetParams {
        sheet: app.document_state.active_path.clone(),
        owner: id(BARE_WIRE),
        net: net.to_string(),
        tab: Default::default(),
        add_open: false,
        directives: Vec::new(),
        parameters: listed
            .iter()
            .map(|(name, sheet)| ParameterRowView {
                name: (*name).to_string(),
                value: String::new(),
                sheet: (*sheet).to_string(),
                overridden_by: None,
                here: *sheet == "nets.snxsch",
            })
            .collect(),
        name_draft: None,
    }));
}

/// Item 4: a net named by a label alone, with no pin, is a net: its wire
/// shows the section, a parameter on it is not unused, and the directive
/// Add finds its wire from the wire and from the label.
#[test]
fn a_label_only_net_takes_parameters_and_a_directive() {
    let mut app = app();
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    assert_eq!(section(&app).map(|s| s.net.as_str()), Some("CLK"));
    add(&mut app);
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "")]);
    assert!(
        app.document_view.panel_ctx.orphan_net_parameters.is_empty(),
        "{:?}",
        app.document_view.panel_ctx.orphan_net_parameters
    );
    select(&mut app, CLK_LABEL, SelectedKind::Label);
    let listed: Vec<&str> = section(&app)
        .expect("the label's section")
        .parameters
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(listed, ["Parameter"]);
    let sheet = doc(&app);
    assert_eq!(
        net_directive_point(sheet, id(CLK_WIRE)),
        Some(Point::new(10.0, 0.0))
    );
    assert_eq!(
        net_directive_point(sheet, id(CLK_LABEL)),
        Some(Point::new(0.0, 0.0))
    );
    assert_eq!(net_directive_point(sheet, id(BARE_WIRE)), None);
}

/// Item 1: an unlabelled wire offers no section, and a forced Add on its
/// number is refused with the reason in Messages.
#[test]
fn an_unnamed_net_offers_no_section_and_refuses_a_parameter() {
    let mut app = app();
    select(&mut app, BARE_WIRE, SelectedKind::Wire);
    assert!(section(&app).is_none(), "{:?}", section(&app));
    let needle = "has no name of its own";
    let said = crate::diagnostics::logged_count(needle);
    forced_section(&mut app, "N$1", &[]);
    app.add_net_parameter();
    assert!(doc(&app).net_parameters.is_empty());
    assert!(crate::diagnostics::logged_count(needle) > said);
}

/// Item 1: wiring drawn before both nets and a wire moved shift every net's
/// number; the parameter stays on CLK and nothing lands on a number.
#[test]
fn renumbered_nets_keep_their_parameters_where_they_were() {
    let mut app = app();
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    add(&mut app);
    typed_value(&mut app, "Parameter", "3.3");
    for (n, y) in [(10, -40.0), (11, -20.0)] {
        let placed = app.apply_engine_command(
            signex_engine::Command::PlaceWireSegment {
                wire: wire(n, Point::new(0.0, y), Point::new(20.0, y)),
            },
            true,
            true,
        );
        assert!(placed, "wire {n}");
    }
    let moved = app.apply_engine_command(
        signex_engine::Command::MoveSelection {
            items: vec![SelectedItem::new(id(BARE_WIRE), SelectedKind::Wire)],
            dx: 0.0,
            dy: -50.0,
            keep_wires: false,
            wiring: signex_types::corner::DragWiringMode::Auto,
        },
        true,
        true,
    );
    assert!(moved);
    forced_section(&mut app, "N$1", &[]);
    app.add_net_parameter();
    let kept: Vec<&String> = doc(&app).net_parameters.keys().collect();
    assert_eq!(kept, ["CLK"]);
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "3.3")]);
    for bare in [BARE_WIRE, 10, 11] {
        select(&mut app, bare, SelectedKind::Wire);
        assert!(section(&app).is_none(), "wire {bare}");
    }
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    let listed = &section(&app).expect("CLK's section").parameters;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].value, "3.3");
}

/// Item 5: Add names the parameter apart from a root sheet's row too, so the
/// new row is not born overridden.
#[test]
fn add_picks_a_name_no_listed_row_holds() {
    let mut app = app();
    forced_section(&mut app, "CLK", &[("Parameter", "root.snxsch")]);
    app.add_net_parameter();
    assert_eq!(rows(&app, "CLK"), [row("Parameter 2", "")]);
}

/// Item 8: Esc drops a typed name, the blur after it keeps nothing; a typed
/// name then left by blur is kept.
#[test]
fn esc_drops_a_typed_name_and_blur_keeps_one() {
    let mut app = app();
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    add(&mut app);
    let typed = |text: &str| PortNetParamsMsg::ParameterNameTyped {
        name: "Parameter".to_string(),
        text: text.to_string(),
    };
    let left = || PortNetParamsMsg::ParameterNameSubmitted {
        name: "Parameter".to_string(),
    };
    send(&mut app, typed("Vdd"));
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameCancelled {
            name: "Parameter".to_string(),
        },
    );
    send(&mut app, left());
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "")]);
    assert_eq!(section(&app).and_then(|s| s.name_draft.clone()), None);

    send(&mut app, typed("Vcc"));
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "")], "a draft only");
    send(&mut app, left());
    assert_eq!(rows(&app, "CLK"), [row("Vcc", "")]);
    assert_eq!(section(&app).and_then(|s| s.name_draft.clone()), None);
}

/// Nit: leaving a value box, or selecting something else, ends the value's
/// typing run, so the next edit of it is its own undo step.
#[test]
fn leaving_a_value_ends_its_undo_step() {
    let mut app = app();
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    add(&mut app);
    typed_value(&mut app, "Parameter", "3");
    typed_value(&mut app, "Parameter", "3.3");
    send(&mut app, PortNetParamsMsg::ParameterValueLeft);
    typed_value(&mut app, "Parameter", "5");
    undo(&mut app);
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "3.3")]);

    // Undo clears the selection, and with it the section.
    assert!(section(&app).is_none());
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    typed_value(&mut app, "Parameter", "6");
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "6")]);
    select(&mut app, CLK_LABEL, SelectedKind::Label);
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    typed_value(&mut app, "Parameter", "7");
    undo(&mut app);
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "6")]);
}

/// Item 8: a click on another object of the canvas, handled ahead of the
/// name box's blur, keeps the typed name as one undo step.
#[test]
fn a_canvas_click_away_keeps_a_typed_name() {
    let sheet = sheet();
    let mut app = app_with(sheet.clone());
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    add(&mut app);
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameTyped {
            name: "Parameter".to_string(),
            text: "Vcc".to_string(),
        },
    );
    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 10.0,
        world_y: 20.0,
    }));
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        [SelectedItem::new(id(BARE_WIRE), SelectedKind::Wire)],
        "the click picks the bare wire"
    );
    assert_eq!(rows(&app, "CLK"), [row("Vcc", "")]);
    // The blur that follows finds nothing left to keep.
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameSubmitted {
            name: "Parameter".to_string(),
        },
    );
    assert_eq!(rows(&app, "CLK"), [row("Vcc", "")]);
    undo(&mut app);
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "")]);
}

/// A reload drops a typed name with the sheet it was typed on: the sheet read
/// from disk comes in clean, with the name its file holds. A refused reload
/// leaves the typed name in its box.
#[test]
fn a_reload_drops_a_typed_name_and_leaves_the_new_sheet_clean() {
    let mut on_disk = sheet();
    on_disk
        .net_parameters
        .insert("CLK".to_string(), vec![parameter("Parameter", "")]);
    let mut app = app_with(on_disk.clone());
    let path = PathBuf::from("nets.snxsch");
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameTyped {
            name: "Parameter".to_string(),
            text: "Vcc".to_string(),
        },
    );
    let typed = Some(("Parameter".to_string(), "Vcc".to_string()));
    let land = |app: &mut Signex, read| {
        let document = RestoreJobDocument::Schematic(Box::new(on_disk.clone()));
        let (_task, installed, _) = app.apply_reloaded_reporting(0, Ok(document), read);
        installed
    };

    let stale = app.disk_read_of(&PathBuf::from("other.snxsch"));
    assert!(!land(&mut app, stale), "a read of another state is refused");
    assert_eq!(section(&app).and_then(|s| s.name_draft.clone()), typed);

    let read = app.disk_read_of(&path);
    assert!(land(&mut app, read));
    // The blur that follows finds nothing left to keep.
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameSubmitted {
            name: "Parameter".to_string(),
        },
    );
    assert_eq!(rows(&app, "CLK"), [row("Parameter", "")]);
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(!app.document_state.engines[&path].can_undo());
}

/// Item 8 across sheets: a name typed on sheet A is dropped when the view
/// switches to sheet B, whose CLK holds a row of that name under the same
/// wire id; neither sheet's row is renamed, by the switch or the late blur.
#[test]
fn a_tab_switch_drops_a_typed_name_and_renames_on_no_sheet() {
    let mut on_both = sheet();
    on_both
        .net_parameters
        .insert("CLK".to_string(), vec![parameter("Parameter", "")]);
    let mut app = app_with(on_both.clone());
    let a = PathBuf::from("nets.snxsch");
    let b = PathBuf::from("other.snxsch");
    app.document_state.engines.insert(
        b.clone(),
        signex_engine::Engine::new(on_both).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "other".to_string(),
        path: b.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameTyped {
            name: "Parameter".to_string(),
            text: "Vcc".to_string(),
        },
    );
    app.document_state.active_tab = 1;
    app.document_state.active_path = Some(b.clone());
    select(&mut app, CLK_WIRE, SelectedKind::Wire);
    assert_eq!(section(&app).and_then(|s| s.name_draft.clone()), None);
    send(
        &mut app,
        PortNetParamsMsg::ParameterNameSubmitted {
            name: "Parameter".to_string(),
        },
    );
    for path in [&a, &b] {
        let kept: Vec<(String, String)> = app.document_state.engines[path]
            .document()
            .net_parameters
            .get("CLK")
            .into_iter()
            .flatten()
            .map(|p| (p.name.clone(), p.value.clone()))
            .collect();
        assert_eq!(kept, [row("Parameter", "")], "{path:?}");
    }
}

const VCC1_LABEL: u128 = 41;

fn parameter(name: &str, value: &str) -> signex_types::schematic::NetParameter {
    signex_types::schematic::NetParameter {
        name: name.to_string(),
        value: value.to_string(),
    }
}

/// VCC1 {Voltage = 3.3, Imax = 1A} and VCC {Voltage = 5}, one wire each.
fn two_rails() -> SchematicSheet {
    let mut sheet = sheet();
    sheet
        .wires
        .push(wire(40, Point::new(0.0, 40.0), Point::new(20.0, 40.0)));
    sheet
        .wires
        .push(wire(42, Point::new(0.0, 60.0), Point::new(20.0, 60.0)));
    sheet.labels.push(Label::with_id(
        id(VCC1_LABEL),
        "VCC1",
        Point::new(0.0, 40.0),
        LabelType::Net,
    ));
    sheet
        .labels
        .push(Label::new("VCC", Point::new(0.0, 60.0), LabelType::Net));
    sheet.net_parameters.insert(
        "VCC1".to_string(),
        vec![parameter("Voltage", "3.3"), parameter("Imax", "1A")],
    );
    sheet
        .net_parameters
        .insert("VCC".to_string(), vec![parameter("Voltage", "5")]);
    sheet
}

/// The two rails with the VCC1 label selected, so Properties shows its name
/// field: a typing run commits once the label is no longer shown.
fn vcc1_selected() -> Signex {
    let sheet = two_rails();
    let mut app = app_with(sheet.clone());
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    select(&mut app, VCC1_LABEL, SelectedKind::Label);
    app
}

fn type_label(app: &mut Signex, text: &str) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::EditLabelText(
        id(VCC1_LABEL),
        text.to_string(),
    ))));
}

/// Enter in the label's name field, or the field losing the focus: the view
/// sends the one message for both (`form_edit_row_leaving`).
fn leave_label_field(app: &mut Signex) {
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::LabelTextLeft(
        id(VCC1_LABEL),
    ))));
}

fn label_text(app: &Signex) -> Option<String> {
    let label = doc(app).labels.iter().find(|l| l.uuid == id(VCC1_LABEL));
    label.map(|l| l.text.clone())
}

/// Item 2 at the app layer, Caner 2026-12-04 (changed with his authorisation
/// from the replaced run-start rule): typing VCC1 → VCC → VCC2 in Properties
/// moves no parameter, though VCC is another net's name. Enter commits the
/// rename and moves VCC1's rows to VCC2 once; VCC keeps its own. One undo
/// puts everything back.
#[test]
fn a_label_typed_through_another_nets_name_keeps_its_parameters() {
    let mut app = vcc1_selected();
    for text in ["VCC", "VCC2"] {
        type_label(&mut app, text);
        assert_eq!(
            doc(&app).net_parameters,
            two_rails().net_parameters,
            "{text}"
        );
    }
    leave_label_field(&mut app);
    assert_eq!(
        rows(&app, "VCC2"),
        [row("Voltage", "3.3"), row("Imax", "1A")]
    );
    assert_eq!(rows(&app, "VCC"), [row("Voltage", "5")]);
    assert!(rows(&app, "VCC1").is_empty());

    undo(&mut app);
    assert_eq!(doc(&app).net_parameters, two_rails().net_parameters);
    assert_eq!(label_text(&app).as_deref(), Some("VCC1"));
}

/// A save in the middle of the typing writes VCC1's rows under VCC1: the
/// bytes a save takes from the sheet hold no list under a half-typed name.
/// Leaving the field afterwards still commits the rename.
#[test]
fn a_save_mid_typing_writes_the_rows_under_the_old_name() {
    let mut app = vcc1_selected();
    type_label(&mut app, "VCC");
    type_label(&mut app, "VCC2");
    let engine = app.document_state.active_engine().expect("engine");
    let text = engine.serialize().expect("the bytes a save writes");
    let saved = signex_types::format::SnxSchematic::parse(&text)
        .expect("parse")
        .sheet;
    assert_eq!(saved.net_parameters, two_rails().net_parameters);
    assert!(saved.labels.iter().any(|l| l.text == "VCC2"));

    leave_label_field(&mut app);
    assert_eq!(
        rows(&app, "VCC2"),
        [row("Voltage", "3.3"), row("Imax", "1A")]
    );
}

/// The field losing the focus with the label renamed commits like Enter:
/// focus out after typing NEW moves the rows to NEW; a second focus out with
/// nothing typed changes nothing.
#[test]
fn focus_leaving_the_label_field_commits_the_rename() {
    let mut app = vcc1_selected();
    for text in ["", "N", "NE", "NEW"] {
        type_label(&mut app, text);
    }
    assert_eq!(doc(&app).net_parameters, two_rails().net_parameters);
    leave_label_field(&mut app);
    assert_eq!(
        rows(&app, "NEW"),
        [row("Voltage", "3.3"), row("Imax", "1A")]
    );
    let after = doc(&app).clone();
    leave_label_field(&mut app);
    assert_eq!(doc(&app).net_parameters, after.net_parameters);
    assert_eq!(label_text(&app).as_deref(), Some("NEW"));
}

/// Caner 2026-12-04: a click on another object of the canvas commits the
/// typed rename, as iced may send the field no blur for it. The click picks
/// the bare wire; VCC2 then holds VCC1's rows and VCC keeps its own.
#[test]
fn a_canvas_click_away_commits_a_typed_label_rename() {
    let mut app = vcc1_selected();
    type_label(&mut app, "VCC");
    type_label(&mut app, "VCC2");
    assert_eq!(doc(&app).net_parameters, two_rails().net_parameters);
    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 10.0,
        world_y: 20.0,
    }));
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        [SelectedItem::new(id(BARE_WIRE), SelectedKind::Wire)],
        "the click picks the bare wire"
    );
    assert_eq!(
        rows(&app, "VCC2"),
        [row("Voltage", "3.3"), row("Imax", "1A")]
    );
    assert_eq!(rows(&app, "VCC"), [row("Voltage", "5")]);
    assert!(rows(&app, "VCC1").is_empty());
    // The blur that may still follow finds nothing left to move.
    leave_label_field(&mut app);
    assert_eq!(
        rows(&app, "VCC2"),
        [row("Voltage", "3.3"), row("Imax", "1A")]
    );
}

/// Caner 2026-12-04: a switch to another sheet's tab commits the typed
/// rename on the sheet it was typed on, and on that sheet only: the other
/// sheet, a copy with the same label id, is untouched.
#[test]
fn a_tab_switch_commits_a_typed_label_rename_on_its_own_sheet() {
    let mut app = vcc1_selected();
    let a = PathBuf::from("nets.snxsch");
    let b = PathBuf::from("other.snxsch");
    app.document_state.engines.insert(
        b.clone(),
        signex_engine::Engine::new(two_rails()).expect("engine"),
    );
    app.document_state.tabs.push(TabInfo {
        title: "other".to_string(),
        path: b.clone(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    type_label(&mut app, "VCC");
    type_label(&mut app, "VCC2");
    let _ = app.update(Message::Tab {
        window_id: main,
        msg: crate::tab_bar::TabMessage::Select(1),
    });
    assert_eq!(app.document_state.active_path.as_deref(), Some(b.as_path()));

    let first = app.document_state.engines[&a].document();
    let moved = first
        .net_parameters
        .get("VCC2")
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        moved,
        [parameter("Voltage", "3.3"), parameter("Imax", "1A")]
    );
    assert_eq!(first.net_parameters["VCC"], [parameter("Voltage", "5")]);
    assert!(!first.net_parameters.contains_key("VCC1"));
    let second = app.document_state.engines[&b].document();
    assert_eq!(second.net_parameters, two_rails().net_parameters);
    let label = second.labels.iter().find(|l| l.uuid == id(VCC1_LABEL));
    assert_eq!(label.map(|l| l.text.as_str()), Some("VCC1"));
}

/// Item 4: the directive Add takes a net's wires from the net itself: two
/// islands joined by two labels of one name are one net, and a power port
/// names a net through its pin.
#[test]
fn the_directive_point_reads_the_named_nets_own_wires() {
    let mut sheet = sheet();
    sheet
        .wires
        .push(wire(50, Point::new(0.0, 40.0), Point::new(20.0, 40.0)));
    sheet
        .wires
        .push(wire(51, Point::new(0.0, 60.0), Point::new(20.0, 60.0)));
    for (n, y) in [(52, 40.0), (53, 60.0)] {
        sheet.labels.push(Label::with_id(
            id(n),
            "SIG",
            Point::new(0.0, y),
            LabelType::Net,
        ));
    }
    // A SIG label on no wire: its net's wires are the two islands.
    sheet.labels.push(Label::with_id(
        id(54),
        "SIG",
        Point::new(60.0, 50.0),
        LabelType::Net,
    ));
    sheet
        .wires
        .push(wire(55, Point::new(30.0, 80.0), Point::new(40.0, 80.0)));
    sheet.symbols.push(signex_types::schematic::Symbol {
        uuid: id(56),
        lib_id: "power:+5V".into(),
        value: "+5V".into(),
        is_power: true,
        position: Point::new(40.0, 80.0),
        unit: 1,
        ..Default::default()
    });

    let point = |owner: u128| net_directive_point(&sheet, id(owner));
    assert_eq!(point(51), Some(Point::new(10.0, 60.0)), "second island");
    assert_eq!(point(53), Some(Point::new(0.0, 60.0)), "its label");
    assert_eq!(point(54), Some(Point::new(0.0, 40.0)), "first SIG wire");
    assert_eq!(point(55), Some(Point::new(35.0, 80.0)), "the +5V wire");
    let at_port = point(56).expect("the port's net has a wire");
    assert_eq!(
        signex_net::wire_at_point(&sheet, &at_port),
        Some(id(55)),
        "{at_port:?}"
    );
}
