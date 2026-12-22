//! `set_object_rotation` takes `keep_wires` as an operand, default `true`, and
//! never reads the person's "keep wires" preference (Hakan, 2026-11-25, #2326
//! comment 7167743982); the Properties Rotation row still passes it.

use serde_json::Value;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Wire};
use uuid::Uuid;

use super::operands::OperandError;
use super::placed_move_tests::{app_with, doc, resistor_with, shape, wire};
use super::{CommandArgs, CommandOutcome};
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;

/// R1 at (50, 50) with a wire into pin 1 at (45, 50).
fn wired_resistor() -> (SchematicSheet, Uuid) {
    resistor_with(vec![wire((30.0, 50.0), (45.0, 50.0))])
}

fn rotation_args(r1: Uuid, extra: &[&str]) -> Result<CommandArgs, OperandError> {
    let command = AppCommandId::new("set_object_rotation").expect("a catalog id");
    let mut operands = vec![format!("id={r1}"), "rotation=90".to_string()];
    operands.extend(extra.iter().map(|s| (*s).to_string()));
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    CommandArgs::parse_operands(&command, &refs)
}

/// The agent's `set_object_rotation` of R1 to 90 degrees; its answer.
fn agent_turn(app: &mut Signex, r1: Uuid, extra: &[&str]) -> Value {
    let command = AppCommandId::new("set_object_rotation").expect("a catalog id");
    let args = rotation_args(r1, extra).expect("operands");
    match app.run_operands_settled(&command, &args).0 {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// 90 degrees picked in R1's Rotation row, as a person does.
fn pick_rotation(app: &mut Signex, r1: Uuid) {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    let item = SelectedItem::new(r1, SelectedKind::Symbol);
    app.interaction_state.active_canvas_mut().selected = vec![item];
    app.update_selection_info();
    let msg = PlacedEditMsg::RotationPicked {
        item,
        degrees: 90.0,
    };
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::PlacedEdit(msg),
    )));
}

fn rotation_of(app: &Signex, r1: Uuid) -> f64 {
    let part = doc(app).symbols.iter().find(|s| s.uuid == r1);
    part.expect("R1").rotation
}

/// Left out, `keep_wires` is true: the wires follow even with the person's
/// preference off, as the Rotation row's turn with the preference on.
#[test]
fn a_rotation_keeps_wires_by_default_whatever_the_persons_preference() {
    let (sheet, r1) = wired_resistor();
    let (mut gui, _g) = app_with(sheet.clone());
    gui.ui_state.move_keeps_wires = true;
    pick_rotation(&mut gui, r1);
    let (mut agent, _a) = app_with(sheet.clone());
    agent.ui_state.move_keeps_wires = false;
    let answer = agent_turn(&mut agent, r1, &[]);

    assert_eq!(answer["rotation"], 90.0, "{answer}");
    assert_ne!(doc(&agent).wires, sheet.wires, "the wires followed");
    assert_eq!(shape(doc(&agent)), shape(doc(&gui)));
}

/// `keep_wires=false` is a plain turn: the wires stay byte-equal, even with
/// the person's preference on.
#[test]
fn keep_wires_false_turns_the_part_alone() {
    let (sheet, r1) = wired_resistor();
    let (mut agent, _a) = app_with(sheet.clone());
    agent.ui_state.move_keeps_wires = true;
    let answer = agent_turn(&mut agent, r1, &["keep_wires=false"]);

    assert_eq!(answer["rotation"], 90.0, "{answer}");
    assert_eq!(rotation_of(&agent, r1), 90.0);
    assert_eq!(doc(&agent).wires, sheet.wires);
}

/// The Rotation row in Properties still passes the person's preference: off,
/// the wires stay byte-equal; on, they follow.
#[test]
fn the_rotation_row_honours_the_persons_keep_wires() {
    let (sheet, r1) = wired_resistor();
    for keeps in [false, true] {
        let (mut app, _d) = app_with(sheet.clone());
        app.ui_state.move_keeps_wires = keeps;
        pick_rotation(&mut app, r1);

        assert_eq!(rotation_of(&app, r1), 90.0, "keeps {keeps}");
        let wires: &[Wire] = &doc(&app).wires;
        assert_eq!(wires == sheet.wires.as_slice(), !keeps, "keeps {keeps}");
    }
}

/// A `keep_wires` that is not `true` or `false` is refused by name.
#[test]
fn a_keep_wires_that_is_not_a_bool_is_refused() {
    let r1 = Uuid::now_v7();
    for junk in ["maybe", "1", "yes", ""] {
        let operand = format!("keep_wires={junk}");
        match rotation_args(r1, &[&operand]) {
            Err(OperandError::Invalid { operand, .. }) => assert_eq!(operand, "keep_wires"),
            other => panic!("`{junk}` not refused: {other:?}"),
        }
    }
}

/// With `keep_wires` the answer names the wires the turn moved; none were
/// removed (#2947).
#[test]
fn a_rotation_that_keeps_wires_names_the_moved_wires() {
    let (sheet, r1) = wired_resistor();
    let (mut app, _d) = app_with(sheet.clone());
    let answer = agent_turn(&mut app, r1, &[]);

    let moved = answer["moved_wires"].as_array().expect("a list");
    assert!(!moved.is_empty(), "{answer}");
    let changed: Vec<String> = doc(&app)
        .wires
        .iter()
        .filter(|w| {
            !sheet
                .wires
                .iter()
                .any(|b| b.uuid == w.uuid && b.end == w.end)
        })
        .map(|w| w.uuid.to_string())
        .collect();
    let named: Vec<&str> = moved.iter().filter_map(Value::as_str).collect();
    assert_eq!(named.len(), changed.len(), "{answer}");
    assert!(changed.iter().all(|id| named.contains(&id.as_str())));
    assert_eq!(answer["removed_wires"], serde_json::json!([]));
    assert!(answer["fallbacks"].is_array(), "{answer}");
}

/// A turn that leaves the wires alone answers three empty lists.
#[test]
fn a_rotation_that_leaves_wires_answers_empty_lists() {
    let (sheet, r1) = wired_resistor();
    let (mut app, _d) = app_with(sheet);
    let answer = agent_turn(&mut app, r1, &["keep_wires=false"]);

    for key in ["moved_wires", "removed_wires", "fallbacks"] {
        assert_eq!(answer[key], serde_json::json!([]), "{key}: {answer}");
    }
}

/// A rotation of a locked part is refused with the lock's reason, before the
/// gateway, so the part and the wires stay as they were.
#[test]
fn a_refused_rotation_names_the_lock_and_changes_nothing() {
    let (mut sheet, r1) = wired_resistor();
    sheet.symbols[0].locked = true;
    let (mut app, _d) = app_with(sheet.clone());
    let item = SelectedItem::new(r1, SelectedKind::Symbol);
    let refusal = app
        .set_placed_rotation(item, 90.0, true)
        .expect_err("a locked part");

    assert!(refusal.reason.contains("R1 is locked"), "{refusal:?}");
    assert!(!refusal.logged, "{refusal:?}");
    assert_eq!(rotation_of(&app, r1), 0.0);
    assert_eq!(doc(&app).wires, sheet.wires);
}

/// R1 of [`wired_resistor`] with a parameter text the user placed at (4, 1)
/// from it, or the same text left to the autoplacer.
fn resistor_with_text(user_placed: bool) -> (SchematicSheet, Uuid) {
    let (mut sheet, r1) = wired_resistor();
    let part = &mut sheet.symbols[0];
    part.fields.insert("Tolerance".into(), "1%".into());
    let mut text = part.new_field_text("Tolerance", Uuid::now_v7());
    text.text.position = Point::new(54.0, 51.0);
    part.field_texts.push(text);
    part.fields_user_placed = user_placed;
    part.fields_autoplaced = !user_placed;
    (sheet, r1)
}

/// A part with placed texts set to 90 by its Rotation row or by
/// `set_object_rotation` ends as the counter-clockwise key leaves it, its
/// text gone round (#4070, every route, UX edge ruling 2026-12-22). Its
/// wires are as today with `keep_wires` on and off: the shape a part without
/// placed texts gets, byte-equal when off.
#[test]
fn a_part_with_placed_texts_set_to_an_angle_turns_as_the_key_with_its_wires() {
    let (sheet, r1) = resistor_with_text(true);
    let (plain_sheet, plain_r1) = resistor_with_text(false);
    let text_of = |app: &Signex| doc(app).symbols[0].field_texts[0].text.position;
    for keeps in [false, true] {
        let (mut keyed, _k) = app_with(sheet.clone());
        keyed.ui_state.move_keeps_wires = keeps;
        keyed.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(r1, SelectedKind::Symbol)];
        let _ = keyed.update(Message::Edit(EditMsg::RotateSelectedCounterclockwise));
        assert_ne!(text_of(&keyed), Point::new(54.0, 51.0), "keeps {keeps}");
        // Today's wires: the same turn of a part without placed texts.
        let (mut today, _t) = app_with(plain_sheet.clone());
        today.ui_state.move_keeps_wires = keeps;
        pick_rotation(&mut today, plain_r1);

        let (mut row, _r) = app_with(sheet.clone());
        row.ui_state.move_keeps_wires = keeps;
        pick_rotation(&mut row, r1);
        let (mut agent, _a) = app_with(sheet.clone());
        let keep = format!("keep_wires={keeps}");
        agent_turn(&mut agent, r1, &[keep.as_str()]);

        for (said, app) in [("row", &row), ("command", &agent)] {
            let at = format!("{said}, keeps {keeps}");
            assert_eq!(text_of(app), text_of(&keyed), "{at}: the text");
            assert_eq!(rotation_of(app, r1), rotation_of(&keyed, r1), "{at}");
            assert_eq!(shape(doc(app)), shape(doc(&keyed)), "{at}: as the key");
            assert_eq!(shape(doc(app)), shape(doc(&today)), "{at}: as today");
            assert_eq!(doc(app).wires == sheet.wires, !keeps, "{at}");
        }
    }
}

/// The Rotation row's and `set_object_rotation`'s half turn of a part with
/// placed texts is one undo step, though it is two quarter turns.
#[test]
fn a_half_turn_of_a_part_with_placed_texts_is_one_undo_step() {
    use crate::panels::{PanelMsg, PlacedEditMsg};
    let (sheet, r1) = resistor_with_text(true);
    let item = SelectedItem::new(r1, SelectedKind::Symbol);
    for by_command in [false, true] {
        let (mut app, _d) = app_with(sheet.clone());
        app.ui_state.move_keeps_wires = true;
        let before = doc(&app).clone();
        if by_command {
            let command = AppCommandId::new("set_object_rotation").expect("a catalog id");
            let id = format!("id={r1}");
            let args = CommandArgs::parse_operands(&command, &[id.as_str(), "rotation=180"])
                .expect("operands");
            let ran = app.run_operands_settled(&command, &args).0;
            assert!(matches!(ran, CommandOutcome::Answered(_)), "{ran:?}");
        } else {
            let msg = PlacedEditMsg::RotationPicked {
                item,
                degrees: 180.0,
            };
            let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(
                PanelMsg::PlacedEdit(msg),
            )));
        }
        let text = doc(&app).symbols[0].field_texts[0].text.position;
        assert_eq!(text, Point::new(46.0, 49.0), "command {by_command}");
        assert_ne!(doc(&app).wires, before.wires, "command {by_command}");

        let _ = app.update(Message::Edit(EditMsg::Undo));
        let at = format!("command {by_command}: one undo");
        assert_eq!(doc(&app).symbols, before.symbols, "{at}");
        assert_eq!(doc(&app).wires, before.wires, "{at}");
    }
}
