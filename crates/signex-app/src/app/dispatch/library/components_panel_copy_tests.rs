//! Copy Part Number on a Components row copies the row's internal part
//! number, not its manufacturer part number (DECISIONS 2026-11-29, #2828).

use std::path::PathBuf;

use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
    ParamMap, PlmReserved, PrimitiveRef, RowId,
};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::library::state::{ComponentsPanelRowKey, LibraryDisplaySettings, OpenLibrary};

fn row(internal_pn: &str, mpn: &str) -> ComponentRow {
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(internal_pn),
        class: ComponentClass::generic(),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(Uuid::nil(), Uuid::nil()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", mpn),
        alternates: Vec::new(),
        supply: Vec::new(),
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

/// An app with one library open, listing one resistor row, and that row's
/// key.
fn app_listing_a_resistor() -> (crate::app::Signex, ComponentsPanelRowKey) {
    let root = PathBuf::from("/libs/copy/copy.snxlib");
    let listed = row("RES-0402-10K", "RC0402FR-0710KL");
    let row_id = RowId(listed.row_id);
    let mut app = app_workspace("/proj", &[]);
    app.library.open_libraries.push(OpenLibrary {
        root: root.clone(),
        display_name: "copy".into(),
        library_id: Uuid::now_v7(),
        tables: [("resistors".to_string(), vec![listed])]
            .into_iter()
            .collect(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    let key = ComponentsPanelRowKey {
        library_path: root,
        table: "resistors".into(),
        row_id,
    };
    (app, key)
}

#[test]
fn copy_part_number_takes_the_internal_part_number() {
    let (app, key) = app_listing_a_resistor();
    assert_eq!(
        app.components_row_part_number(&key).as_deref(),
        Some("RES-0402-10K")
    );

    // A row no longer listed copies nothing.
    let gone = ComponentsPanelRowKey {
        row_id: RowId(Uuid::now_v7()),
        ..key
    };
    assert_eq!(app.components_row_part_number(&gone), None);
}

/// The row menu open on `key`, as a right-click on the row leaves it.
fn open_row_menu(app: &mut crate::app::Signex, key: &ComponentsPanelRowKey) {
    app.library.components_panel.row_menu = Some(crate::library::state::ComponentsRowMenu {
        key: key.clone(),
        x: 0.0,
        y: 0.0,
        window: None,
    });
}

/// The clipboard after Copy Part Number is picked from the row menu open on
/// `key`, the task its arm returns run as the runtime runs it.
fn clipboard_after_copy(
    app: &mut crate::app::Signex,
    key: &ComponentsPanelRowKey,
) -> Option<String> {
    open_row_menu(app, key);
    let task = app.update(crate::app::Message::Library(
        crate::library::messages::LibraryMessage::ComponentsPanelRowMenuPicked(
            crate::library::state::ComponentsRowAction::CopyPartNumber,
        ),
    ));
    let mut driver = crate::task_driver::TaskDriver::new();
    driver.settle(app, task).expect("the copy task settled");
    assert!(
        app.library.components_panel.row_menu.is_none(),
        "picking closes the menu"
    );
    driver.clipboard_text().map(str::to_owned)
}

/// Review of #3316: the Copy Part Number arm itself, not only the lookup it
/// calls, puts the internal PN on the clipboard (#2828), and a row no longer
/// listed puts nothing there.
#[test]
fn the_copy_part_number_row_puts_the_internal_part_number_on_the_clipboard() {
    let (mut app, key) = app_listing_a_resistor();
    assert_eq!(
        clipboard_after_copy(&mut app, &key).as_deref(),
        Some("RES-0402-10K")
    );

    let gone = ComponentsPanelRowKey {
        row_id: RowId(Uuid::now_v7()),
        ..key
    };
    assert_eq!(clipboard_after_copy(&mut app, &gone), None);
}
