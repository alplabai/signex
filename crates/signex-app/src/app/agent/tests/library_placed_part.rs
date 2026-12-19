//! `query_library` reads a placed part's id on the sheets its `document`
//! names: a project names its loaded sheets, the active one first, and a
//! miss there says to name the sheet. The command client sends `part` and
//! `search_parts`'s `query` as JSON string lists.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::Symbol;
use uuid::Uuid;

use super::library_scope::{doc, two_projects};
use super::{SHEET_A, call_settled};
use crate::app::Signex;
use crate::app::command::queries::tests::{sheet, uid};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

/// The words a miss on a named project's sheets adds to the refusal.
const NAME_THE_SHEET: &str = "a placed part's id is read from a loaded sheet";

/// Sheet `a` of project A (folder `dir`) again, now also holding R7, placed
/// from library `library`'s one row; R7's id.
fn r7_on_sheet_a(app: &mut Signex, dir: &Path, library: Uuid) -> Uuid {
    let row_id = app
        .library
        .open_libraries
        .iter()
        .find(|open| open.library_id == library)
        .expect("library A is open")
        .tables
        .values()
        .flatten()
        .next()
        .expect("a row in A")
        .row_id;
    let placed = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".into(),
        reference: "R7".into(),
        unit: 1,
        library_id: Some(library),
        row_id: Some(row_id),
        ..Symbol::default()
    };
    let mut on_a = sheet(SHEET_A);
    on_a.grid_mm = 0.01;
    on_a.symbols.push(placed.clone());
    let engine = signex_engine::Engine::new(on_a).expect("engine");
    app.document_state
        .engines
        .insert(dir.join("a.snxsch"), engine);
    placed.uuid
}

/// `query_library` with `operands`, through the query path.
fn query(app: &mut Signex, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new("query_library").expect("a catalog id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_query(&command, &args).expect("a query").0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// `document` naming project A finds R7 on sheet `a` while the active sheet
/// is `b`, and answers its row with `resolved_from`; an id on none of the
/// project's loaded sheets is refused saying to name the sheet, and a named
/// sheet that lacks the part keeps the plain refusal.
#[test]
fn a_project_document_reads_a_placed_part_on_its_loaded_sheets() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let r7 = r7_on_sheet_a(&mut app, a.path(), id_a);
    app.document_state.active_path = Some(a.path().join("b.snxsch"));
    let project = format!("document={}", a.path().join("P.snxprj").display());
    let library = format!("library={id_a}");

    let operands = [library.clone(), format!("part={r7}"), project.clone()];
    let CommandOutcome::Answered(found) = query(&mut app, &operands) else {
        panic!("not answered");
    };
    assert_eq!(found["rows"][0]["internal_pn"], "R-1", "{found}");
    let from = &found["resolved_from"];
    assert_eq!(from["symbol"], r7.to_string());
    assert_eq!(from["designator"], "R7");
    assert_eq!(from["document"], uid(SHEET_A).to_string());

    let unknown = format!("part={}", Uuid::now_v7());
    let why = refusal(query(
        &mut app,
        &[library.clone(), unknown.clone(), project],
    ));
    assert!(why.contains("has no part"), "{why}");
    assert!(why.contains(NAME_THE_SHEET), "{why}");

    let on_b = format!("document={}", a.path().join("b.snxsch").display());
    let why = refusal(query(&mut app, &[library, format!("part={r7}"), on_b]));
    assert!(why.contains("has no part"), "{why}");
    assert!(!why.contains(NAME_THE_SHEET), "{why}");
}

/// On the channel `part` and `query` arrive as JSON string lists: one entry
/// per item, a part not found in its own.
#[test]
fn part_and_query_json_lists_answer_every_item() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let r7 = r7_on_sheet_a(&mut app, a.path(), id_a);

    let parts = json!([r7.to_string(), "R-1", "X-9"]);
    let args = json!({"library": id_a.to_string(), "document": doc(a.path()), "part": parts});
    let reply = call_settled(&mut app, "query_library", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    let entries = reply["data"]["parts"].as_array().expect("parts");
    assert_eq!(entries.len(), 3, "{reply}");
    assert_eq!(entries[0]["resolved_from"]["symbol"], r7.to_string());
    assert_eq!(entries[1]["rows"][0]["internal_pn"], "R-1");
    assert_eq!(entries[2]["part"], "X-9");
    assert!(entries[2]["error"].is_string(), "{reply}");

    let args = json!({"document": doc(a.path()), "query": ["R-1", "no-such-part"]});
    let reply = call_settled(&mut app, "search_parts", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    let queries = reply["data"]["queries"].as_array().expect("queries");
    let given: Vec<&Value> = queries.iter().map(|one| &one["query"]).collect();
    assert_eq!(given, [&json!("R-1"), &json!("no-such-part")], "{reply}");
}

/// On the channel a plain string is one value, its comma kept (`4,7k`): no
/// `parts` or `queries` wrapper; a list item holding a comma is one item.
#[test]
fn a_comma_in_a_plain_part_or_query_is_part_of_the_value() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, id_a, _) = two_projects(a.path(), b.path());
    let library = id_a.to_string();

    let args = json!({"library": library, "document": doc(a.path()), "part": "4,7k"});
    let reply = call_settled(&mut app, "query_library", args);
    assert_eq!(reply["status"], "refused", "{reply}");
    let why = reply["reason"].as_str().unwrap_or_default();
    assert!(why.contains("has no part `4,7k`"), "{reply}");

    let args = json!({"library": library, "document": doc(a.path()), "part": ["4,7k"]});
    let reply = call_settled(&mut app, "query_library", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    let entries = reply["data"]["parts"].as_array().expect("parts");
    assert_eq!(entries.len(), 1, "{reply}");
    assert_eq!(entries[0]["part"], "4,7k");

    let args = json!({"document": doc(a.path()), "query": "4,7k"});
    let reply = call_settled(&mut app, "search_parts", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(reply["data"].get("queries").is_none(), "{reply}");
    let args = json!({"document": doc(a.path()), "query": ["4,7k"]});
    let reply = call_settled(&mut app, "search_parts", args);
    let queries = reply["data"]["queries"].as_array().expect("queries");
    assert_eq!(queries.len(), 1, "{reply}");
    assert_eq!(queries[0]["query"], "4,7k");
}
