//! `add_board_graphic` and `set_board_graphic` (#2424): a drawing as the
//! Graphics tools make it, and one field of a drawing as its Properties rows
//! set it, on the board `document` names. X and Y values are read from the
//! board origin with Y up. One undo step through the engine command a click
//! or a field runs, answered with the drawing as JSON.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::graphic as gfx;
use signex_engine::pcb::primitive_edit::{GraphicEdit, graphic_edit_command};
use signex_i18n_ids::{MessageId, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::object_id::IdSource;
use signex_types::pcb::{BoardGraphic, PcbBoard, Point};
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_graphic::{
    BoardGraphicKind, is_polygon_token, takes_board_graphics, takes_fill, text_from_field,
};
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::{OperandValue, OperandValues};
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
    /// `add_board_graphic document=<board> kind=<kind> layer=<layer>
    /// [at=x,y] [start=x,y] [end=x,y] [text=<t>]`: one drawing. The window
    /// gives a `layer` or `text` left out (`command/window_values.rs`); here
    /// a missing one is refused.
    pub(super) fn plan_add_board_graphic(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let kind = graphic_kind(operands)?;
        let layer = graphic_layer(kind, operands)?;
        // The project's drawing defaults, not the person's tool form (#2876).
        let defaults = self.board_drawing_defaults_for(&path);
        let style = gfx::GraphicStyle {
            layer,
            width_mm: defaults.width_mm,
        };
        let id = (&call.ids).next_id();
        let point = |name| graphic_point(board, kind, operands, name);
        let drawing = match kind {
            BoardGraphicKind::Line => gfx::new_line(id, point("start")?, point("end")?, style),
            BoardGraphicKind::Arc => {
                gfx::new_arc(id, point("at")?, point("start")?, point("end")?, style)
            }
            BoardGraphicKind::Circle => gfx::new_circle(id, point("at")?, point("end")?, style),
            BoardGraphicKind::Rectangle => {
                gfx::new_rectangle(id, point("start")?, point("end")?, style)
            }
            BoardGraphicKind::TextFrame => {
                let body = text(operands, "text").ok_or_else(|| needs(kind, "text"))?;
                let (a, b) = (point("start")?, point("end")?);
                let height = defaults.text_height_mm;
                gfx::new_text_frame(id, a, b, style, text_from_field(body), height)
            }
        };
        let drawing = drawing.ok_or_else(|| format!("the points make no {}", kind.id()))?;
        let command = gfx::place_graphic(drawing);
        let answer = BoardAnswer::read(move |path, engine, _| {
            gfx::graphic_of(engine.board(), id).map_or(Value::Null, |graphic| {
                graphic_answer(path, graphic, engine.revision())
            })
        });
        labelled_edit(&path, board, [command], graphic_name(kind), answer)
    }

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

/// `kind`: the kind of drawing.
fn graphic_kind(operands: &OperandValues) -> Result<BoardGraphicKind, String> {
    text(operands, "kind")
        .and_then(BoardGraphicKind::from_id)
        .ok_or_else(|| {
            let kinds: Vec<&str> = BoardGraphicKind::ALL.iter().map(|k| k.id()).collect();
            format!("`kind` is one of {}", kinds.join(", "))
        })
}

/// `layer`: a layer a drawing goes on.
fn graphic_layer(kind: BoardGraphicKind, operands: &OperandValues) -> Result<PcbLayer, String> {
    let token = text(operands, "layer").ok_or_else(|| needs(kind, "layer"))?;
    let layer = parse_pcb_layer(token.trim())
        .ok_or_else(|| format!("`{token}` is not a board layer name"))?;
    if !takes_board_graphics(layer) {
        return Err(
            "a drawing goes on any layer but a keep-out; name one with `layer`".to_string(),
        );
    }
    Ok(layer)
}

/// The point `name`, read from the origin of `board`.
fn graphic_point(
    board: &PcbBoard,
    kind: BoardGraphicKind,
    operands: &OperandValues,
    name: &str,
) -> Result<Point, String> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Ok(board.options.origin.from_user(Point::new(*x, *y))),
        _ => Err(needs(kind, name)),
    }
}

/// Why a drawing of `kind` without the operand `name` is not made.
fn needs(kind: BoardGraphicKind, name: &str) -> String {
    format!("a {} needs the operand `{name}`", kind.id())
}

/// The name of the tool that draws `kind`, and of its undo step.
pub(crate) fn graphic_name(kind: BoardGraphicKind) -> MessageId {
    match kind {
        BoardGraphicKind::Line => ids::PCB_TOOL_LINE,
        BoardGraphicKind::Arc => ids::PCB_TOOL_GRAPHIC_ARC,
        BoardGraphicKind::Circle => ids::PCB_TOOL_FULL_CIRCLE,
        BoardGraphicKind::Rectangle => ids::PCB_TOOL_RECTANGLE,
        BoardGraphicKind::TextFrame => ids::PCB_TOOL_TEXT_FRAME,
    }
}

/// The drawing as an answer carries it.
fn graphic_answer(path: &Path, graphic: &BoardGraphic, revision: u64) -> Value {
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
