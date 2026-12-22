//! #4180: a command client's net-class command waits for what the person
//! has typed into the project's net classes and not committed (a Net
//! Classes panel field, a board Net Classes cell): it is refused with the
//! reason `revert` gives for the same draft, and the table, its history and
//! the draft stay as they were. A sheet the person draws on does not hold
//! a pick, the person's own edits are not held, and with nothing typed the
//! commands run as before. A dry run of an update reports the refusal its
//! apply would give. The fixture is `project_group_revert`'s project
//! `demo`: its sheet in front, its board open behind it.

use std::path::Path;

use serde_json::{Value, json};
use signex_types::net_class::NetClass;

use super::call_settled;
use super::project_group_revert::{
    app_with_project, board_revision, doc, gnd_in_power, has_class, project, refusal,
};
use crate::app::Signex;
use crate::panels::{BoardNetClassDraft, BoardNetClassField, NetClassDraft};

const PANEL_BUSY: &str = "the person is typing into a net class of demo.snxprj; \
     try again when done; nothing was changed";
const CELL_BUSY: &str = "the person is typing into a board net class of demo.snxprj; \
     try again when done; nothing was changed";

/// [`app_with_project`] with the class `Power` in the table and the Net
/// Classes section showing the project with `Power` selected, nothing
/// typed yet.
fn app_with_power(dir: &Path) -> Signex {
    let mut app = app_with_project(dir, true);
    let power = NetClass::named("Power");
    let id = project(&app);
    app.document_state.projects[0].data.net_classes = vec![power.clone()];
    let panel = &mut app.document_view.panel_ctx.net_classes;
    panel.project = Some(id);
    panel.selected = 0;
    panel.draft = NetClassDraft::from_class(&power);
    app
}

/// The person types a width into the selected class's field and does not
/// commit it.
fn type_a_width(app: &mut Signex) {
    app.document_view.panel_ctx.net_classes.draft.width = "0.4".to_string();
}

/// The person types a clearance into a board Net Classes cell and does not
/// commit it.
fn type_a_cell(app: &mut Signex, dir: &Path) {
    let board = dir.join("demo.snxpcb");
    let state = app.interaction_state.board_net_classes.for_board(&board);
    state.draft = Some(BoardNetClassDraft {
        class: "Power".to_string(),
        field: BoardNetClassField::Clearance,
        text: "0.2".to_string(),
    });
}

/// A command client's `assign_net_class` of GND into `Power` on the sheet.
fn pick_gnd(app: &mut Signex, dir: &Path) -> Value {
    let args = json!({"document": doc(dir, "demo.snxsch"), "net_name": "GND", "class": "Power"});
    call_settled(app, "assign_net_class", args)
}

/// What a refused command leaves as it was: the table, whether its history
/// has a step, and the sheet's next pick marker.
fn table_and_history(app: &Signex, dir: &Path) -> String {
    let id = project(app);
    let table = &app.document_state.projects[0].data.net_classes;
    let history = app.document_state.net_class_history.get(&id);
    let steps = history.map(|h| (h.can_undo(), h.can_redo()));
    let sheet = app.document_state.engines.get(&dir.join("demo.snxsch"));
    let marker = sheet.and_then(|engine| engine.next_class_pick(true));
    format!("{:?}", (table, steps, marker))
}

/// The ruling: a pick that would reload the person's typed Net Classes
/// draft is refused with the busy reason and changes nothing. Fails on
/// 0cdcb55ef: the pick runs on the panel showing the project, and `sync`
/// reloads the draft from the table, so the typed width is gone.
#[test]
fn a_pick_is_refused_while_the_person_types_into_a_net_class() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    type_a_width(&mut app);
    let draft = app.document_view.panel_ctx.net_classes.draft.clone();
    let before = table_and_history(&app, dir.path());

    let reason = refusal(pick_gnd(&mut app, dir.path()));

    assert_eq!(reason, PANEL_BUSY);
    assert_eq!(table_and_history(&app, dir.path()), before, "nothing moved");
    assert!(!gnd_in_power(&app), "the pick did not land");
    let kept = &app.document_view.panel_ctx.net_classes.draft;
    assert_eq!(*kept, draft, "the typed width stays");
}

/// A board-side command with a board Net Classes cell typed is refused
/// likewise. Fails on 0cdcb55ef: `edit_board_net_classes` asks the lease
/// only, so the class is added under the typed cell.
#[test]
fn a_board_class_command_is_refused_while_the_person_types_a_cell() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    type_a_cell(&mut app, dir.path());
    let before = table_and_history(&app, dir.path());

    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let reason = refusal(call_settled(&mut app, "add_net_class", args));

    assert_eq!(reason, CELL_BUSY);
    assert!(!has_class(&app, "Fast"), "no class was added");
    assert_eq!(table_and_history(&app, dir.path()), before, "nothing moved");
    let board = dir.path().join("demo.snxpcb");
    let (cell, _) = app.interaction_state.board_net_classes.of(&board);
    assert_eq!(cell.map(|c| c.text), Some("0.2".to_string()), "the cell");
}

/// The ruling: a sheet the person draws on does not hold the pick, since
/// nothing of the sheet's content changes. Passes on 0cdcb55ef too (no
/// forward command waits on a busy sheet there); it keeps the fix from
/// asking the sheet.
#[test]
fn a_pick_on_the_sheet_the_person_draws_on_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    app.interaction_state.wire_drawing = true;
    let sheet = dir.path().join("demo.snxsch");
    assert!(app.person_busy_on(&sheet).is_some(), "the person draws");

    let reply = pick_gnd(&mut app, dir.path());

    assert_eq!(reply["status"], "ran", "{reply}");
    assert!(gnd_in_power(&app), "the pick landed");
    assert!(app.person_busy_on(&sheet).is_some(), "the wire goes on");
}

/// With nothing typed both a pick and a board-side command run as before,
/// and the panel's draft follows the table. Passes on 0cdcb55ef too; it
/// keeps the fix from refusing a panel that only shows the project.
#[test]
fn with_nothing_typed_the_class_commands_run_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());

    let picked = pick_gnd(&mut app, dir.path());
    assert_eq!(picked["status"], "ran", "{picked}");
    assert!(gnd_in_power(&app), "the pick landed");
    let args = json!({"document": doc(dir.path(), "demo.snxpcb"), "name": "Fast"});
    let added = call_settled(&mut app, "add_net_class", args);
    assert_eq!(added["status"], "answered", "{added}");
    assert!(has_class(&app, "Fast"), "the class was added");

    let panel = &app.document_view.panel_ctx.net_classes;
    let table = &app.document_state.projects[0].data.net_classes;
    let stored = table.get(panel.selected).map(NetClassDraft::from_class);
    assert_eq!(Some(panel.draft.clone()), stored, "the draft follows");
}

/// The person's own board Net Classes edit is not held by their typed
/// cell; only a command client's is. Passes on 0cdcb55ef too; it keeps
/// the fix on the command client's path.
#[test]
fn the_persons_own_class_edit_is_not_held() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    type_a_cell(&mut app, dir.path());
    let board = dir.path().join("demo.snxpcb");

    let add = signex_engine::NetClassCommand::Add {
        class: NetClass::named("Mine"),
    };
    let added = app.edit_board_net_classes(&board, add);

    assert!(added.is_ok(), "{added:?}");
    assert!(has_class(&app, "Mine"));
}

/// `update_pcb_from_schematic` that would write a net class is refused
/// before anything moves while the person types into a net class: no
/// class, no rule, the board as it was, the draft kept. Fails on
/// 0cdcb55ef: the update lands and its class step reloads the draft.
#[test]
fn an_update_that_writes_a_class_waits_for_the_persons_draft() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    type_a_width(&mut app);
    let draft = app.document_view.panel_ctx.net_classes.draft.clone();
    let board = dir.path().join("demo.snxpcb");
    let revision = board_revision(&app, &board);

    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reason = refusal(call_settled(&mut app, "update_pcb_from_schematic", args));

    let busy = "the person is typing into a net class of demo.snxprj";
    assert!(reason.contains(busy), "{reason}");
    assert!(!has_class(&app, "HS"), "no class was written");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(rules.is_none(), "no rule was written");
    assert_eq!(board_revision(&app, &board), revision, "the board");
    let kept = &app.document_view.panel_ctx.net_classes.draft;
    assert_eq!(*kept, draft, "the typed width stays");
}

/// A dry run of `update_pcb_from_schematic` on the channel: its reply's
/// `data`.
fn dry_run_update(app: &mut Signex, dir: &Path) -> Value {
    let args = json!({"document": doc(dir, "demo.snxsch"), "dry_run": true});
    let reply = call_settled(app, "update_pcb_from_schematic", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    assert_eq!(reply["data"]["dry_run"], true, "{reply}");
    assert_eq!(reply["changed"], json!([]), "a dry run changes nothing");
    reply["data"].clone()
}

/// A dry run of an update that would write a class reports the
/// refusal the apply gives while the person types into a net class, in the
/// field that says why an apply would be refused, and changes nothing.
/// Fails on 7291ebedd: the dry run asks only the board and the list, so
/// `execute_blocked` is absent while the apply is refused.
#[test]
fn a_dry_run_reports_the_draft_refusal_the_apply_gives() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    type_a_width(&mut app);
    let draft = app.document_view.panel_ctx.net_classes.draft.clone();
    let board = dir.path().join("demo.snxpcb");
    let revision = board_revision(&app, &board);
    let before = table_and_history(&app, dir.path());

    let dry = dry_run_update(&mut app, dir.path());

    assert_eq!(dry["execute_blocked"], PANEL_BUSY, "{dry}");
    assert_eq!(dry["net_classes"], json!(["HS"]), "what an apply would put");
    assert_eq!(table_and_history(&app, dir.path()), before, "nothing moved");
    let rules = &app.document_state.projects[0].data.rules;
    assert!(rules.is_none(), "no rule was written");
    assert_eq!(board_revision(&app, &board), revision, "the board");
    let kept = &app.document_view.panel_ctx.net_classes.draft;
    assert_eq!(*kept, draft, "the typed width stays");
    // The apply is refused with the same reason, under its own line.
    let args = json!({"document": doc(dir.path(), "demo.snxsch"), "apply": true});
    let reason = refusal(call_settled(&mut app, "update_pcb_from_schematic", args));
    assert!(reason.contains(PANEL_BUSY), "{reason}");
}

/// With nothing typed the dry run reports as before: no `execute_blocked`,
/// and the class an apply would put. Passes on 7291ebedd too; it keeps the
/// fix from reporting a panel that only shows the project.
#[test]
fn with_nothing_typed_a_dry_run_reports_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_with_power(dir.path());
    let before = table_and_history(&app, dir.path());

    let dry = dry_run_update(&mut app, dir.path());

    assert_eq!(dry.get("execute_blocked"), None, "{dry}");
    assert_eq!(dry["net_classes"], json!(["HS"]), "{dry}");
    assert_eq!(table_and_history(&app, dir.path()), before, "nothing moved");
}
