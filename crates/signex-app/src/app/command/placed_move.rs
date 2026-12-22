//! The operand move of a placed object (#2552): `set_object_position` with
//! its wire handling as arguments, never read from `UiState` (ADR-0006).
//! It runs the `MoveSelection` a drag commits, through the drag's gateway, so
//! the rubber band and its guard are the drag's; the answer names the wires
//! that changed and every contact the guard could not keep.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use signex_engine::EngineNotice;
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SelectedItem, Wire};

use super::placed_operands::PlacedRefusal;
use super::{CommandArgs, OperandValue};
use crate::app::Signex;
use crate::app::mutation_gateway::MutationOutcome as Applied;

/// The `keep_wires` operand; left out, wires follow.
pub(super) fn keep_wires(args: &CommandArgs) -> bool {
    !matches!(args.operand("keep_wires"), Some(OperandValue::Bool(false)))
}

/// The `wiring` operand; left out, `auto`.
pub(super) fn wiring(args: &CommandArgs) -> Result<DragWiringMode, String> {
    let Some(value) = args.operand("wiring") else {
        return Ok(DragWiringMode::Auto);
    };
    let OperandValue::Text(word) = value else {
        return Err(WIRING_WORDS.to_string());
    };
    match word.trim() {
        "auto" => Ok(DragWiringMode::Auto),
        "horizontal_first" => Ok(DragWiringMode::HorizontalFirst),
        "vertical_first" => Ok(DragWiringMode::VerticalFirst),
        "straight" => Ok(DragWiringMode::Straight),
        "angle45_start" => Ok(DragWiringMode::Angle45Start),
        "angle45_end" => Ok(DragWiringMode::Angle45End),
        other => Err(format!("{WIRING_WORDS}, got `{other}`")),
    }
}

const WIRING_WORDS: &str = "`wiring` is auto, horizontal_first, vertical_first, straight, \
                            angle45_start or angle45_end";

impl Signex {
    /// Put `item`'s position at `at` (stored mm), its wires following when
    /// `keep_wires`, bent by `wiring`. The answer adds `moved_wires` and
    /// `removed_wires` (wire ids) and `fallbacks`, the contacts kept as a
    /// plain move with the Messages line naming them.
    pub(crate) fn move_placed(
        &mut self,
        item: SelectedItem,
        at: Point,
        keep_wires: bool,
        wiring: DragWiringMode,
    ) -> Result<Value, PlacedRefusal> {
        move_placed(self, item, at, keep_wires, wiring)
    }

    /// Run `commands` through the drag's gateway, as one undo step, and
    /// answer for `item` with `moved_wires`, `removed_wires` and `fallbacks`:
    /// the report a move and a rotation both give. A refusal's Messages line
    /// is the gateway's, `Engine command failed: ..`.
    pub(super) fn apply_reporting_wires(
        &mut self,
        item: SelectedItem,
        commands: Vec<signex_engine::Command>,
    ) -> Result<Value, PlacedRefusal> {
        apply_reporting_wires(self, item, commands)
    }
}

fn move_placed(
    app: &mut Signex,
    item: SelectedItem,
    at: Point,
    keep_wires: bool,
    wiring: DragWiringMode,
) -> Result<Value, PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let command = signex_engine::move_to_command(engine.document(), &item, at, keep_wires, wiring)
        .ok_or_else(|| PlacedRefusal::new("this object has no position to set"))?;
    app.apply_reporting_wires(item, vec![command])
}

fn apply_reporting_wires(
    app: &mut Signex,
    item: SelectedItem,
    mut commands: Vec<signex_engine::Command>,
) -> Result<Value, PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    let before = engine.document().wires.clone();
    if let Some(reason) = commands.iter().find_map(|c| engine.lock_refusal(c)) {
        return Err(PlacedRefusal::new(reason));
    }
    let (outcome, reason, notices) = match commands.len() {
        1 => app.apply_engine_command_noticing(commands.remove(0), true, true),
        _ => app.apply_engine_commands_noticing(commands, true, true),
    };
    if outcome == Applied::Failed {
        return Err(PlacedRefusal {
            reason: reason.unwrap_or_else(|| "the engine refused the edit".into()),
            logged: true,
        });
    }
    let mut answer = app.placed_answer(item)?;
    let after = (app.document_state.edit_engine())
        .map(|engine| engine.document().wires.clone())
        .unwrap_or_default();
    let (moved, removed) = wire_changes(&before, &after);
    answer["moved_wires"] = json!(moved);
    answer["removed_wires"] = json!(removed);
    answer["fallbacks"] = notices.iter().map(fallback).collect();
    Ok(answer)
}

/// The ids of wires that are new or have other ends, and of wires gone.
fn wire_changes(before: &[Wire], after: &[Wire]) -> (Vec<String>, Vec<String>) {
    let ends = |w: &Wire| (w.start, w.end);
    let was: HashMap<_, _> = before.iter().map(|w| (w.uuid, ends(w))).collect();
    let moved = (after.iter())
        .filter(|w| was.get(&w.uuid) != Some(&ends(w)))
        .map(|w| w.uuid.to_string())
        .collect();
    let kept: HashSet<_> = after.iter().map(|w| w.uuid).collect();
    let removed = (before.iter())
        .filter(|w| !kept.contains(&w.uuid))
        .map(|w| w.uuid.to_string())
        .collect();
    (moved, removed)
}

/// One fallback of the answer: its kind, what it names and its Messages line.
fn fallback(notice: &EngineNotice) -> Value {
    let message = crate::app::engine_notices::notice_line(&signex_i18n::I18n::en_us(), notice);
    let (kind, names): (&str, Vec<String>) = match notice {
        EngineNotice::PinsNotKept { pins } => ("pins_not_kept", pins.clone()),
        EngineNotice::DraggedWireLeft { held } => ("dragged_wire_left", held.clone()),
        EngineNotice::HeldPinsNotJoined { pins } => ("held_pins_not_joined", pins.clone()),
        EngineNotice::PinDotRefused { pins } => (
            "pin_dot_refused",
            pins.iter().map(|p| p.pin.clone()).collect(),
        ),
        EngineNotice::PinsLeftBare { pins } => (
            "pins_left_bare",
            pins.iter().map(|p| p.pin.clone()).collect(),
        ),
        EngineNotice::MoveRefused { pin, .. } => ("move_refused", vec![pin.clone()]),
        EngineNotice::NetParameterDropped { net, name, .. } => {
            ("net_parameter_dropped", vec![net.clone(), name.clone()])
        }
        EngineNotice::NetParameterUnnamed { net, name } => {
            ("net_parameter_unnamed", vec![net.clone(), name.clone()])
        }
        // #4176: the same kind for a client; the person's line differs.
        EngineNotice::TypedDrawingEditDropped | EngineNotice::TypedDrawingEditRefused => {
            ("typed_drawing_edit_dropped", Vec::new())
        }
        EngineNotice::GripEndLeft { at } => {
            return json!({ "kind": "grip_end_left", "at": [at.x, at.y], "message": message });
        }
    };
    json!({ "kind": kind, "names": names, "message": message })
}

#[cfg(test)]
mod tests {
    use signex_engine::{BarePin, RefusedPinDot};

    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    fn wire_at(id: u128, from: (f64, f64), to: (f64, f64)) -> Wire {
        Wire {
            uuid: uuid::Uuid::from_u128(id),
            start: Point::new(from.0, from.1),
            end: Point::new(to.0, to.1),
            ..Default::default()
        }
    }

    /// The quadratic reading of the same rule, as the oracle.
    fn naive_wire_changes(before: &[Wire], after: &[Wire]) -> (Vec<String>, Vec<String>) {
        let moved = (after.iter())
            .filter(|a| {
                !before
                    .iter()
                    .any(|b| b.uuid == a.uuid && b.start == a.start && b.end == a.end)
            })
            .map(|w| w.uuid.to_string())
            .collect();
        let removed = (before.iter())
            .filter(|b| !after.iter().any(|a| a.uuid == b.uuid))
            .map(|w| w.uuid.to_string())
            .collect();
        (moved, removed)
    }

    /// `wire_changes` names the same wires as the naive reading on every
    /// mix of unchanged, moved, removed and new wires.
    #[test]
    fn wire_changes_agrees_with_the_naive_reading() {
        let a = wire_at(1, (0.0, 0.0), (5.0, 0.0));
        let b = wire_at(2, (0.0, 5.0), (5.0, 5.0));
        let c = wire_at(3, (0.0, 9.0), (5.0, 9.0));
        let b_moved = wire_at(2, (0.0, 6.0), (5.0, 6.0));
        let d = wire_at(4, (9.0, 9.0), (9.0, 12.0));
        let tables: [(Vec<Wire>, Vec<Wire>); 7] = [
            (vec![], vec![]),
            (vec![a.clone(), b.clone()], vec![a.clone(), b.clone()]),
            (vec![a.clone(), b.clone()], vec![a.clone(), b_moved.clone()]),
            (vec![a.clone(), b.clone(), c.clone()], vec![a.clone()]),
            (vec![a.clone()], vec![a.clone(), d.clone()]),
            (vec![a.clone(), b.clone()], vec![b_moved, c, d.clone()]),
            (vec![a, b], vec![]),
        ];
        for (before, after) in tables {
            assert_eq!(
                wire_changes(&before, &after),
                naive_wire_changes(&before, &after)
            );
        }
        let (moved, removed) = wire_changes(&[], std::slice::from_ref(&d));
        assert_eq!((moved, removed), (vec![d.uuid.to_string()], vec![]));
    }

    /// Every notice kind answers its kind, what it names (a grip end its
    /// `at`) and its Messages line.
    #[test]
    fn every_fallback_kind_has_its_answer_shape() {
        let pin_dot = RefusedPinDot {
            pin: "R3 pin 2".into(),
            through: Some("VCC".into()),
            other: None,
        };
        let cases = [
            (
                EngineNotice::DraggedWireLeft {
                    held: names(&["R7 pin 1"]),
                },
                json!({"kind": "dragged_wire_left", "names": ["R7 pin 1"]}),
            ),
            (
                EngineNotice::HeldPinsNotJoined {
                    pins: names(&["U1 pin 4"]),
                },
                json!({"kind": "held_pins_not_joined", "names": ["U1 pin 4"]}),
            ),
            (
                EngineNotice::PinDotRefused {
                    pins: vec![pin_dot],
                },
                json!({"kind": "pin_dot_refused", "names": ["R3 pin 2"]}),
            ),
            (
                EngineNotice::PinsLeftBare {
                    pins: vec![BarePin {
                        pin: "C1 pin 1".into(),
                        other_net: Some("GND".into()),
                        was_on: Some("+5V".into()),
                    }],
                },
                json!({"kind": "pins_left_bare", "names": ["C1 pin 1"]}),
            ),
            (
                EngineNotice::MoveRefused {
                    pin: "J1 pin 1".into(),
                    net: Some("GND".into()),
                },
                json!({"kind": "move_refused", "names": ["J1 pin 1"]}),
            ),
            (
                EngineNotice::GripEndLeft {
                    at: Point::new(1.5, -2.0),
                },
                json!({"kind": "grip_end_left", "at": [1.5, -2.0]}),
            ),
            (
                EngineNotice::PinsNotKept {
                    pins: names(&["R1 pin 1", "R1 pin 2"]),
                },
                json!({"kind": "pins_not_kept", "names": ["R1 pin 1", "R1 pin 2"]}),
            ),
        ];
        for (notice, mut expected) in cases {
            let line =
                crate::app::engine_notices::notice_line(&signex_i18n::I18n::en_us(), &notice);
            assert!(!line.is_empty(), "{notice:?}");
            expected["message"] = json!(line);
            assert_eq!(fallback(&notice), expected, "{notice:?}");
        }
    }
}
