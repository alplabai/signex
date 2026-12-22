//! #4052: a label, power port or junction given `dry_run` or `allow_merge`
//! answers, as data, the nets whose names it changes, and a wire run answers
//! the same list beside `merged`. What is refused does not change.

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_net::join_cases::label_port_join::{LABEL_R3_2, labels_only};
use signex_types::schematic::SchematicSheet;

use super::queries::tests::path;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;

/// One sheet per test file name: the fixture folder is the test's own.
const FILE: &str = "name-report.snxsch";

/// A GND label on the stub of R3.2, the net `X`: it joins X and GND.
const JOIN: [&str; 2] = ["at=30,60", "text=GND"];

/// The #4046 sheet with R3.2's label renamed `X`, on a 1 mm grid: the net
/// GND on R2.2's stub (y = 40), X on R3.2's (y = 60), and R1.2's unnamed stub
/// (y = 20), each stub from x = 25 to x = 35.
fn x_and_gnd() -> SchematicSheet {
    let mut sheet = labels_only();
    let label = sheet.labels.iter_mut().find(|l| l.uuid == LABEL_R3_2);
    label.expect("the fixture label").text = "X".into();
    sheet.grid_mm = 1.0;
    sheet
}

fn app() -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &path(FILE), x_and_gnd());
    app.document_state.mark_document_clean(&path(FILE));
    app
}

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, operands).expect("operands parse");
    app.run_operands_settled(&id, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The sheet and its revision, for "nothing changed".
fn state(app: &Signex) -> (Value, u64) {
    let engine = &app.document_state.engines[&path(FILE)];
    let sheet = serde_json::to_value(engine.document()).expect("the sheet serializes");
    (sheet, engine.revision())
}

fn sorted(names: &Value) -> Vec<String> {
    let mut out: Vec<String> = (names.as_array().into_iter().flatten())
        .filter_map(|name| name.as_str().map(str::to_string))
        .collect();
    out.sort();
    out
}

/// Each entry of `name_changes`: its kind, its named nets before (each
/// sorted, the list sorted) and its names after (sorted).
type Change = (String, Vec<Vec<String>>, Vec<String>);

fn changes(answer: &Value) -> Vec<Change> {
    let list = answer["name_changes"].as_array().expect("name_changes");
    list.iter()
        .map(|change| {
            let mut before: Vec<Vec<String>> = (change["before"].as_array().into_iter().flatten())
                .map(sorted)
                .collect();
            before.sort();
            let kind = change["kind"].as_str().unwrap_or_default().to_string();
            (kind, before, sorted(&change["after"]))
        })
        .collect()
}

/// X and GND made one net carrying both names.
fn x_joins_gnd() -> Change {
    let names = |list: &[&str]| list.iter().map(|n| (*n).to_string()).collect::<Vec<_>>();
    (
        "net".to_string(),
        vec![names(&["GND"]), names(&["X"])],
        names(&["GND", "X"]),
    )
}

#[test]
fn a_dry_run_with_allow_merge_names_the_nets_a_label_joins_and_changes_nothing() {
    let mut app = app();
    let before = state(&app);
    let answer = answered(run(
        &mut app,
        "place_net_label",
        &[JOIN[0], JOIN[1], "allow_merge=true", "dry_run=true"],
    ));
    assert_eq!(answer["dry_run"], true, "{answer}");
    assert_eq!(changes(&answer), [x_joins_gnd()], "{answer}");
    assert!(answer.get("names_unchecked").is_none(), "{answer}");
    assert_eq!(state(&app), before, "a dry run lands nothing");
    assert!(!app.document_state.is_document_dirty(&path(FILE)));
}

#[test]
fn the_same_label_without_allow_merge_is_refused_dry_run_or_not() {
    let mut app = app();
    let before = state(&app);
    for operands in [vec![JOIN[0], JOIN[1], "dry_run=true"], JOIN.to_vec()] {
        let reason = refusal(run(&mut app, "place_net_label", &operands));
        assert!(
            reason.contains("would join the nets")
                && reason.contains("{GND}")
                && reason.contains("{X}")
                && reason.contains("allow_merge=true"),
            "{operands:?}: {reason}"
        );
        assert_eq!(state(&app), before, "{operands:?}: nothing changed");
    }
}

#[test]
fn a_placement_that_joins_nothing_answers_an_empty_list() {
    let mut app = app();
    let before = state(&app);
    // On R1.2's unnamed stub: a first name renames nothing.
    for (id, operands) in [
        (
            "place_net_label",
            vec!["at=30,20", "text=Y", "dry_run=true"],
        ),
        (
            "place_power_symbol",
            vec![
                "at=30,20",
                "net_name=VCC",
                "lib_id=power:VCC",
                "dry_run=true",
            ],
        ),
        ("place_junction", vec!["at=30,20", "dry_run=true"]),
    ] {
        let answer = answered(run(&mut app, id, &operands));
        assert_eq!(answer["dry_run"], true, "{id}: {answer}");
        assert_eq!(answer["name_changes"], json!([]), "{id}: {answer}");
        assert_eq!(state(&app), before, "{id}: a dry run lands nothing");
    }
}

#[test]
fn the_edit_given_allow_merge_lands_and_answers_what_it_joined() {
    let mut app = app();
    let before = state(&app);
    let answer = answered(run(
        &mut app,
        "place_net_label",
        &[JOIN[0], JOIN[1], "allow_merge=true"],
    ));
    assert_eq!(answer["dry_run"], false, "{answer}");
    assert_eq!(changes(&answer), [x_joins_gnd()], "{answer}");
    assert!(state(&app).1 > before.1, "the label landed");
    let sheet = app.document_state.engines[&path(FILE)].document();
    let gnd = sheet.labels.iter().filter(|l| l.text == "GND").count();
    assert_eq!(gnd, 2, "R2.2's GND label and the new one");
}

#[test]
fn an_edit_inside_apply_edits_reports_its_own_changes() {
    let mut app = app();
    let revision = state(&app).1;
    let edits = json!([
        {"id": "place_net_label", "args": {"at": [30, 20], "text": "Y"}},
        {"id": "place_net_label", "args": {"at": [30, 60], "text": "GND", "allow_merge": true}},
    ]);
    let document = format!("document={}", path(FILE).display());
    let expect = format!("expect_revision={revision}");
    let edits = format!("edits={edits}");
    let operands = [document.as_str(), expect.as_str(), edits.as_str()];
    let answer = answered(run(&mut app, "apply_edits", &operands));
    let results = answer["results"].as_array().expect("results");
    assert!(results[0].get("name_changes").is_none(), "{answer}");
    assert_eq!(changes(&results[1]), [x_joins_gnd()], "{answer}");
}

#[test]
fn a_wire_run_answers_the_same_list_beside_merged() {
    let mut app = app();
    // From GND's stub end to X's: a short, joined on purpose.
    let ends = [
        "start=35,40",
        "end=35,60",
        "allow_merge=true",
        "dry_run=true",
    ];
    let answer = answered(run(&mut app, "place_wire", &ends));
    assert_eq!(changes(&answer), [x_joins_gnd()], "{answer}");
    assert_eq!(sorted(&answer["merged"]), ["GND", "X"], "{answer}");
}
