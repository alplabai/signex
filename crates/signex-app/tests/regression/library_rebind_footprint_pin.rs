//! #4247 — picking another footprint for a library row (the picker Re-bind…
//! opens too) clears the row's footprint version pin, so the part is placed
//! with the new footprint and not refused for the old one's version. Picking
//! the footprint the row already has keeps its pin.

use signex_app::app::Message;
use signex_app::library::messages::{LibraryMessage, PrimitivePickerMsg};
use signex_app::library::place::resolve_placement;
use signex_app::library::state::{EditorAddress, PrimitivePickerTarget};
use signex_library::adapter::LibraryAdapter;
use signex_library::adapters::local_git::LocalGitAdapter;
use signex_library::primitive::{Footprint, PrimitiveRef};
use signex_library::{ComponentRow, PrimitiveKind, RowId};

use crate::library_place_symbol::{
    Fixture, PLACE_AT, app_with_library, click, complete, doc, fixture,
};

/// Save a footprint `name` at `version` in the fixture's library.
fn seed_footprint(f: &Fixture, name: &str, version: &str) -> PrimitiveRef {
    let adapter = LocalGitAdapter::open(&f.snxlib).expect("open");
    let mut footprint = Footprint::empty(name);
    footprint.version = version.into();
    let uuid = footprint.uuid;
    adapter
        .save_footprint(footprint, "seed footprint")
        .expect("save footprint");
    PrimitiveRef::new(f.library_id, uuid)
}

fn row(f: &Fixture) -> ComponentRow {
    LocalGitAdapter::open(&f.snxlib)
        .expect("open")
        .read_row("ICs", RowId(f.row_id))
        .expect("row")
}

/// The row bound to `footprint`, pinned at `version`, as a row made
/// against an older copy is.
fn pin_row(f: &Fixture, footprint: PrimitiveRef, version: &str) {
    let mut row = row(f);
    row.footprint_ref = Some(footprint);
    row.footprint_version = version.into();
    LocalGitAdapter::open(&f.snxlib)
        .expect("open")
        .update_row("ICs", row, "pin footprint")
        .expect("pin");
}

/// Pick `footprint` for the row through the Library Browser's picker.
fn pick(f: &Fixture, footprint: PrimitiveRef) {
    let mut editor = app_with_library(f);
    let address = EditorAddress::new(f.snxlib.clone(), "ICs".into(), RowId(f.row_id));
    let _ = editor.update(Message::Library(LibraryMessage::OpenPrimitivePicker {
        kind: PrimitiveKind::Footprint,
        target: PrimitivePickerTarget::BrowserRow(address),
    }));
    let task = editor.update(Message::Library(LibraryMessage::PrimitivePicker(
        PrimitivePickerMsg::Pick(footprint),
    )));
    crate::drive::drive(&mut editor, task);
}

#[test]
fn picking_another_footprint_clears_the_pin_and_the_part_places_with_it() {
    let f = fixture();
    let old = seed_footprint(&f, "SOIC-8", "0.0.1");
    let new = seed_footprint(&f, "SOIC-8 (2)", "0.0.2");
    pin_row(&f, old, "0.0.1");

    pick(&f, new);

    let row = row(&f);
    assert_eq!(row.footprint_ref, Some(new));
    assert_eq!(row.footprint_version, "", "the old footprint's pin is gone");
    let open = [(f.library_id, f.snxlib.clone())];
    let resolved = resolve_placement(&f.snxlib, "ICs", RowId(f.row_id), &open);
    assert!(
        resolved.is_ok(),
        "the part resolves: {:?}",
        resolved.as_ref().err()
    );
    let mut app = app_with_library(&f);
    // The sheet `app_with_library` makes active; another one is refused.
    complete(&mut app, &f, "place-364.snxsch", resolved.map(Box::new));
    click(&mut app, PLACE_AT);
    assert_eq!(doc(&app).symbols[0].footprint, "SOIC-8 (2)");
}

#[test]
fn picking_the_footprint_the_row_has_keeps_its_pin() {
    let f = fixture();
    let footprint = seed_footprint(&f, "SOIC-8", "0.0.3");
    pin_row(&f, footprint, "0.0.3");

    pick(&f, footprint);

    let row = row(&f);
    assert_eq!(row.footprint_ref, Some(footprint));
    assert_eq!(row.footprint_version, "0.0.3");
}
