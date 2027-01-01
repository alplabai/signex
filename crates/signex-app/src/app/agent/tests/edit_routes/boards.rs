//! #2326: a board edit gives the same board on the agent socket and on the
//! command line, as one step that undo takes back and redo brings again
//! exactly, with one line in the edit journal. A held or read-only board
//! refuses it on both. No edit list takes a board edit, whatever the
//! command, and the refusal leaves the board and the list's sheet alone.
//! The edits name their board while a copy of it is in view, so one that
//! went to the board in view would show there.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::refusals::edit_lines;
use super::*;
use crate::app::command::board_click_operand_tests::board_edit_bar_tests::{
    Edit, after, every_edit, full_board, list,
};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};

/// The routes that take a board edit.
const BOARD_ROUTES: [Route; 2] = [Route::Socket, Route::CommandLine];

/// Items of [`full_board`]: its part R1 and the GND track out of the via.
const R1: Uuid = Uuid::from_u128(0x50);
const TRACK: Uuid = Uuid::from_u128(0x10);
/// The part [`two_parts`] adds.
const R2: Uuid = Uuid::from_u128(0x51);

/// [`full_board`] with R2 right of R1 and lower, for the alignments.
fn two_parts() -> PcbBoard {
    let mut board = full_board();
    let mut second = board.footprints[0].clone();
    second.uuid = R2;
    second.reference = "R2".into();
    second.position.x += 20.0;
    second.position.y += 10.0;
    board.footprints.push(second);
    board
}

/// `operands` of the command `id` on the board with two parts.
fn edit(id: &'static str, operands: &[&str]) -> Edit {
    Edit {
        id,
        operands: operands.iter().map(|text| (*text).to_string()).collect(),
        board: two_parts(),
    }
}

/// Parts moved, turned, flipped and lined up; a track locked, unlocked and
/// deleted, as the lock commands take no part.
fn part_edits() -> Vec<Edit> {
    let (one, both) = (list("ids", &[R1]), list("ids", &[R1, R2]));
    let track = list("ids", &[TRACK]);
    let mut unlock = edit("unlock_board_items", &[&track]);
    unlock.board = after("lock_board_items", &[&track]);
    vec![
        edit("set_footprint_position", &["designator=R1", "at=70,-40"]),
        edit("set_footprint_rotation", &["designator=R1", "degrees=90"]),
        edit("set_footprint_side", &["designator=R1", "side=bottom"]),
        edit("rotate_clockwise", &[&one]),
        edit("rotate_selection", &[&one]),
        edit("flip_selection", &[&one]),
        edit("align_left", &[&both]),
        edit("align_top", &[&both]),
        edit("delete_selection", &[&track]),
        edit("lock_board_items", &[&track]),
        unlock,
    ]
}

/// Copper and areas laid where the board is empty.
fn copper_edits() -> Vec<Edit> {
    const CORNERS: &str = "corners=40,-62;50,-62;50,-72;40,-72";
    let run = [
        "start=60,-65",
        "end=70,-65",
        "layer=TopCopper",
        "width=0.25",
        "net=SIG",
    ];
    let top = "layer=TopCopper";
    vec![
        edit("place_board_track", &run),
        edit("place_board_route", &run),
        edit("place_board_via", &["at=80,-65", "net=GND"]),
        edit("place_board_polygon_pour", &[top, CORNERS, "net=GND"]),
        edit(
            "place_board_fill",
            &[top, "start=40,-62", "end=50,-72", "net=GND"],
        ),
        edit("place_board_region", &[top, CORNERS, "net=GND"]),
        edit("place_board_keepout", &["layer=TopKeepout", CORNERS]),
        edit("place_board_pour_cutout", &[top, CORNERS]),
    ]
}

/// Every edit of the table, what people use most first.
fn board_edits() -> Vec<Edit> {
    let mut edits = part_edits();
    edits.extend(copper_edits());
    edits.extend(every_edit());
    edits
}

fn board_path(f: &Fixture) -> PathBuf {
    f.dir.path().join("board.snxpcb")
}

/// The board in front of the person, which no edit names.
fn path_in_view(f: &Fixture) -> PathBuf {
    f.dir.path().join("other.snxpcb")
}

/// `board` open as the board of the fixture's project, with the person in
/// front of another board that has the same items and can be edited.
fn person_at_another_board(board: PcbBoard) -> Fixture {
    let mut f = person_at_the_sheet();
    f.app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let mut in_view = board.clone();
    in_view.uuid = Uuid::from_u128(2);
    in_view.unknown.newer_minor_source = None;
    let (path, other) = (board_path(&f), path_in_view(&f));
    f.app.open_pcb_tab(path, "board".into(), board);
    f.app.open_pcb_tab(other, "other".into(), in_view);
    f
}

/// The board at `path` as it would be written.
fn written_at(f: &Fixture, path: &Path) -> Value {
    let board = f.app.document_state.pcb_board(path);
    serde_json::to_value(board.expect("the board")).expect("a board serialises")
}

/// The board the edits name, as it would be written.
fn board_written(f: &Fixture) -> Value {
    written_at(f, &board_path(f))
}

/// The other board is still in view, as `before` and without a step.
fn assert_view_untouched(f: &Fixture, before: &Value, what: &str) {
    let path = path_in_view(f);
    assert_eq!(f.app.active_tab_path().as_ref(), Some(&path), "{what}");
    assert_eq!(written_at(f, &path), *before, "{what}: the board in view");
    assert_eq!(history_at(f, &path), (0, false), "{what}: in view");
}

/// The ids in `value`.
fn ids_in(value: &Value) -> HashSet<Uuid> {
    match value {
        Value::Object(map) => map.values().flat_map(ids_in).collect(),
        Value::Array(items) => items.iter().flat_map(ids_in).collect(),
        Value::String(text) => Uuid::parse_str(text).into_iter().collect(),
        _ => HashSet::new(),
    }
}

/// `value` with one word for each id not in `known`, as every run makes its
/// own; an object the board had must keep its id.
fn new_ids_aside(value: Value, known: &HashSet<Uuid>) -> Value {
    match value {
        Value::Object(map) => (map.into_iter())
            .map(|(key, value)| (key, new_ids_aside(value, known)))
            .collect(),
        Value::Array(items) => (items.into_iter())
            .map(|item| new_ids_aside(item, known))
            .collect(),
        Value::String(text) if Uuid::parse_str(&text).is_ok_and(|id| !known.contains(&id)) => {
            Value::from("new id")
        }
        other => other,
    }
}

/// How many steps the board at `path` can undo, and whether it can redo one.
fn history_at(f: &Fixture, path: &Path) -> (usize, bool) {
    let engine = f.app.document_state.board_engine(path);
    let engine = engine.expect("the board");
    (engine.undo_len(), engine.can_redo())
}

/// [`history_at`] of the board the edits name.
fn board_history(f: &Fixture) -> (usize, bool) {
    history_at(f, &board_path(f))
}

/// The operands of `edit`, its board named, as the socket's JSON object.
fn board_args(f: &Fixture, edit: &Edit) -> Map<String, Value> {
    let named = |text: &String| {
        let (name, value) = text.split_once('=').expect("name=value");
        (name.to_string(), Value::from(value))
    };
    let mut args: Map<String, Value> = edit.operands.iter().map(named).collect();
    args.insert("document".into(), f.doc("board.snxpcb").into());
    args
}

/// Ask for `edit` by `route`; the reason when it is refused.
fn ask_board(f: &mut Fixture, route: Route, edit: &Edit) -> Result<(), String> {
    let args = board_args(f, edit);
    match route {
        Route::Window => panic!("the window has no operands"),
        Route::Socket => on_the_socket(f, edit.id, args.into()),
        Route::EditList => as_a_list(f, &json!([{"id": edit.id, "args": args}])),
        Route::CommandLine => {
            let mut texts = edit.operands.clone();
            texts.push(format!("document={}", f.doc("board.snxpcb")));
            by_command_line(f, edit.id, &texts)
        }
    }
}

/// The edit journal has one line, which says `outcome` and has a reason only
/// for a refusal.
fn assert_one_line(f: &Fixture, outcome: &str, what: &str) {
    let lines = edit_lines(f);
    assert_eq!(lines.len(), 1, "{what}: {lines:?}");
    assert_eq!(lines[0].outcome, outcome, "{what}: {lines:?}");
    let refused = outcome == "refused";
    assert_eq!(lines[0].reason.is_some(), refused, "{what}: {lines:?}");
    if refused {
        assert_eq!(lines[0].group, None, "{what}: an undo group");
    }
}

/// `name` (undo or redo) of the edited board, which it names.
fn step_the_board(f: &mut Fixture, name: &str, what: &str) {
    let document = format!("document={}", f.doc("board.snxpcb"));
    assert_eq!(
        by_command_line(f, name, &[document]),
        Ok(()),
        "{what}: {name}"
    );
}

/// The edit just made is the board's only step: one undo gives back `before`,
/// one redo the edited board, ids included.
fn assert_one_board_step(f: &mut Fixture, before: &Value, what: &str) {
    let edited = board_written(f);
    assert_ne!(edited, *before, "{what}: nothing changed");
    assert_eq!(board_history(f), (1, false), "{what}");

    step_the_board(f, "undo", what);
    assert_eq!(board_written(f), *before, "{what}: undone");
    assert_eq!(board_history(f), (0, true), "{what}: undone");

    step_the_board(f, "redo", what);
    assert_eq!(board_written(f), edited, "{what}: redone");
    assert_eq!(board_history(f), (1, false), "{what}: redone");
}

/// Both routes leave the same board for every edit, as one step.
fn assert_the_boards_agree(edits: &[Edit]) {
    for edit in edits {
        let mut first: Option<Value> = None;
        for route in BOARD_ROUTES {
            let what = format!("{} by {route:?}", edit.id);
            let mut f = person_at_another_board(edit.board.clone());
            let before = board_written(&f);
            let in_view = written_at(&f, &path_in_view(&f));

            assert_eq!(ask_board(&mut f, route, edit), Ok(()), "{what}");

            assert_view_untouched(&f, &in_view, &what);
            assert_one_line(&f, "ran", &what);
            if route == Route::Socket {
                assert_allowed_as_the_agent(&f, edit.id, &what);
            }
            let made = new_ids_aside(board_written(&f), &ids_in(&before));
            assert_eq!(*first.get_or_insert_with(|| made.clone()), made, "{what}");
            assert_one_board_step(&mut f, &before, &what);
            assert_view_untouched(&f, &in_view, &what);
        }
    }
}

#[test]
fn a_part_edit_is_the_same_step_on_the_socket_and_the_command_line() {
    assert_the_boards_agree(&part_edits());
}

#[test]
fn a_copper_edit_is_the_same_step_on_the_socket_and_the_command_line() {
    assert_the_boards_agree(&copper_edits());
}

#[test]
fn every_other_board_edit_is_the_same_step_on_the_socket_and_the_command_line() {
    assert_the_boards_agree(&every_edit());
}

/// `edit` by `route` is refused naming `expected`; both boards, their history
/// and the sheet stay as they were, and the journal has one refused line.
fn assert_board_refused(f: &mut Fixture, route: Route, edit: &Edit, expected: &str) {
    let what = format!("{} by {route:?}", edit.id);
    let (board, sheet) = (board_written(f), written(f));
    let in_view = written_at(f, &path_in_view(f));

    let reason = ask_board(f, route, edit).expect_err(&what);

    assert!(reason.contains(expected), "{what}: {reason}");
    assert_eq!(board_written(f), board, "{what}");
    assert_eq!(board_history(f), (0, false), "{what}");
    assert_view_untouched(f, &in_view, &what);
    assert_eq!(written(f), sheet, "{what}: the sheet");
    assert_eq!(history(f), (false, false), "{what}: the sheet");
    assert_one_line(f, "refused", &what);
}

#[test]
fn a_read_only_board_refuses_every_edit_on_the_socket_and_the_command_line() {
    for edit in board_edits() {
        for route in BOARD_ROUTES {
            let mut newer = edit.board.clone();
            newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
            let mut f = person_at_another_board(newer);
            assert_board_refused(&mut f, route, &edit, "read-only");
        }
    }
}

fn hold_board(f: &mut Fixture, path: &Path) {
    let (host, book) = holder_host();
    f.app.install_extensions(host);
    hold(&book, path);
}

#[test]
fn a_held_board_refuses_every_edit_on_the_socket_and_the_command_line() {
    for edit in board_edits() {
        for route in BOARD_ROUTES {
            let mut f = person_at_another_board(edit.board.clone());
            let path = board_path(&f);
            hold_board(&mut f, &path);
            assert_board_refused(&mut f, route, &edit, HELD_REASON);
        }
    }
}

#[test]
fn an_edit_list_refuses_every_board_edit() {
    for edit in board_edits() {
        let mut f = person_at_another_board(edit.board.clone());
        let expected = "which no sheet's undo step covers";
        assert_board_refused(&mut f, Route::EditList, &edit, expected);
    }
}
