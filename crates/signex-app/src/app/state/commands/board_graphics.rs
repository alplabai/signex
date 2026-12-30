//! `set_board_graphic` (#2424): one field of a board drawing, as its
//! Properties rows set it, on the board `document` names. X and Y values are
//! read from the board origin with Y up. One undo step through the engine
//! command a field runs, answered with the drawing as JSON.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::graphic as gfx;
use signex_engine::pcb::primitive_edit::{GraphicEdit, graphic_edit_command};
use signex_i18n_ids::{MessageId, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{BoardGraphic, PcbBoard};
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_graphic::{BoardGraphicKind, is_polygon_token, takes_fill, text_from_field};
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::typed_mm::parse_number;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// The fields `set_board_graphic` takes, in the order its error lists them.
const FIELDS: [&str; 13] = [
    "layer",
    "width",
    "start_x",
    "start_y",
    "end_x",
    "end_y",
    "center_x",
    "center_y",
    "radius",
    "text",
    "text_height",
    "filled",
    "end_cap",
];

impl DocumentState {
    /// `set_board_graphic document=<board> id=<uuid> field=<field>
    /// value=<v>`: nothing when the drawing already reads so.
    pub(super) fn plan_set_board_graphic(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let id = text(operands, "id")
            .and_then(|id| Uuid::parse_str(id.trim()).ok())
            .ok_or_else(|| "`id` is a drawing's uuid".to_string())?;
        let (Some(field), Some(value)) = (text(operands, "field"), text(operands, "value")) else {
            let reason = "needs the operands `field` and `value`";
            return Err(reason.to_string().into());
        };
        let graphic =
            gfx::graphic_of(board, id).ok_or_else(|| format!("no drawing {id} on the board"))?;
        let edit = graphic_field(board, graphic, field, value)?;
        let command =
            graphic_edit_command(board, &[id], &edit).map_err(|refusal| refusal.to_string())?;
        let changes = command.is_some();
        let answer = BoardAnswer::read(move |path, engine, _| {
            let Some(graphic) = gfx::graphic_of(engine.board(), id) else {
                return Value::Null;
            };
            let mut answer = graphic_answer(path, graphic, engine.revision());
            answer["changed"] = json!(changes);
            answer
        });
        labelled_edit(&path, board, command, field_label(field), answer)
    }
}

/// The drawing as an answer carries it.
pub(crate) fn graphic_answer(path: &Path, graphic: &BoardGraphic, revision: u64) -> Value {
    json!({
        "document": path.display().to_string(),
        "id": graphic.uuid.to_string(),
        "kind": graphic.kind().map(BoardGraphicKind::id),
        "layer": graphic.layer,
        "revision": revision,
        "graphic": serde_json::to_value(graphic).unwrap_or(Value::Null),
    })
}

/// The edit `field=value` stands for on `graphic`, X and Y read from
/// `board`'s origin. `filled` and `end_cap` are refused where Properties
/// shows no Filled or Ends row for the drawing (#4342), so a command never
/// answers "unchanged" for a setting the drawing cannot take.
fn graphic_field(
    board: &PcbBoard,
    graphic: &BoardGraphic,
    field: &str,
    value: &str,
) -> Result<GraphicEdit, String> {
    let origin = board.options.origin;
    let number =
        || parse_number(value).ok_or_else(|| format!("`{value}` is not a number for `{field}`"));
    Ok(match field.trim() {
        "filled" => filled_field(graphic, value)?,
        "end_cap" => end_cap_field(graphic, value)?,
        "layer" => GraphicEdit::Layer(
            parse_pcb_layer(value.trim())
                .ok_or_else(|| format!("`{value}` is not a board layer name"))?,
        ),
        "width" => GraphicEdit::Width(number()?),
        "start_x" => GraphicEdit::StartX(origin.board_x(number()?)),
        "start_y" => GraphicEdit::StartY(origin.board_y(number()?)),
        "end_x" => GraphicEdit::EndX(origin.board_x(number()?)),
        "end_y" => GraphicEdit::EndY(origin.board_y(number()?)),
        "center_x" => GraphicEdit::CenterX(origin.board_x(number()?)),
        "center_y" => GraphicEdit::CenterY(origin.board_y(number()?)),
        "radius" => GraphicEdit::Radius(number()?),
        "text" => GraphicEdit::Text(text_from_field(value)),
        "text_height" => GraphicEdit::TextHeight(number()?),
        other => {
            return Err(format!(
                "`{other}` is not a drawing field (one of {})",
                FIELDS.join(", ")
            ));
        }
    })
}

/// `filled=true|false` on `graphic`: only a rectangle, circle or polygon off
/// copper and the board outline takes it, as Properties shows its Filled
/// row (#4324, `takes_fill`).
fn filled_field(graphic: &BoardGraphic, value: &str) -> Result<GraphicEdit, String> {
    let on = match value.trim() {
        "true" => true,
        "false" => false,
        other => return Err(format!("`{other}` is not `true` or `false` for `filled`")),
    };
    if takes_fill(&graphic.graphic_type, &graphic.layer) {
        return Ok(GraphicEdit::Filled(on));
    }
    let closed = matches!(
        graphic.kind(),
        Some(BoardGraphicKind::Rectangle | BoardGraphicKind::Circle)
    ) || is_polygon_token(&graphic.graphic_type);
    Err(if closed {
        format!(
            "drawing {} is on {}: a drawing on copper or the board outline is drawn as \
             its outline only, never filled",
            graphic.uuid, graphic.layer
        )
    } else {
        format!(
            "drawing {} is not a closed shape: only a rectangle, circle or polygon can be \
             filled",
            graphic.uuid
        )
    })
}

/// `end_cap=round|square|flat` on `graphic`: only a line has ends, as
/// Properties shows its Ends row (#2575).
fn end_cap_field(graphic: &BoardGraphic, value: &str) -> Result<GraphicEdit, String> {
    let cap = end_cap_named(value)?;
    if graphic.kind() != Some(BoardGraphicKind::Line) {
        return Err(format!(
            "drawing {} is not a line: only a line has an end cap",
            graphic.uuid
        ));
    }
    Ok(GraphicEdit::EndCap(cap))
}

/// The line end a command's `end_cap` names.
pub(super) fn end_cap_named(token: &str) -> Result<EndCap, String> {
    EndCap::from_token(token).ok_or_else(|| {
        let caps: Vec<&str> = EndCap::ALL.iter().map(|cap| cap.token()).collect();
        format!("`{token}` is not an end cap (one of {})", caps.join(", "))
    })
}

/// The catalog name of a drawing field, for the undo label.
fn field_label(field: &str) -> MessageId {
    match field.trim() {
        "layer" => ids::PCB_PRIM_LAYER,
        "start_x" | "start_y" => ids::PCB_PRIM_START,
        "end_x" | "end_y" => ids::PCB_PRIM_END,
        "center_x" | "center_y" => ids::PCB_PRIM_GRAPHIC_CENTER,
        "radius" => ids::PCB_PRIM_GRAPHIC_RADIUS,
        "text" => ids::PCB_PRIM_GRAPHIC_TEXT,
        "text_height" => ids::PCB_PRIM_GRAPHIC_TEXT_HEIGHT,
        "filled" => ids::PCB_PRIM_GRAPHIC_FILLED,
        "end_cap" => ids::PCB_PRIM_ENDS,
        _ => ids::PCB_PRIM_WIDTH,
    }
}
