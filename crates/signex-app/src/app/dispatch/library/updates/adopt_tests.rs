//! "Update from library" on the sheet in view: what one adopted body leaves
//! on the sheet, in Undo, in Messages and in the drift list, landed or
//! refused (rows 35 and 37 of the ADR-0006 command inventory). The update of
//! an open sheet that is not in view is `lease_tests.rs`; the update with no
//! undo step (row 36) is in `tests/regression/library_update_apply.rs`.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::{
    LibPin, LibSymbol, LinkStamp, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol,
};

use crate::app::Signex;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::edit_tail_seam_tests::messages::short_unique;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::diagnostics::{logged_count, recent_entries};
use crate::library::part_sync::{PartChange, PartIdentity, PartSync};

const LIB_ID: &str = "LibAdopt:Two";

/// A body with its one pin on the unit the fixture's part is placed as.
fn body(description: &str) -> LibSymbol {
    let mut body = body_without_units(description);
    body.pins.push(LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "A".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
            inside_mark: None,
        },
    });
    body
}

/// A body that no longer has the placed unit: the engine refuses it.
fn body_without_units(description: &str) -> LibSymbol {
    serde_json::from_value(json!({ "id": LIB_ID, "description": description }))
        .expect("a library symbol of an id and a description")
}

fn sheet_with_part() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    let body_ref = sheet
        .embed_body(body("old"))
        .expect("an empty sheet has no other body");
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: LIB_ID.into(),
        body_ref,
        reference: "U1".into(),
        library_version: "1.0.0".into(),
        ..Default::default()
    });
    sheet
}

/// `sheet` in view and clean, its library symbol listed as drifted. The file
/// name is the test's own, so its Messages lines can be counted.
fn in_view(app: &mut Signex, sheet: SchematicSheet) -> (PathBuf, String) {
    let name = format!("{}.snxsch", short_unique("ad"));
    let path = PathBuf::from("/adopt").join(&name);
    add_sheet_with(app, &path, sheet);
    app.document_state.mark_document_clean(&path);
    app.library
        .drift
        .drifted
        .entry(path.clone())
        .or_default()
        .insert(LIB_ID.to_owned());
    app.library.drift.check_pending = false;
    (path, name)
}

/// Adopt `fresh` at version 2.0.0 as one undo step, with the part's
/// footprint following its row when `with_footprint`.
fn adopt(app: &mut Signex, path: &Path, fresh: LibSymbol, with_footprint: bool) -> bool {
    let part = &app.document_state.engines[path].document().symbols[0];
    let sync = PartSync {
        symbol: part.uuid,
        reference: part.reference.clone(),
        have: PartIdentity::of_symbol(part),
        change: PartChange {
            footprint: Some("SOIC-8".into()),
            ..Default::default()
        },
        kept: Vec::new(),
    };
    let stamps = vec![(part.uuid, LinkStamp::version("2.0.0"))];
    let syncs = with_footprint.then_some(sync).into_iter().collect();
    app.adopt_library_symbol(path, fresh, stamps, syncs, None, true)
}

/// The body's description, the pinned version and the footprint of the part.
fn held(app: &Signex, path: &Path) -> (String, String, String) {
    let sheet = app.document_state.engines[path].document();
    let part = &sheet.symbols[0];
    let body = sheet.body_of(part).expect("the part draws with a body");
    (
        body.description.clone(),
        part.library_version.clone(),
        part.footprint.clone(),
    )
}

fn values(description: &str, version: &str, footprint: &str) -> (String, String, String) {
    (description.into(), version.into(), footprint.into())
}

/// Nothing of a refused update is left: the sheet, its history, its dirty
/// mark and the drift the user is offered are as they were.
fn assert_untouched(app: &mut Signex, path: &Path) {
    assert_eq!(held(app, path), values("old", "1.0.0", ""));
    assert!(!app.document_state.is_document_dirty(path), "still clean");
    assert!(app.library.drift.is_drifted(path, LIB_ID), "still offered");
    assert!(!app.apply_engine_undo(true), "no undo step");
}

#[test]
fn an_update_of_the_body_and_the_part_is_one_undo_step() {
    let (mut app, _task) = Signex::new();
    let (path, _) = in_view(&mut app, sheet_with_part());

    assert!(adopt(&mut app, &path, body("new"), true), "it lands");

    assert_eq!(held(&app, &path), values("new", "2.0.0", "SOIC-8"));
    assert!(app.document_state.is_document_dirty(&path));
    assert!(!app.library.drift.is_drifted(&path, LIB_ID));
    assert!(app.library.drift.check_pending, "a drift check is owed");
    let shown = app.interaction_state.active_canvas().render_cache.as_ref();
    let shown = shown.expect("the sheet is drawn").snapshot();
    assert_eq!(shown.symbols[0].footprint, "SOIC-8", "the canvas follows");

    assert!(app.apply_engine_undo(true));
    assert_eq!(held(&app, &path), values("old", "1.0.0", ""));
    assert!(!app.document_state.is_document_dirty(&path));
    assert!(!app.apply_engine_undo(true), "it was one step");
}

#[test]
fn an_update_of_the_body_alone_is_one_undo_step() {
    let (mut app, _task) = Signex::new();
    let (path, _) = in_view(&mut app, sheet_with_part());

    assert!(adopt(&mut app, &path, body("new"), false), "it lands");

    assert_eq!(held(&app, &path), values("new", "2.0.0", ""));
    assert!(app.apply_engine_undo(true));
    assert_eq!(held(&app, &path), values("old", "1.0.0", ""));
    assert!(!app.apply_engine_undo(true), "it was one step");
}

/// The body alone runs as one command and the body with its part as a batch;
/// each has its own line for the engine's reason.
#[test]
fn a_body_the_engine_refuses_changes_nothing_and_says_why() {
    for (with_footprint, line) in [
        (false, "Engine command failed"),
        (true, "Engine command execution failed"),
    ] {
        let (mut app, _task) = Signex::new();
        let mut sheet = sheet_with_part();
        let reference = short_unique("U");
        sheet.symbols[0].reference.clone_from(&reference);
        let (path, _) = in_view(&mut app, sheet);

        assert!(!adopt(
            &mut app,
            &path,
            body_without_units("new"),
            with_footprint
        ));

        assert_untouched(&mut app, &path);
        assert_eq!(logged_count(&reference), 1, "the reason, once");
        let said = recent_entries()
            .iter()
            .any(|entry| entry.message.contains(&reference) && entry.message.contains(line));
        assert!(said, "{line}");
    }
}

#[test]
fn an_update_of_a_read_only_sheet_is_refused_and_said_once() {
    let (mut app, _task) = Signex::new();
    let mut sheet = sheet_with_part();
    sheet.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (path, name) = in_view(&mut app, sheet);
    let before = logged_count(&name);

    assert!(!adopt(&mut app, &path, body("new"), false));
    assert!(!adopt(&mut app, &path, body("new"), true));

    assert_untouched(&mut app, &path);
    assert_eq!(logged_count(&name), before + 1, "once for the open sheet");
}

/// The lease is named before the read-only sheet, so the line is the holder's.
#[test]
fn an_update_of_a_held_sheet_is_refused_with_the_holders_reason() {
    let (host, book) = holder_host();
    let (app, _task) = Signex::new();
    let mut app = app.with_extensions(host);
    let mut sheet = sheet_with_part();
    sheet.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (path, name) = in_view(&mut app, sheet);
    hold(&book, &path);
    let before = logged_count(&name);

    assert!(!adopt(&mut app, &path, body("new"), true));

    assert_eq!(held(&app, &path), values("old", "1.0.0", ""));
    assert!(app.library.drift.is_drifted(&path, LIB_ID), "still offered");
    assert_eq!(logged_count(&name), before + 1);
    let said = recent_entries()
        .iter()
        .any(|entry| entry.message.contains(&name) && entry.message.contains(HELD_REASON));
    assert!(said, "the holder's reason is in Messages");
}
