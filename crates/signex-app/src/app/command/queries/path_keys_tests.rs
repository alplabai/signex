//! #3516: an answer that names a document as an object (a `path`, and the
//! `project` it belongs to) under a top-level key declares that key in its
//! catalog row's `path_keys`. The CLI's scrub judges only declared keys, so a
//! row that forgets one shows an attached run another open project's file.
//! Every query is run on one fixture and checked, the board queries
//! ([`BOARD_QUERIES`]) on a project with its board open; the few neither
//! fixture can run are listed in [`NOT_RUN`] with why.

use std::path::Path;

use serde_json::Value;
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::check_drc_tests::{BOARD, open_board, run_drc, sample_board, write_board};
use super::query_command_ids;
use super::render_view_tests;
use super::tests::{WIRE_A, answer, path, uid};
use crate::app::Signex;
use crate::app::agent::journal::tests_support::bound_project;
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

/// `list_diff_pairs` reads the closed sheet `child`, so it needs its project
/// folder on disk and bound, which [`app_asked`] has not.
#[test]
fn a_pair_listing_of_a_closed_sheet_declares_the_documents_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let (project, _) = bound_project(&mut app, dir.path());
    let operand = format!("document={}", project.display());
    let outcome = run_headless_with(&mut app, "list_diff_pairs", vec![operand]);
    let CommandOutcome::Answered(listed) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(listed["incomplete"], false, "{listed}");
    assert_eq!(
        undeclared_document_keys("list_diff_pairs", &listed),
        Vec::<String>::new()
    );
}

/// `variant_bom` reads the closed sheet `child` too, and is refused over a
/// sheet it could not read, so it needs the files [`app_asked`] has not.
#[test]
fn a_variant_bom_with_a_closed_sheet_declares_the_documents_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let (project, _) = bound_project(&mut app, dir.path());
    let operand = format!("document={}", project.display());
    let outcome = run_headless_with(&mut app, "variant_bom", vec![operand]);
    let CommandOutcome::Answered(bom) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert!(bom["lines"].is_array(), "{bom}");
    assert_eq!(
        undeclared_document_keys("variant_bom", &bom),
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
    // Each reads the project's files or folders on disk off the UI thread;
    // the fixture keeps its sheets in memory and writes no file.
    ("query_cross_references", "reads the project's net index"),
    ("query_power_tree", "reads the project's sheets on disk"),
    ("query_rail_budget", "reads the project's sheets on disk"),
    ("query_bom", "reads the project's sheets on disk"),
    // Checked by `a_pair_listing_of_a_closed_sheet_declares_the_documents_it_names`.
    ("list_diff_pairs", "reads the project's sheets on disk"),
    // Checked by `a_variant_bom_with_a_closed_sheet_declares_the_documents_it_names`.
    ("variant_bom", "reads the project's sheets on disk"),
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

/// The queries that read a board: [`app_asked`] has none, so each is run on
/// [`board_app_asked`] instead.
const BOARD_QUERIES: &[&str] = &[
    "check_drc",
    "rules_effective",
    "rules_explain",
    "rules_conflicts",
    "measure_board",
    "query_board_nets",
    "query_unrouted_connections",
    "board_panel",
    "check_board_against_schematic",
    "board_status",
    "layout_plan_get",
    "layout_plan_status",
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
        "describe" => vec!["command=list_documents".to_string()],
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
    run_headless_with(app, id, operands_for(id))
}

/// Query `id` with `owned` operands run as a headless run runs it, its
/// reads settled.
fn run_headless_with(app: &mut Signex, id: &str, owned: Vec<String>) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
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
        if NOT_RUN.iter().any(|(skipped, _)| *skipped == id) || BOARD_QUERIES.contains(&id) {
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

/// [`BOARD_QUERIES`] names queries only, each once, none of them also in
/// [`NOT_RUN`], so it cannot hide a row by a stale or misspelt id.
#[test]
fn the_board_queries_are_queries() {
    let mut seen = std::collections::BTreeSet::new();
    for id in BOARD_QUERIES {
        assert!(query_command_ids().any(|query| query == *id), "{id}");
        assert!(seen.insert(*id), "{id} is listed twice");
        assert!(
            !NOT_RUN.iter().any(|(skipped, _)| skipped == id),
            "{id} is also not run"
        );
    }
}

/// [`project_app`] (sheets `top` and `child` on disk) with [`RULE`] stored,
/// `board.snxpcb` ([`sample_board`]) listed, written and open, and Run DRC
/// done on it; the board's path and the index of a clearance finding of
/// that run, the one `rules_explain` is asked about.
fn board_app_asked(dir: &tempfile::TempDir) -> (Signex, std::path::PathBuf, usize) {
    let mut app = project_app(dir);
    let board = dir.path().join(BOARD);
    write_board(&board, sample_board());
    let project = &mut app.document_state.projects[0].data;
    project.pcb_file = Some(BOARD.into());
    project.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(RULE.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    open_board(&mut app, &board);
    let report = run_drc(&mut app, &board);
    let clearance = report
        .violations
        .iter()
        .position(|v| matches!(v.kind, signex_drc::ViolationKind::Clearance))
        .expect("GND and VCC 0.1 mm apart break the clearance");
    (app, board, clearance)
}

/// The operands board query `id` is run with on [`board_app_asked`]: the
/// project file for a Rules read, the board for every other one, and what
/// its required operands need.
fn board_operands_for(id: &str, project: &Path, board: &Path, violation: usize) -> Vec<String> {
    let project = format!("document={}", project.display());
    let board = format!("document={}", board.display());
    match id {
        "rules_effective" => vec![project, "net=SIG".to_string()],
        "rules_explain" => vec![project, format!("violation={violation}")],
        "rules_conflicts" => vec![project],
        "measure_board" => vec![board, "start=0,0".to_string(), "end=3,4".to_string()],
        _ => vec![board],
    }
}

/// #3575 item 12: every board query answers on a project with its board
/// open and declares each top-level document or element object its answer
/// carries, as [`every_query_declares_the_documents_its_answer_names`]
/// holds the other queries to.
#[test]
fn every_board_query_declares_the_documents_its_answer_names() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board, violation) = board_app_asked(&dir);
    let project = app.document_state.projects[0].path.clone();
    let mut wrong = Vec::new();
    for id in BOARD_QUERIES {
        let operands = board_operands_for(id, &project, &board, violation);
        match run_headless_with(&mut app, id, operands) {
            CommandOutcome::Answered(value) => {
                let undeclared = undeclared_document_keys(id, &value);
                if !undeclared.is_empty() {
                    wrong.push(format!("{id} does not declare {undeclared:?}"));
                }
            }
            other => wrong.push(format!("{id} did not answer on the board: {other:?}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
