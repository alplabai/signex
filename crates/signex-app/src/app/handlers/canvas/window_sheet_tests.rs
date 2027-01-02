//! A canvas tool in an undocked window looks at, and changes, the sheet of
//! that window (#2326): the main window shows another one meanwhile.

use iced::Task;
use iced::window::Id;
use signex_types::schematic::{HarnessConnector, Point, SchematicSheet};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::queries::tests::path;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::state::WindowKind;
use crate::canvas::CanvasSlot;

const AT: Point = Point { x: 25.4, y: 25.4 };

/// A sheet with one harness connector at [`AT`], with no entry. Both sheets
/// hold the same ids, as a copied sheet does.
fn copied_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    sheet.harness.connectors.push(HarnessConnector {
        uuid: Uuid::from_u128(7),
        harness_type: "SPI_BUS".into(),
        position: AT,
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: Vec::new(),
        locked: false,
    });
    sheet
}

/// `main.snxsch` in the main window and `other.snxsch` in an undocked one.
fn app_with_window() -> (Signex, Id) {
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &path("other.snxsch"), copied_sheet());
    add_sheet_with(&mut app, &path("main.snxsch"), copied_sheet());
    app.ui_state.main_window_id = Some(Id::unique());
    let window = Id::unique();
    let shown = WindowKind::UndockedTab {
        path: path("other.snxsch"),
        title: "other".to_string(),
    };
    app.ui_state.windows.insert(window, shown);
    let canvases = &mut app.interaction_state.canvases;
    canvases.insert(window, CanvasSlot::default());
    (app, window)
}

fn sheet<'a>(app: &'a Signex, name: &str) -> &'a SchematicSheet {
    app.document_state.engines[&path(name)].document()
}

#[test]
fn a_junction_on_mains_sheet_does_not_stop_one_in_the_window() {
    let (mut app, window) = app_with_window();
    assert!(app.place_junction_at(AT));

    let mut placed = false;
    drop(app.run_in_window(window, false, |app| {
        placed = app.place_junction_at(AT);
        Task::none()
    }));

    assert!(placed, "the window's sheet had none there");
    assert_eq!(sheet(&app, "other.snxsch").junctions.len(), 1);
    assert_eq!(sheet(&app, "main.snxsch").junctions.len(), 1);
}

#[test]
fn a_harness_entry_goes_on_the_connector_of_the_window() {
    let (mut app, window) = app_with_window();

    drop(app.run_in_window(window, false, |app| {
        app.harness_entry_click(AT);
        Task::none()
    }));

    let entries = |name| sheet(&app, name).harness.connectors[0].entries.len();
    assert_eq!(entries("other.snxsch"), 1);
    assert_eq!(entries("main.snxsch"), 0, "the same id, another sheet");
}
