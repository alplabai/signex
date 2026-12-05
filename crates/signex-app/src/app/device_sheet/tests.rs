//! #3511 — Device Sheet Symbol: the listing of the open libraries'
//! `devices/` folders, the picker's search, and the tool: Place puts the
//! picked sheet on the cursor, a click places it as one undo step with its
//! link and an entry per port and opens no dialog, Esc goes back to Select.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::schematic::{Label, LabelType, LibrarySheetLink, Point, SchematicSheet};
use uuid::Uuid;

use super::listing::{DeviceLibrary, DeviceSheet, DeviceSheetListing, read_device_sheets};
use super::{DeviceSheetMsg, DeviceSheetPicker};
use crate::active_bar::{ActiveBarAction, ActiveBarMsg};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{EditMsg, InputMsg, Message, Signex, Tool, ToolMessage};

const USB: Uuid = Uuid::from_u128(0x3511);

/// A device sheet exposing `ports` as hierarchical ports.
pub(super) fn device(uuid: Uuid, title: Option<&str>, ports: &[&str]) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid,
        paper_size: "A4".to_string(),
        ..SchematicSheet::default()
    };
    for (row, port) in ports.iter().enumerate() {
        let at = Point::new(10.16, 10.16 + 2.54 * row as f64);
        sheet
            .labels
            .push(Label::new(*port, at, LabelType::Hierarchical));
    }
    if let Some(title) = title {
        sheet.title_block.insert("title".into(), title.into());
    }
    sheet
}

pub(super) fn write_sheet(path: &Path, sheet: SchematicSheet) {
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write the sheet");
}

#[test]
fn the_listing_reads_each_libraries_devices_folder_and_reports_a_bad_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let stock = dir.path().join("stock");
    let devices = stock.join("devices");
    std::fs::create_dir_all(devices.join("sub")).unwrap();
    write_sheet(
        &devices.join("usb_c_power.snxsch"),
        device(USB, Some("USB-C power input"), &["VBUS", "CC1", "GND"]),
    );
    write_sheet(
        &devices.join("buck_3v3.snxsch"),
        device(Uuid::from_u128(2), None, &["VIN", "VOUT"]),
    );
    std::fs::write(devices.join("broken.snxsch"), "not a sheet").unwrap();
    // Folders under `devices/` are not read.
    write_sheet(
        &devices.join("sub").join("deep.snxsch"),
        device(Uuid::from_u128(3), None, &["X"]),
    );
    // A library without a `devices/` folder holds none.
    let lab = dir.path().join("lab");
    std::fs::create_dir_all(&lab).unwrap();
    let libraries = [
        DeviceLibrary {
            name: "Stock".into(),
            root: stock.clone(),
        },
        DeviceLibrary {
            name: "Lab parts".into(),
            root: lab,
        },
    ];

    let listing = read_device_sheets(&libraries);

    let found: Vec<(&str, &str, &str, usize)> = listing
        .sheets
        .iter()
        .map(|s| {
            (
                s.library.as_str(),
                s.path.as_str(),
                s.name.as_str(),
                s.ports,
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("Stock", "devices/buck_3v3.snxsch", "buck_3v3", 2),
            (
                "Stock",
                "devices/usb_c_power.snxsch",
                "USB-C power input",
                3
            ),
        ]
    );
    let usb = &listing.sheets[1];
    assert_eq!(usb.uuid, USB, "the parsed sheet's own uuid");
    assert_eq!(
        usb.link(),
        LibrarySheetLink {
            library: "Stock".into(),
            path: "devices/usb_c_power.snxsch".into(),
            sheet_uuid: USB,
        }
    );
    assert_eq!(listing.unreadable.len(), 1, "{:?}", listing.unreadable);
    assert!(
        listing.unreadable[0].contains("broken.snxsch"),
        "{:?}",
        listing.unreadable
    );
}

fn listed(uuid: u128, library: &str, path: &str, name: &str, ports: &[&str]) -> DeviceSheet {
    let sheet = device(Uuid::from_u128(uuid), Some(name), ports);
    DeviceSheet {
        library: library.into(),
        path: path.into(),
        name: name.into(),
        uuid: sheet.uuid,
        ports: ports.len(),
        sheet: Arc::new(sheet),
    }
}

/// Stock's two device sheets, then Lab parts' one, as the mockup lists them.
fn listing() -> Arc<DeviceSheetListing> {
    Arc::new(DeviceSheetListing {
        sheets: vec![
            listed(
                0x3511,
                "Stock",
                "devices/usb_c_power.snxsch",
                "USB-C power input",
                &["VBUS", "CC1", "CC2", "5V", "GND"],
            ),
            listed(
                0x3512,
                "Stock",
                "devices/buck_3v3.snxsch",
                "3V3 buck regulator",
                &["VIN", "VOUT", "EN", "GND"],
            ),
            listed(
                0x3513,
                "Lab parts",
                "devices/rs485.snxsch",
                "RS-485 transceiver",
                &["A", "B"],
            ),
        ],
        unreadable: Vec::new(),
    })
}

fn group_names(picker: &DeviceSheetPicker) -> Vec<(String, Vec<String>)> {
    picker
        .groups()
        .into_iter()
        .map(|group| {
            let cards = group.cards.iter().map(|(_, s)| s.name.clone()).collect();
            (group.library.to_string(), cards)
        })
        .collect()
}

#[test]
fn the_picker_groups_by_library_and_its_search_filters_the_cards() {
    let mut picker = DeviceSheetPicker::new(1, PathBuf::from("main.snxsch"));
    assert!(!picker.is_listed());
    assert!(picker.groups().is_empty());
    picker.take_listing(listing());
    assert_eq!(picker.picked, Some(0), "the first card is picked");
    assert_eq!(
        group_names(&picker),
        [
            (
                "Stock".to_string(),
                vec![
                    "USB-C power input".to_string(),
                    "3V3 buck regulator".to_string()
                ]
            ),
            (
                "Lab parts".to_string(),
                vec!["RS-485 transceiver".to_string()]
            ),
        ]
    );
    // By name, without case; the hidden pick gives way to the first shown.
    picker.set_query("rs-485".into());
    assert_eq!(
        group_names(&picker),
        [(
            "Lab parts".to_string(),
            vec!["RS-485 transceiver".to_string()]
        )]
    );
    assert_eq!(
        picker.picked_sheet().map(|s| s.name.as_str()),
        Some("RS-485 transceiver")
    );
    // By the path inside the library.
    picker.set_query("BUCK_".into());
    assert_eq!(
        picker.picked_sheet().map(|s| s.name.as_str()),
        Some("3V3 buck regulator")
    );
    // A card the search hides cannot be picked.
    picker.pick(0);
    assert_eq!(picker.picked, Some(1));
    picker.set_query("nothing like it".into());
    assert!(picker.groups().is_empty());
    assert!(
        picker.picked_sheet().is_none(),
        "Place has nothing to place"
    );
    assert_eq!(picker.total(), 3);
}

/// A project in `dir` with an empty `main.snxsch` open, snapped to 2.54 mm.
pub(super) fn app_in(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    let main = dir.join("main.snxsch");
    let sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..SchematicSheet::default()
    };
    add_sheet_with(&mut app, &main, sheet);
    (app, main)
}

/// The Active Bar row opens the picker; the listing lands; `pick` is
/// placed with Place.
fn arm(app: &mut Signex, pick: usize) {
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(
        ActiveBarAction::PlaceDeviceSheetSymbol,
    )));
    assert!(
        app.ui_state.device_sheet.picker.is_some(),
        "the picker opens"
    );
    let generation = app.ui_state.device_sheet.reads;
    let _ = app.update(
        DeviceSheetMsg::Listed {
            generation,
            result: Ok(listing()),
        }
        .into(),
    );
    let _ = app.update(DeviceSheetMsg::CardPicked(pick).into());
    let _ = app.update(DeviceSheetMsg::PlaceRequested.into());
}

fn symbols_on(app: &Signex) -> Vec<signex_types::schematic::ChildSheet> {
    let engine = app.document_state.active_engine().expect("the sheet");
    engine.document().child_sheets.clone()
}

#[test]
fn a_click_places_the_device_sheet_symbol_as_one_undo_step_and_no_dialog() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _main) = app_in(dir.path());
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    arm(&mut app, 0);
    assert!(
        app.ui_state.device_sheet.picker.is_none(),
        "Place closes it"
    );
    assert_eq!(app.interaction_state.current_tool, Tool::DeviceSheet);
    let ghost = app
        .placement_ghost_for_window(window)
        .expect("the symbol follows the cursor");
    let drawn = &ghost.fragment().child_sheets;
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].pins.len(), 5, "its entries are the sheet's ports");
    assert!(
        symbols_on(&app).is_empty(),
        "nothing placed before the click"
    );

    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 25.4,
        world_y: 50.8,
    }));

    let placed = symbols_on(&app);
    assert_eq!(placed.len(), 1);
    let symbol = &placed[0];
    let at = symbol.position;
    assert!(
        (at.x - 25.4).abs() < 1e-6 && (at.y - 50.8).abs() < 1e-6,
        "its corner lands on the clicked grid point: {at:?}"
    );
    let link = symbol.library_sheet.as_ref().expect("the library link");
    assert_eq!(link.library, "Stock");
    assert_eq!(link.path, "devices/usb_c_power.snxsch");
    assert_eq!(link.sheet_uuid, Uuid::from_u128(0x3511));
    let mut entries: Vec<&str> = symbol.pins.iter().map(|p| p.name.as_str()).collect();
    entries.sort_unstable();
    assert_eq!(entries, ["5V", "CC1", "CC2", "GND", "VBUS"]);
    assert!(
        app.ui_state.create_child_sheet_confirm.is_none(),
        "no create-child-sheet dialog: the child is the library sheet"
    );
    assert_eq!(
        app.interaction_state.current_tool,
        Tool::DeviceSheet,
        "the tool stays armed for the next one"
    );
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(symbols_on(&app).is_empty(), "one undo step takes it away");
}

#[test]
fn esc_closes_the_picker_then_drops_the_symbol_back_to_select() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _main) = app_in(dir.path());
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(
        ActiveBarAction::PlaceDeviceSheetSymbol,
    )));
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    assert!(app.ui_state.device_sheet.picker.is_none(), "Esc cancels it");
    assert_eq!(app.interaction_state.current_tool, Tool::Select);

    arm(&mut app, 2);
    assert!(app.ui_state.device_sheet.placing.is_some());
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.ui_state.device_sheet.placing.is_none());
    let _ = app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 25.4,
        world_y: 50.8,
    }));
    assert!(symbols_on(&app).is_empty(), "nothing is placed after Esc");

    // Right-click's cancel does the same.
    arm(&mut app, 2);
    let _ = app.update(Message::Tool(ToolMessage::CancelDrawing));
    assert_eq!(app.interaction_state.current_tool, Tool::Select);
    assert!(app.ui_state.device_sheet.placing.is_none());
}

#[test]
fn a_listing_older_than_the_open_picker_is_dropped() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _main) = app_in(dir.path());
    let _ = app.update(Message::ActiveBar(ActiveBarMsg::Action(
        ActiveBarAction::PlaceDeviceSheetSymbol,
    )));
    let stale = app.ui_state.device_sheet.reads - 1;
    let _ = app.update(
        DeviceSheetMsg::Listed {
            generation: stale,
            result: Ok(listing()),
        }
        .into(),
    );
    let picker = app.ui_state.device_sheet.picker.as_ref().expect("open");
    assert!(!picker.is_listed());
}

#[test]
fn the_tool_is_live_on_a_schematic_and_says_why_elsewhere() {
    assert!(!crate::active_bar::is_planned(
        &ActiveBarAction::PlaceDeviceSheetSymbol
    ));
    // With no sheet open the picker does not open.
    let (mut app, _task) = Signex::new();
    let _ = app.update(DeviceSheetMsg::Requested.into());
    assert!(app.ui_state.device_sheet.picker.is_none());
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, _main) = app_in(dir.path());
    let id = crate::keymap::AppCommandId::new("place_device_sheet_symbol").expect("catalog id");
    let (start, _task) = Signex::new();
    assert!(
        !crate::app::command::is_enabled(&id, &start.command_context(None)),
        "greyed with no sheet open"
    );
    assert!(
        crate::app::command::is_enabled(&id, &app.command_context(None)),
        "live on a schematic"
    );
}
