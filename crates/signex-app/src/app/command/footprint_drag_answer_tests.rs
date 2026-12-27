//! docs/DECISIONS.md, 2026-12-20: `set_footprint_position` lists the
//! tracks and copper arcs it dragged, by id and net, and warns in Messages
//! when dragged copper now touches copper of another net; a move that drags
//! nothing answers as before, and the list form lists the drags of every
//! footprint. A move that drags copper answers once its check lands off the
//! UI thread, and warns of nothing when the board changed meanwhile (#4114).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::{Value, json};
use signex_drc::{CheckScope, FullCheck};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

const R1: Uuid = Uuid::from_u128(7);
const C3: Uuid = Uuid::from_u128(9);
const TRACK: Uuid = Uuid::from_u128(900);

fn track(id: Uuid, a: (f64, f64), b: (f64, f64), net: u32) -> Value {
    json!({
        "uuid": id, "start": {"x": a.0, "y": a.1}, "end": {"x": b.0, "y": b.1},
        "width": 0.25, "layer": "TopCopper", "net": net
    })
}

/// R1 at (10, 10) with its net A pad 1 at (11, 10) and net A's track from
/// (20, 10) onto it, C3 with no track at (10, 20), and net B's track from
/// (15, 0) to (15, 9), clear of net A's; open in its tab.
fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    app_with(dir, Vec::new(), Vec::new())
}

/// [`app_with_board`] with the tracks `more` and the copper arcs `arcs`.
fn app_with(dir: &Path, more: Vec<Value>, arcs: Vec<Value>) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let part = |id: Uuid, name: &str, x: f64, y: f64| {
        json!({
            "uuid": id, "reference": name, "position": {"x": x, "y": y},
            "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(id.as_u128() * 16), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
            }]
        })
    };
    let mut segments = vec![
        track(TRACK, (20.0, 10.0), (11.0, 10.0), 1),
        track(Uuid::from_u128(901), (15.0, 0.0), (15.0, 9.0), 2),
    ];
    segments.extend(more);
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"}],
        "footprints": [part(R1, "R1", 10.0, 10.0), part(C3, "C3", 10.0, 20.0)],
        "segments": segments,
        "free": {"arcs": arcs}
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

/// `set_footprint_position` with `operands` after `document`: the answer
/// and the Messages lines it logged.
fn moved(app: &mut Signex, path: &Path, operands: &[String]) -> (Value, Vec<String>) {
    let _ = crate::diagnostics::init_logging();
    let command = AppCommandId::new("set_footprint_position").unwrap();
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend(operands.iter().map(String::as_str));
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let caught = crate::diagnostics::Capture::begin();
    let outcome = app.run_headless_command_in_test(&command, args).0;
    let lines: Vec<String> = caught
        .finish()
        .into_iter()
        .map(|line| line.message)
        .collect();
    match outcome {
        CommandOutcome::Answered(answer) => (answer, lines),
        other => panic!("not answered: {other:?}"),
    }
}

/// `name=x,y` for the board point (`x`, `y`), in the operand's frame.
fn point(app: &Signex, path: &Path, name: &str, x: f64, y: f64) -> String {
    let origin = app.document_state.pcb_board(path).unwrap().options.origin;
    let shown = origin.to_user(Point::new(x, y));
    format!("{name}={},{}", shown.x, shown.y)
}

fn dragged_ids(answer: &Value) -> Vec<String> {
    let listed = answer["dragged"].as_array().expect("dragged is listed");
    (listed.iter())
        .map(|track| track["id"].as_str().expect("an id").to_string())
        .collect()
}

fn touches(lines: &[String]) -> Vec<&String> {
    (lines.iter())
        .filter(|line| line.contains("now touches another net's copper"))
        .collect()
}

#[test]
fn a_move_that_drags_a_track_lists_it_with_its_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let operands = [format!("id={R1}"), point(&app, &path, "at", 10.0, 11.0)];
    let (answer, lines) = moved(&mut app, &path, &operands);

    assert_eq!(answer["changed"], true);
    assert!(
        dragged_ids(&answer).contains(&TRACK.to_string()),
        "{answer}"
    );
    for track in answer["dragged"].as_array().unwrap() {
        assert_eq!(track["net"], "A", "{track}");
    }
    assert!(
        touches(&lines).is_empty(),
        "no other net is touched: {lines:?}"
    );
}

#[test]
fn a_drag_across_another_nets_track_is_warned_of() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    // R1's pad goes to (11, 4): the dragged track's way down to it crosses
    // net B's track at x = 15.
    let operands = [format!("id={R1}"), point(&app, &path, "at", 10.0, 4.0)];
    let (answer, lines) = moved(&mut app, &path, &operands);

    let dragged = dragged_ids(&answer);
    assert!(dragged.contains(&TRACK.to_string()), "{answer}");
    let warned = touches(&lines);
    assert!(!warned.is_empty(), "a WARN line: {lines:?}");
    for line in warned {
        assert!(
            dragged.iter().any(|id| line.contains(id.as_str())),
            "{line}"
        );
    }
}

#[test]
fn a_move_that_drags_nothing_answers_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let operands = [format!("id={C3}"), point(&app, &path, "at", 12.0, 22.0)];
    let (answer, lines) = moved(&mut app, &path, &operands);

    assert_eq!(answer["changed"], true);
    let mut keys: Vec<&str> = answer
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    let before = [
        "changed",
        "designator",
        "document",
        "id",
        "position",
        "rotation",
        "side",
    ];
    assert_eq!(keys, before, "{answer}");
    assert!(touches(&lines).is_empty(), "{lines:?}");
}

#[test]
fn the_list_form_lists_the_tracks_every_footprint_dragged() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let (a, b) = (
        origin.to_user(Point::new(10.0, 11.0)),
        origin.to_user(Point::new(12.0, 22.0)),
    );
    let operands = [
        format!("ids={R1},{C3}"),
        format!("points={},{};{},{}", a.x, a.y, b.x, b.y),
    ];
    let (answer, _) = moved(&mut app, &path, &operands);

    assert_eq!(answer["footprints"].as_array().map(Vec::len), Some(2));
    assert!(
        dragged_ids(&answer).contains(&TRACK.to_string()),
        "{answer}"
    );
}

/// Net A's copper arc from R1's pad (11, 10) through (16, 15) to C3's pad
/// (11, 20). R1 and C3 moved 2 mm right together shift it whole, its
/// middle onto net B's track at y = 15: it is listed and warned of.
#[test]
fn a_dragged_copper_arc_is_listed_and_warned_of() {
    let arc = Uuid::from_u128(950);
    let arcs = vec![json!({
        "uuid": arc, "start": {"x": 11.0, "y": 10.0}, "mid": {"x": 16.0, "y": 15.0},
        "end": {"x": 11.0, "y": 20.0}, "width": 0.25, "layer": "TopCopper", "net": 1
    })];
    let net_b = vec![track(Uuid::from_u128(902), (17.0, 15.0), (19.0, 15.0), 2)];
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), net_b, arcs);
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let (a, b) = (
        origin.to_user(Point::new(12.0, 10.0)),
        origin.to_user(Point::new(12.0, 20.0)),
    );
    let operands = [
        format!("ids={R1},{C3}"),
        format!("points={},{};{},{}", a.x, a.y, b.x, b.y),
    ];
    let (answer, lines) = moved(&mut app, &path, &operands);

    assert!(dragged_ids(&answer).contains(&arc.to_string()), "{answer}");
    let listed = answer["dragged"].as_array().unwrap();
    let entry = listed.iter().find(|d| d["id"] == arc.to_string().as_str());
    assert_eq!(entry.map(|d| &d["net"]), Some(&json!("A")), "{answer}");
    let warned = touches(&lines);
    assert!(
        warned.iter().any(|line| line.contains(&arc.to_string())),
        "a WARN line for the arc: {lines:?}"
    );
}

/// The Messages lines `caught` gathered.
fn said(caught: crate::diagnostics::Capture) -> Vec<String> {
    (caught.finish().into_iter())
        .map(|line| line.message)
        .collect()
}

/// R1 moved to (10, 4) through the operand path and stopped before its
/// task runs: its dragged track then crosses net B's. The ticket the
/// answer waits on, the task that runs the check, and the lines the move
/// logged.
fn move_dispatched(app: &mut Signex, path: &Path) -> (u64, Task<Message>, Vec<String>) {
    let _ = crate::diagnostics::init_logging();
    let command = AppCommandId::new("set_footprint_position").unwrap();
    let operands = [
        format!("document={}", path.display()),
        format!("id={R1}"),
        point(app, path, "at", 10.0, 4.0),
    ];
    let texts: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    let caught = crate::diagnostics::Capture::begin();
    let agent = crate::app::agent::Origin::agent(Some(4242));
    let ran = app.with_origin(agent, |app| app.run_operands(&command, &args));
    let lines = said(caught);
    match ran {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task, lines),
        (other, _) => panic!("the move waits for its check: {other:?}"),
    }
}

/// The answer waiting on `ticket` once `task` ran, and the lines its
/// landing logged.
fn landed(app: &mut Signex, ticket: u64, task: Task<Message>) -> (Value, Vec<String>) {
    let caught = crate::diagnostics::Capture::begin();
    let outcome = app.settle_deferred(ticket, task).0;
    let lines = said(caught);
    match outcome {
        CommandOutcome::Answered(answer) => (answer, lines),
        other => panic!("not answered: {other:?}"),
    }
}

/// #4114: the dragged copper's new short is warned of once the move's
/// check lands, not while the move runs.
#[test]
fn a_dragged_short_is_warned_of_once_the_check_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let (ticket, task, ran) = move_dispatched(&mut app, &path);
    assert!(touches(&ran).is_empty(), "no WARN line yet: {ran:?}");

    let (answer, lines) = landed(&mut app, ticket, task);
    assert!(
        dragged_ids(&answer).contains(&TRACK.to_string()),
        "{answer}"
    );
    assert!(!touches(&lines).is_empty(), "a WARN line: {lines:?}");
}

/// #4114 (docs/DECISIONS.md, 2026-12-20): a move undone before its check
/// lands warns of nothing and answers `"drc": null` with the reason; its
/// `dragged` still says what the move took along.
#[test]
fn a_move_undone_before_its_check_lands_warns_of_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let (ticket, task, _) = move_dispatched(&mut app, &path);
    let undone = app
        .document_state
        .undo_board(&path)
        .expect("the board undoes");
    assert!(undone, "the move is taken back");

    let (answer, lines) = landed(&mut app, ticket, task);
    assert_eq!(answer.get("drc"), Some(&Value::Null), "{answer}");
    assert_eq!(
        answer["drc_reason"], "the board changed before the check finished",
        "{answer}"
    );
    assert!(
        dragged_ids(&answer).contains(&TRACK.to_string()),
        "{answer}"
    );
    assert!(touches(&lines).is_empty(), "no WARN line: {lines:?}");
}

/// R1 moved to (`x`, `y`), through to its answer.
fn move_r1(app: &mut Signex, path: &Path, x: f64, y: f64) -> (Value, Vec<String>) {
    let operands = [format!("id={R1}"), point(app, path, "at", x, y)];
    moved(app, path, &operands)
}

/// #4139: the board a move leaves is the next move's board before, so its
/// check is the kept one.
#[test]
fn the_next_move_reuses_the_check_of_the_board_the_last_one_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());

    move_r1(&mut app, &path, 10.0, 11.0);
    let first = app.document_state.edit_checks.of(&path);
    assert_eq!(first.len(), 2, "the boards after and before");
    move_r1(&mut app, &path, 10.0, 4.0);
    let second = app.document_state.edit_checks.of(&path);

    assert_eq!(second.len(), 2, "never more than two");
    assert!(Arc::ptr_eq(&second[1], &first[0]), "no second check of it");
    let scopes = [&first[1], &first[0], &second[0]].map(|check| check.scope());
    let full = CheckScope::Full(FullCheck::NoEarlier);
    let expected = [full, CheckScope::Local, CheckScope::Local];
    assert_eq!(scopes, expected, "only the first check ran in full");
}

/// #4139: moves whose checks start from kept ones, and take the fills and
/// ratsnest the headless view made, answer what moves whose checks make
/// everything answer. The last one drags net A's track across net B's.
#[test]
fn moves_that_reuse_checks_say_what_new_checks_say() {
    let (dir, new_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut app, path) = app_with_board(dir.path());
    let (mut new, new_path) = app_with_board(new_dir.path());
    app.interaction_state.pcb_ratsnest.run_inline();
    let mut warnings = Vec::new();
    for (x, y) in [(10.0, 11.0), (10.0, 4.0), (18.0, 4.0)] {
        let (answer, lines) = move_r1(&mut app, &path, x, y);
        new.document_state.forget_edit_checks(&new_path);
        let (new_answer, new_lines) = move_r1(&mut new, &new_path, x, y);
        let kept = app.document_state.edit_checks.of(&path);
        let new_kept = new.document_state.edit_checks.of(&new_path);
        assert!(kept[0].from_view, "the view's fills were not made again");
        assert!(!new_kept[0].from_view, "the view had made none yet");
        let said = nets_and_warnings(&answer, &lines);
        assert_eq!(said, nets_and_warnings(&new_answer, &new_lines), "{x},{y}");
        warnings = said.1;
    }
    assert!(!warnings.is_empty(), "the last move is warned of");
}

/// The nets a move dragged and its WARN lines, each dragged track by its
/// place in the answer: a bent track's id is new in every app.
fn nets_and_warnings(answer: &Value, lines: &[String]) -> (Vec<Value>, Vec<String>) {
    let dragged = answer["dragged"].as_array().expect("dragged tracks");
    let nets = dragged.iter().map(|track| track["net"].clone()).collect();
    let by_place = |line: &String| {
        (dragged.iter().enumerate()).fold(line.clone(), |line, (at, track)| {
            line.replace(track["id"].as_str().expect("an id"), &format!("#{at}"))
        })
    };
    (nets, touches(lines).into_iter().map(by_place).collect())
}

/// #4139: after an undo the board is the one before the move, whose check
/// is kept too.
#[test]
fn a_move_after_an_undo_reuses_the_check_of_the_board_before() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    move_r1(&mut app, &path, 10.0, 11.0);
    let first = app.document_state.edit_checks.of(&path);
    let undone = (app.document_state.undo_board(&path)).expect("the board undoes");
    assert!(undone, "the move is taken back");

    let (_, lines) = move_r1(&mut app, &path, 10.0, 4.0);
    let second = app.document_state.edit_checks.of(&path);
    assert!(Arc::ptr_eq(&second[1], &first[1]), "no second check of it");
    assert!(!touches(&lines).is_empty(), "a WARN line: {lines:?}");
}

/// #4139: a closed board's checks go with its tab.
#[test]
fn closing_the_board_drops_its_checks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    move_r1(&mut app, &path, 10.0, 11.0);
    assert!(!app.document_state.edit_checks.of(&path).is_empty());
    let index = (app.document_state.tabs.iter())
        .position(|tab| tab.path == path)
        .expect("the board's tab");
    let _closed = app.close_tab_now(index);

    assert!(app.document_state.edit_checks.of(&path).is_empty());
}
