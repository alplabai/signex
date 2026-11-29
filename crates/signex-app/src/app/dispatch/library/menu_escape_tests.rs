//! Esc closes an open measurement menu before anything else Esc does
//! (#2573): a Library Browser range filter's, an inline component
//! editor's, and a Components panel filter bound's before its popover.

use std::path::PathBuf;

use signex_library::{
    ComponentClass, ComponentRow, DatasheetRef, InternalPn, LifecycleState, ManufacturerPart,
    ParamMap, PlmReserved, PrimitiveRef,
};
use signex_types::quantity::Unit;
use uuid::Uuid;

use crate::app::Signex;
use crate::library::messages::{ComponentsTableMsg, RangeBound, RangeFilterMsg};
use crate::library::state::{ComponentPreviewState, EditorAddress, LibraryBrowserState};

fn row() -> ComponentRow {
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new("R-1"),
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
        primary_mpn: ManufacturerPart::draft("Acme", "MPN"),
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

fn opened() -> RangeFilterMsg {
    RangeFilterMsg::PrefixMenuOpened {
        key: "value".into(),
        bound: RangeBound::Low,
    }
}

fn picked() -> RangeFilterMsg {
    RangeFilterMsg::ColumnPicked {
        key: "value".into(),
        unit: Unit::Ohm,
    }
}

#[test]
fn escape_closes_a_browser_range_filter_menu_and_keeps_the_filter() {
    let (mut app, _task) = Signex::new();
    let root = PathBuf::from("menu-escape").join("Lib.snxlib");
    let mut browser = LibraryBrowserState::new(root.clone());
    browser.range_filters.apply(picked());
    browser.range_filters.apply(opened());
    app.library.library_browsers.insert(root.clone(), browser);

    let _ = app.handle_escape_pressed(None);
    let filters = &app.library.library_browsers[&root].range_filters;
    assert_eq!(filters.open_prefix_menu("value"), None);
    assert!(filters.get("value").is_some());
}

#[test]
fn escape_closes_an_inline_editor_unit_menu() {
    let (mut app, _task) = Signex::new();
    let root = PathBuf::from("menu-escape").join("Lib.snxlib");
    let row = row();
    let address = EditorAddress::new(root, "R".into(), signex_library::RowId(row.row_id));
    let mut editor = ComponentPreviewState::from_row(row);
    editor.gui.params_unit_menu = Some("value".into());
    app.document_state
        .row_drafts
        .insert(address.clone(), editor.draft);
    app.library.editors.insert(address.clone(), editor.gui);

    assert!(app.close_measurement_menu_in(None));
    assert_eq!(app.library.editors[&address].params_unit_menu, None);
    assert!(!app.close_measurement_menu_in(None));
}

#[test]
fn escape_closes_a_filter_bound_menu_before_the_popover() {
    let (mut app, _task) = Signex::new();
    // A fresh app shows the first-run tour, which takes Esc first.
    app.ui_state.first_run_tour_open = false;
    // The popover's Esc answers only while the panel is in front.
    app.document_view
        .dock
        .show_panel(crate::panels::PanelKind::Components);
    let table = &mut app.library.components_panel.table;
    let _ = table.apply(ComponentsTableMsg::RangeFilter(picked()));
    let _ = table.apply(ComponentsTableMsg::RangeFilter(opened()));
    let _ = table.apply(ComponentsTableMsg::FilterToggled);
    assert!(table.popover.is_some());
    let open = table
        .filters()
        .is_some_and(|f| f.range.has_open_prefix_menu());
    assert!(open, "the bound's prefix menu is open before Esc");

    let _ = app.handle_escape_pressed(None);
    let table = &app.library.components_panel.table;
    let filters = table.filters().expect("the filter stays");
    assert!(!filters.range.has_open_prefix_menu());
    assert!(table.popover.is_some(), "the popover outlives the menu");

    let _ = app.handle_escape_pressed(None);
    assert!(app.library.components_panel.table.popover.is_none());
}
