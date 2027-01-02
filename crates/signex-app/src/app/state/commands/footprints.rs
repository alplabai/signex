//! Board footprints named by uuid or designator and edited in place (#2936):
//! `set_footprint_rotation` and `set_footprint_side`, what the Component
//! view's Rotation and Layer rows set, and `set_footprint_text` (#2368), a
//! designator or comment placed on its own as a drag places it. A locked
//! footprint refuses the whole edit. Points are read from the board origin,
//! Y up. The answer is each footprint, or the text, as the board then holds
//! it.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use pcb_geom::{BoardTextField, FootprintText};
use serde_json::{Value, json};
use signex_engine::pcb::BoardCommand;
use signex_engine::pcb::component::{self, LocationField, RotationSnap};
use signex_engine::pcb::footprint_text_edit::{FootprintTextEdit, footprint_text_command};
use signex_engine::pcb::placement;
use signex_i18n_ids::{MessageId, ids};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::BoardSide;
use signex_types::schematic::HAlign;
use uuid::Uuid;

use super::board::{BoardAnswer, BoardPlan, refused_under};
use super::string_face;
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::parse_number;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// The placement fields `set_footprint_text` takes, in the order its error
/// lists them, before the face fields of `set_board_string` (#4383).
const TEXT_FIELDS: [&str; 5] = ["x", "y", "rotation", "height", "justify"];

/// The face edit `field=value` asks for, read as `set_board_string` reads
/// it; None for a field that is not a face field.
fn face_edit(field: &str, value: &str) -> Option<Result<FootprintTextEdit, String>> {
    use signex_engine::pcb::primitive_edit::TextEdit;
    if !string_face::FIELDS.contains(&field.trim()) {
        return None;
    }
    Some(
        string_face::field_edit(field, value).and_then(|edit| match edit {
            TextEdit::Font(family) => Ok(FootprintTextEdit::Font(family)),
            TextEdit::Bold(on) => Ok(FootprintTextEdit::Bold(on)),
            TextEdit::Italic(on) => Ok(FootprintTextEdit::Italic(on)),
            TextEdit::Inverted(on) => Ok(FootprintTextEdit::Inverted(on)),
            TextEdit::InvertedMargin(mm) => Ok(FootprintTextEdit::InvertedMargin(mm)),
            _ => Err(format!("`{field}` is not a text field")),
        }),
    )
}

/// Every field `set_footprint_text` takes, for its error.
fn every_text_field() -> String {
    TEXT_FIELDS
        .iter()
        .chain(string_face::FIELDS.iter())
        .copied()
        .collect::<Vec<_>>()
        .join(", ")
}

impl DocumentState {
    /// `set_footprint_rotation document=<board> id=<uuid> degrees=<deg>`:
    /// each footprint turned about its own origin. Any angle within ±360 is
    /// taken and stored in 0..360 (#3027). `snap=true` lands it on the board
    /// angle step (#3672); without it, or with the step Off, it is exact.
    pub(super) fn plan_set_footprint_rotation(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(OperandValue::Angle(degrees)) = operands.get("degrees") else {
            let reason = "`set_footprint_rotation` needs the operand `degrees`";
            return Err(not_changed(reason.to_string().into()));
        };
        let snap = match operands.get("snap") {
            Some(OperandValue::Bool(true)) => RotationSnap::BoardStep,
            _ => RotationSnap::Exact,
        };
        let label = ids::PCB_COMPONENT_ROTATION;
        plan_footprints(self, call, operands, label, |board, ids| {
            let field = LocationField::Rotation;
            component::location_commands_snapped(board, ids, field, *degrees, snap)
                .map_err(|refusal| refusal.to_string())
        })
        .map_err(not_changed)
    }

    /// `set_footprint_side document=<board> id=<uuid> side=top|bottom`: each
    /// footprint flipped onto that side.
    pub(super) fn plan_set_footprint_side(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(side) = text(operands, "side").and_then(side_of_id) else {
            let reason = "`side` is `top` or `bottom`";
            return Err(not_changed(reason.to_string().into()));
        };
        let label = ids::PCB_COMPONENT_LAYER;
        plan_footprints(self, call, operands, label, |board, ids| {
            component::side_commands(board, ids, side).map_err(|refusal| refusal.to_string())
        })
        .map_err(not_changed)
    }

    /// `set_footprint_text document=<board> designator=<ref>
    /// text=designator|comment|text<N> field=<field> value=<v>`: one field
    /// of one text; nothing when it already reads so. `text<N>` is a free
    /// text (#4582, `free_texts`).
    pub(super) fn plan_set_footprint_text(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let named = text(operands, "text").unwrap_or_default();
        if let Some(number) = super::free_texts::free_text_number(named) {
            return self.plan_set_free_text(call, operands, number);
        }
        let (path, board) = self.editable_output_board(call, operands)?;
        let which = BoardTextField::of_id(named.trim())
            .ok_or_else(|| "`text` is `designator`, `comment` or `text<N>`".to_string())?;
        let (Some(typed), Some(field), Some(value)) = (
            text(operands, "designator"),
            text(operands, "field"),
            text(operands, "value"),
        ) else {
            let reason = "needs the operands `designator`, `field` and `value`";
            return Err(reason.to_string().into());
        };
        // `-QAC1`, as the designator is shown, names the stored `QAC1` (#1416).
        let designator = self.stored_reference_for(&path, typed);
        let footprint = placement::by_designator(board, designator)?;
        let edit = text_edit(board, footprint, which, field, value)?;
        let command = footprint_text_command(board, footprint, which, edit)
            .map_err(|refusal| refusal.to_string())?;
        let designator = designator.trim().to_string();
        Ok(CommandPlan::Board(BoardPlan {
            commands: command.into_iter().collect(),
            board: path,
            label: None,
            refused_as: None,
            logs_refusal: false,
            notices: Vec::new(),
            answer: BoardAnswer::read(move |path, engine, changed| {
                let text = text_answer(engine.board(), footprint, which, &designator);
                edited(path, text, changed)
            }),
        }))
    }
}

/// `refusal` under the footprint commands' "not changed" line.
pub(super) fn not_changed(refusal: PlanRefusal) -> PlanRefusal {
    refused_under(ids::PCB_FOOTPRINT_COMMAND_REFUSED, refusal)
}

/// Plan the edit `build` makes of the named footprints, in an undo step
/// named `label`.
fn plan_footprints(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    label: MessageId,
    build: impl FnOnce(&PcbBoard, &BTreeSet<Uuid>) -> Result<Vec<BoardCommand>, String>,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.editable_output_board(call, operands)?;
    let footprints = named_footprints(docs, &path, operands)?;
    let commands = build(board, &footprints.iter().copied().collect())?;
    let is_list = operands.contains_key("ids");
    Ok(CommandPlan::Board(BoardPlan {
        board: path,
        commands,
        label: Some(label),
        refused_as: Some(ids::PCB_FOOTPRINT_COMMAND_REFUSED),
        logs_refusal: false,
        notices: Vec::new(),
        answer: footprints_after_run(footprints, is_list),
    }))
}

/// Answers `footprints` as the board holds them after the run: a list when
/// the call named them with `ids`.
pub(super) fn footprints_after_run(footprints: Vec<Uuid>, is_list: bool) -> BoardAnswer {
    BoardAnswer::read(move |path, engine, changed| {
        let board = engine.board();
        let held = if is_list {
            listed(board, &footprints)
        } else {
            footprint_answer(board, footprints[0])
        };
        edited(path, held, changed)
    })
}

/// The footprints the edit names: `ids` (uuids or designators), `id` (a
/// uuid) or `designator`, exactly one of them.
pub(crate) fn named_footprints(
    docs: &DocumentState,
    path: &Path,
    operands: &OperandValues,
) -> Result<Vec<Uuid>, String> {
    let given = ["ids", "id", "designator"]
        .into_iter()
        .filter(|name| operands.contains_key(*name))
        .count();
    if given != 1 {
        return Err("name the footprints once: `id`, `designator` or `ids`".into());
    }
    if let Some(listed) = footprint_ids(docs, path, operands) {
        return listed;
    }
    if let Some(id) = text(operands, "id") {
        let id = Uuid::parse_str(id.trim()).map_err(|_| format!("`id` {id} is not a uuid"))?;
        return Ok(vec![id]);
    }
    let typed = text(operands, "designator").unwrap_or_default();
    footprint_by_designator(docs, path, typed).map(|id| vec![id])
}

/// The footprints `ids` names on the board at `path`, by uuid or by
/// designator, mixed in one list, each once, in the order given; `None` when
/// `ids` was not given. An all-uuid list is taken as given, as before
/// designators were read.
pub(crate) fn footprint_ids(
    docs: &DocumentState,
    path: &Path,
    operands: &OperandValues,
) -> Option<Result<Vec<Uuid>, String>> {
    match operands.get("ids")? {
        OperandValue::Targets(ids) => Some(Ok(ids.clone())),
        OperandValue::Text(text) => Some(resolved(docs, path, text)),
        _ => Some(Err("`ids` lists footprints by uuid or designator".into())),
    }
}

/// The one footprint of the board at `path` whose designator is `typed`, as
/// the board shows it (`-QAC1` names the stored `QAC1`, #1416). Refused for
/// one no footprint carries and one several share, naming their uuids.
pub(crate) fn footprint_by_designator(
    docs: &DocumentState,
    path: &Path,
    typed: &str,
) -> Result<Uuid, String> {
    let designator = docs.stored_reference_for(path, typed);
    let board = docs.pcb_board(path).ok_or("the board is not open")?;
    placement::by_designator(board, designator)
}

/// Each comma part of `text`: a uuid as itself, anything else a designator
/// of the board's footprints.
fn resolved(docs: &DocumentState, path: &Path, text: &str) -> Result<Vec<Uuid>, String> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let id = match Uuid::parse_str(part) {
            Ok(id) => id,
            Err(_) => {
                footprint_by_designator(docs, path, part).map_err(|why| format!("`ids`: {why}"))?
            }
        };
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The side as the operand and the answer write it.
fn side_id(side: BoardSide) -> &'static str {
    match side {
        BoardSide::Top => "top",
        BoardSide::Bottom => "bottom",
    }
}

fn side_of_id(text: &str) -> Option<BoardSide> {
    [BoardSide::Top, BoardSide::Bottom]
        .into_iter()
        .find(|side| side_id(*side) == text.trim())
}

/// `answer` with the board's path and whether the run changed it.
fn edited(path: &Path, mut answer: Value, changed: bool) -> Value {
    answer["document"] = json!(path.display().to_string());
    answer["changed"] = json!(changed);
    answer
}

/// The footprints `ids` names, as an answer lists them.
fn listed(board: &PcbBoard, ids: &[Uuid]) -> Value {
    let footprints: Vec<Value> = ids.iter().map(|id| footprint_answer(board, *id)).collect();
    json!({ "footprints": footprints })
}

/// One footprint as the answer carries it, in the board's own frame.
pub(crate) fn footprint_answer(board: &PcbBoard, id: Uuid) -> Value {
    let Some(fp) = board.footprints.iter().find(|fp| fp.uuid == id) else {
        return Value::Null;
    };
    let at = board.options.origin.to_user(fp.position);
    json!({
        "id": fp.uuid,
        "designator": fp.reference,
        "position": {"x": at.x, "y": at.y},
        "rotation": fp.rotation,
        "side": side_id(component::side_of(fp)),
    })
}

/// The text `which` of `footprint` on `board`, where it can be placed.
fn placed_text(board: &PcbBoard, footprint: Uuid, which: BoardTextField) -> Option<FootprintText> {
    let fp = board.footprints.iter().find(|fp| fp.uuid == footprint)?;
    pcb_geom::footprint_text(fp, which)?.ok()
}

/// The edit `field=value` stands for on the text `which` of `footprint`; X
/// and Y are read from the board's origin, the other axis kept.
fn text_edit(
    board: &PcbBoard,
    footprint: Uuid,
    which: BoardTextField,
    field: &str,
    value: &str,
) -> Result<FootprintTextEdit, String> {
    if let Some(edit) = face_edit(field, value) {
        return edit;
    }
    let origin = board.options.origin;
    let number =
        || parse_number(value).ok_or_else(|| format!("`{value}` is not a number for `{field}`"));
    let at = || {
        placed_text(board, footprint, which)
            .map(|text| text.placement.anchor.to_mm())
            .ok_or_else(|| format!("the component has no {} text", which.id()))
    };
    Ok(match field.trim() {
        "x" => FootprintTextEdit::At(Point::new(origin.board_x(number()?), at()?.y)),
        "y" => FootprintTextEdit::At(Point::new(at()?.x, origin.board_y(number()?))),
        "rotation" => FootprintTextEdit::Rotation(number()?),
        "height" => FootprintTextEdit::Height(number()?),
        "justify" => FootprintTextEdit::Justify(
            justify_of(value)
                .ok_or_else(|| "`justify` is `left`, `center` or `right`".to_string())?,
        ),
        other => {
            return Err(format!(
                "`{other}` is not a text field (one of {})",
                every_text_field()
            ));
        }
    })
}

/// The text as an answer carries it, with the footprint's `designator`.
fn text_answer(
    board: &PcbBoard,
    footprint: Uuid,
    which: BoardTextField,
    designator: &str,
) -> Value {
    let Some(text) = placed_text(board, footprint, which) else {
        return json!({ "designator": designator });
    };
    let at = board.options.origin.to_user(text.placement.anchor.to_mm());
    json!({
        "text": which.id(),
        "value": text.content,
        "x": at.x,
        "y": at.y,
        "rotation": text.placement.rotation_deg,
        "height": text.size_mm,
        "justify": justify_id(text.justify),
        "mirrored": text.placement.mirrored,
        "layer": signex_types::format::pcb_layer_token(text.layer),
        "face": serde_json::to_value(&text.face).unwrap_or(Value::Null),
        "designator": designator,
    })
}

fn justify_id(justify: HAlign) -> &'static str {
    match justify {
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
    }
}

fn justify_of(value: &str) -> Option<HAlign> {
    [HAlign::Left, HAlign::Center, HAlign::Right]
        .into_iter()
        .find(|j| justify_id(*j) == value.trim())
}
