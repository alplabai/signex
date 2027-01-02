//! The commit seam of a cross-sheet group (#2178). A commit that fails after
//! another sheet's landed takes that one back:
//! `state/sheet_change/step_tests.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_engine::Command;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};

use iced::Task;

use super::apply::Prepared;
use super::group_run::run_group;
use crate::app::Signex;
use crate::app::command::agent_edit_cross_sheet_tests::{kid, top, two_sheets};
use crate::app::command::operand_handlers::{asked_right, operand_route};
use crate::app::command::queries::tests::path;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::ports::admission::RunRight;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::state::command_registry::CommandRoute;
use crate::keymap::AppCommandId;

/// An edit that spoils every open transaction, as a command that fails the
/// engine's transaction and still says it ran.
fn spoil(app: &mut Signex, _: &CommandArgs) -> (CommandOutcome, Task<crate::app::Message>) {
    for engine in app.document_state.engines.values_mut() {
        engine.fail_transaction();
    }
    (CommandOutcome::Ran, Task::none())
}

fn spoiling_edit(path: &std::path::Path) -> Prepared {
    Prepared {
        id: AppCommandId::new("place_junction").unwrap(),
        args: CommandArgs::none(),
        handler: CommandRoute::Handler(spoil),
        path: path.to_path_buf(),
    }
}

/// `edits`, each with the right to run it.
fn with_rights<const N: usize>(
    app: &Signex,
    edits: [Prepared; N],
) -> ([Prepared; N], Vec<RunRight>) {
    let rights = (edits.iter())
        .map(|edit| asked_right(app, &edit.id).expect("it may run"))
        .collect();
    (edits, rights)
}

/// Every open sheet at the revision it has now.
fn revisions(app: &Signex) -> HashMap<PathBuf, u64> {
    let engines = app.document_state.engines.iter();
    engines
        .map(|(path, engine)| (path.clone(), engine.revision()))
        .collect()
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// One sheet: the commit itself refuses, with the engine's own words, as it
/// always did; nothing is left open or changed.
#[test]
fn a_one_sheet_call_whose_transaction_failed_is_refused_with_the_engines_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = two_sheets(&dir);
    let top = top(&dir);
    let before = app.document_state.engines[&top].revision();
    let expected = revisions(&app);
    let (edits, rights) = with_rights(&app, [spoiling_edit(&top)]);
    let ran = run_group(
        &mut app,
        &top,
        std::slice::from_ref(&top),
        &expected,
        (&edits, &rights),
        "Agent: x".into(),
    );
    let reason = refusal(ran.0);
    let engine_says = signex_engine::EngineError::TransactionFailed.to_string();
    assert_eq!(reason, format!("{engine_says}. Nothing was applied"));
    assert!(!app.document_state.engines[&top].in_transaction());
    assert_eq!(app.document_state.engines[&top].revision(), before);
}

/// Several sheets: no engine commits until every one can, so none landed.
#[test]
fn a_cross_sheet_call_with_a_spoiled_transaction_commits_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = two_sheets(&dir);
    let (top, kid) = (top(&dir), kid(&dir));
    let before = (
        app.document_state.engines[&top].revision(),
        app.document_state.engines[&kid].revision(),
    );
    let expected = revisions(&app);
    let (edits, rights) = with_rights(&app, [spoiling_edit(&top)]);
    let ran = run_group(
        &mut app,
        &top,
        &[top.clone(), kid.clone()],
        &expected,
        (&edits, &rights),
        "Agent: x".into(),
    );
    assert_eq!(
        refusal(ran.0),
        "a sheet's transaction cannot commit. Nothing was applied"
    );
    for path in [&top, &kid] {
        let engine = &app.document_state.engines[path];
        assert!(!engine.in_transaction() && !engine.can_undo());
    }
    assert_eq!(
        (
            app.document_state.engines[&top].revision(),
            app.document_state.engines[&kid].revision()
        ),
        before
    );
}

/// Deletes the wires with an end at 34,34 on the sheet the list edits, as a
/// later `delete_selection` of a wire the list placed does.
fn delete_the_wire(
    app: &mut Signex,
    _: &CommandArgs,
) -> (CommandOutcome, Task<crate::app::Message>) {
    let key = signex_net::pt_key(&Point::new(34.0, 34.0));
    let items: Vec<SelectedItem> = (app.document_state.edit_engine())
        .map(|engine| {
            (engine.document().wires.iter())
                .filter(|w| {
                    signex_net::pt_key(&w.start) == key || signex_net::pt_key(&w.end) == key
                })
                .map(|w| SelectedItem::new(w.uuid, SelectedKind::Wire))
                .collect()
        })
        .unwrap_or_default();
    assert!(!items.is_empty(), "the list's wire is on the sheet");
    assert!(app.apply_engine_command(Command::DeleteSelection { items }, false, false));
    (CommandOutcome::Ran, Task::none())
}

/// A wire the list places and a later edit deletes leaves no end to judge:
/// both its ends met nothing, and the list still lands.
#[test]
fn a_wire_the_list_places_and_then_deletes_is_not_judged() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let sheet = path("placed-then-deleted.snxsch");
    let blank = SchematicSheet {
        grid_mm: 1.0,
        ..SchematicSheet::default()
    };
    fixture::add_sheet_with(&mut app, &sheet, blank);
    app.ui_state.snap_enabled = false;
    let wire = AppCommandId::new("place_wire").unwrap();
    let edits = [
        Prepared {
            args: CommandArgs::parse_operands(&wire, &["start=34,34", "end=36,34"]).unwrap(),
            handler: operand_route(&app.commands, &wire).expect("a handler"),
            path: sheet.clone(),
            id: wire,
        },
        Prepared {
            id: AppCommandId::new("delete_selection").unwrap(),
            args: CommandArgs::none(),
            handler: CommandRoute::Handler(delete_the_wire),
            path: sheet.clone(),
        },
    ];
    let expected = revisions(&app);
    let (edits, rights) = with_rights(&app, edits);
    let ran = run_group(
        &mut app,
        &sheet,
        std::slice::from_ref(&sheet),
        &expected,
        (&edits, &rights),
        "Agent: x".into(),
    );
    assert!(matches!(ran.0, CommandOutcome::Answered(_)), "{:?}", ran.0);
    assert!(
        app.document_state.engines[&sheet]
            .document()
            .wires
            .is_empty()
    );
}
