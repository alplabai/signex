//! Row 23 of the ADR-0006 command inventory (`run_on_target`,
//! `placement_operands.rs`): what a placement run from operands says when it
//! cannot start, pinned as trunk does it today. The edit never runs on a
//! refusal; the target and the owed repaint are put back on every path.

use signex_engine::{DocumentPatch, Engine};
use signex_i18n::RenderTranslatable;

use super::placement_operands::run_edit_on_sheet;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path, sheet};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

fn run(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn junction_at(file: &str) -> Vec<String> {
    vec![
        format!("document={}", path(file).display()),
        "at=50.8,50.8".to_string(),
    ]
}

fn junctions(app: &Signex, file: &str) -> usize {
    app.document_state.engines[&path(file)]
        .document()
        .junctions
        .len()
}

/// The sheet `file` held again as one written by a newer Signex: read-only.
fn make_read_only(app: &mut Signex, file: &str, id: u128) {
    let mut doc = sheet(id);
    doc.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let engine = Engine::new(doc).expect("engine");
    app.document_state.engines.insert(path(file), engine);
}

/// Two clean sheets with `visible` the active one.
fn two_sheets(visible: &str) -> Signex {
    let mut app = app_with(&[("a.snxsch", 100), ("b.snxsch", 101)]);
    colours::activate(&mut app, &path(visible));
    app
}

/// Pins inventory row 23, `run_on_target`: with no schematic open the run is
/// refused with that reason and the edit is never called. (The enablement
/// gate of `run_operands` stands in front of this on the command path, see
/// the next test, so this run is made here, where the refusal is.)
#[test]
fn a_placement_run_with_no_schematic_open_is_refused_and_never_runs_the_edit() {
    let (mut app, _task) = Signex::new();
    let (outcome, _task) = run_edit_on_sheet(
        &mut app,
        &CommandArgs::none(),
        |_, _| -> Result<CommandOutcome, String> { panic!("the edit must not run") },
    );
    assert_eq!(refusal(outcome), "no schematic is open");
    assert!(app.document_state.agent_edits.target.is_none());
}

/// Pins inventory row 23, the command path in front of `run_on_target`: with
/// no schematic open a placement run from operands is refused by the
/// enablement gate of `run_operands` (`place_junction` needs a schematic),
/// with the gate's reason and not the run's own lowercase one.
#[test]
fn a_placement_command_with_no_schematic_open_is_refused_by_the_enablement_gate() {
    let (mut app, _task) = Signex::new();
    let reason = refusal(run(
        &mut app,
        "place_junction",
        &["at=50.8,50.8".to_string()],
    ));
    assert_eq!(reason, "No schematic is open");
    assert_ne!(
        reason, "no schematic is open",
        "the gate answers, not the run"
    );
    assert!(app.document_state.agent_edits.target.is_none());
}

/// Pins inventory row 23, `run_on_target`, reached through `run_on_document`:
/// `document` names the read-only sheet b while a is visible. The reason is
/// returned, neither sheet changes, a stays the active one, and the edit
/// target and the owed repaint are put back.
#[test]
fn a_named_read_only_sheet_is_refused_while_another_is_visible_and_the_target_is_put_back() {
    let mut app = two_sheets("a.snxsch");
    make_read_only(&mut app, "b.snxsch", 101);
    let before = (junctions(&app, "a.snxsch"), junctions(&app, "b.snxsch"));

    let reason = refusal(run(&mut app, "place_junction", &junction_at("b.snxsch")));

    assert!(reason.contains("read-only"), "{reason}");
    assert!(reason.contains("snxsch/9.9"), "{reason}");
    assert!(reason.contains("b.snxsch"), "{reason}");
    assert_eq!(
        (junctions(&app, "a.snxsch"), junctions(&app, "b.snxsch")),
        before
    );
    assert!(!app.document_state.is_document_dirty(&path("a.snxsch")));
    assert!(!app.document_state.is_document_dirty(&path("b.snxsch")));
    assert_eq!(app.document_state.active_path, Some(path("a.snxsch")));
    assert!(app.document_state.agent_edits.target.is_none());
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);
}

/// Pins inventory row 23, `run_on_target`: the Messages line of a read-only
/// refusal is written once per opened engine, whichever route reaches it (the
/// active sheet, then the same sheet by `document`); every call still
/// answers with the reason.
#[test]
fn the_read_only_line_is_logged_once_per_opened_sheet_on_either_route() {
    let file = "once-ro23.snxsch";
    let mut app = app_with(&[(file, 100)]);
    make_read_only(&mut app, file, 100);
    let line = format!("Not changed: {file} is read-only");
    // The commands run with the app, on this thread.
    let caught = OwnLines::begin();

    let on_active = vec!["at=50.8,50.8".to_string()];
    let first = refusal(run(&mut app, "place_junction", &on_active));
    assert!(first.contains("read-only"), "{first}");
    assert_eq!(caught.count(&line), 1, "the first refusal logs");
    assert_eq!(app.document_state.read_only_refusal_noted.len(), 1);

    let second = refusal(run(&mut app, "place_junction", &junction_at(file)));
    assert_eq!(second, first, "the reason is given every time");
    assert_eq!(caught.count(&line), 1, "the second does not log");
    assert_eq!(app.document_state.read_only_refusal_noted.len(), 1);
}

/// Pins inventory row 23, `run_on_target` (the lease check of
/// `refuse_if_read_only_at`): a sheet an extension holds is refused with the
/// extension's reason through the placement run, and nothing changes.
#[test]
fn a_held_sheet_is_refused_through_the_placement_run_with_the_extensions_reason() {
    let (host, book) = holder_host();
    let mut app = two_sheets("a.snxsch").with_extensions(host);
    hold(&book, &path("b.snxsch"));
    let revision = app.document_state.engines[&path("b.snxsch")].revision();
    let before = junctions(&app, "b.snxsch");

    let reason = refusal(run(&mut app, "place_junction", &junction_at("b.snxsch")));

    assert!(reason.contains(HELD_REASON), "{reason}");
    assert_eq!(junctions(&app, "b.snxsch"), before);
    assert_eq!(
        app.document_state.engines[&path("b.snxsch")].revision(),
        revision
    );
    assert!(!app.document_state.is_document_dirty(&path("b.snxsch")));
    assert!(app.document_state.agent_edits.target.is_none());
    assert_eq!(app.document_state.agent_edits.owed, DocumentPatch::NONE);

    // A sheet the extension does not hold still takes the same placement.
    let free = run(&mut app, "place_junction", &junction_at("a.snxsch"));
    assert_eq!(free, CommandOutcome::Ran);
}

/// Pins inventory row 23, `run_on_target` (`refuse_if_leased`): the lease
/// line is logged once for a document while it is the line last shown; a
/// second refusal of the same sheet still answers with the reason.
#[test]
fn a_held_sheets_refusal_line_is_logged_once_through_the_placement_run() {
    let (host, book) = holder_host();
    let mut app =
        app_with(&[("lease23-a.snxsch", 100), ("lease23-b.snxsch", 101)]).with_extensions(host);
    colours::activate(&mut app, &path("lease23-a.snxsch"));
    hold(&book, &path("lease23-b.snxsch"));
    let needle = "lease23-b.snxsch";
    // The commands run with the app, on this thread.
    let caught = OwnLines::begin();

    let first = refusal(run(
        &mut app,
        "place_junction",
        &junction_at("lease23-b.snxsch"),
    ));
    assert!(first.contains(HELD_REASON), "{first}");
    assert_eq!(caught.count(needle), 1, "the first refusal logs");

    let second = refusal(run(
        &mut app,
        "place_junction",
        &junction_at("lease23-b.snxsch"),
    ));
    assert_eq!(second, first);
    assert_eq!(caught.count(needle), 1, "the second does not log");
}
