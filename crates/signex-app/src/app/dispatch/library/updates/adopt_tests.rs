//! What one body adopted from its library leaves on the sheet, in Undo, in
//! Messages and in the drift list, landed or refused (rows 35 to 37 of the
//! ADR-0006 command inventory): "Update from library" on the sheet in view,
//! and the update with no undo step a personal library gets as a sheet
//! opens, in view or behind. The scan that asks for the second is in
//! `tests/regression/library_update_apply.rs`.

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

/// Adopt `fresh` at version 2.0.0 as the scan of a sheet that opens does
/// for a personal library: the body alone, with no undo step.
fn adopt_at_open(app: &mut Signex, path: &Path, fresh: LibSymbol) -> bool {
    let part = app.document_state.engines[path].document().symbols[0].uuid;
    let stamps = vec![(part, LinkStamp::version("2.0.0"))];
    app.adopt_library_symbol(path, fresh, stamps, Vec::new(), None, false)
}

/// `path` left for another sheet, as its tab would be.
fn put_behind(app: &mut Signex) {
    let other = PathBuf::from("/adopt").join(short_unique("in-view"));
    add_sheet_with(app, &other, SchematicSheet::default());
}

fn can_undo(app: &Signex, path: &Path) -> bool {
    app.document_state.engines[path].can_undo()
}

/// Whether Messages holds a line with both texts.
fn said(one: &str, other: &str) -> bool {
    recent_entries()
        .iter()
        .any(|entry| entry.message.contains(one) && entry.message.contains(other))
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
        let before = logged_count(&reference);

        assert!(!adopt(
            &mut app,
            &path,
            body_without_units("new"),
            with_footprint
        ));

        assert_untouched(&mut app, &path);
        assert_eq!(logged_count(&reference), before + 1, "the reason, once");
        assert!(said(&reference, line), "{line}");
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
    assert!(said(&name, HELD_REASON), "the holder's reason");
}

/// What nobody did is not offered to Undo: the sheet is dirty, in view or
/// behind another tab, and stays so.
#[test]
fn an_update_at_open_leaves_the_sheet_dirty_and_no_undo_step() {
    for behind in [false, true] {
        let (mut app, _task) = Signex::new();
        let (path, _) = in_view(&mut app, sheet_with_part());
        if behind {
            put_behind(&mut app);
        }

        assert!(adopt_at_open(&mut app, &path, body("new")), "{behind}");

        assert_eq!(held(&app, &path), values("new", "2.0.0", ""));
        assert!(!can_undo(&app, &path), "{behind}: no undo step");
        assert!(app.document_state.is_document_dirty(&path), "{behind}");
        assert!(!app.library.drift.is_drifted(&path, LIB_ID), "{behind}");
        assert!(app.library.drift.check_pending, "{behind}");
        assert!(!app.apply_engine_undo(true), "{behind}: nothing to undo");
        assert_eq!(held(&app, &path), values("new", "2.0.0", ""));
        assert!(app.document_state.is_document_dirty(&path), "{behind}");
    }
}

/// The Command Log keeps what the person did, for Replay: "Update from
/// library" is that, and the update a sheet gets as it opens is not.
#[test]
fn an_update_at_open_stays_out_of_the_command_log() {
    let (mut app, _task) = Signex::new();
    let (path, _) = in_view(&mut app, sheet_with_part());

    let at_open = app.sheet_edits_recorded_in_test(|app| {
        assert!(adopt_at_open(app, &path, body("at open")), "it lands");
    });
    let asked_for = app.sheet_edits_recorded_in_test(|app| {
        assert!(adopt(app, &path, body("asked for"), false), "it lands");
    });

    assert_eq!((at_open, asked_for), (0, 1));
}

/// Refused by the engine: the body lost the placed unit, or the sheet has a
/// history that an edit without a step would break. Each place has its line.
#[test]
fn an_update_at_open_the_engine_refuses_changes_nothing_and_says_why() {
    for (behind, line) in [
        (false, "Engine command failed"),
        (true, "Library update not applied"),
    ] {
        let (mut app, _task) = Signex::new();
        let mut sheet = sheet_with_part();
        let reference = short_unique("U");
        sheet.symbols[0].reference.clone_from(&reference);
        let (path, _) = in_view(&mut app, sheet);
        if behind {
            put_behind(&mut app);
        }

        let before = logged_count(&reference);

        let gone = body_without_units("new");
        assert!(!adopt_at_open(&mut app, &path, gone), "{line}");

        assert_untouched(&mut app, &path);
        assert_eq!(
            logged_count(&reference),
            before + 1,
            "{line}: the reason, once"
        );
        assert!(said(&reference, line), "{line}");
    }
}

#[test]
fn an_update_at_open_is_refused_once_the_sheet_has_a_history() {
    for behind in [false, true] {
        let (mut app, _task) = Signex::new();
        let (path, _) = in_view(&mut app, sheet_with_part());
        assert!(adopt(&mut app, &path, body("edited"), false), "{behind}");
        if behind {
            put_behind(&mut app);
        }

        assert!(!adopt_at_open(&mut app, &path, body("new")), "{behind}");

        assert_eq!(held(&app, &path).0, "edited", "{behind}");
        assert!(can_undo(&app, &path), "{behind}: the edit is still offered");
    }
}

#[test]
fn an_update_at_open_of_a_held_sheet_is_refused_with_the_holders_reason() {
    for behind in [false, true] {
        let (host, book) = holder_host();
        let (app, _task) = Signex::new();
        let mut app = app.with_extensions(host);
        let (path, name) = in_view(&mut app, sheet_with_part());
        if behind {
            put_behind(&mut app);
        }
        hold(&book, &path);
        let before = logged_count(&name);

        assert!(!adopt_at_open(&mut app, &path, body("new")), "{behind}");

        assert_eq!(held(&app, &path), values("old", "1.0.0", ""));
        assert!(!app.document_state.is_document_dirty(&path), "{behind}");
        assert!(app.library.drift.is_drifted(&path, LIB_ID), "{behind}");
        assert_eq!(logged_count(&name), before + 1, "{behind}: once");
        assert!(said(&name, HELD_REASON), "{behind}: the holder's reason");
    }
}

/// The scan passes over a read-only sheet, in view or not
/// (`library_update_apply.rs`); the edit itself is refused too.
#[test]
fn an_update_at_open_of_a_read_only_sheet_in_view_is_refused_and_said_once() {
    let (mut app, _task) = Signex::new();
    let mut sheet = sheet_with_part();
    sheet.unknown.newer_minor_source = Some("snxsch/1.99".into());
    let (path, name) = in_view(&mut app, sheet);
    let before = logged_count(&name);

    assert!(!adopt_at_open(&mut app, &path, body("new")));
    assert!(!adopt_at_open(&mut app, &path, body("new")));

    assert_untouched(&mut app, &path);
    assert_eq!(logged_count(&name), before + 1, "once for the open sheet");
}
