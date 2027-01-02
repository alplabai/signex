//! #2326: what `query_provenance` answers and refuses as a whole, and that
//! asking it changes nothing and ends no typing run. What each history lists
//! is in the tests beside the query, and what a command client gets is in
//! `agent/tests/provenance.rs`.

use serde_json::{Value, json};
use signex_engine::Command;

use super::tests::{SHEET, answer, app_with, path, refusal, uid};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::state::BoardSketchSession;

/// The symbol U3 of the fixture's sheet.
const U3: u128 = 7;

fn doc(file: &str) -> String {
    format!("document={}", path(file).display())
}

/// One more keystroke in U3's MPN cell on the sheet `a`.
fn type_value(app: &mut Signex, value: &str) {
    let engine = (app.document_state.engines)
        .get_mut(&path("a.snxsch"))
        .expect("the sheet");
    let command = Command::SetSymbolField {
        symbol_id: uid(U3),
        key: "MPN".into(),
        value: value.into(),
    };
    assert!(engine.execute(command).expect("an edit").changed);
}

fn steps(answer: &Value) -> &Vec<Value> {
    answer["steps"].as_array().expect("a list of steps")
}

#[test]
fn a_sheets_answer_has_every_key() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    type_value(&mut app, "LM358DR");
    let revision = app.document_state.engines[&path("a.snxsch")].revision();
    let listed = answer(&mut app, "list_documents", &[]);
    let mut document = listed["documents"][0].clone();
    // Whether a save will be refused is said by `list_documents` and
    // `query_document_holders` only (DECISIONS, 2026-12-31).
    let row = document.as_object_mut().expect("the row of the sheet");
    assert_eq!(row.remove("save_refused"), Some(Value::Null));

    assert_eq!(
        answer(&mut app, "query_provenance", &[&doc("a.snxsch")]),
        json!({
            "document": document,
            "revision": revision,
            "since": 0,
            "steps": [{
                "history": "sheet",
                "revision": revision,
                "command": null,
                "operands": {},
                "origin": "window",
                "client": null,
                "rule": null,
                "added": [],
                "changed": [{ "kind": "symbol", "id": uid(U3).to_string() }],
                "removed": [],
            }],
        })
    );
}

/// The steps of the sketch open on a board are listed whole, whatever
/// `since` says, and only in the answer about that board.
#[test]
fn an_open_sketchs_steps_are_listed_with_its_board_only() {
    let mut app = app_at_work();
    let new_board = || {
        signex_types::project::SetupProfile::Standard
            .pcb(2)
            .new_board()
    };
    let board = new_board();
    app.open_pcb_tab(path("one.snxpcb"), "one".into(), board.clone());
    app.open_pcb_tab(path("two.snxpcb"), "two".into(), new_board());
    let (one, two) = (&*doc("one.snxpcb"), &*doc("two.snxpcb"));
    let without = answer(&mut app, "query_provenance", &[one]);
    assert_eq!(without.get("sketch_steps"), None, "{without}");

    let session = BoardSketchSession::open(&path("one.snxpcb"), &board);
    app.interaction_state.board_sketch = Some(session);
    let untouched = answer(&mut app, "query_provenance", &[one]);
    assert_eq!(untouched["sketch_steps"], json!([]), "{untouched}");

    let session = (app.interaction_state.board_sketch.as_mut()).expect("the sketch");
    session.editor.record_edit(None, |editor| {
        editor.draft.file.display_name = "Renamed".into();
        true
    });
    let since = format!("since={}", signex_engine::latest_revision());
    let sketched = answer(&mut app, "query_provenance", &[one, &since]);
    let listed = sketched["sketch_steps"].as_array().expect("its steps");
    assert_eq!(listed.len(), 1, "{sketched}");
    assert_eq!(listed[0]["history"], "board_sketch");
    assert_eq!(
        listed[0]["changed"],
        json!([{ "kind": "setting", "id": "display_name" }])
    );
    assert!(steps(&sketched).is_empty(), "{sketched}");

    let other = answer(&mut app, "query_provenance", &[two]);
    assert_eq!(other.get("sketch_steps"), None, "{other}");
}

/// The document is looked up first, then `since` is read, then a document
/// that is not loaded is refused.
#[test]
fn the_reasons_come_in_this_order() {
    let mut app = app_at_work();
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let (gone, closed) = (&*doc("gone.snxsch"), &*doc("board.snxpcb"));
    let not_listed = &*format!(
        "not an open or referenced document: {}",
        path("gone.snxsch").display()
    );
    let refusals: [(&[&str], &str); 4] = [
        (&[], "`query_provenance` needs the operand `document`"),
        (&[gone, "since=x"], not_listed),
        (
            &[closed, "since=x"],
            "`since` is a revision number, not `x`",
        ),
        (&[closed], "board is not loaded, so it has no undo history"),
    ];
    for (operands, reason) in refusals {
        assert_eq!(refusal(&mut app, "query_provenance", operands), reason);
    }
}

/// Asked between two keystrokes, answered or refused, it leaves the sheet and
/// the typing run on it as they were: what was typed is one undo step.
#[test]
fn asking_it_edits_nothing_and_ends_no_typing_run() {
    let mut app = app_with(&[("a.snxsch", SHEET)]);
    let sheet = &*doc("a.snxsch");
    type_value(&mut app, "L");
    let before = app.document_state.engines[&path("a.snxsch")].revision();
    answer(&mut app, "query_provenance", &[sheet]);
    refusal(&mut app, "query_provenance", &[sheet, "since=x"]);
    let after = app.document_state.engines[&path("a.snxsch")].revision();
    assert_eq!(after, before);

    type_value(&mut app, "LM");
    let typed = answer(&mut app, "query_provenance", &[sheet]);
    assert_eq!(steps(&typed).len(), 1, "{typed}");
}
