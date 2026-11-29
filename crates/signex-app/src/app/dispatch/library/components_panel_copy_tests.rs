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

#[test]
fn copy_part_number_takes_the_internal_part_number() {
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
        library_path: root.clone(),
        table: "resistors".into(),
        row_id,
    };
    assert_eq!(
        app.components_row_part_number(&key).as_deref(),
        Some("RES-0402-10K")
    );

    // A row no longer listed copies nothing.
    let gone = ComponentsPanelRowKey {
        library_path: root,
        table: "resistors".into(),
        row_id: RowId(Uuid::now_v7()),
    };
    assert_eq!(app.components_row_part_number(&gone), None);
}
