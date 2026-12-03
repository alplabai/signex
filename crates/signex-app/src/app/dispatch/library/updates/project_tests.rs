//! #3320: a closed sheet of the project that could not be read makes the
//! Update the project's even when it is the only other sheet, as a
//! read-only one does (#3301): the done line counts the sheets of the
//! project that changed.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol,
};

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::library::drift::ClosedRead;

const LIB_ID: &str = "Lib3320:U3320";

/// One-unit library symbol: its pin is on unit 1, the unit `U1` is placed
/// as, so an Update to it is not refused as removing that unit.
fn body(description: &str) -> LibSymbol {
    let mut symbol: LibSymbol =
        serde_json::from_value(json!({ "id": LIB_ID, "description": description }))
            .expect("lib symbol");
    symbol.pins.push(LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "A".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    symbol
}

/// A sheet placing `U1` with the old body.
fn placing_the_old_body() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    let key = sheet.embed_body(body("old")).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: LIB_ID.into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    sheet
}

/// A project of `a.snxsch` (open, placing the old body) and `b.snxsch`.
fn project() -> (Signex, PathBuf) {
    project_in(Path::new("/p3320"))
}

/// [`project`] in the folder `dir`.
fn project_in(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch", "b.snxsch"]);
    let path = dir.join("a.snxsch");
    open_with(&mut app.document_state, &path, placing_the_old_body());
    (app, path)
}

fn unreadable_b() -> ClosedRead {
    unreadable_b_in(Path::new("/p3320"))
}

fn unreadable_b_in(dir: &Path) -> ClosedRead {
    ClosedRead {
        unreadable: vec![(dir.join("b.snxsch"), "permission denied".into())],
        ..Default::default()
    }
}

/// #3489: a follower left as it was says why after a long sheet path.
#[test]
fn an_unreadable_follower_says_why_after_a_long_path() {
    let dir = crate::diagnostics::long_test_dir();
    let (app, sheet) = project_in(&dir);

    let followers = app.project_followers(&sheet, &body("new"), &unreadable_b_in(&dir));

    assert!(followers.is_some(), "the Update is the project's");
    assert!(crate::diagnostics::said_whole(
        &dir.join("b.snxsch"),
        "as it was: it could not be read (permission denied)."
    ));
}

/// #3489: an open read-only follower is left as it was, said after a long
/// sheet path.
#[test]
fn a_read_only_follower_says_why_after_a_long_path() {
    let dir = crate::diagnostics::long_test_dir();
    let (mut app, sheet) = project_in(&dir);
    let other = dir.join("b.snxsch");
    let mut newer = placing_the_old_body();
    newer.unknown.newer_minor_source = Some("snxsch/1.99".into());
    open_with(&mut app.document_state, &other, newer);

    let followers = app.project_followers(&sheet, &body("new"), &ClosedRead::default());

    assert!(followers.is_some(), "the Update is the project's");
    assert!(crate::diagnostics::said_whole(
        &other,
        "as it was: it is read-only."
    ));
}

#[test]
fn an_unreadable_only_follower_makes_the_update_the_projects() {
    let (app, sheet) = project();
    let fresh = body("new");
    assert!(
        app.project_followers(&sheet, &fresh, &ClosedRead::default())
            .is_none(),
        "no other sheet: the Update is the one sheet's"
    );
    let followers = app
        .project_followers(&sheet, &fresh, &unreadable_b())
        .expect("an unreadable sheet may draw the symbol");
    assert!(followers.open.is_empty() && followers.closed.is_empty());
}

#[test]
fn the_done_line_reports_the_projects_update() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, sheet) = project();
    let fresh = body("new");
    let followers = app
        .project_followers(&sheet, &fresh, &unreadable_b())
        .expect("followers");
    let before = crate::diagnostics::newest_entry_id();
    assert!(app.adopt_across_project(&sheet, fresh, Vec::new(), Vec::new(), followers));
    let lines: Vec<String> = crate::diagnostics::entries_since(before)
        .entries
        .into_iter()
        .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|m| m.contains("U3320"))
        .collect();
    assert!(
        lines
            .iter()
            .any(|m| m.contains("changed on 1 sheet of the project")),
        "reported as the project's Update, as for a read-only sheet: {lines:?}"
    );
}
