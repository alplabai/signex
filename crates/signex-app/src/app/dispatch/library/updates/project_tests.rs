//! #3320: a closed sheet of the project that could not be read makes the
//! Update the project's even when it is the only other sheet, and the done
//! line then says only the sheet the Update ran on changed.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_types::schematic::{LibSymbol, SchematicSheet, Symbol};

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::library::drift::ClosedRead;

const LIB_ID: &str = "Lib3320:U3320";

fn body(description: &str) -> LibSymbol {
    serde_json::from_value(json!({ "id": LIB_ID, "description": description })).expect("lib symbol")
}

/// A project of `a.snxsch` (open, placing the old body) and `b.snxsch`.
fn project() -> (Signex, PathBuf) {
    let mut app = app_workspace("/p3320", &["a.snxsch", "b.snxsch"]);
    let mut sheet = SchematicSheet::default();
    let key = sheet.embed_body(body("old")).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: LIB_ID.into(),
        body_ref: key,
        reference: "U1".into(),
        ..Default::default()
    });
    let path = Path::new("/p3320").join("a.snxsch");
    open_with(&mut app.document_state, &path, sheet);
    (app, path)
}

fn unreadable_b() -> ClosedRead {
    ClosedRead {
        unreadable: vec![(
            Path::new("/p3320").join("b.snxsch"),
            "permission denied".into(),
        )],
        ..Default::default()
    }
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
fn the_done_line_says_only_this_sheet_changed() {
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
            .any(|m| m.contains("changed on this sheet only")),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|m| m.contains("as one undo step")),
        "no line counts sheets of the project as changed: {lines:?}"
    );
}
