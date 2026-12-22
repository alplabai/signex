//! #4182: a command client's `undo` / `redo document=..` whose
//! step is an undo group's waits for the person's work on what the group
//! moves. After the person's Update PCB Execute (one group: a board row, a
//! net class and a rule, #4175), a net class typed in the Net Classes
//! panel and not committed holds the step whether the client names the
//! board or the project, and the refusal names the project file. Each test
//! fails on 0b42a9c50: the board's grouped step refuses only in Messages
//! and the client hears "Nothing to undo"; the project's grouped rules step
//! reports as run while nothing moved.

use std::path::Path;

use signex_i18n::RenderTranslatable;
use signex_types::net_class::NetClass;

use super::dialog_group_tests::{
    app_with, board_of, board_revision, classes, execute, rules, ticked_sheet,
};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::panels::NetClassDraft;

const TYPED: &str = "the person is typing into a net class of demo.snxprj; try again when done; nothing was changed";

/// `undo` (`undo`, else `redo`) `document=<path>` from a command client.
fn step(app: &mut Signex, path: &Path, undo: bool) -> CommandOutcome {
    let command = AppCommandId::new(if undo { "undo" } else { "redo" }).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The person types a width into the class `name` in the Net Classes
/// panel and does not commit it. Returns the draft.
fn type_class_width(app: &mut Signex, name: &str) -> NetClassDraft {
    let id = app.document_state.projects[0].id;
    let table = classes(app);
    let row = table.iter().position(|c| c.name == name).expect(name);
    let panel = &mut app.document_view.panel_ctx.net_classes;
    panel.project = Some(id);
    panel.selected = row;
    panel.draft = NetClassDraft::from_class(&table[row]);
    panel.draft.width = "9.9".to_string();
    panel.draft.clone()
}

fn project_file(app: &Signex) -> std::path::PathBuf {
    app.document_state.projects[0].path.clone()
}

#[test]
fn undo_by_board_of_a_group_waits_for_a_typed_net_class() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    let draft = type_class_width(&mut app, "HS");
    let before = (board_revision(&app, tmp.path()), classes(&app), rules(&app));

    let board = board_of(tmp.path());
    assert_eq!(refusal(step(&mut app, &board, true)), TYPED);
    let after = (board_revision(&app, tmp.path()), classes(&app), rules(&app));
    assert_eq!(after, before, "nothing moved");
    assert_eq!(app.document_view.panel_ctx.net_classes.draft, draft);
}

#[test]
fn redo_by_board_of_a_group_waits_for_a_typed_net_class() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    // The undo takes the group's HS class back; PWR, older than Execute
    // and not in the schematic, stays for the person to type into.
    let pwr = NetClass::named("PWR");
    app.document_state.projects[0].data.net_classes.push(pwr);
    execute(&mut app, true);
    let board = board_of(tmp.path());
    assert_eq!(step(&mut app, &board, true), CommandOutcome::Ran, "undone");
    let draft = type_class_width(&mut app, "PWR");
    let before = (board_revision(&app, tmp.path()), classes(&app), rules(&app));

    assert_eq!(refusal(step(&mut app, &board, false)), TYPED);
    let after = (board_revision(&app, tmp.path()), classes(&app), rules(&app));
    assert_eq!(after, before, "nothing moved");
    assert_eq!(app.document_view.panel_ctx.net_classes.draft, draft);
}

#[test]
fn undo_by_project_of_a_grouped_rules_step_waits_for_a_typed_net_class() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    let id = app.document_state.projects[0].id;
    assert!(
        app.project_step_is_rules(id, true),
        "the project's step is the rules step"
    );
    let draft = type_class_width(&mut app, "HS");
    let before = (board_revision(&app, tmp.path()), classes(&app), rules(&app));

    let project = project_file(&app);
    assert_eq!(refusal(step(&mut app, &project, true)), TYPED);
    let after = (board_revision(&app, tmp.path()), classes(&app), rules(&app));
    assert_eq!(after, before, "nothing moved");
    assert_eq!(app.document_view.panel_ctx.net_classes.draft, draft);
}
