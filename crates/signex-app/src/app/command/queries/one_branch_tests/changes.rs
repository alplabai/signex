//! A change between the board and the schematic is made from one state of the
//! project (#4445): Update PCB, Compare Board with Schematic and Back
//! Annotate. A command waits as an export does and checks again before its
//! first change; an Apply of chosen differences is refused instead. When one
//! state cannot be reached nothing is changed, on the
//! board or on a sheet, and the refusal names the document.

use std::path::Path;
use std::time::Duration;

use iced::Task;
use signex_types::format::SnxPcb;
use signex_types::pcb::{Footprint, SymbolLink};
use signex_types::project::SetupProfile;
use signex_types::schematic::{InstancePath, SchematicSheet};
use uuid::Uuid;

use super::{
    AFTER, BEFORE, BOARD, CLOSED, OPEN, PROJECT, Parts, Scene, answered, brought_by, closed_sheet,
    open_sheet, parts_in, refused, write_sheet,
};
use crate::app::Message;
use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::keymap::permission::AgentPermissionMode;

mod allowed;
mod dialogs;

const UPDATE: &str = "update_pcb_from_schematic";
const APPLY: &str = "apply_board_schematic_differences";
const BACK: &str = "back_annotate_schematics";
const COMMANDS: [&str; 3] = [UPDATE, APPLY, BACK];
/// The two that take no choice from an earlier answer, so they may start
/// again on a new state. `APPLY` names differences its caller chose.
const RESTARTED: [&str; 2] = [UPDATE, BACK];

/// The designators of the footprints of the two parts before any change.
const ON_BOARD: Parts = ["J1", "U1"];
/// The parts of the design when only the closed sheet is of the other branch.
const CLOSED_AFTER: Parts = [BEFORE[0], AFTER[1]];

/// The symbol of the open sheet and the one of the closed sheet, the same on
/// both branches, so the footprints stay linked to them.
const SYMBOLS: [Uuid; 2] = [Uuid::from_u128(0x4445_0001), Uuid::from_u128(0x4445_0002)];

fn with_symbol(mut sheet: SchematicSheet, symbol: Uuid) -> SchematicSheet {
    sheet.symbols[0].uuid = symbol;
    sheet
}

fn open_page(parts: Parts) -> SchematicSheet {
    with_symbol(open_sheet(parts), SYMBOLS[0])
}

fn closed_page(parts: Parts) -> SchematicSheet {
    with_symbol(closed_sheet(parts), SYMBOLS[1])
}

fn write_pages(folder: &Path, parts: Parts) {
    write_sheet(folder, OPEN, open_page(parts));
    write_sheet(folder, CLOSED, closed_page(parts));
}

fn footprint(index: usize) -> Footprint {
    let mut footprint: Footprint = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x4445_f001 + index as u128),
        "reference": ON_BOARD[index],
        "value": ON_BOARD[index],
        "position": {"x": 10.0 + 10.0 * index as f64, "y": 10.0},
        "layer": "TopCopper"
    }))
    .expect("a footprint");
    footprint.schematic_link = Some(SymbolLink::new(InstancePath::root(), [SYMBOLS[index]]));
    footprint
}

/// The project with a sheet in view and its board open, whose footprints are
/// linked to the parts of both sheets and named otherwise.
fn synced_scene() -> Scene {
    synced_scene_of(vec![footprint(0), footprint(1)])
}

/// [`synced_scene`] with these footprints on its board.
fn synced_scene_of(footprints: Vec<Footprint>) -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_pages(dir.path(), BEFORE);
    let mut scene = Scene::of(dir, &[OPEN, CLOSED], open_page(BEFORE));
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.footprints = footprints;
    let path = scene.folder.join(BOARD);
    let text = SnxPcb::new(board.clone()).write_string().expect("encode");
    std::fs::write(&path, text).expect("write the board");
    let docs = &mut scene.app.document_state;
    docs.projects[0].data.pcb_file = Some(BOARD.to_string());
    docs.active_project = Some(docs.projects[0].id);
    (scene.app).open_pcb_tab_behind(path, BOARD.to_string(), board);
    let docs = &mut scene.app.document_state;
    docs.active_tab = 0;
    docs.active_path = Some(scene.folder.join(OPEN));
    scene
}

/// The switch landed, and both sheets are of the other branch on disk. The
/// task holds the reload of the open one.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_pages(&scene.folder, AFTER);
    scene.land_switch(&[OPEN, CLOSED])
}

/// The checkout changed the closed sheet only: no reload runs.
fn land_closed_switch(scene: &mut Scene) -> Task<Message> {
    write_sheet(&scene.folder, CLOSED, closed_page(AFTER));
    scene.land_switch(&[CLOSED])
}

/// The reload of the open sheet cannot read it.
fn leave_open_sheet_behind(scene: &mut Scene, reloads: Task<Message>) {
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names
}

fn on_board(scene: &Scene) -> Vec<String> {
    let board = scene.folder.join(BOARD);
    let engine = scene.app.document_state.board_engine(&board);
    let footprints = &engine.expect("the board is open").board().footprints;
    sorted(footprints.iter().map(|f| f.reference.clone()).collect())
}

/// The parts of the sheets in memory. A sheet a change writes is loaded.
fn on_sheets(scene: &Scene) -> Vec<String> {
    let engines = scene.app.document_state.engines.values();
    sorted(
        engines
            .flat_map(|engine| &engine.document().symbols)
            .map(|symbol| symbol.reference.clone())
            .collect(),
    )
}

/// Neither the board nor a sheet took a change.
fn assert_untouched(scene: &Scene, name: &str) {
    assert_eq!(on_board(scene), ON_BOARD, "`{name}` changed the board");
    let sheets = on_sheets(scene);
    let is_annotated = ON_BOARD.iter().any(|part| sheets.iter().any(|s| s == part));
    assert!(!is_annotated, "`{name}` changed a sheet: {sheets:?}");
}

type Call = (AppCommandId, CommandArgs);

/// `id` for the board of the scene. The differences to apply are asked for
/// now; their ids are the same on both branches.
fn call(scene: &mut Scene, id: &str) -> Call {
    let command = AppCommandId::new(id).expect("a catalog id");
    let mut operands = vec![format!("document={}", scene.folder.join(BOARD).display())];
    if id == UPDATE {
        operands.push("apply=true".to_string());
    }
    if id == APPLY {
        let report = scene.answer("check_board_against_schematic", BOARD);
        let rows = report["differences"].as_array().expect("differences");
        let ids: Vec<&str> = (rows.iter())
            .filter(|row| row["kind"] == "value_change")
            .filter_map(|row| row["id"].as_str())
            .collect();
        assert!(!ids.is_empty(), "{report}");
        operands.push(format!("to_board={}", ids.join(",")));
    }
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    (command, args)
}

fn send(scene: &mut Scene, (command, args): &Call) -> (CommandOutcome, Task<Message>) {
    scene.app.run_operands(command, args)
}

/// All `id` reads before it changes anything, brought but not reported.
fn read_so_far(scene: &mut Scene, id: &str, work: Task<Message>) -> Vec<Message> {
    if id != APPLY {
        return brought_by(work);
    }
    // The comparison reads the project first and works out its rows then.
    let next = scene.step(work);
    brought_by(next)
}

/// `id` went through and took the design of `parts`, both of them.
fn assert_took(scene: &Scene, id: &str, outcome: CommandOutcome, parts: Parts) {
    let answer = answered(id, outcome);
    if id == BACK {
        assert_eq!(parts_in(&answer), parts, "{answer}");
        assert_eq!(on_sheets(scene), ON_BOARD, "{answer}");
        return;
    }
    assert_eq!(on_board(scene), parts, "`{id}`: {answer}");
}

fn assert_refused(scene: &Scene, id: &str, outcome: CommandOutcome, words: &[&str]) {
    let text = refused(id, outcome);
    for word in words {
        assert!(text.contains(word), "`{id}` does not say {word:?}: {text}");
    }
    assert_untouched(scene, id);
    assert!(scene.app.agent.readings.is_empty(), "{id}");
    assert!(scene.app.agent.update_pcb_run.is_none(), "{id}");
}

#[test]
fn a_change_waits_for_the_reload_and_takes_the_new_branch() {
    for id in RESTARTED {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let reloads = switch(&mut scene);

        let asked = send(&mut scene, &call);
        assert!(scene.is_waiting(), "`{id}` did not wait: {:?}", asked.0);
        assert_untouched(&scene, id);
        let outcome = scene.outcome(asked, reloads);

        assert_took(&scene, id, outcome, AFTER);
        assert!(scene.app.agent.readings.is_empty(), "{id}");
    }
}

#[test]
fn a_sheet_left_behind_refuses_every_change_by_its_name() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let reloads = switch(&mut scene);
        leave_open_sheet_behind(&mut scene, reloads);

        let asked = send(&mut scene, &call);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "before the branch switch", OPEN];
        assert_refused(&scene, id, outcome, &words);
    }
}

#[test]
fn every_change_with_no_time_left_is_refused_by_the_name_of_the_document() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        scene.app.agent.read_wait = Duration::ZERO;
        let _reloads = switch(&mut scene);

        let asked = send(&mut scene, &call);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "is still being read again", OPEN];
        assert_refused(&scene, id, outcome, &words);
    }
}

/// With no time to wait, a change that waited would be refused.
#[test]
fn with_no_switch_no_change_waits() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        scene.app.agent.read_wait = Duration::ZERO;
        let call = call(&mut scene, id);

        let asked = send(&mut scene, &call);
        assert!(!scene.is_waiting(), "{id}");
        let outcome = scene.outcome(asked, Task::none());

        assert_took(&scene, id, outcome, BEFORE);
        assert!(scene.app.agent.readings.is_empty(), "{id}");
    }
}

/// The switch lands after the command read its project and before its first
/// change: what it read is dropped and it reads again.
#[test]
fn a_change_whose_project_changed_before_it_is_made_reads_again() {
    for id in RESTARTED {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let (asked, work) = send(&mut scene, &call);
        let read = read_so_far(&mut scene, id, work);
        let reloads = switch(&mut scene);

        let left = scene.report(read);

        assert!(scene.is_waiting(), "`{id}` went on with what it had read");
        assert_untouched(&scene, id);
        let outcome = scene.outcome((asked, left), reloads);
        assert_took(&scene, id, outcome, AFTER);
    }
}

#[test]
fn a_change_whose_project_changed_with_no_time_left_is_not_made() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        scene.app.agent.read_wait = Duration::ZERO;
        let (asked, work) = send(&mut scene, &call);
        let read = read_so_far(&mut scene, id, work);
        let _reloads = switch(&mut scene);

        let left = scene.report(read);
        let outcome = scene.outcome((asked, left), Task::none());

        assert_refused(&scene, id, outcome, &["Nothing was changed", OPEN]);
    }
}

/// The ids keep their names on the other branch and stand for other values
/// there, which the caller has not seen.
#[test]
fn an_apply_sent_before_the_reload_is_refused_until_its_caller_checks_again() {
    let mut scene = synced_scene();
    let chosen = call(&mut scene, APPLY);
    let reloads = switch(&mut scene);

    let asked = send(&mut scene, &chosen);
    assert!(!scene.is_waiting(), "it waits: {:?}", asked.0);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was changed", "check again", OPEN];
    assert_refused(&scene, APPLY, outcome, &words);
    scene.settle(reloads);
    assert_untouched(&scene, APPLY);
    let chosen = call(&mut scene, APPLY);
    let asked = send(&mut scene, &chosen);
    let outcome = scene.outcome(asked, Task::none());
    assert_took(&scene, APPLY, outcome, AFTER);
}

/// The switch lands after the Apply read its project: with the reload still
/// to come, and with nothing left to read again.
#[test]
fn an_apply_whose_project_changed_before_it_is_made_is_refused() {
    for (has_reload, document) in [(true, OPEN), (false, PROJECT)] {
        let mut scene = synced_scene();
        let chosen = call(&mut scene, APPLY);
        let (asked, work) = send(&mut scene, &chosen);
        let read = read_so_far(&mut scene, APPLY, work);
        let reloads = if has_reload {
            switch(&mut scene)
        } else {
            scene.begin_switch();
            land_closed_switch(&mut scene)
        };

        let left = scene.report(read);

        assert!(!scene.is_waiting(), "it waits to start again");
        let outcome = scene.outcome((asked, left), reloads);
        let words = ["Nothing was changed", "check again", document];
        assert_refused(&scene, APPLY, outcome, &words);
    }
}

#[test]
fn an_apply_beside_a_sheet_left_behind_says_to_check_again() {
    let mut scene = synced_scene();
    let chosen = call(&mut scene, APPLY);
    let reloads = switch(&mut scene);
    leave_open_sheet_behind(&mut scene, reloads);

    let asked = send(&mut scene, &chosen);
    let outcome = scene.outcome(asked, Task::none());

    assert_refused(&scene, APPLY, outcome, &["check again", OPEN]);
}

/// The checkout holds what these two read, and they read again after it.
#[test]
fn a_change_whose_read_lands_during_a_checkout_reads_again() {
    for id in RESTARTED {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let (asked, work) = send(&mut scene, &call);
        scene.begin_switch();

        let left = scene.step(work);

        assert_untouched(&scene, id);
        let landed = land_closed_switch(&mut scene);
        let outcome = scene.outcome((asked, left), landed);
        assert_took(&scene, id, outcome, CLOSED_AFTER);
    }
}

/// A step of an Apply that lands during a checkout is refused and never
/// applied after it (docs/DECISIONS.md, 2026-11-27). Its caller is told to
/// choose anew, for each step it can be.
#[test]
fn an_apply_whose_step_lands_during_a_checkout_is_refused_and_its_caller_told() {
    for has_read in [false, true] {
        let mut scene = synced_scene();
        let call = call(&mut scene, APPLY);
        let (asked, work) = send(&mut scene, &call);
        let CommandOutcome::Deferred { mut ticket } = asked else {
            panic!("the read has not run: {asked:?}");
        };
        let step = if has_read {
            read_so_far(&mut scene, APPLY, work)
        } else {
            brought_by(work)
        };
        scene.begin_switch();

        let left = scene.report(step);

        let told = scene.finished(&mut ticket).expect("the caller is told");
        let words = [
            "Nothing was changed",
            "a branch switch was running",
            "check again",
            "choose from the new answer",
            BOARD,
        ];
        assert_refused(&scene, APPLY, told, &words);
        let landed = land_closed_switch(&mut scene);
        scene.settle(landed);
        scene.settle(left);
        assert_untouched(&scene, APPLY);
        assert!(scene.finished(&mut ticket).is_none(), "one outcome");
    }
}

/// With no `document` the command stands for the active project, and stays
/// with it while it waits.
#[test]
fn an_update_that_waits_stays_with_its_project_when_another_becomes_active() {
    let mut scene = synced_scene();
    let command = AppCommandId::new(UPDATE).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &["apply=true"]).expect("operands parse");
    let reloads = switch(&mut scene);
    let asked = send(&mut scene, &(command, args));
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let docs = &mut scene.app.document_state;
    let other = docs.mint_project_id();
    let mut project = docs.projects[0].clone();
    project.id = other;
    project.path = scene.folder.join("other").join("Other.snxprj");
    project.data.pcb_file = None;
    docs.projects.push(project);
    docs.active_project = Some(other);

    let outcome = scene.outcome(asked, reloads);

    assert_took(&scene, UPDATE, outcome, AFTER);
}

/// The command sent by an agent that may edit the project.
fn send_for_an_agent(scene: &mut Scene, call: &Call) -> (CommandOutcome, Task<Message>) {
    let project = scene.folder.join(PROJECT);
    let modes = &mut scene.app.agent.permission.project_modes;
    modes.insert(project, AgentPermissionMode::AutoEdit);
    let origin = Origin::agent(Some(4445));
    (scene.app).with_origin(origin, |app| app.run_operands(&call.0, &call.1))
}

#[test]
fn an_agents_change_goes_through_while_it_may_make_it() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);

        let asked = send_for_an_agent(&mut scene, &call);
        let outcome = scene.outcome(asked, Task::none());

        assert_took(&scene, id, outcome, BEFORE);
    }
}

#[test]
fn a_change_that_waited_is_turned_away_when_its_agent_may_no_longer_make_it() {
    for id in RESTARTED {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let reloads = switch(&mut scene);
        let asked = send_for_an_agent(&mut scene, &call);
        assert!(scene.is_waiting(), "`{id}` did not wait");
        scene.app.document_state.admission.forget_membership();

        let outcome = scene.outcome(asked, reloads);

        assert_refused(&scene, id, outcome, &["no-ceiling"]);
    }
}

#[test]
fn a_change_is_turned_away_before_it_is_made_when_its_agent_may_no_longer_make_it() {
    for id in COMMANDS {
        let mut scene = synced_scene();
        let call = call(&mut scene, id);
        let (asked, work) = send_for_an_agent(&mut scene, &call);
        let read = read_so_far(&mut scene, id, work);
        scene.app.document_state.admission.forget_membership();

        let left = scene.report(read);
        let outcome = scene.outcome((asked, left), Task::none());

        assert_refused(&scene, id, outcome, &["no-ceiling"]);
    }
}
