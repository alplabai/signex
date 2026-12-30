//! #2877: an edit list carries the drawing order and `delete_selection`,
//! the items named by explicit `ids`, never the person's selection. Every
//! step runs in list order inside the list's one undo group.

use serde_json::{Value, json};
use signex_types::schematic::{Point, SchDrawing};

use super::super::queries::tests::{WIRE_A, path, sheet, uid};
use super::{A, applied, apply, fixture, refusal, revert};
use crate::app::Signex;

/// One sheet per test file name: the log is shared with the tests beside.
const FILE: &str = "order-2877.snxsch";
/// The drawings of the sheet, in drawing order.
const DRAWINGS: [u128; 3] = [201, 202, 203];
/// A uuid nothing on the sheet carries.
const NOTHING: u128 = 999;

fn line(n: u128) -> SchDrawing {
    SchDrawing::Line {
        uuid: uid(n),
        start: Point::new(n as f64, 60.0),
        end: Point::new(n as f64, 65.0),
        width: 0.25,
        stroke_color: None,
        locked: false,
    }
}

/// The fixture sheet with three drawings, clean and in view, snap off.
fn app_with_drawings() -> Signex {
    let _ = crate::diagnostics::init_logging();
    let (mut app, _task) = Signex::new();
    let mut drawn = sheet(A);
    drawn.drawings = DRAWINGS.iter().copied().map(line).collect();
    // On it are both the whole-mm and the 1.27 mm points placed (#2874).
    drawn.grid_mm = 0.1;
    fixture::add_sheet_with(&mut app, &path(FILE), drawn);
    app.document_state.mark_document_clean(&path(FILE));
    app.ui_state.snap_enabled = false;
    app
}

fn ids(items: &[u128]) -> Value {
    let texts: Vec<String> = items.iter().map(|n| uid(*n).to_string()).collect();
    json!(texts)
}

fn order(app: &Signex) -> Vec<u128> {
    let sheet = app.document_state.engines[&path(FILE)].document();
    sheet.drawings.iter().map(|d| d.uuid().as_u128()).collect()
}

/// Revision, undo position, dirty, text notes, drawing order, wires.
type Held = (u64, usize, bool, Vec<String>, Vec<u128>, Vec<u128>);

/// What the lists below change, and the sheet's place on the timeline.
fn held(app: &Signex) -> Held {
    let engine = &app.document_state.engines[&path(FILE)];
    let sheet = engine.document();
    let notes = sheet.text_notes.iter().map(|n| n.text.clone()).collect();
    let mut wires: Vec<u128> = sheet.wires.iter().map(|w| w.uuid.as_u128()).collect();
    wires.sort_unstable();
    (
        engine.revision(),
        engine.undo_position(),
        app.document_state.is_document_dirty(&path(FILE)),
        notes,
        order(app),
        wires,
    )
}

/// A placement, a reorder of a drawing that was there and a delete of a
/// wire are one undo group; one Ctrl+Z, or `revert`, takes all three back.
#[test]
fn a_placement_a_reorder_and_a_delete_in_one_list_are_one_undo_group() {
    for by_revert in [false, true] {
        let mut app = app_with_drawings();
        let before = held(&app);
        let answer = applied(
            &mut app,
            FILE,
            json!([
                {"id": "place_text", "args": {"at": [12.7, 12.7], "text": "AGENT 2877"}},
                {"id": "bring_drawings_to_front", "args": {"ids": ids(&[DRAWINGS[0]])}},
                {"id": "delete_selection", "args": {"ids": ids(&[WIRE_A])}},
            ]),
        );
        assert_eq!(answer["changed"], true, "{answer}");
        assert_eq!(answer["edits"], 3);
        assert_eq!(answer["results"][1]["changed"], true, "{answer}");
        assert_eq!(answer["results"][2]["changed"], true, "{answer}");
        let group = answer["group"].as_u64().expect("a group id");
        let engine = &app.document_state.engines[&path(FILE)];
        assert_eq!(engine.undo_position(), before.1 + 1, "one step, not three");
        assert_eq!(engine.next_undo_group().map(|g| g.get()), Some(group));
        let after = held(&app);
        assert!(after.3.iter().any(|t| t == "AGENT 2877"), "{after:?}");
        assert_eq!(after.4, [202, 203, 201]);
        assert!(!after.5.contains(&WIRE_A), "the wire went");

        if by_revert {
            let done = match revert(&mut app, FILE, group) {
                super::CommandOutcome::Answered(done) => done,
                other => panic!("revert was not answered: {other:?}"),
            };
            assert_eq!(done["reverted"], true, "{done}");
        } else {
            assert!(app.apply_engine_undo(false));
        }
        // All but the revision, which moves on with the take-back.
        let back = held(&app);
        assert_eq!(
            (back.1, back.2, &back.3, &back.4, &back.5),
            (before.1, before.2, &before.3, &before.4, &before.5),
            "by_revert={by_revert}"
        );
    }
}

/// #2326: an alignment and a turn in one list are one undo group; the turn
/// acts on the part and the note where the alignment left them.
#[test]
fn an_alignment_and_a_turn_in_one_list_are_one_undo_group() {
    let places = |app: &Signex| {
        let sheet = app.document_state.engines[&path(FILE)].document();
        (sheet.symbols[0].position, sheet.text_notes[0].position)
    };
    let mut app = app_with_drawings();
    let (before, at_first) = (held(&app), places(&app));
    let sheet = app.document_state.engines[&path(FILE)].document();
    let both = json!([sheet.symbols[0].uuid, sheet.text_notes[0].uuid]);
    let answer = applied(
        &mut app,
        FILE,
        json!([
            {"id": "align_left", "args": {"ids": both}},
            {"id": "rotate_clockwise", "args": {"ids": both}},
        ]),
    );
    assert_eq!(answer["results"][0]["changed"], true, "{answer}");
    assert_eq!(answer["results"][1]["changed"], true, "{answer}");
    let engine = &app.document_state.engines[&path(FILE)];
    assert_eq!(engine.undo_position(), before.1 + 1, "one step, not two");
    // One above the other after the alignment, so side by side after the turn.
    let (part, note) = places(&app);
    assert!((part.y - note.y).abs() < 1e-6, "{part:?} {note:?}");
    assert!((part.x - note.x).abs() > 1.0, "{part:?} {note:?}");

    let group = answer["group"].as_u64().expect("a group id");
    let super::CommandOutcome::Answered(done) = revert(&mut app, FILE, group) else {
        panic!("revert was not answered");
    };
    assert_eq!(done["reverted"], true, "{done}");
    assert_eq!(places(&app), at_first);
}

/// Each step sees the sheet the steps before it left: the same two order
/// steps in the other order give another order.
#[test]
fn an_order_step_acts_on_the_order_an_earlier_step_left() {
    let run = |edits: Value| {
        let mut app = app_with_drawings();
        let answer = applied(&mut app, FILE, edits);
        assert_eq!(answer["changed"], true, "{answer}");
        order(&app)
    };
    let to_back = json!({"id": "send_drawings_to_back", "args": {"ids": ids(&[203])}});
    let forward = json!({"id": "bring_drawings_forward", "args": {"ids": ids(&[203])}});
    assert_eq!(
        run(json!([to_back.clone(), forward.clone()])),
        [201, 203, 202]
    );
    assert_eq!(run(json!([forward, to_back])), [203, 201, 202]);
}

/// A delete after a move in the same list deletes the moved object; the
/// one undo puts it back where it was before the move.
#[test]
fn a_delete_after_a_move_in_the_same_list_acts_on_the_moved_object() {
    let mut app = app_with_drawings();
    let note = |app: &Signex| {
        let sheet = app.document_state.engines[&path(FILE)].document();
        sheet.text_notes.first().map(|n| (n.uuid, n.position))
    };
    let (id, at) = note(&app).expect("the fixture's text note");
    let answer = applied(
        &mut app,
        FILE,
        json!([
            {"id": "set_object_position", "args": {"id": id.to_string(), "at": [7.62, 35.56]}},
            {"id": "delete_selection", "args": {"ids": [id.to_string()]}},
        ]),
    );
    assert_eq!(answer["changed"], true, "{answer}");
    assert_eq!(note(&app), None);
    assert!(app.apply_engine_undo(false));
    assert_eq!(note(&app), Some((id, at)));
}

/// A step naming an item an earlier step of the same list deleted is
/// refused, and so is the whole list.
#[test]
fn an_order_step_on_a_drawing_an_earlier_step_deleted_refuses_the_list() {
    let mut app = app_with_drawings();
    let before = held(&app);
    let reason = refusal(apply(
        &mut app,
        FILE,
        json!([
            {"id": "delete_selection", "args": {"ids": ids(&[202])}},
            {"id": "bring_drawings_forward", "args": {"ids": ids(&[202])}},
        ]),
    ));
    let at = "edit 2 (`bring_drawings_forward`)";
    assert!(reason.contains(at), "{reason}");
    assert!(reason.contains("names nothing on the sheet"), "{reason}");
    assert!(reason.contains("Nothing was applied"), "{reason}");
    assert_eq!(held(&app), before);
}

/// An id that names nothing refuses the whole list with its position, and
/// nothing changes: the placement before it is rolled back.
#[test]
fn an_unknown_id_refuses_the_whole_list_with_its_position() {
    for (command, items) in [
        ("delete_selection", vec![WIRE_A, NOTHING]),
        ("send_drawings_backward", vec![NOTHING]),
    ] {
        let mut app = app_with_drawings();
        let before = held(&app);
        let reason = refusal(apply(
            &mut app,
            FILE,
            json!([
                {"id": "place_junction", "args": {"at": [20, 20]}},
                {"id": command, "args": {"ids": ids(&items)}},
            ]),
        ));
        let at = format!("edit 2 (`{command}`)");
        assert!(reason.contains(&at), "{reason}");
        assert!(reason.contains("names nothing on the sheet"), "{reason}");
        assert!(reason.contains("Nothing was applied"), "{reason}");
        assert_eq!(held(&app), before, "{command}");
        let engine = &app.document_state.engines[&path(FILE)];
        let junctions = &engine.document().junctions;
        assert!(junctions.iter().all(|j| j.position.x != 20.0));
        assert!(!engine.in_transaction());
    }
}

/// `delete_selection` and the commands of #2326 naming a board inside a
/// sheet's list are refused with the board edit's reason, before anything
/// runs; the board and the sheet keep what they had.
#[test]
fn a_step_naming_a_board_in_a_list_is_refused_with_the_board_reason() {
    let mut app = app_with_drawings();
    let board_path = path("board-2877.snxpcb");
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(json!({
        "uuid": uid(300),
        "footprints": [{
            "uuid": uid(301), "reference": "U1", "position": {"x": 10.0, "y": 10.0},
            "rotation": 0.0, "layer": "TopCopper", "locked": false,
            "pads": [{"uuid": uid(302), "number": "1", "pad_type": "smd", "shape": "rect",
                      "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
                      "drill": null, "layers": ["TopCopper"]}]
        }]
    }))
    .expect("a board");
    app.open_pcb_tab_behind(board_path.clone(), "board-2877".into(), board);
    let live = |app: &Signex| {
        let board = app.document_state.pcb_board(&board_path);
        serde_json::to_string(board.expect("the board")).unwrap()
    };
    let (sheet_before, board_before) = (held(&app), live(&app));
    for command in ["delete_selection", "align_left", "rotate_clockwise"] {
        let reason = refusal(apply(
            &mut app,
            FILE,
            json!([
                {"id": "place_junction", "args": {"at": [20, 20]}},
                {"id": command, "args": {
                    "document": board_path.display().to_string(), "ids": ids(&[301])}},
            ]),
        ));
        assert!(
            reason.contains(&format!("edit 2 (`{command}`)")),
            "{reason}"
        );
        assert!(
            reason.contains("it edits a board, which no sheet's undo step covers"),
            "{reason}"
        );
        assert_eq!(held(&app), sheet_before, "{command}");
        assert_eq!(live(&app), board_before, "{command}");
    }
}
