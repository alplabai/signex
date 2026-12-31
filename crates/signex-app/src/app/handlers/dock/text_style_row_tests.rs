//! #4394: the Style row of a net label, a text note, a part's designator and
//! value and a parameter text selected on its own. A Bold or Italic box sets
//! that one flag of the stored style through the path `set_object_text` and
//! `set_part_text` set it, one undo step each; the row reads the stored
//! style back from the selection; a designator with no stored text is
//! refused with a Messages line.

use signex_engine::TextTarget;
use signex_types::schematic::{
    HAlign, Label, LabelType, Point, SCHEMATIC_TEXT_MM, SchematicSheet, SelectedItem, SelectedKind,
    Symbol, TextNote, TextProp, TextStyle, VAlign,
};
use uuid::Uuid;

use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{PanelKind, PanelMsg, PlacedEditMsg};

const LABEL: Uuid = Uuid::from_u128(0x4394_0001);
const NOTE: Uuid = Uuid::from_u128(0x4394_0002);
const PART: Uuid = Uuid::from_u128(0x4394_0003);
const BARE: Uuid = Uuid::from_u128(0x4394_0004);
const PARAMETER: Uuid = Uuid::from_u128(0x4394_0005);
const WINDOW: iced::Size = iced::Size::new(360.0, 6000.0);

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};
const BOLD_ITALIC: TextStyle = TextStyle {
    bold: true,
    italic: true,
};

fn text_prop(at: Point) -> TextProp {
    TextProp {
        position: at,
        rotation: 0.0,
        font_size: SCHEMATIC_TEXT_MM,
        font_family: None,
        style: TextStyle::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Center,
        hidden: false,
    }
}

/// A net label, a plain note, a part with a designator, a value and a shown
/// Tolerance text, and a part with no stored designator or value text.
fn sheet() -> SchematicSheet {
    let mut part = Symbol {
        uuid: PART,
        lib_id: "Device:R".into(),
        reference: "R1".into(),
        value: "10k".into(),
        position: Point::new(76.2, 76.2),
        ref_text: Some(text_prop(Point::new(76.2, 72.0))),
        val_text: Some(text_prop(Point::new(76.2, 80.0))),
        ..Default::default()
    };
    part.fields.insert("Tolerance".into(), "1%".into());
    let tolerance = part.new_field_text("Tolerance", PARAMETER);
    assert!(part.set_field_text("Tolerance", Some(tolerance)));
    let bare = Symbol {
        uuid: BARE,
        lib_id: "Device:R".into(),
        reference: "R2".into(),
        value: "1k".into(),
        position: Point::new(127.0, 76.2),
        ..Default::default()
    };
    SchematicSheet {
        uuid: Uuid::from_u128(0x4394),
        paper_size: "A4".into(),
        labels: vec![Label::with_id(
            LABEL,
            "SDA",
            Point::new(25.4, 25.4),
            LabelType::Net,
        )],
        text_notes: vec![TextNote {
            uuid: NOTE,
            text: "NOTE".into(),
            position: Point::new(50.8, 120.0),
            rotation: 0.0,
            font_size: SCHEMATIC_TEXT_MM,
            font_family: None,
            style: TextStyle::default(),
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
        symbols: vec![part, bare],
        ..Default::default()
    }
}

fn app() -> (Signex, tempfile::TempDir) {
    app_of(sheet())
}

fn app_of(sheet: SchematicSheet) -> (Signex, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet);
    (app, dir)
}

fn doc(app: &Signex) -> &SchematicSheet {
    app.document_state
        .active_engine()
        .expect("engine")
        .document()
}

/// The sheet as data, to compare whole.
fn value(sheet: &SchematicSheet) -> serde_json::Value {
    serde_json::to_value(sheet).expect("a sheet serialises")
}

fn select(app: &mut Signex, item: SelectedItem) {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
}

/// The placed edits a click on `label` in the Properties panel of the
/// selection publishes; any other message fails the test.
fn click(app: &Signex, label: &str) -> Vec<PlacedEditMsg> {
    let ctx = &app.document_view.panel_ctx;
    let view = crate::panels::view_panel(PanelKind::Properties, ctx);
    (crate::layout_probe::messages_on_click(view, WINDOW, label).into_iter())
        .map(|msg| match msg {
            PanelMsg::PlacedEdit(edit) => edit,
            other => panic!("{label}: {other:?}"),
        })
        .collect()
}

fn send(app: &mut Signex, edit: PlacedEditMsg) {
    let msg = PanelMsg::PlacedEdit(edit);
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

/// The stored style of each text the rows edit.
fn style_of(app: &Signex, item: SelectedItem) -> TextStyle {
    let sheet = doc(app);
    let part = |id| sheet.symbols.iter().find(|s| s.uuid == id).expect("part");
    match item.kind {
        SelectedKind::Label => sheet.labels[0].style,
        SelectedKind::TextNote => sheet.text_notes[0].style,
        SelectedKind::SymbolRefField => part(item.uuid).ref_text.as_ref().expect("text").style,
        SelectedKind::SymbolValField => part(item.uuid).val_text.as_ref().expect("text").style,
        SelectedKind::SymbolParamField => {
            let (_, field) = sheet.field_text_by_id(item.uuid).expect("text");
            field.text.style
        }
        kind => panic!("no Style row for {kind:?}"),
    }
}

/// The edit a box of the row sends for `item` and `style`.
fn picked(item: SelectedItem, style: TextStyle) -> PlacedEditMsg {
    let target = match item.kind {
        SelectedKind::Label => TextTarget::Label(item.uuid),
        SelectedKind::TextNote => TextTarget::TextNote(item.uuid),
        SelectedKind::SymbolRefField => TextTarget::SymbolReference(item.uuid),
        SelectedKind::SymbolValField => TextTarget::SymbolValue(item.uuid),
        SelectedKind::SymbolParamField => {
            let text_id = item.uuid;
            return PlacedEditMsg::ParameterStylePicked { text_id, style };
        }
        kind => panic!("no Style row for {kind:?}"),
    };
    PlacedEditMsg::TextStylePicked { target, style }
}

fn rows() -> [(&'static str, SelectedItem); 5] {
    [
        ("net label", SelectedItem::new(LABEL, SelectedKind::Label)),
        ("note", SelectedItem::new(NOTE, SelectedKind::TextNote)),
        (
            "designator",
            SelectedItem::new(PART, SelectedKind::SymbolRefField),
        ),
        (
            "value",
            SelectedItem::new(PART, SelectedKind::SymbolValField),
        ),
        (
            "parameter",
            SelectedItem::new(PARAMETER, SelectedKind::SymbolParamField),
        ),
    ]
}

/// Each row's Bold box turns bold on, one undo step; read back from the
/// stored text, its Italic box then keeps bold and turns italic on.
#[test]
fn each_style_row_sets_bold_then_italic_one_undo_step_each() {
    for (name, item) in rows() {
        let (mut app, _dir) = app();
        select(&mut app, item);
        let before = value(doc(&app));

        let sent = click(&app, "Bold");
        assert_eq!(sent, vec![picked(item, BOLD)], "{name}");
        send(&mut app, sent[0].clone());
        assert_eq!(style_of(&app, item), BOLD, "{name}");

        select(&mut app, item);
        let sent = click(&app, "Italic");
        assert_eq!(sent, vec![picked(item, BOLD_ITALIC)], "{name}: reads bold");
        send(&mut app, sent[0].clone());
        assert_eq!(style_of(&app, item), BOLD_ITALIC, "{name}");

        let engine = app.document_state.active_engine_mut().expect("engine");
        assert!(engine.undo().expect("undoes").is_some(), "{name}");
        assert!(engine.undo().expect("undoes").is_some(), "{name}");
        assert_eq!(value(engine.document()), before, "{name}: two steps");
        assert!(!engine.can_undo(), "{name}: one step each");
    }
}

/// A box that is ticked turns its flag off and keeps the other.
#[test]
fn a_ticked_box_turns_its_flag_off() {
    for (name, item) in rows() {
        let (mut app, _dir) = app();
        select(&mut app, item);
        send(&mut app, picked(item, BOLD_ITALIC));
        select(&mut app, item);

        let sent = click(&app, "Bold");

        let italic = TextStyle {
            bold: false,
            italic: true,
        };
        assert_eq!(sent, vec![picked(item, italic)], "{name}");
    }
}

/// A part with no stored designator text is refused as `set_object_text`
/// refuses it: nothing changes and Messages says why.
#[test]
fn a_designator_with_no_stored_text_is_refused_in_messages() {
    let (mut app, _dir) = app();
    let before = value(doc(&app));
    let mark = crate::diagnostics::newest_entry_id();

    let item = SelectedItem::new(BARE, SelectedKind::SymbolRefField);
    send(&mut app, picked(item, BOLD));

    assert_eq!(value(doc(&app)), before);
    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        said.iter().any(|e| e.message.contains("bold or italic")),
        "{said:?}"
    );
}

/// A rich note keeps its bold and italic in its own text: no Style row.
#[test]
fn a_rich_note_has_no_style_row() {
    let mut rich = sheet();
    rich.text_notes[0].format = signex_types::schematic::TextNoteFormat::Typst;
    let (mut app, _dir) = app_of(rich);
    select(&mut app, SelectedItem::new(NOTE, SelectedKind::TextNote));

    let ctx = &app.document_view.panel_ctx;
    let view = crate::panels::view_panel(PanelKind::Properties, ctx);
    let shown = crate::layout_probe::lay_out_texts(view, WINDOW);
    assert!(!shown.iter().any(|t| t.text == "Bold"), "{shown:?}");
}

const PORT: Uuid = Uuid::from_u128(0x4394_0006);
const BARE_PORT: Uuid = Uuid::from_u128(0x4394_0007);

/// A power port VCC whose name has a stored text, and one GND whose has
/// none.
fn ports() -> SchematicSheet {
    let port = |uuid, value: &str, at: Point, val_text| Symbol {
        uuid,
        lib_id: "power:VCC".into(),
        reference: "#PWR01".into(),
        value: value.into(),
        is_power: true,
        position: at,
        val_text,
        ..Default::default()
    };
    let at = Point::new(50.8, 50.8);
    let other = Point::new(101.6, 50.8);
    SchematicSheet {
        uuid: Uuid::from_u128(0x4395),
        paper_size: "A4".into(),
        symbols: vec![
            port(PORT, "VCC", at, Some(text_prop(Point::new(50.8, 47.0)))),
            port(BARE_PORT, "GND", other, None),
        ],
        ..Default::default()
    }
}

/// Caner, 2026-12-29: a power port's Properties have the Bold and Italic
/// row too. It sets the name's style as a value's row does, one undo step
/// each, and reads the stored style back.
#[test]
fn a_power_ports_style_row_sets_its_names_bold_then_italic() {
    let (mut app, _dir) = app_of(ports());
    let item = SelectedItem::new(PORT, SelectedKind::Symbol);
    let target = TextTarget::SymbolValue(PORT);
    let name_style = |app: &Signex| {
        let port = doc(app)
            .symbols
            .iter()
            .find(|s| s.uuid == PORT)
            .expect("port");
        port.val_text.as_ref().expect("text").style
    };
    select(&mut app, item);
    let before = value(doc(&app));

    // The name's row reads "Text Style"; "Style" stays the shape tiles.
    let view = crate::panels::view_panel(PanelKind::Properties, &app.document_view.panel_ctx);
    let texts: Vec<String> = (crate::layout_probe::lay_out_texts(view, WINDOW).into_iter())
        .map(|t| t.text)
        .collect();
    assert_eq!(
        texts.iter().filter(|t| *t == "Text Style").count(),
        1,
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Style"), "{texts:?}");

    let sent = click(&app, "Bold");
    let bold = PlacedEditMsg::TextStylePicked {
        target,
        style: BOLD,
    };
    assert_eq!(sent, vec![bold]);
    send(&mut app, sent[0].clone());
    assert_eq!(name_style(&app), BOLD);

    select(&mut app, item);
    let sent = click(&app, "Italic");
    let both = PlacedEditMsg::TextStylePicked {
        target,
        style: BOLD_ITALIC,
    };
    assert_eq!(sent, vec![both], "reads bold back");
    send(&mut app, sent[0].clone());
    assert_eq!(name_style(&app), BOLD_ITALIC);

    let engine = app.document_state.active_engine_mut().expect("engine");
    assert!(engine.undo().expect("undoes").is_some());
    assert!(engine.undo().expect("undoes").is_some());
    assert_eq!(value(engine.document()), before, "two steps");
}

/// A power port whose name has no stored text is refused as a part's
/// value is: nothing changes and Messages says why.
#[test]
fn a_power_port_with_no_stored_name_text_is_refused_in_messages() {
    let (mut app, _dir) = app_of(ports());
    let before = value(doc(&app));
    let mark = crate::diagnostics::newest_entry_id();

    let target = TextTarget::SymbolValue(BARE_PORT);
    send(
        &mut app,
        PlacedEditMsg::TextStylePicked {
            target,
            style: BOLD,
        },
    );

    assert_eq!(value(doc(&app)), before);
    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        said.iter().any(|e| e.message.contains("bold or italic")),
        "{said:?}"
    );
}

/// #4403 review: ticking Bold on a text whose family has no bold face (the
/// bundled JetBrains Mono has Regular and Medium only) says so in Messages at
/// once, as a family pick does, and only once: Italic after it adds nothing.
#[test]
fn ticking_bold_in_a_family_with_no_bold_face_is_said_once_at_once() {
    // The missing-font check waits for the installed-font catalog; a test
    // run starts no font scan, so install a hermetic one first.
    crate::fonts::catalog::install(
        crate::fonts::catalog::FontCatalog::from_families::<_, &str>([]),
    );
    crate::fonts::measure::install_hermetic();
    let mut sheet = sheet();
    sheet.labels[0].font_family = Some("JetBrains Mono".into());
    let (mut app, _dir) = app_of(sheet);
    let mark = crate::diagnostics::newest_entry_id();
    let no_bold = |mark| {
        (crate::diagnostics::entries_since(mark).entries.into_iter())
            .filter(|e| e.message.contains("JetBrains Mono") && e.message.contains("no bold face"))
            .count()
    };

    let target = TextTarget::Label(LABEL);
    send(
        &mut app,
        PlacedEditMsg::TextStylePicked {
            target,
            style: BOLD,
        },
    );
    assert_eq!(doc(&app).labels[0].style, BOLD);
    assert_eq!(no_bold(mark), 1);

    let style = BOLD_ITALIC;
    send(&mut app, PlacedEditMsg::TextStylePicked { target, style });
    assert_eq!(no_bold(mark), 1);
}
