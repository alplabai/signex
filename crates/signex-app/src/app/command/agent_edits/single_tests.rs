//! Row 8 of the ADR-0006 command inventory (`run_as_one_step`, `single.rs`):
//! how one command run as one step ends when it fails, and what it
//! reports when it lands, pinned as trunk does it today. The handler stands
//! in for the operand handler of a command that brings in a child sheet
//! (`join_agent_step`), then fails in the way each test names.

use std::path::PathBuf;

use iced::Task;
use signex_engine::StepOrigin;
use signex_i18n::RenderTranslatable;

use super::super::{CommandArgs, CommandOutcome, Ran};
use super::run_command_as_step;
use crate::app::Signex;
use crate::app::agent::Origin;
use crate::app::command::agent_edit_cross_sheet_tests::{kid, top};
use crate::app::command::operand_handlers::{OperandHandler, asked_right, refused};
use crate::app::command::project_name_tests::{child, project_app};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::edit_tail_seam_tests::messages::{
    crossing_sheet, kept_move, sheet_path, short_unique,
};
use crate::app::handlers::editing_commands::net_color_driver as colours;
use crate::app::state::command_registry::CommandRoute;
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

fn command() -> AppCommandId {
    AppCommandId::new("place_junction").expect("a valid id")
}

/// `run_as_one_step` of `handler` on `document`.
fn one_step(app: &mut Signex, document: &std::path::Path, handler: OperandHandler) -> Ran {
    let id = command();
    let operands = [
        format!("document={}", document.display()),
        "at=50.8,50.8".to_string(),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands parse");
    let route = CommandRoute::Handler(handler);
    let right = asked_right(app, &id).expect("the person may run it");
    run_command_as_step(app, (&id, &right), &args, route, StepOrigin::Socket)
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The child sheet joins the step the handler runs in, as a command that
/// writes a sheet it was not given does.
fn join_child(app: &mut Signex) {
    let sheet = app
        .document_state
        .edit_path()
        .expect("the step's sheet")
        .to_path_buf();
    let child_path: PathBuf = sheet.with_file_name("child.snxsch");
    app.join_agent_step("test", &child_path, Some(&child()))
        .expect("the child joins the step");
}

fn ran() -> Ran {
    (CommandOutcome::Ran, Task::none())
}

/// The handler took the step's own sheet away after the child joined.
fn drops_its_sheet(app: &mut Signex, _: &CommandArgs) -> Ran {
    join_child(app);
    let sheet = (app.document_state.edit_path())
        .expect("the step's sheet")
        .to_path_buf();
    app.document_state.engines.remove(&sheet);
    ran()
}

/// The handler spoiled every open transaction after the child joined.
fn spoils_every_sheet(app: &mut Signex, _: &CommandArgs) -> Ran {
    join_child(app);
    for engine in app.document_state.engines.values_mut() {
        engine.fail_transaction();
    }
    ran()
}

/// The handler spoiled the step's only transaction.
fn spoils_its_sheet(app: &mut Signex, _: &CommandArgs) -> Ran {
    for engine in app.document_state.engines.values_mut() {
        engine.fail_transaction();
    }
    ran()
}

/// What "nothing was applied" means for the project fixture after a failed
/// step: no transaction open, no entry, no joined sheet left, the target put
/// back, and the child that was loaded for the step dropped again.
fn assert_nothing_applied(app: &Signex, dir: &tempfile::TempDir, revision: u64) {
    let (top, kid) = (top(dir), kid(dir));
    if let Some(engine) = app.document_state.engines.get(&top) {
        assert!(!engine.in_transaction());
        assert!(!engine.can_undo());
        assert_eq!(engine.revision(), revision);
    }
    assert!(
        !app.document_state.engines.contains_key(&kid),
        "the child loaded for the step is dropped again"
    );
    assert!(app.document_state.agent_edits.joined.is_empty());
    assert!(app.document_state.agent_edits.target.is_none());
}

/// Pins inventory row 8, `run_as_one_step` (the sheet-gone check of
/// `close_agent_step`, `state/sheet_change/agent_step.rs`): the step's own
/// sheet is gone when the handler returns, so the joined child is rolled back
/// and dropped and the step is refused with "the sheet is not loaded".
#[test]
fn a_step_whose_sheet_is_gone_rolls_back_the_joined_child_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = top(&dir);
    let revision = app.document_state.engines[&top].revision();

    let ran = one_step(&mut app, &top, drops_its_sheet);

    assert_eq!(refusal(ran.0), "the sheet is not loaded");
    assert_nothing_applied(&app, &dir, revision);
}

/// Pins inventory row 8, `run_as_one_step` (the readiness check of
/// `land_step`, `state/sheet_change/step.rs`, with a joined sheet): one
/// transaction cannot commit, so both are rolled back, nothing lands and the
/// joined child is dropped.
#[test]
fn a_step_with_a_joined_sheet_that_cannot_commit_applies_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = top(&dir);
    let revision = app.document_state.engines[&top].revision();

    let ran = one_step(&mut app, &top, spoils_every_sheet);

    assert_eq!(
        refusal(ran.0),
        "a sheet's transaction cannot commit. Nothing was applied"
    );
    assert_nothing_applied(&app, &dir, revision);
}

/// Pins inventory row 8, `run_as_one_step` (the error arm of `commit_sheets`,
/// `state/sheet_change/step.rs`): with the step's own sheet alone the
/// readiness check is skipped, the commit itself refuses with the engine's
/// words, and the sheet is rolled back. With a joined sheet this arm cannot be
/// reached: the readiness check refuses first.
#[test]
fn a_one_sheet_step_whose_commit_fails_is_refused_with_the_engines_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = top(&dir);
    let revision = app.document_state.engines[&top].revision();

    let ran = one_step(&mut app, &top, spoils_its_sheet);

    let engine_says = signex_engine::EngineError::TransactionFailed.to_string();
    assert_eq!(
        refusal(ran.0),
        format!("{engine_says}. Nothing was applied")
    );
    assert_nothing_applied(&app, &dir, revision);
}

/// The handler brings the child in and answers with the join's refusal, as
/// `sync_sheet_entries` does.
fn refused_the_child(app: &mut Signex, _: &CommandArgs) -> Ran {
    let child_path = (app.document_state.edit_path())
        .expect("the step's sheet")
        .with_file_name("child.snxsch");
    match app.join_agent_step("test", &child_path, Some(&child())) {
        Ok(_) => ran(),
        Err(why) => refused(why),
    }
}

/// Pins the lease check of `join_agent_step` on the one-step route: the
/// command names only its own sheet, so the check on that sheet never asked
/// about the child. A child an extension holds is refused with the
/// extension's reason, is never loaded, and the step applies nothing.
#[test]
fn a_child_an_extension_holds_does_not_join_the_running_step() {
    let dir = tempfile::tempdir().unwrap();
    let (host, book) = holder_host();
    let mut app = project_app(&dir).with_extensions(host);
    let top = top(&dir);
    hold(&book, &kid(&dir));
    let revision = app.document_state.engines[&top].revision();

    let ran = one_step(&mut app, &top, refused_the_child);

    let reason = refusal(ran.0);
    assert!(reason.contains(HELD_REASON), "{reason}");
    assert_nothing_applied(&app, &dir, revision);
}

/// Pins who gets the one-step transaction: only a request on the command
/// client's socket (`agent.serving`). The same command run headless has an
/// agent's origin too, but its step carries no undo group and no label. (The
/// headless front end may group the plain steps after the run, as a
/// `Command` group: `request/undo_group.rs`.)
#[test]
fn a_headless_edit_stays_ungrouped_where_the_socket_makes_one_labelled_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let top = top(&dir);
    let id = command();
    let args = |at: &str| {
        let operands = [format!("document={}", top.display()), format!("at={at}")];
        let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
        CommandArgs::parse_operands(&id, &refs).expect("operands parse")
    };
    let agent = Origin::agent(None);

    let headless = app.with_origin(agent.clone(), |app| {
        app.run_operands_settled(&id, &args("50.8,50.8")).0
    });

    assert_eq!(headless, CommandOutcome::Ran);
    let engine = &app.document_state.engines[&top];
    assert!(engine.can_undo(), "the junction landed");
    assert_eq!(engine.next_undo_group(), None);
    assert!(app.document_state.agent_edits.labels.is_empty());

    app.agent.serving = true;
    let socket = app.with_origin(agent, |app| {
        app.run_operands_settled(&id, &args("60.96,50.8")).0
    });
    app.agent.serving = false;

    assert_eq!(socket, CommandOutcome::Ran);
    let group = (app.document_state.engines[&top].next_undo_group())
        .expect("the socket's edit is one grouped step");
    assert_eq!(
        app.document_state.agent_edits.labels.get(&group),
        Some(&"Command client: place_junction on top.snxsch".to_string())
    );
}

/// The one-step handler that moves the part of `crossing_sheet` and keeps
/// its wires, which raises one pin warning and one typed notice.
fn moves_the_part(app: &mut Signex, _: &CommandArgs) -> Ran {
    let part = (app.document_state.edit_engine())
        .and_then(|engine| {
            (engine.document().symbols.iter())
                .find(|symbol| symbol.reference.starts_with("TP"))
                .map(|symbol| symbol.uuid)
        })
        .expect("the part to move");
    assert!(app.apply_engine_command(kept_move(part), true, true));
    ran()
}

/// Pins inventory row 8, `run_as_one_step` (the notices `land_step` collects,
/// `state/sheet_change/step.rs`, and the `log_info` in single.rs): the engine's
/// warning and notice are held while the transaction is open and reach
/// Messages once, after the commit, and the step's own line follows once.
#[test]
fn a_landed_step_reports_the_engines_warnings_once_and_logs_its_label() {
    let reference = short_unique("TP");
    let file = format!("{}.snxsch", short_unique("os"));
    let (doc, _part) = crossing_sheet(&reference);
    let (mut app, _task) = Signex::new();
    let sheet = sheet_path(&file);
    colours::add_sheet_with(&mut app, &sheet, doc);
    let warning =
        format!("could not keep {reference} pin 1 connected without crossing another net");
    let label = format!("place_junction on {file} (undo group");
    // The step runs with the app, on this thread.
    let caught = OwnLines::begin();

    let ran = one_step(&mut app, &sheet, moves_the_part);

    assert!(matches!(ran.0, CommandOutcome::Ran), "{:?}", ran.0);
    assert_eq!(caught.count(&warning), 1, "the legacy warning");
    assert_eq!(
        caught.count(&reference),
        2,
        "the warning and the typed notice both name the pin"
    );
    assert_eq!(caught.count(&label), 1, "the step's own line");
}
