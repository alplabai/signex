//! #2418 — the Location rows as drawn: each placed kind shows editable X / Y
//! in the panel's unit with Y from the page origin, a sheet symbol its Size,
//! and a locked object read-only values under the lock's reason.

use signex_types::coord::Unit;
use signex_types::schematic::{
    ChildSheet, FillType, Junction, Label, LabelType, Point, SchematicSheet, SelectedItem,
    SelectedKind, Symbol,
};
use uuid::Uuid;

use crate::app::{Signex, TabInfo, TabKind};

/// `sheet` open and active in a schematic tab at `path`.
fn add_sheet_with(app: &mut Signex, path: &std::path::Path, sheet: SchematicSheet) {
    app.document_state.tabs.push(TabInfo {
        title: path.display().to_string(),
        path: path.to_path_buf(),
        project_id: None,
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.apply_loaded_schematic(Some(sheet), false, false, false);
}

const PART: u128 = 1;
const LABEL: u128 = 2;
const JUNCTION: u128 = 3;
const SHEET: u128 = 4;
const WIRE: u128 = 5;

/// An A4 sheet (Lower Left origin, 210 mm tall); every object at y = 10, so
/// each shows Y 200.
fn sheet(part_locked: bool) -> SchematicSheet {
    let mut label = Label::new("NET", Point::new(30.0, 10.0), LabelType::Net);
    label.uuid = Uuid::from_u128(LABEL);
    SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(PART),
            lib_id: "Device:R".into(),
            reference: "R1".into(),
            position: Point::new(10.0, 10.0),
            locked: part_locked,
            ..Default::default()
        }],
        labels: vec![label],
        wires: vec![signex_types::schematic::Wire {
            uuid: Uuid::from_u128(WIRE),
            start: Point::new(80.0, 10.0),
            end: Point::new(100.0, 10.0),
            stroke_width: 0.0,
            color: None,
            locked: false,
            unknown_columns: Default::default(),
        }],
        junctions: vec![Junction {
            uuid: Uuid::from_u128(JUNCTION),
            position: Point::new(40.0, 10.0),
            diameter: 0.0,
            minted: false,
            unknown: Default::default(),
            unknown_columns: Default::default(),
        }],
        child_sheets: vec![ChildSheet {
            uuid: Uuid::from_u128(SHEET),
            name: "Power".into(),
            filename: "power.snxsch".into(),
            position: Point::new(60.0, 10.0),
            size: (25.4, 12.7),
            stroke_width: 0.15,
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

/// The texts the Properties view of `item` shows, bidi isolation marks
/// dropped, with the panel in `unit`.
fn shown(app: &mut Signex, item: SelectedItem, unit: Unit) -> Vec<String> {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.unit = unit;
    ctx.paper_size = "A4".into();
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    crate::layout_probe::lay_out_texts(view, iced::Size::new(400.0, 4000.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn app(part_locked: bool) -> (tempfile::TempDir, Signex) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    add_sheet_with(
        &mut app,
        &dir.path().join("main.snxsch"),
        sheet(part_locked),
    );
    (dir, app)
}

/// A part, a label, a junction and a sheet symbol each show one Position
/// row: an X and a Y field with the panel's unit inside (#2523). The values
/// sit in edit boxes, so they are not plain text in the drawn tree.
#[test]
fn every_placed_kind_shows_an_editable_position_pair_in_the_panels_unit() {
    let (_dir, mut app) = app(false);
    for (n, kind) in [
        (PART, SelectedKind::Symbol),
        (LABEL, SelectedKind::Label),
        (JUNCTION, SelectedKind::Junction),
        (SHEET, SelectedKind::ChildSheet),
    ] {
        let texts = shown(
            &mut app,
            SelectedItem::new(Uuid::from_u128(n), kind),
            Unit::Mm,
        );
        for label in ["Position", "X", "Y", "mm"] {
            assert!(
                texts.iter().any(|t| t == label),
                "{kind:?} lacks {label}: {texts:?}"
            );
        }
        assert!(
            !texts.iter().any(|t| t == "200.000"),
            "{kind:?}: Y is an edit box, not a read-only value"
        );
    }
    let texts = shown(
        &mut app,
        SelectedItem::new(Uuid::from_u128(SHEET), SelectedKind::ChildSheet),
        Unit::Mil,
    );
    for label in ["Position", "Size", "W", "H", "mil"] {
        assert!(texts.iter().any(|t| t == label), "lacks {label}: {texts:?}");
    }
    let rotation = shown(
        &mut app,
        SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol),
        Unit::Mm,
    );
    // The 4-step Rotation control (#2523), the stored 0 as its first step.
    for label in ["Rotation", "0°", "90°", "180°", "270°"] {
        assert!(rotation.iter().any(|t| t == label), "{label}: {rotation:?}");
    }
}

/// A locked part shows the lock's reason, and its position and rotation as
/// read-only values (Y counted from the Lower Left origin: 210 - 10).
#[test]
fn a_locked_part_shows_the_reason_and_read_only_values() {
    let (_dir, mut app) = app(true);
    let texts = shown(
        &mut app,
        SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol),
        Unit::Mm,
    );
    assert!(
        texts.iter().any(|t| t.starts_with("Locked: R1 is locked")),
        "{texts:?}"
    );
    for value in ["10.000", "200.000", "0°"] {
        assert!(texts.iter().any(|t| t == value), "lacks {value}: {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t == "90°"),
        "a locked rotation is one read-only value, not the control: {texts:?}"
    );
}

/// #2059: each read-only position value follows its own axis tag, X then Y,
/// and its unit follows it.
#[test]
fn each_position_axis_heads_its_own_value() {
    let (_dir, mut app) = app(true);
    let texts = shown(
        &mut app,
        SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol),
        Unit::Mm,
    );
    let after = |label: &str, n: usize| {
        let at = texts.iter().position(|t| t == label);
        at.and_then(|i| texts.get(i + n)).map(String::as_str)
    };
    assert_eq!(after("Position", 1), Some("X"), "{texts:?}");
    assert_eq!(after("X", 1), Some("10.000"), "{texts:?}");
    assert_eq!(after("X", 2), Some("mm"), "{texts:?}");
    assert_eq!(after("Y", 1), Some("200.000"), "{texts:?}");
}

/// A wire's position is its start: the pair reads Start (mockup row 43).
#[test]
fn a_wire_position_reads_start() {
    let (_dir, mut app) = app(false);
    let texts = shown(
        &mut app,
        SelectedItem::new(Uuid::from_u128(WIRE), SelectedKind::Wire),
        Unit::Mm,
    );
    assert!(texts.iter().any(|t| t == "Start"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Position"), "{texts:?}");
}

// ── mockup rows 43, 45, 47: wire Start / End, power-port State, note Text ──

const RUN_WIRE: u128 = 11;
const PORT: u128 = 12;
const NOTE: u128 = 13;

/// A sheet with a 10 mm wire from (10, 10) to (20, 10), a +3V3 power port and
/// a text note.
fn wire_port_note_sheet() -> SchematicSheet {
    use signex_types::schematic::{HAlign, TextNote, VAlign, Wire};
    SchematicSheet {
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: Uuid::from_u128(RUN_WIRE),
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            stroke_width: 0.0,
            color: None,
            locked: false,
            unknown_columns: Default::default(),
        }],
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(PORT),
            lib_id: "power:+3V3".into(),
            value: "+3V3".into(),
            is_power: true,
            position: Point::new(60.0, 60.0),
            ..Default::default()
        }],
        text_notes: vec![TextNote {
            uuid: Uuid::from_u128(NOTE),
            text: "note".into(),
            position: Point::new(90.0, 40.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }],
        ..Default::default()
    }
}

fn wire_port_note_app() -> (tempfile::TempDir, Signex) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    add_sheet_with(
        &mut app,
        &dir.path().join("wire_port_note.snxsch"),
        wire_port_note_sheet(),
    );
    // The rows are typed in mm: pinned, not read from the shared prefs.
    app.ui_state.unit = Unit::Mm;
    app.document_view.panel_ctx.unit = Unit::Mm;
    (dir, app)
}

fn active_doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

/// Select `item` as a click does: inside one pass of the update loop.
fn select(app: &mut Signex, item: SelectedItem) {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let _ = app.update(crate::app::Message::Ui(crate::app::UiMsg::Noop));
}

fn panel_msg(app: &mut Signex, msg: crate::panels::PanelMsg) {
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        msg,
    )));
}

fn undo(app: &mut Signex) {
    let _ = app.update(crate::app::Message::Edit(crate::app::EditMsg::Undo));
}

/// Type `text` into `field` of `item` and press Enter.
fn type_field(app: &mut Signex, item: SelectedItem, field: crate::panels::PlacedField, text: &str) {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    panel_msg(
        app,
        PanelMsg::PlacedEdit(PlacedEditMsg::Typed {
            item,
            field: field.clone(),
            text: text.into(),
        }),
    );
    panel_msg(
        app,
        PanelMsg::PlacedEdit(PlacedEditMsg::Submitted { item, field }),
    );
}

/// Mockup row 43: Start and End are one X / Y pair row each, both
/// editable, and the read-only Length follows.
#[test]
fn a_wires_start_and_end_are_pair_rows() {
    let (_dir, mut app) = wire_port_note_app();
    let wire = SelectedItem::new(Uuid::from_u128(RUN_WIRE), SelectedKind::Wire);
    let texts = shown(&mut app, wire, Unit::Mm);
    for label in ["Start", "End", "Length"] {
        assert!(texts.iter().any(|t| t == label), "lacks {label}: {texts:?}");
    }
    let axes = texts.iter().filter(|t| *t == "X" || *t == "Y").count();
    assert_eq!(axes, 4, "two X / Y pairs: {texts:?}");
    assert!(
        !texts.iter().any(|t| t.starts_with("End X")),
        "End is one pair row, not two boxes: {texts:?}"
    );
    assert!(texts.iter().any(|t| t == "10.000 mm"), "{texts:?}");
}

/// Maintainer decision 2026-11-20: a typed End X stretches the end only,
/// in one undo step, and Length follows.
#[test]
fn a_typed_end_stretches_only_the_end() {
    use crate::panels::PlacedField;
    let (_dir, mut app) = wire_port_note_app();
    let wire = SelectedItem::new(Uuid::from_u128(RUN_WIRE), SelectedKind::Wire);
    select(&mut app, wire);
    type_field(&mut app, wire, PlacedField::EndX, "30");
    let moved = &active_doc(&app).wires[0];
    assert_eq!(moved.start, Point::new(10.0, 10.0), "the start stays");
    assert_eq!(moved.end, Point::new(30.0, 10.0));
    let after = shown(&mut app, wire, Unit::Mm);
    assert!(after.iter().any(|t| t == "20.000 mm"), "{after:?}");
    undo(&mut app);
    let back = &active_doc(&app).wires[0];
    let ends = (back.start, back.end);
    assert_eq!(ends, (Point::new(10.0, 10.0), Point::new(20.0, 10.0)));
}

/// Maintainer decision 2026-11-20: a typed Start X stretches the start only
/// (the wire does not move), in one undo step, and Length follows.
#[test]
fn a_typed_start_stretches_only_the_start() {
    use crate::panels::PlacedField;
    let (_dir, mut app) = wire_port_note_app();
    let wire = SelectedItem::new(Uuid::from_u128(RUN_WIRE), SelectedKind::Wire);
    select(&mut app, wire);
    type_field(&mut app, wire, PlacedField::X, "5");
    let moved = &active_doc(&app).wires[0];
    assert_eq!(moved.start, Point::new(5.0, 10.0));
    assert_eq!(moved.end, Point::new(20.0, 10.0), "the end stays");
    let after = shown(&mut app, wire, Unit::Mm);
    assert!(after.iter().any(|t| t == "15.000 mm"), "{after:?}");
    // Start Y (A4, Lower Left origin: 190 shown is 20 stored) turns it.
    type_field(&mut app, wire, PlacedField::Y, "190");
    let turned = &active_doc(&app).wires[0];
    assert_eq!(turned.start, Point::new(5.0, 20.0));
    assert_eq!(turned.end, Point::new(20.0, 10.0), "the end stays");
    undo(&mut app);
    let start = active_doc(&app).wires[0].start;
    assert_eq!(start, Point::new(5.0, 10.0), "one undo step each");
    undo(&mut app);
    let back = &active_doc(&app).wires[0];
    let ends = (back.start, back.end);
    assert_eq!(ends, (Point::new(10.0, 10.0), Point::new(20.0, 10.0)));
}

/// Mockup row 45: a power port ends in State ▸ Locked; its checkbox locks
/// the port.
#[test]
fn a_power_ports_locked_row_locks_it() {
    use crate::panels::PanelMsg;
    let (_dir, mut app) = wire_port_note_app();
    let port = SelectedItem::new(Uuid::from_u128(PORT), SelectedKind::Symbol);
    select(&mut app, port);
    let ctx = app.document_view.panel_ctx.clone();
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    let window = iced::Size::new(400.0, 4000.0);
    let laid = crate::layout_probe::lay_out_texts(view, window);
    let locked = laid
        .iter()
        .find(|t| t.text == "Locked")
        .expect("Locked row");
    let checkbox = iced::Point::new(
        locked.bounds.x + crate::panels::PROPERTY_LABEL_WIDTH + 16.0,
        locked.bounds.center_y(),
    );
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    let sent = crate::layout_probe::messages_on_click_at(view, window, None, checkbox);
    let toggle = sent
        .into_iter()
        .find(|m| matches!(m, PanelMsg::ToggleSymbolLocked(id) if *id == port.uuid))
        .expect("the Locked checkbox toggles the port");
    panel_msg(&mut app, toggle);
    assert!(active_doc(&app).symbols[0].locked, "the port is locked");
}

/// Send `action` to the Text box of `note`.
fn note_act(app: &mut Signex, note: SelectedItem, action: iced::widget::text_editor::Action) {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    panel_msg(
        app,
        PanelMsg::PlacedEdit(PlacedEditMsg::NoteActed { item: note, action }),
    );
}

/// Mockup row 47: typing into the note's Text box keeps a draft (the sheet
/// unchanged); Ctrl+Enter applies the whole multi-line text as one undo
/// step.
#[test]
fn a_notes_multi_line_edit_commits_once() {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    use iced::widget::text_editor::{Action, Edit, Motion};
    let (_dir, mut app) = wire_port_note_app();
    let note = SelectedItem::new(Uuid::from_u128(NOTE), SelectedKind::TextNote);
    select(&mut app, note);
    note_act(&mut app, note, Action::Move(Motion::DocumentEnd));
    note_act(&mut app, note, Action::Edit(Edit::Enter));
    for c in "two".chars() {
        note_act(&mut app, note, Action::Edit(Edit::Insert(c)));
    }
    assert_eq!(
        active_doc(&app).text_notes[0].text,
        "note",
        "typing keeps a draft"
    );
    panel_msg(
        &mut app,
        PanelMsg::PlacedEdit(PlacedEditMsg::NoteSubmitted { item: note }),
    );
    assert_eq!(active_doc(&app).text_notes[0].text, "note\ntwo");
    undo(&mut app);
    assert_eq!(active_doc(&app).text_notes[0].text, "note", "one undo step");
}

/// Mockup row 47: text typed into a note and left by selecting another
/// object is applied, not dropped.
#[test]
fn leaving_a_typed_note_applies_its_text() {
    use iced::widget::text_editor::{Action, Edit, Motion};
    let (_dir, mut app) = wire_port_note_app();
    let note = SelectedItem::new(Uuid::from_u128(NOTE), SelectedKind::TextNote);
    select(&mut app, note);
    note_act(&mut app, note, Action::Move(Motion::DocumentEnd));
    note_act(&mut app, note, Action::Edit(Edit::Insert('!')));
    let wire = SelectedItem::new(Uuid::from_u128(RUN_WIRE), SelectedKind::Wire);
    select(&mut app, wire);
    assert_eq!(active_doc(&app).text_notes[0].text, "note!");
}

/// The messages the note's Properties view sends while the pointer moves
/// into the Text box and out of the panel, twice.
fn messages_moving_over_the_text_box(app: &Signex) -> Vec<crate::panels::PanelMsg> {
    let ctx = app.document_view.panel_ctx.clone();
    let view = || {
        super::view_selected_element_properties(
            &ctx,
            iced::Color::WHITE,
            iced::Color::WHITE,
            iced::Color::BLACK,
        )
    };
    let window = iced::Size::new(400.0, 4000.0);
    let laid = crate::layout_probe::lay_out_texts(view(), window);
    let label = laid.iter().rfind(|t| t.text == "Text").expect("Text row");
    let inside = iced::Point::new(
        label.bounds.x + crate::panels::PROPERTY_LABEL_WIDTH + 30.0,
        label.bounds.center_y(),
    );
    let outside = iced::Point::new(395.0, 3990.0);
    let path = [inside, outside, inside, outside];
    crate::layout_probe::messages_for_moves(view(), window, &path)
}

/// The pointer leaving the Text box commits nothing: typing, moving in and
/// out, typing more and then Ctrl+Enter is one edit and one undo step.
#[test]
fn moving_the_pointer_in_and_out_while_typing_is_one_undo_step() {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    use iced::widget::text_editor::{Action, Edit, Motion};
    let (_dir, mut app) = wire_port_note_app();
    let note = SelectedItem::new(Uuid::from_u128(NOTE), SelectedKind::TextNote);
    select(&mut app, note);
    note_act(&mut app, note, Action::Move(Motion::DocumentEnd));
    note_act(&mut app, note, Action::Edit(Edit::Insert('a')));
    for msg in messages_moving_over_the_text_box(&app) {
        panel_msg(&mut app, msg);
    }
    assert_eq!(active_doc(&app).text_notes[0].text, "note", "nothing yet");
    note_act(&mut app, note, Action::Edit(Edit::Insert('b')));
    for msg in messages_moving_over_the_text_box(&app) {
        panel_msg(&mut app, msg);
    }
    panel_msg(
        &mut app,
        PanelMsg::PlacedEdit(PlacedEditMsg::NoteSubmitted { item: note }),
    );
    assert_eq!(active_doc(&app).text_notes[0].text, "noteab");
    undo(&mut app);
    assert_eq!(active_doc(&app).text_notes[0].text, "note");
    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "the whole edit was one undo step");
}

/// The texts of the Properties view of `item` as laid out in a 400 px
/// panel, bidi isolation marks dropped, after `adjust` has set what the
/// test needs on the panel context.
fn laid_out(
    app: &mut Signex,
    item: SelectedItem,
    adjust: impl FnOnce(&mut crate::panels::PanelContext),
) -> Vec<crate::layout_probe::LaidOutText> {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.unit = Unit::Mm;
    ctx.paper_size = "A4".into();
    adjust(&mut ctx);
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    crate::layout_probe::lay_out_texts(view, iced::Size::new(400.0, 4000.0))
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

/// The bounds of the last text that reads `label`: a row's own text, after
/// any illustration callout of the same name.
fn row_text(texts: &[crate::layout_probe::LaidOutText], label: &str) -> iced::Rectangle {
    texts
        .iter()
        .rev()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("no text {label:?}: {texts:#?}"))
        .bounds
}

/// Mockup row 44: Justification is a row like every other, its name in the
/// label column at the top of the grid (`.fr.top`), with the anchor word
/// centred beside the grid, not a heading on a line above the grid.
#[test]
fn the_justification_name_sits_on_the_grids_row() {
    let (_dir, mut app) = app(false);
    let label = SelectedItem::new(Uuid::from_u128(LABEL), SelectedKind::Label);
    let texts = laid_out(&mut app, label, |_| {});
    let name = row_text(&texts, "Justification");
    let word = row_text(&texts, "Bottom left");
    // The grid is three cells and four gaps high; the word is centred on it.
    let body = crate::styles::TypeScale::DEFAULT.body;
    let gap = crate::styles::Spacing::DEFAULT.xs / 2.0;
    let grid_h = body * crate::panels::form_look::ANCHOR_CELL_EM * 3.0 + gap * 4.0;
    let grid_top = word.center_y() - grid_h / 2.0;
    let name_top = grid_top + body * super::rows::TOP_LABEL_INSET_EM;
    assert!(
        (name.y - name_top).abs() < name.height / 2.0,
        "the name is at the grid's top: name {name:?}, word {word:?}, grid top {grid_top}"
    );
    assert!(
        name.x + name.width <= word.x,
        "the name is left of the grid and its word: {name:?}, {word:?}"
    );
    let net_name = row_text(&texts, "Net Name");
    assert!(
        (name.x - net_name.x).abs() < 1.0,
        "the name is in the label column: {name:?}, {net_name:?}"
    );
}

/// Mockup row 44: with project classes to pick from, Net Class is the row
/// straight under Net Name, before Font.
#[test]
fn net_class_is_the_row_straight_under_net_name() {
    let (_dir, mut app) = app(false);
    let label = SelectedItem::new(Uuid::from_u128(LABEL), SelectedKind::Label);
    let texts = laid_out(&mut app, label, |ctx| {
        ctx.net_classes.label = Some(crate::panels::LabelClassPick {
            project: crate::app::ProjectId::test_id(1),
            net: "NET".into(),
            classes: vec![signex_types::net_class::NetClass {
                name: "HighSpeed".into(),
                nets: vec!["NET".into()],
                ..Default::default()
            }],
        });
    });
    let net_name = row_text(&texts, "Net Name");
    let mut column: Vec<&crate::layout_probe::LaidOutText> = texts
        .iter()
        .filter(|t| (t.bounds.x - net_name.x).abs() < 1.0 && t.bounds.y >= net_name.y)
        .collect();
    column.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    let names: Vec<&str> = column.iter().take(3).map(|t| t.text.as_str()).collect();
    assert_eq!(names, ["Net Name", "Net Class", "Font"], "{texts:#?}");
}

// ── #2640: the coordinate bound, a note's Rotation, the part ⋯ menu ──

/// A Position row refuses a coordinate the file cannot store: nothing
/// moves, Messages says why, the draft stays and the sheet stays saveable.
#[test]
fn a_position_past_the_files_range_is_refused_and_the_sheet_stays_saveable() {
    use crate::panels::PlacedField;
    const SAID: &str = "too far out for the sheet to be saved";
    let (_dir, mut app) = wire_port_note_app();
    let port = SelectedItem::new(Uuid::from_u128(PORT), SelectedKind::Symbol);
    select(&mut app, port);
    let before = crate::diagnostics::logged_count(SAID);
    type_field(&mut app, port, PlacedField::X, "1e13");
    assert_eq!(active_doc(&app).symbols[0].position, Point::new(60.0, 60.0));
    assert!(crate::diagnostics::logged_count(SAID) > before, "said why");
    let draft = app.document_view.panel_ctx.placed.draft.as_ref();
    assert_eq!(
        draft.map(|d| d.text.as_str()),
        Some("1e13"),
        "the draft stays"
    );
    let engine = app.document_state.active_engine().expect("engine");
    assert!(engine.serialize().is_ok(), "the sheet is still saveable");
}

/// The wire / port / note sheet with the note turned to `degrees`.
fn note_app(degrees: f64) -> (tempfile::TempDir, Signex) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let mut sheet = wire_port_note_sheet();
    sheet.text_notes[0].rotation = degrees;
    add_sheet_with(&mut app, &dir.path().join("note.snxsch"), sheet);
    (dir, app)
}

/// The colour the `segment` cell of `row` is drawn with in the Properties
/// of `item`: the pixel just inside the top-left of its label, above the
/// glyphs. The marked cell has the active fill, the others the track.
fn segment_fill(app: &mut Signex, item: SelectedItem, row: &str, segment: &str) -> [u8; 4] {
    // The size `laid_out` lays the view out in.
    let size = iced::Size::new(400.0, 4000.0);
    let texts = laid_out(app, item, |_| {});
    let middle = |t: &crate::layout_probe::LaidOutText| t.bounds.y + t.bounds.height / 2.0;
    let cell = (texts.iter().filter(|t| t.text == row))
        .find_map(|label| {
            texts.iter().find(|t| {
                t.text == segment
                    && t.bounds.x > label.bounds.x
                    && (middle(t) - middle(label)).abs() < 8.0
            })
        })
        .unwrap_or_else(|| panic!("{segment:?} of {row:?} missing from {texts:#?}"))
        .bounds;
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.unit = Unit::Mm;
    ctx.paper_size = "A4".into();
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    let pixels = crate::layout_probe::draw_pixels(view, size);
    let (x, y) = ((cell.x + 1.0) as usize, (cell.y + 1.0) as usize);
    let at = (y * size.width as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

/// A note at 45° (from a file) marks no Rotation step, as the Tab form
/// does, where it showed as 90°; at 90° the 90° step is marked. Showing the
/// row writes nothing.
#[test]
fn a_note_off_the_quarter_turns_marks_no_rotation_step() {
    let note = SelectedItem::new(Uuid::from_u128(NOTE), SelectedKind::TextNote);
    let steps = ["0°", "90°", "180°", "270°"];
    let (_on_dir, mut on_step) = note_app(90.0);
    let on = segment_fill(&mut on_step, note, "Rotation", "90°");
    let off = segment_fill(&mut on_step, note, "Rotation", "0°");
    assert_ne!(on, off, "90° draws as on");

    let (_dir, mut app) = note_app(45.0);
    select(&mut app, note);
    for step in steps {
        let fill = segment_fill(&mut app, note, "Rotation", step);
        assert_eq!(fill, off, "{step} is not marked for 45°");
    }
    assert_eq!(active_doc(&app).text_notes[0].rotation, 45.0);
    let engine = app.document_state.active_engine().expect("engine");
    assert!(!engine.can_undo(), "nothing was rewritten");
}

/// The part ⋯ menu closes on Esc (the part stays selected) and when the
/// part is no longer the one selected, so selecting it again shows the
/// menu closed.
#[test]
fn the_part_menu_closes_on_esc_and_on_a_new_selection() {
    use crate::panels::{PanelKind, PanelMsg, PartPanelMsg};
    let (_dir, mut app) = app(false);
    app.ui_state.first_run_tour_open = false;
    app.document_view.dock.show_panel(PanelKind::Properties);
    let part = SelectedItem::new(Uuid::from_u128(PART), SelectedKind::Symbol);
    let label = SelectedItem::new(Uuid::from_u128(LABEL), SelectedKind::Label);
    let menu = |app: &Signex| app.document_view.panel_ctx.part_panel.menu_for;
    let toggle = PanelMsg::Part(PartPanelMsg::MenuToggled(part.uuid));

    select(&mut app, part);
    panel_msg(&mut app, toggle.clone());
    assert_eq!(menu(&app), Some(part.uuid));
    let _ = app.handle_escape_pressed(None);
    assert_eq!(menu(&app), None, "Esc closes the menu");
    let selected = &app.interaction_state.active_canvas().selected;
    assert_eq!(selected.as_slice(), [part], "and only the menu");

    panel_msg(&mut app, toggle);
    assert_eq!(menu(&app), Some(part.uuid));
    select(&mut app, label);
    assert_eq!(menu(&app), None, "another selection closes it");
    select(&mut app, part);
    assert_eq!(menu(&app), None, "the part comes back with it closed");
}

const GLOBAL_PORT: u128 = 21;
const HIER_PORT: u128 = 22;

/// The label sheet with a global and a hierarchical port beside the net
/// label.
fn ports_app() -> (tempfile::TempDir, Signex) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let mut s = sheet(false);
    for (id, kind, x) in [
        (GLOBAL_PORT, LabelType::Global, 120.0),
        (HIER_PORT, LabelType::Hierarchical, 150.0),
    ] {
        let mut port = Label::new("PORT", Point::new(x, 10.0), kind);
        port.uuid = Uuid::from_u128(id);
        s.labels.push(port);
    }
    add_sheet_with(&mut app, &dir.path().join("ports.snxsch"), s);
    (dir, app)
}

/// What a click at `point` on the Properties view of `item` sends.
fn clicked_at(
    app: &mut Signex,
    item: SelectedItem,
    point: iced::Point,
) -> Vec<crate::panels::PanelMsg> {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.unit = Unit::Mm;
    ctx.paper_size = "A4".into();
    let view = super::view_selected_element_properties(
        &ctx,
        iced::Color::WHITE,
        iced::Color::WHITE,
        iced::Color::BLACK,
    );
    crate::layout_probe::messages_on_click_at(view, iced::Size::new(400.0, 4000.0), None, point)
}

/// #2639 (Caner, 2026-11-27): a global and a hierarchical port show the
/// Justification row as a net label does, and a press on the grid's middle
/// right cell sends `EditLabelDirection` for that port (anchor at the right,
/// reading left). The net label keeps its row.
#[test]
fn ports_show_the_justification_grid_and_a_press_sets_the_direction() {
    use signex_types::schematic::HAlign;
    let (_dir, mut app) = ports_app();
    for id in [GLOBAL_PORT, HIER_PORT, LABEL] {
        let item = SelectedItem::new(Uuid::from_u128(id), SelectedKind::Label);
        let texts = laid_out(&mut app, item, |_| {});
        let name = row_text(&texts, "Justification");
        let word = row_text(&texts, "Bottom left");
        assert!(name.x + name.width <= word.x, "{id}: {name:?} {word:?}");
        // The grid ends a row gap left of its word; its right column's
        // centre is the container padding and half a cell further in.
        let body = crate::styles::TypeScale::DEFAULT.body;
        let gap = crate::styles::Spacing::DEFAULT.xs / 2.0;
        let cell = body * crate::panels::form_look::ANCHOR_CELL_EM;
        let right_cell = iced::Point::new(
            word.x - crate::styles::Spacing::DEFAULT.m - gap - cell / 2.0,
            word.center_y(),
        );
        let sent = clicked_at(&mut app, item, right_cell);
        assert!(
            sent.iter().any(|m| matches!(
                m,
                crate::panels::PanelMsg::EditLabelDirection(uuid, deg, HAlign::Right)
                    if *uuid == item.uuid && *deg == 0.0
            )),
            "{id}: {sent:?}"
        );
    }
}
