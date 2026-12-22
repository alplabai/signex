//! #4175: the person's Update PCB Execute that writes net classes or design
//! rules is one undo group with its board step. One Ctrl+Z or Ctrl+Y on the
//! board (and the Edit menu's or the toolbar's Undo and Redo) moves the
//! board, the net classes and the rules together, or nothing, with a line
//! that says which later edit or typing holds it and where to take it back.
//! An Execute that writes only classes or rules is a step of the board's
//! timeline too; a board-only Execute stays a plain board step. Every test
//! but the last pin fails on 7291ebedd, where the dialog's Execute makes
//! three unrelated steps and the board's Undo reaches only its own.

use std::path::{Path, PathBuf};

use signex_engine::NetClassCommand;
use signex_engine::pcb::BoardCommand;
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::net_class::NetClass;
use signex_types::pcb::Point;
use signex_types::project::ProjectRules;
use signex_types::schematic::SchematicSheet;

use super::UpdatePcbMsg;
use super::rules_only_tests::{BOARD, class_and_rule_sheet};
use super::tests::headless_project_with_sheet;
use crate::app::{Message, Signex, UndoGroupKind};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

/// `sheet` with R1's value changed, so the board's R1 row is ticked too.
fn with_r1_changed(mut sheet: SchematicSheet) -> SchematicSheet {
    let r1 = sheet.symbols.iter_mut().find(|s| s.reference == "R1");
    let r1 = r1.expect("R1 on the sample sheet");
    r1.value = format!("{}0", r1.value);
    sheet
}

/// A board row, a net class and a rule to write.
pub(super) fn ticked_sheet() -> SchematicSheet {
    with_r1_changed(class_and_rule_sheet())
}

pub(super) fn app_with(dir: &Path, sheet: SchematicSheet) -> Signex {
    let board = SnxPcb::parse(BOARD).expect("the corpus board parses").board;
    headless_project_with_sheet(dir, board, sheet)
}

pub(super) fn board_of(dir: &Path) -> PathBuf {
    dir.join("demo.snxpcb")
}

fn send(app: &mut Signex, message: Message) {
    let task = app.update(message);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("settled");
}

/// Open the dialog on the project, wait for its list (with a ticked board
/// row when `ticked`) and press Execute.
pub(super) fn execute(app: &mut Signex, ticked: bool) {
    let project = app.document_state.active_project.expect("a project");
    let open = UpdatePcbMsg::RequestedForProject(project);
    send(app, Message::from(open));
    let state = app.ui_state.update_pcb.as_ref().expect("the dialog");
    assert!(state.is_ready(), "{:?}", state.failure());
    assert_eq!(state.execute_count() > 0, ticked, "the board rows");
    send(app, Message::from(UpdatePcbMsg::ExecuteRequested));
    assert!(app.ui_state.update_pcb.is_none(), "Execute ran and closed");
}

fn board<'a>(app: &'a Signex, dir: &Path) -> &'a signex_types::pcb::PcbBoard {
    let docs = &app.document_state;
    docs.pcb_board(&board_of(dir)).expect("the board")
}

fn r1_value(app: &Signex, dir: &Path) -> String {
    let footprints = &board(app, dir).footprints;
    let r1 = footprints.iter().find(|f| f.reference == "R1");
    r1.expect("R1 on the board").value.clone()
}

fn board_json(app: &Signex, dir: &Path) -> String {
    serde_json::to_string(board(app, dir)).expect("the board serialises")
}

/// `(can_undo, can_redo)` the board offers.
fn offered(app: &Signex, dir: &Path) -> (bool, bool) {
    let docs = &app.document_state;
    docs.board_history_available(&board_of(dir))
}

pub(super) fn board_revision(app: &Signex, dir: &Path) -> u64 {
    let engine = app.document_state.board_engine(&board_of(dir));
    engine.expect("the board").revision()
}

fn has_class(app: &Signex, name: &str) -> bool {
    let table = &app.document_state.projects[0].data.net_classes;
    table.iter().any(|c| c.name == name)
}

pub(super) fn classes(app: &Signex) -> Vec<NetClass> {
    app.document_state.projects[0].data.net_classes.clone()
}

pub(super) fn rules(app: &Signex) -> Option<ProjectRules> {
    app.document_state.projects[0].data.rules.clone()
}

/// The board's Ctrl+Z (`undo`) or Ctrl+Y, and the Messages lines it logged.
fn step_board(app: &mut Signex, dir: &Path, undo: bool) -> (bool, Vec<String>) {
    // A Capture sees only the lines the installed logger hands it; nextest
    // runs each test in a process of its own, so install it here.
    let _ = crate::diagnostics::init_logging();
    let caught = crate::diagnostics::Capture::begin();
    let moved = app.step_board_history(&board_of(dir), undo);
    let lines = caught.finish().into_iter().map(|e| e.message).collect();
    (moved, lines)
}

/// A person's net-class edit in the board's Net Classes panel.
fn add_class_later(app: &mut Signex, dir: &Path) {
    let class = NetClass::named("Later");
    let added = app.edit_board_net_classes(&board_of(dir), NetClassCommand::Add { class });
    added.expect("the panel adds the class");
}

/// Plan test 1: one Ctrl+Z takes the board value, the class and the rule
/// back, and Messages names all three; one Ctrl+Y brings them back. Fails
/// on 7291ebedd: the class and the rule stay after the board's Ctrl+Z.
#[test]
fn one_undo_takes_back_the_dialogs_board_classes_and_rules() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    let (value, rules_before) = (r1_value(&app, tmp.path()), rules(&app));
    execute(&mut app, true);
    let (executed, rules_executed) = (r1_value(&app, tmp.path()), rules(&app));
    assert_ne!(executed, value, "the board row ran");
    assert!(has_class(&app, "HS"), "the class was written");
    assert_ne!(rules_executed, rules_before, "the rule was written");

    let (moved, lines) = step_board(&mut app, tmp.path(), true);
    assert!(moved, "one Ctrl+Z");
    assert_eq!(r1_value(&app, tmp.path()), value, "the board went back");
    assert!(!has_class(&app, "HS"), "the class went back");
    assert_eq!(rules(&app), rules_before, "the rule went back");
    let undone = "Undone: the Update PCB: demo.snxpcb, net classes, design rules";
    assert!(lines.iter().any(|l| l == undone), "{lines:?}");

    let (moved, _) = step_board(&mut app, tmp.path(), false);
    assert!(moved, "one Ctrl+Y");
    assert_eq!(r1_value(&app, tmp.path()), executed);
    assert!(has_class(&app, "HS"));
    assert_eq!(rules(&app), rules_executed);
}

/// Plan test 2: a class edited in the panel after Execute refuses the
/// whole Undo: the board, the classes and the rules stay, and the line
/// names the project file. Fails on 7291ebedd: the board goes back alone.
#[test]
fn a_class_edited_after_execute_refuses_the_whole_undo() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    add_class_later(&mut app, tmp.path());
    let before = (board_revision(&app, tmp.path()), classes(&app), rules(&app));

    let (moved, lines) = step_board(&mut app, tmp.path(), true);

    assert!(!moved, "refused");
    let after = (board_revision(&app, tmp.path()), classes(&app), rules(&app));
    assert_eq!(after, before, "nothing moved");
    assert!(lines.iter().any(|l| l.contains("demo.snxprj")), "{lines:?}");
}

/// Plan test 3: an Execute that writes only a class and a rule is a step of
/// the board's timeline: Ctrl+Z takes it back before the older board edit,
/// and a second Ctrl+Z takes that edit. Fails on 7291ebedd: the first
/// Ctrl+Z takes the board edit and the class stays.
#[test]
fn a_classes_only_execute_undoes_before_the_older_board_edit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    let (unedited, rules_before) = (board_json(&app, tmp.path()), rules(&app));
    let outline = BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 40.0, y: 0.0 },
            Point { x: 40.0, y: 40.0 },
        ],
    };
    let board = board_of(tmp.path());
    app.execute_board_commands(&board, vec![outline], None)
        .expect("the person's board edit");
    let edited = board_json(&app, tmp.path());
    execute(&mut app, false);
    assert!(has_class(&app, "HS"));

    let (moved, _) = step_board(&mut app, tmp.path(), true);
    assert!(moved);
    assert!(!has_class(&app, "HS"), "the class went back first");
    assert_eq!(rules(&app), rules_before, "and the rule");
    assert_eq!(board_json(&app, tmp.path()), edited, "the board edit stays");

    let (moved, _) = step_board(&mut app, tmp.path(), true);
    assert!(moved);
    let after = board_json(&app, tmp.path());
    assert_eq!(after, unedited, "then the board edit");
}

/// Plan test 4: a board with no step of its own offers Undo after an
/// Execute that wrote a class, and Redo after that Undo. Fails on
/// 7291ebedd: the board has nothing to undo.
#[test]
fn board_undo_is_offered_after_a_classes_only_execute() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    assert_eq!(offered(&app, tmp.path()), (false, false));

    execute(&mut app, false);
    assert_eq!(offered(&app, tmp.path()), (true, false));

    assert!(step_board(&mut app, tmp.path(), true).0);
    assert_eq!(offered(&app, tmp.path()), (false, true));
}

/// Plan test 5: after a save of both files, the Undo marks the board and
/// the project unsaved, and the Redo makes both clean again. Fails on
/// 7291ebedd: the Undo leaves the project's classes and rules, so the
/// project stays clean.
#[test]
fn undo_after_save_marks_board_and_project_unsaved() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    let (board, project) = (board_of(tmp.path()), tmp.path().join("demo.snxprj"));
    app.document_state.mark_document_clean(&board);
    app.document_state.mark_document_clean(&project);
    let unsaved = |app: &Signex| {
        let dirty = |path: &Path| app.document_state.is_document_dirty(path);
        (dirty(&board), dirty(&project))
    };
    assert_eq!(unsaved(&app), (false, false), "both saved");

    assert!(step_board(&mut app, tmp.path(), true).0);
    assert_eq!(unsaved(&app), (true, true), "both unsaved after the Undo");

    assert!(step_board(&mut app, tmp.path(), false).0);
    assert_eq!(unsaved(&app), (false, false), "both clean after the Redo");
}

/// Plan test 6 (a pin, Q1): an Execute that writes no class and no rule
/// stays a plain board step with no group. Passes on 7291ebedd as well.
#[test]
fn a_board_only_execute_stays_a_plain_step() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sheet = SnxSchematic::parse(crate::sample_project::SHEET_SOURCE)
        .expect("the sample sheet parses")
        .sheet;
    let mut app = app_with(tmp.path(), with_r1_changed(sheet));
    execute(&mut app, true);

    let docs = &app.document_state;
    let engine = docs.board_engine(&board_of(tmp.path())).expect("the board");
    assert!(engine.can_undo(), "the board step");
    assert_eq!(engine.next_undo_group(), None, "no group");
    let kinds: Vec<UndoGroupKind> = docs.undo_groups.values().map(|r| r.kind).collect();
    assert!(!kinds.contains(&UndoGroupKind::UpdatePcb), "{kinds:?}");
}

/// The refusal says which later edit holds the Update PCB and
/// where to undo it, the class edit first, then a rules edit. Fails on
/// 7291ebedd: there is no group, so the board's Ctrl+Z moves the board.
#[test]
fn the_blocked_line_names_the_later_edit_and_where_to_undo_it() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    add_class_later(&mut app, tmp.path());

    let (moved, lines) = step_board(&mut app, tmp.path(), true);
    assert!(!moved);
    let class_line = "Cannot undo the Update PCB: demo.snxprj has a later net-class edit. \
                      Undo it in the Net Classes panel first.";
    assert_eq!(lines, [class_line]);

    // The person takes the class edit back in the panel, then edits rules.
    assert!(app.step_board_net_classes(&board_of(tmp.path()), false));
    let id = app.document_state.projects[0].id;
    app.replace_rules_of(id, None, true).expect("a rules edit");

    let (moved, lines) = step_board(&mut app, tmp.path(), true);
    assert!(!moved);
    let rules_line = "Cannot undo the Update PCB: demo.snxprj has a later design-rules edit. \
                      Undo it in the Rules tab of demo.snxprj first.";
    assert_eq!(lines, [rules_line]);
}

/// A board renamed after an Execute that wrote only a class and a rule
/// keeps reaching the group from its new path (`rekey_undo_sheets`, the
/// rename's record move). Fails on 7291ebedd: there is no group; fails on
/// 65e61d856: the reach keeps the old path, so the renamed board's Undo
/// skips the group and takes an older board edit.
#[test]
fn a_renamed_board_still_reaches_a_classes_only_execute() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    execute(&mut app, false);
    let (old, new) = (board_of(tmp.path()), tmp.path().join("renamed.snxpcb"));
    assert!(app.document_state.board_reach_group(&old, true).is_some());

    app.document_state.rekey_undo_sheets(&old, &new);

    let docs = &app.document_state;
    assert!(docs.board_reach_group(&new, true).is_some(), "the new path");
    assert!(docs.board_reach_group(&old, true).is_none(), "the old path");
}

fn enabled(app: &Signex, command: &str) -> bool {
    let id = AppCommandId::new(command).expect("a command id");
    crate::app::command::enablement::is_enabled(&id, &app.command_context(None))
}

/// On a board with no steps of its own, the Edit menu's and the
/// toolbar's Undo (both a row running `undo`, enabled by the same context)
/// is on after an Execute that wrote a class and takes it back; Redo then
/// brings it back. Fails on 7291ebedd: Undo is off on that board.
#[test]
fn menu_and_toolbar_undo_reach_a_classes_only_execute() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    execute(&mut app, false);
    let board = board_of(tmp.path());
    assert!(app.activate_tab_for_path(&board), "the board");
    assert!(enabled(&app, "undo"), "Undo is on");

    send(&mut app, Message::Menu(MenuMessage::command("undo")));
    assert!(!has_class(&app, "HS"), "the menu's Undo took it back");
    assert!(enabled(&app, "redo"), "Redo is on");

    send(&mut app, Message::Menu(MenuMessage::command("redo")));
    assert!(has_class(&app, "HS"), "the menu's Redo brought it back");
}

/// A net class typed in the Net Classes panel and not
/// committed refuses the group's Undo (#4180's check), and nothing moves:
/// the board, the classes, the rules and the typed text. Fails on
/// 7291ebedd: the board goes back alone.
#[test]
fn a_typed_net_class_refuses_the_groups_undo() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    execute(&mut app, true);
    let id = app.document_state.projects[0].id;
    let table = classes(&app);
    let hs = table.iter().position(|c| c.name == "HS").expect("HS");
    let panel = &mut app.document_view.panel_ctx.net_classes;
    panel.project = Some(id);
    panel.selected = hs;
    panel.draft = crate::panels::NetClassDraft::from_class(&table[hs]);
    panel.draft.width = "9.9".to_string();
    let draft = panel.draft.clone();
    let before = (board_revision(&app, tmp.path()), classes(&app), rules(&app));

    let (moved, lines) = step_board(&mut app, tmp.path(), true);

    assert!(!moved, "refused");
    let after = (board_revision(&app, tmp.path()), classes(&app), rules(&app));
    assert_eq!(after, before, "nothing moved");
    assert_eq!(app.document_view.panel_ctx.net_classes.draft, draft);
    let line = "Cannot undo the Update PCB: demo.snxprj has a net class typed in the Net \
                Classes panel and not committed. Commit or clear it there first.";
    assert_eq!(lines, [line]);
}

/// The person's own `update_pcb_from_schematic apply=true`,
/// replayed from the Command Log (`Signex::replay_operands`, the person's
/// origin), lands in the same group: one board Ctrl+Z takes the board, the
/// class and the rule back. Fails on 7291ebedd: the run makes no group, so
/// the class and the rule stay.
#[test]
fn a_replayed_apply_is_one_group_too() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    let (value, rules_before) = (r1_value(&app, tmp.path()), rules(&app));
    let id = AppCommandId::new("update_pcb_from_schematic").expect("id");
    let document = super::tests::document(tmp.path());
    let texts = [document, "apply=true".to_string()];
    let task = app
        .replay_operands(&id, serde_json::Map::new(), &texts)
        .expect("the operands parse");
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("settled");
    assert!(has_class(&app, "HS"), "the apply ran");
    assert_ne!(r1_value(&app, tmp.path()), value);
    let board = board_of(tmp.path());
    let grouped = app.document_state.undo_groups.values().any(|record| {
        let reach = record.board_reach.as_ref();
        record.kind == UndoGroupKind::UpdatePcb && reach.is_some_and(|r| r.board == board)
    });
    assert!(grouped, "the person's group");

    assert!(step_board(&mut app, tmp.path(), true).0);
    assert_eq!(r1_value(&app, tmp.path()), value);
    assert!(!has_class(&app, "HS"));
    assert_eq!(rules(&app), rules_before);
}

/// The window's own dispatch of `update_pcb_from_schematic` opens the
/// dialog: given `apply=true` it still writes nothing to the board, the net
/// classes or the rules. Only Replay (above) applies the operand form.
#[test]
fn the_windows_dispatch_with_apply_writes_nothing() {
    use crate::app::command::{CommandArgs, CommandRequest, RequestSurface};
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    let (value, rules_before) = (r1_value(&app, tmp.path()), rules(&app));
    let id = AppCommandId::new("update_pcb_from_schematic").expect("id");
    let document = super::tests::document(tmp.path());
    let args = CommandArgs::parse_operands(&id, &[&document, "apply=true"]).expect("operands");
    let surface = RequestSurface::Gui { window: None };
    let subject = app.window_subject();
    let (_, task) = app.run_command_request(surface, subject, CommandRequest::new(id, args));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("settled");
    assert_eq!(r1_value(&app, tmp.path()), value, "the board is untouched");
    assert!(!has_class(&app, "HS"), "no net class is written");
    assert_eq!(rules(&app), rules_before, "the rules are untouched");
}

/// A person's new board edit: the outline set to a triangle.
fn edit_outline(app: &mut Signex, dir: &Path) {
    let outline = BoardCommand::SetBoardOutline {
        outline: vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 30.0, y: 0.0 },
            Point { x: 30.0, y: 30.0 },
        ],
    };
    app.execute_board_commands(&board_of(dir), vec![outline], None)
        .expect("the person's board edit");
}

/// An Execute (`ticked`: with a board row), the board's Ctrl+Z on it, then
/// a new board edit. Returns the rules the Execute wrote and the board as
/// the edit left it.
fn undone_then_board_edited(
    app: &mut Signex,
    dir: &Path,
    ticked: bool,
) -> (Option<ProjectRules>, String) {
    execute(app, ticked);
    let rules_executed = rules(app);
    assert!(app.activate_tab_for_path(&board_of(dir)), "the board");
    assert!(step_board(app, dir, true).0, "the board's Ctrl+Z");
    assert!(!has_class(app, "HS"), "the class went back");
    assert!(offered(app, dir).1, "Redo reaches the group");
    edit_outline(app, dir);
    (rules_executed, board_json(app, dir))
}

/// After a classes-only Execute and its Undo, a new board edit
/// ends the board's reach to the group: Redo is off (the keys' check, the
/// Edit menu's and the toolbar's), and Ctrl+Y brings no class and no rule
/// back. Once the edit is undone, Ctrl+Y redoes the edit, not the group.
/// Fails on 6ecffc33e: Redo stays on, and Ctrl+Y brings the class and the
/// rule back after the edit.
#[test]
fn a_new_board_edit_ends_the_boards_redo_of_a_classes_only_execute() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    let rules_before = rules(&app);
    let (_, edited) = undone_then_board_edited(&mut app, tmp.path(), false);
    assert_eq!(offered(&app, tmp.path()), (true, false), "Redo is off");
    assert!(!enabled(&app, "redo"), "the menu's and toolbar's too");

    let (moved, _) = step_board(&mut app, tmp.path(), false);
    assert!(!moved, "Ctrl+Y has nothing to redo");
    assert!(!has_class(&app, "HS"), "the class stays back");
    assert_eq!(rules(&app), rules_before, "the rule stays back");
    assert_eq!(board_json(&app, tmp.path()), edited, "the edit stays");

    assert!(step_board(&mut app, tmp.path(), true).0, "Ctrl+Z: the edit");
    assert_eq!(offered(&app, tmp.path()), (false, true));
    assert!(step_board(&mut app, tmp.path(), false).0, "Ctrl+Y");
    assert_eq!(board_json(&app, tmp.path()), edited, "the edit came back");
    assert!(!has_class(&app, "HS"), "the group did not");
    assert_eq!(rules(&app), rules_before);
    assert_eq!(offered(&app, tmp.path()), (true, false), "still off");
}

/// The group the board no longer reaches stays in the net-class
/// and rules histories: the Net Classes panel's Redo brings the class and
/// the rule back, and the board edit stays. Passes on 6ecffc33e too: a pin
/// that ending the board's reach leaves those histories alone.
#[test]
fn the_net_classes_panel_still_redoes_the_group_after_a_board_edit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    let (rules_executed, edited) = undone_then_board_edited(&mut app, tmp.path(), false);

    assert!(app.step_board_net_classes(&board_of(tmp.path()), true));
    assert!(has_class(&app, "HS"), "the panel's Redo brought the class");
    assert_eq!(rules(&app), rules_executed, "and the rule");
    assert_eq!(board_json(&app, tmp.path()), edited, "the edit stays");
}

/// The same from the Rules tab: its Redo brings the rule and
/// the class back. Passes on 6ecffc33e too (a pin, as above).
#[test]
fn the_rules_tab_still_redoes_the_group_after_a_board_edit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), class_and_rule_sheet());
    let (rules_executed, edited) = undone_then_board_edited(&mut app, tmp.path(), false);

    let id = app.document_state.projects[0].id;
    assert!(app.step_rules_of(id, false), "the Rules tab's Redo");
    assert_eq!(rules(&app), rules_executed, "the rule came back");
    assert!(has_class(&app, "HS"), "and the class");
    assert_eq!(board_json(&app, tmp.path()), edited, "the edit stays");
}

/// A group with a real board step follows the group rule. The
/// new edit dropped its board step, so the board's Redo is off and Ctrl+Y
/// moves nothing, and the Net Classes panel's Redo refuses, naming the
/// board. Fails on 6ecffc33e: the board's Redo stays on through the
/// group's class step.
#[test]
fn a_group_with_a_board_step_is_not_redone_after_a_board_edit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut app = app_with(tmp.path(), ticked_sheet());
    let value = r1_value(&app, tmp.path());
    let (_, edited) = undone_then_board_edited(&mut app, tmp.path(), true);
    assert_eq!(r1_value(&app, tmp.path()), value, "the board row went back");
    assert_eq!(offered(&app, tmp.path()), (true, false), "Redo is off");

    assert!(!step_board(&mut app, tmp.path(), false).0, "Ctrl+Y");
    assert!(!has_class(&app, "HS"));

    let caught = crate::diagnostics::Capture::begin();
    let redone = app.step_board_net_classes(&board_of(tmp.path()), true);
    let lines: Vec<String> = caught.finish().into_iter().map(|e| e.message).collect();
    assert!(!redone, "the panel's Redo is refused");
    let line = "Cannot redo the Update PCB: demo.snxpcb has a later step. \
                Undo the newer edit there first.";
    assert_eq!(lines, [line]);
    assert!(!has_class(&app, "HS"), "nothing moved");
    assert_eq!(board_json(&app, tmp.path()), edited);
}
