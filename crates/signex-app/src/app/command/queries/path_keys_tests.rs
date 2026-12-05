//! #3516: an answer that names a document as an object (a `path`, and the
//! `project` it belongs to) under a top-level key declares that key in its
//! catalog row's `path_keys`. The CLI's scrub judges only declared keys, so a
//! row that forgets one shows an attached run another open project's file.
//! Every query is run on one fixture and checked; the few it cannot run are
//! listed in [`NOT_RUN`] with why.

use serde_json::Value;
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::query_command_ids;
use super::render_view_tests;
use super::tests::{WIRE_A, answer, path, uid};
use crate::app::Signex;
use crate::app::agent::tests::app_at_work;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::command::catalog::{PathShape, metadata_for_str};
use crate::keymap::AppCommandId;

/// The top-level keys of `answer` that hold a document object (it says whose
/// it is by `path`) or an element object (its `document` does) and that the
/// row of `id` does not declare with that shape.
fn undeclared_document_keys(id: &str, answer: &Value) -> Vec<String> {
    let declared = metadata_for_str(id).expect("a catalog row").path_keys;
    let Value::Object(map) = answer else {
        return Vec::new();
    };
    map.iter()
        .filter_map(|(key, value)| {
            let object = value.as_object()?;
            let shape = if object.contains_key("path") {
                PathShape::Document
            } else if object.get("document").is_some_and(Value::is_object) {
                PathShape::Element
            } else {
                return None;
            };
            let covered = declared
                .iter()
                .any(|path_key| path_key.key == key.as_str() && path_key.shape == shape);
            (!covered).then(|| key.clone())
        })
        .collect()
}

/// `render_view` with no `document` answers with the active tab's entry.
#[test]
fn a_render_of_the_active_tab_declares_the_document_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let rendered = render_view_tests::answer(&mut app, &["width=40", "height=30"]);
    assert!(rendered["document"]["path"].is_string(), "{rendered}");
    assert_eq!(
        undeclared_document_keys("render_view", &rendered),
        Vec::<String>::new()
    );
}

/// `query_provenance` answers with the entry of the document it lists.
#[test]
fn a_provenance_answer_declares_the_document_it_names() {
    let mut app = app_at_work();
    let operand = format!("document={}", path("a.snxsch").display());
    let listed = answer(&mut app, "query_provenance", &[&operand]);
    assert!(listed["document"]["path"].is_string(), "{listed}");
    assert_eq!(
        undeclared_document_keys("query_provenance", &listed),
        Vec::<String>::new()
    );
}

/// The check itself: an object under an undeclared key is reported, a string
/// is not (a file name is the answer's own data).
#[test]
fn an_undeclared_document_object_is_reported() {
    let answer = serde_json::json!({
        "document": {"path": "/b/y.snxsch"},
        "element": {"document": {"path": "/b/y.snxsch"}},
        "name": "y.snxsch",
    });
    assert_eq!(
        undeclared_document_keys("save_all", &answer),
        vec!["document".to_string(), "element".to_string()]
    );
    assert_eq!(
        undeclared_document_keys("resolve", &answer),
        Vec::<String>::new()
    );
}

/// The queries the catalog-wide check does not run, each with why: the
/// fixture ([`app_asked`]) cannot give what they read. A query not listed
/// here is run and must answer, so a new one is checked by default.
const NOT_RUN: &[(&str, &str)] = &[
    // Refused: the root sheet's child sheet is not read, so the hierarchy
    // the pins are listed through is unknown.
    ("query_pins", "the fixture's sheet hierarchy is not read"),
    // Each reads a board, and the fixture has none.
    ("check_drc", "needs a board"),
    ("rules_effective", "needs a board"),
    ("rules_explain", "needs a board"),
    ("rules_conflicts", "needs a board"),
    ("measure_board", "needs a board"),
    ("query_board_nets", "needs a board"),
    ("board_panel", "needs a board"),
    ("check_board_against_schematic", "needs a board"),
    ("board_status", "needs a board"),
    ("layout_plan_get", "needs a board"),
    ("layout_plan_status", "needs a board"),
    // Each reads the project's files or folders on disk off the UI thread;
    // the fixture keeps its sheets in memory and writes no file.
    ("query_cross_references", "reads the project's net index"),
    ("query_power_tree", "reads the project's sheets on disk"),
    ("query_rail_budget", "reads the project's sheets on disk"),
    ("query_bom", "reads the project's sheets on disk"),
    ("list_annotations", "reads the project's notebook files"),
    ("list_snippets", "reads the snippet folders"),
    ("list_templates", "reads the template folders"),
    ("list_image_assets", "reads the project's image folder"),
    // Each needs a document kind or a project setting the fixture lacks.
    ("query_block_diagram", "needs a block diagram"),
    ("compare_variants", "needs a variant besides Base"),
    // Its answer's `library` object carries the library folder's `path`;
    // judging it needs a mounted library (#3516 follow-up).
    ("query_library", "needs an open library"),
    ("notebook_measurements", "needs a notebook"),
    ("notebook_timeline", "needs a notebook"),
    ("notebook_attachments", "needs a notebook"),
];

/// The one rule [`app_asked`] stores, so the Rules reads have a row.
const RULE: &str =
    "rule sig_b on clearance when net == \"SIG\" require clearance >= 0.4mm then warning\n";

/// [`app_at_work`] (sheets `a` and `b` of project `P`, `b` the active tab)
/// with [`RULE`] stored in its project.
fn app_asked() -> Signex {
    let mut app = app_at_work();
    app.document_state.projects[0].data.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(RULE.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    app
}

/// The operands query `id` is run with: what its required operands need on
/// [`app_asked`], and sheet `a` as the `document` of any other row that
/// takes one.
fn operands_for(id: &str) -> Vec<String> {
    let sheet = format!("document={}", path("a.snxsch").display());
    let takes_document = metadata_for_str(id)
        .expect("a catalog row")
        .operands
        .iter()
        .any(|operand| operand.name == "document");
    match id {
        "resolve" => vec![format!("id={}", uid(WIRE_A))],
        "find_items" => vec!["designator=U3".to_string()],
        "rules_get" => vec![sheet, "id=sig_b".to_string()],
        "rules_preset_diff" => vec![sheet, "preset=tier:standard".to_string()],
        "find_similar_items" => vec![sheet, format!("id={}", uid(WIRE_A))],
        "project_settings" => vec![format!("document={}", path("P.snxprj").display())],
        // No `document`: it draws the active tab, the case of #3516.
        "render_view" => vec!["width=40".to_string(), "height=30".to_string()],
        _ if takes_document => vec![sheet],
        _ => Vec::new(),
    }
}

/// Query `id` run as a headless run runs it, its reads settled.
fn run_headless(app: &mut Signex, id: &str) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let owned = operands_for(id);
    let operands: Vec<&str> = owned.iter().map(String::as_str).collect();
    let args = if operands.is_empty() {
        CommandArgs::none()
    } else {
        CommandArgs::parse_operands(&command, &operands).expect("operands parse")
    };
    match app.run_query_headless(&command, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    }
}

/// #3516 fix bullet 2: every query that answers on the fixture declares each
/// top-level document or element object its answer carries. A query that
/// does not answer here fails too, until it is given operands in
/// [`operands_for`] or listed in [`NOT_RUN`] with why.
#[test]
fn every_query_declares_the_documents_its_answer_names() {
    let mut app = app_asked();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for id in query_command_ids() {
        if NOT_RUN.iter().any(|(skipped, _)| *skipped == id) {
            continue;
        }
        match run_headless(&mut app, id) {
            CommandOutcome::Answered(value) => {
                checked += 1;
                let undeclared = undeclared_document_keys(id, &value);
                if !undeclared.is_empty() {
                    wrong.push(format!("{id} does not declare {undeclared:?}"));
                }
            }
            other => wrong.push(format!("{id} did not answer on the fixture: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(checked >= 20, "only {checked} queries were checked");
}

/// [`NOT_RUN`] names queries only, each once, so it cannot hide a row by a
/// stale or misspelt id.
#[test]
fn the_queries_not_run_are_queries() {
    let mut seen = std::collections::BTreeSet::new();
    for (id, why) in NOT_RUN {
        assert!(query_command_ids().any(|query| query == *id), "{id}");
        assert!(seen.insert(*id), "{id} is listed twice");
        assert!(!why.is_empty(), "{id} says why");
    }
}
