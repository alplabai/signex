//! #4367 — the Personal-mode update applied when a sheet opens copies no
//! symbol picture, so a fresh body that holds one is not applied there: the
//! part keeps its body and version, the update stays pending for Update from
//! library (which copies the picture), and the Messages panel says why. A
//! body without a picture is applied as before.

use crate::library_place_symbol::{app_with_library, doc, fixture, place};
use crate::library_symbol_drift::{add_pin, edit_library_symbol, pin_count};
use crate::library_update_apply::{make_version_stale, scan};
use signex_app::app::Signex;
use signex_library::primitive::{SymbolGraphic, SymbolGraphicKind};
use signex_types::image_asset::content_hash;
use signex_types::schematic::{Point, SchImage};
use uuid::Uuid;

/// The constant part of the Messages line; Fluent wraps `$part` in bidi
/// marks, so the needle leaves it out.
const NOT_UPDATED: &str =
    "was not updated automatically: its symbol holds a picture; use Update from library";

fn version(app: &Signex) -> String {
    doc(app).symbols[0].library_version.clone()
}

fn pending(app: &Signex) -> bool {
    let sheet = app.document_state.active_path.clone().unwrap();
    app.library.skipped_updates_for.contains(&sheet)
}

/// Give the library symbol a picture on unit 1, stored by content hash.
fn add_picture(s: &mut signex_library::primitive::Symbol) {
    let hash = content_hash(b"\x89PNG-4367-auto-update");
    let image = SchImage::new(
        Uuid::from_u128(0x0436_700a),
        Point::new(-2.0, -1.0),
        (4.0, 2.0),
        signex_library::symbol_picture_path(&hash, signex_types::image_asset::ImageFormat::Png),
        hash,
    );
    s.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Image(image),
        stroke_width: 0.1,
        fill: None,
        part_number: 1,
        unfilled: false,
    });
}

#[test]
fn personal_auto_update_leaves_a_body_with_a_picture_pending() {
    let _ = signex_app::diagnostics::init_logging();
    let f = fixture();
    let mut app = app_with_library(&f);
    place(&mut app, &f);
    let before = pin_count(&app);
    make_version_stale(&mut app);
    edit_library_symbol(&f, |s| {
        add_pin(s);
        add_picture(s);
    });
    let logged_before = signex_app::diagnostics::recent_entries()
        .iter()
        .filter(|e| e.message.contains(NOT_UPDATED))
        .count();

    scan(&mut app);

    assert_eq!(pin_count(&app), before, "the old body stays");
    assert_eq!(doc(&app).body_images().count(), 0, "no picture landed");
    assert_eq!(version(&app), "0.0.1", "the version is not stamped");
    assert!(pending(&app), "the update stays pending");
    assert!(
        app.document_state.image_copies.is_empty(),
        "no copy is owed for a body that did not land"
    );
    let logged = signex_app::diagnostics::recent_entries()
        .iter()
        .filter(|e| e.message.contains(NOT_UPDATED))
        .count();
    assert!(
        logged > logged_before,
        "the Messages panel says the part waits for Update from library"
    );
}

#[test]
fn personal_auto_update_still_applies_a_body_without_a_picture() {
    let f = fixture();
    let mut app = app_with_library(&f);
    place(&mut app, &f);
    let before = pin_count(&app);
    make_version_stale(&mut app);
    edit_library_symbol(&f, add_pin);

    scan(&mut app);

    assert_eq!(pin_count(&app), before + 1, "the fresh body is adopted");
    assert_eq!(version(&app), "1.2.3", "the version is stamped");
    assert!(!pending(&app), "nothing stays pending");
    assert!(app.library.library_updates.is_none(), "no dialog is asked");
}
