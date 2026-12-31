//! #4400: the Font Size and Style rows of a sheet symbol and of a sheet
//! entry selected on the sheet. Each pick is one undo step, and the row
//! reads the stored font back.

use signex_engine::TextTarget;
use signex_types::schematic::{
    ChildSheet, Point, SCHEMATIC_PT_TO_MM, SchematicSheet, SelectedItem, SelectedKind, SheetPin,
    SheetTextFont, TextStyle,
};
use uuid::Uuid;

use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::{PanelKind, PanelMsg, PlacedEditMsg};

const CHILD: Uuid = Uuid::from_u128(0x4400_0021);
const PIN: Uuid = Uuid::from_u128(0x4400_0022);
const WINDOW: iced::Size = iced::Size::new(360.0, 6000.0);
const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};

fn sheet() -> SchematicSheet {
    SchematicSheet {
        paper_size: "A4".into(),
        child_sheets: vec![ChildSheet {
            uuid: CHILD,
            name: "Power".into(),
            filename: "power.snxsch".into(),
            position: Point::new(50.8, 50.8),
            size: (30.48, 20.32),
            stroke_width: 0.0,
            fill: Default::default(),
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: vec![SheetPin {
                uuid: PIN,
                name: "VIN".into(),
                direction: "input".into(),
                position: Point::new(50.8, 55.88),
                rotation: 180.0,
                auto_generated: false,
                user_moved: false,
                font: Default::default(),
            }],
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        ..Default::default()
    }
}

fn app() -> (Signex, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    add_sheet_with(&mut app, &dir.path().join("main.snxsch"), sheet());
    (app, dir)
}

fn child(app: &Signex) -> &ChildSheet {
    &app.document_state
        .active_engine()
        .expect("engine")
        .document()
        .child_sheets[0]
}

fn select(app: &mut Signex, item: SelectedItem) {
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
}

fn click(app: &Signex, label: &str) -> Vec<PanelMsg> {
    let ctx = &app.document_view.panel_ctx;
    let view = crate::panels::view_panel(PanelKind::Properties, ctx);
    crate::layout_probe::messages_on_click(view, WINDOW, label)
}

/// How many times the Properties panel of `item` shows the caption `id`
/// (#4436).
fn captions(app: &mut Signex, item: SelectedItem, id: signex_i18n::MessageId) -> usize {
    select(app, item);
    let caption = (app.ui_state.i18n).message_plain(id, &[]);
    let ctx = &app.document_view.panel_ctx;
    let view = crate::panels::view_panel(PanelKind::Properties, ctx);
    (crate::layout_probe::lay_out_texts(view, WINDOW).into_iter())
        .filter(|laid| laid.text == caption)
        .count()
}

/// #4436: the canvas draws no sheet symbol file name, so its Font rows say
/// the font shows in export only. A harness-typed entry draws its type,
/// not its name, on the canvas and in export, so its rows say the font is
/// stored but not drawn. A plain entry, which is drawn, says neither.
#[test]
fn texts_the_canvas_does_not_draw_say_where_their_font_shows() {
    use signex_i18n::ids::{PROPERTIES_FONT_EXPORT_ONLY, PROPERTIES_FONT_NOT_DRAWN};
    let (mut app, _dir) = app();
    let symbol = SelectedItem::new(CHILD, SelectedKind::ChildSheet);
    let entry = SelectedItem::new(PIN, SelectedKind::SheetPin);
    let export_only = PROPERTIES_FONT_EXPORT_ONLY;
    assert_eq!(captions(&mut app, symbol, export_only), 1, "the file name");
    assert_eq!(captions(&mut app, entry, export_only), 0, "a plain entry");
    assert_eq!(captions(&mut app, entry, PROPERTIES_FONT_NOT_DRAWN), 0);

    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let mut typed = sheet();
    typed.harness.entry_types.insert(PIN, "SPI_BUS".into());
    add_sheet_with(&mut app, &dir.path().join("typed.snxsch"), typed);
    assert_eq!(captions(&mut app, entry, export_only), 0, "a harness entry");
    assert_eq!(
        captions(&mut app, entry, PROPERTIES_FONT_NOT_DRAWN),
        1,
        "a harness entry"
    );
}

fn send(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

/// Bold on the first Style row of the selection, then a size, then Default:
/// the name of a sheet symbol and a sheet entry alike.
#[test]
fn the_rows_set_the_font_of_the_name_and_of_an_entry() {
    let name = SelectedItem::new(CHILD, SelectedKind::ChildSheet);
    let entry = SelectedItem::new(PIN, SelectedKind::SheetPin);
    let stored: [fn(&ChildSheet) -> &SheetTextFont; 2] = [|c| &c.name_font, |c| &c.pins[0].font];
    for ((item, target), font) in [
        (name, TextTarget::SheetName(CHILD)),
        (entry, TextTarget::SheetEntry(PIN)),
    ]
    .into_iter()
    .zip(stored)
    {
        let (mut app, _dir) = app();
        select(&mut app, item);

        let sent = click(&app, "Bold");
        let picked = PanelMsg::PlacedEdit(PlacedEditMsg::TextStylePicked {
            target,
            style: BOLD,
        });
        assert_eq!(format!("{sent:?}"), format!("{:?}", [&picked]));
        send(&mut app, picked);
        assert_eq!(font(child(&app)).style, BOLD, "{target:?}");

        let size =
            |size_pt| PanelMsg::PlacedEdit(PlacedEditMsg::SheetTextSizePicked { target, size_pt });
        send(&mut app, size(Some(14)));
        assert_eq!(font(child(&app)).size, Some(14.0 * SCHEMATIC_PT_TO_MM));
        send(&mut app, size(None));
        assert_eq!(font(child(&app)).size, None, "{target:?}: Default");

        // The row reads the stored bold: its box now turns it off.
        select(&mut app, item);
        let sent = click(&app, "Bold");
        let off = PanelMsg::PlacedEdit(PlacedEditMsg::TextStylePicked {
            target,
            style: TextStyle::default(),
        });
        assert_eq!(format!("{sent:?}"), format!("{:?}", [&off]));

        let engine = app.document_state.active_engine_mut().expect("engine");
        for _ in 0..3 {
            assert!(engine.undo().expect("undoes").is_some());
        }
        assert!(font(&engine.document().child_sheets[0]).is_default());
        assert!(!engine.can_undo(), "{target:?}: one step each");
    }
}
