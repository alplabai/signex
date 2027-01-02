//! `set_object_position` and `set_object_rotation` (#2418, #2552) with their
//! wire handling as arguments, never read from `UiState` (ADR-0006). A move
//! is the `MoveSelection` a drag commits, so the rubber band and its guard
//! are the drag's; the answer names the wires that changed and every contact
//! the guard could not keep. The Properties rows make the same commands here.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};
use signex_engine::{Command, Engine, EngineNotice};
use signex_types::corner::DragWiringMode;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind, Wire};

use super::edit_sheet::plan_on_edit_sheet;
use super::properties::{coordinate, named_object, unless_locked};
use super::sheet_answer::WordNotice;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadObject, RunShown, SheetAnswer, SheetPlan,
};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// The edit of one object and the wires it may take along.
struct MovedObject {
    command: Command,
    item: SelectedItem,
    /// The sheet's wires before the edit, for the answer. `None` for a wire's
    /// or bus's own end, which takes none along.
    wires: Option<Vec<Wire>>,
}

impl DocumentState {
    /// `set_object_position id=.. at=x,y [keep_wires=..] [wiring=..]
    /// [document=..]`. A wire's or bus's position is its start, and setting
    /// it stretches the start only, the end kept, as the Properties Start row
    /// does (#2640).
    pub(super) fn plan_set_object_position(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_moved_object(call, operands, |sheet, item| {
            let at = coordinate(operands, "at")?;
            let wiring = wiring(operands)?;
            if matches!(item.kind, SelectedKind::Wire | SelectedKind::Bus) {
                return Ok(MovedObject {
                    command: end_command(sheet, item, true, at)?,
                    item,
                    wires: None,
                });
            }
            Ok(MovedObject {
                command: position_command(sheet, item, at, keep_wires(operands), wiring)?,
                item,
                wires: Some(sheet.wires.clone()),
            })
        })
    }

    /// `set_object_rotation id=.. rotation=deg [keep_wires=..] [document=..]`.
    pub(super) fn plan_set_object_rotation(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_moved_object(call, operands, |sheet, item| {
            let Some(OperandValue::Angle(degrees)) = operands.get("rotation") else {
                return Err("operand `rotation` is missing".to_string());
            };
            Ok(MovedObject {
                command: rotation_command(sheet, item, *degrees, keep_wires(operands))?,
                item,
                wires: Some(sheet.wires.clone()),
            })
        })
    }

    /// Plan the move or turn `edit` makes of the object `id` names. A lock is
    /// named after every reason of the operands.
    fn plan_moved_object(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        edit: impl FnOnce(&SchematicSheet, SelectedItem) -> Result<MovedObject, String>,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let MovedObject {
                command,
                item,
                wires,
            } = moved_object(self.engines.get(sheet), operands, edit)?;
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands: vec![command],
                answer: SheetAnswer::Object(ReadObject {
                    item,
                    adds: Box::new(move |sheet, notices, word, answer| {
                        if let Some(before) = wires {
                            add_wire_changes(answer, &before, &sheet.wires, notices, word);
                        }
                    }),
                }),
                shown: RunShown::COMMAND,
                asked: AskedAs::Operands,
                notices: Vec::new(),
            })
        })
    }
}

fn moved_object(
    engine: Option<&Engine>,
    operands: &OperandValues,
    edit: impl FnOnce(&SchematicSheet, SelectedItem) -> Result<MovedObject, String>,
) -> Result<MovedObject, String> {
    let (engine, item) = named_object(engine, operands)?;
    let moved = edit(engine.document(), item)?;
    unless_locked(engine, &moved.command)?;
    Ok(moved)
}

/// The command that puts `item`'s position at `at` (stored mm), its wires
/// following when `keep_wires`, bent by `wiring`.
pub(crate) fn position_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    at: Point,
    keep_wires: bool,
    wiring: DragWiringMode,
) -> Result<Command, String> {
    signex_engine::move_to_command(sheet, &item, at, keep_wires, wiring)
        .ok_or_else(|| "this object has no position to set".to_string())
}

/// The command that turns `item` to `degrees` (stored, counter-clockwise), a
/// part's wires following when `keep_wires`.
pub(crate) fn rotation_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    degrees: f64,
    keep_wires: bool,
) -> Result<Command, String> {
    signex_engine::rotate_to_command(sheet, &item, degrees, keep_wires)
        .ok_or_else(|| "only a part or a label has a rotation to set".to_string())
}

/// The command that puts one end of the wire or bus `item` (its start when
/// `start`) at `to` (stored mm), the other end kept. Refused when the two
/// ends would meet.
pub(crate) fn end_command(
    sheet: &SchematicSheet,
    item: SelectedItem,
    start: bool,
    to: Point,
) -> Result<Command, String> {
    let no_ends = || "only a wire or a bus has ends to set".to_string();
    let (from, end) = signex_engine::run_ends(sheet, &item).ok_or_else(no_ends)?;
    let kept = if start { end } else { from };
    if signex_net::pt_key(&to) == signex_net::pt_key(&kept) {
        return Err("the two ends would meet".to_string());
    }
    signex_engine::run_end_command(sheet, &item, start, to).ok_or_else(no_ends)
}

/// The `keep_wires` operand; left out, wires follow.
fn keep_wires(operands: &OperandValues) -> bool {
    !matches!(operands.get("keep_wires"), Some(OperandValue::Bool(false)))
}

/// The `wiring` operand; left out, `auto`.
fn wiring(operands: &OperandValues) -> Result<DragWiringMode, String> {
    let Some(value) = operands.get("wiring") else {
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

/// Adds `moved_wires` and `removed_wires` (wire ids) to `answer`, and
/// `fallbacks`, the contacts kept as a plain move with the Messages line
/// naming them.
fn add_wire_changes(
    answer: &mut Value,
    before: &[Wire],
    after: &[Wire],
    notices: &[EngineNotice],
    word: &WordNotice,
) {
    let (moved, removed) = wire_changes(before, after);
    answer["moved_wires"] = json!(moved);
    answer["removed_wires"] = json!(removed);
    answer["fallbacks"] = (notices.iter().map(|notice| fallback(notice, word))).collect();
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
fn fallback(notice: &EngineNotice, word: &WordNotice) -> Value {
    let message = word(notice);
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
        EngineNotice::TypedDrawingEditDropped => ("typed_drawing_edit_dropped", Vec::new()),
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
        let word = |notice: &EngineNotice| {
            crate::app::engine_notices::notice_line(&signex_i18n::I18n::en_us(), notice)
        };
        for (notice, mut expected) in cases {
            let line = word(&notice);
            assert!(!line.is_empty(), "{notice:?}");
            expected["message"] = json!(line);
            assert_eq!(fallback(&notice, &word), expected, "{notice:?}");
        }
    }
}
