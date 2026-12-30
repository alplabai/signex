//! The free pad, string and arc of a board (#2373, #4418): `add_board_pad`,
//! `add_board_string` and `add_board_arc`, and the builders these commands,
//! the tools' clicks and their previews share, so a command given the values
//! of a click makes the same object. A command starts from the board's own
//! values, never from what the person set in a tool's form.

use serde_json::Value;
use signex_commands::reply::{BoardObjectReply, reply_data};
use signex_engine::pcb::{BoardCommandError, BoardItem, draw};
use signex_i18n_ids::{Translatable, ids};
use signex_types::object_id::IdSource as _;
use signex_types::pcb::{BoardText, Pad, PadNet, PadShape, PcbBoard, Point};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_end_cap::EndCap;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use super::board::{BoardAnswer, labelled_edit};
use super::board_areas::named_net;
use super::board_graphics::end_cap_named;
use super::board_items::pad_shape_named;
use super::board_operands::{board_layer, board_point, from_origin, length, missing, turn};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_mm::operand_mm;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::mm_points;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

/// What a new free pad is given; the rest is the default pad's.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PadSpec {
    pub(crate) designator: Option<String>,
    pub(crate) shape: Option<PadShape>,
    pub(crate) size_x_mm: Option<f64>,
    pub(crate) size_y_mm: Option<f64>,
    pub(crate) hole_mm: Option<f64>,
    pub(crate) rotation: Option<f64>,
    /// 0 is no net; `None` the net of the copper under the pad.
    pub(crate) net: Option<u32>,
}

/// What a new board string is given.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StringSpec {
    pub(crate) text: String,
    pub(crate) height_mm: Option<f64>,
    pub(crate) rotation: Option<f64>,
}

/// What a new track arc is given; `None` follows the board.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct ArcSpec {
    pub(crate) width_mm: Option<f64>,
    /// A copper arc's net; 0 is no net.
    pub(crate) net: Option<u32>,
    pub(crate) end_cap: EndCap,
}

/// The free pad at `at` on `board` for `layer`: a surface pad on the top or
/// bottom copper, else through-hole (Caner 2026-11-21).
pub(crate) fn new_pad(
    board: &PcbBoard,
    id: Uuid,
    at: Point,
    layer: PcbLayer,
    spec: &PadSpec,
) -> Pad {
    let number = spec.designator.clone().unwrap_or_else(|| "1".into());
    let mut pad = draw::new_free_pad_on(board, id, at, number, layer);
    if let Some(shape) = spec.shape {
        pad.shape = shape;
    }
    pad.size.x = spec.size_x_mm.unwrap_or(pad.size.x);
    pad.size.y = spec.size_y_mm.unwrap_or(pad.size.y);
    pad.rotation = spec.rotation.unwrap_or(pad.rotation);
    if let (Some(hole), Some(drill)) = (spec.hole_mm, pad.drill.as_mut()) {
        drill.diameter = hole;
    }
    match spec.net {
        Some(0) => pad.net = None,
        Some(number) => {
            let name = net_name(board, number).unwrap_or_default();
            pad.net = Some(PadNet { number, name });
        }
        None => {}
    }
    pad
}

/// The string at `at` on `layer`; `None` on a layer that takes no text.
pub(crate) fn new_string(
    id: Uuid,
    at: Point,
    layer: PcbLayer,
    spec: StringSpec,
) -> Option<BoardText> {
    let mut text = draw::new_text(id, at, layer, spec.text)?;
    text.font_size = spec.height_mm.unwrap_or(text.font_size);
    text.rotation = spec.rotation.unwrap_or(text.rotation);
    Some(text)
}

/// The arc through `points` (start, a point on it, end) on `layer`; `None`
/// when they make no arc.
pub(crate) fn new_arc(
    board: &PcbBoard,
    id: Uuid,
    points: (Point, Point, Point),
    layer: PcbLayer,
    spec: ArcSpec,
) -> Option<TrackArc> {
    let width = spec
        .width_mm
        .unwrap_or_else(|| draw::default_track_width(board));
    let mut arc = draw::new_arc(board, id, points, layer, width)?;
    if let Some(net) = spec.net.filter(|_| layer.is_copper()) {
        arc.net = net;
    }
    arc.end_cap = spec.end_cap;
    Some(arc)
}

fn net_name(board: &PcbBoard, number: u32) -> Option<String> {
    let net = board.nets.iter().find(|net| net.number == number)?;
    Some(net.name.clone())
}

impl DocumentState {
    /// `add_board_pad document=<board> at=x,y layer=<layer> [designator=..]
    /// [shape=..] [size=x,y] [hole=..] [degrees=..] [net=..]`.
    pub(super) fn plan_add_board_pad(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let at = board_point(board, operands, "at")?;
        let layer = board_layer(board, operands)?;
        let spec = pad_spec(board, layer, operands)?;
        let pad = new_pad(board, (&call.ids).next_id(), at, layer, &spec);
        check_pad(&pad)?;
        let reply = BoardObjectReply {
            document: path.display().to_string(),
            id: pad.uuid.to_string(),
            kind: "pad".to_string(),
            layers: pad.layers.clone(),
            net: pad.net.as_ref().map(|net| net.name.clone()),
            revision: 0,
        };
        let item = BoardItem::FreePad(pad);
        labelled_edit(
            &path,
            board,
            [draw::place_item(item)],
            ids::PCB_TOOL_PAD,
            added(reply),
        )
    }

    /// `add_board_string document=<board> at=x,y layer=<layer> text=..
    /// [font_size=..] [degrees=..]`.
    pub(super) fn plan_add_board_string(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let at = board_point(board, operands, "at")?;
        let layer = board_layer(board, operands)?;
        let words = text(operands, "text").ok_or_else(|| missing("text"))?;
        if words.trim().is_empty() {
            let reason = "`text` is empty, and an empty string shows nothing on the board";
            return Err(reason.to_string().into());
        }
        let spec = StringSpec {
            text: words.to_string(),
            height_mm: length(operands, "font_size"),
            rotation: turn(operands),
        };
        let string = new_string((&call.ids).next_id(), at, layer, spec).ok_or_else(|| {
            format!(
                "`{}` takes no string; name a copper, silkscreen, mechanical or \
                 documentation layer",
                text(operands, "layer").unwrap_or_default()
            )
        })?;
        let reply = BoardObjectReply {
            document: path.display().to_string(),
            id: string.uuid.to_string(),
            kind: "string".to_string(),
            layers: vec![string.layer.clone()],
            net: None,
            revision: 0,
        };
        labelled_edit(
            &path,
            board,
            [draw::place_text(string)],
            ids::PCB_TOOL_STRING,
            added(reply),
        )
    }

    /// `add_board_arc document=<board> layer=<layer> start=x,y through=x,y
    /// end=x,y [width=..] [net=..] [end_cap=..]`.
    pub(super) fn plan_add_board_arc(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.editable_output_board(call, operands)?;
        let layer = board_layer(board, operands)?;
        let points = (
            board_point(board, operands, "start")?,
            through_point(board, operands)?,
            board_point(board, operands, "end")?,
        );
        let spec = arc_spec(board, layer, operands)?;
        let arc = new_arc(board, (&call.ids).next_id(), points, layer, spec)
            .ok_or_else(|| PlanRefusal::Named(Translatable::new(ids::PCB_TOOL_NO_ARC)))?;
        let reply = BoardObjectReply {
            document: path.display().to_string(),
            id: arc.uuid.to_string(),
            kind: "arc".to_string(),
            layers: vec![arc.layer.clone()],
            net: (arc.net != 0).then(|| net_name(board, arc.net)).flatten(),
            revision: 0,
        };
        let item = BoardItem::Arc(arc);
        labelled_edit(
            &path,
            board,
            [draw::place_item(item)],
            ids::PCB_TOOL_ARC,
            added(reply),
        )
    }
}

/// `reply` with the revision the run left.
fn added(reply: BoardObjectReply) -> BoardAnswer {
    BoardAnswer::read(move |_, engine, _| {
        let revision = engine.revision();
        reply_data(&BoardObjectReply { revision, ..reply }).unwrap_or(Value::Null)
    })
}

/// The pad the operands describe. What the pad on `layer` would not show is
/// refused.
fn pad_spec(
    board: &PcbBoard,
    layer: PcbLayer,
    operands: &OperandValues,
) -> Result<PadSpec, PlanRefusal> {
    let hole_mm = length(operands, "hole");
    let surface = matches!(
        layer,
        PcbLayer::Copper(CopperLayer::Top | CopperLayer::Bottom)
    );
    if surface && hole_mm.is_some() {
        return Err(
            "a pad on the top or bottom copper is a surface pad without a hole; name \
                    another layer for a through-hole pad"
                .to_string()
                .into(),
        );
    }
    let shape = (text(operands, "shape").map(pad_shape_named)).transpose()?;
    if matches!(shape, Some(PadShape::Trapezoid | PadShape::Custom)) {
        return Err(
            "a trapezoid or custom pad needs its delta or corners, which this command does not \
             take"
                .to_string()
                .into(),
        );
    }
    let size = pad_size(operands)?;
    Ok(PadSpec {
        designator: text(operands, "designator").map(|name| name.trim().to_string()),
        shape,
        size_x_mm: size.map(|size| size.x),
        size_y_mm: size.map(|size| size.y),
        hole_mm,
        rotation: turn(operands),
        net: named_net(board, operands)?,
    })
}

/// The operand `size`, both sides above zero.
fn pad_size(operands: &OperandValues) -> Result<Option<Point>, String> {
    match operands.get("size") {
        None => Ok(None),
        Some(OperandValue::Point(x, y)) if *x > 0.0 && *y > 0.0 => Ok(Some(Point::new(*x, *y))),
        Some(_) => Err("`size` is the pad's width and height in mm, both above zero".to_string()),
    }
}

/// A round pad has one size, and a hole fits inside its pad, as in
/// Properties.
fn check_pad(pad: &Pad) -> Result<(), String> {
    if pad.shape == PadShape::Circle && pad.size.x != pad.size.y {
        return Err("a circle pad is as wide as it is high; use `shape=oval`".to_string());
    }
    let hole = pad.drill.as_ref().map_or(0.0, |drill| drill.diameter);
    let diameter = pad.size.x.min(pad.size.y);
    if hole > diameter {
        return Err(BoardCommandError::HoleTooLarge { hole, diameter }.to_string());
    }
    Ok(())
}

/// The one point `through` gives.
fn through_point(board: &PcbBoard, operands: &OperandValues) -> Result<Point, PlanRefusal> {
    let raw = text(operands, "through").ok_or_else(|| missing("through"))?;
    match mm_points(raw).as_deref() {
        Some(&[point]) => from_origin(board, point),
        _ => Err(format!("`through` is one point x,y in mm on the arc, not `{raw}`").into()),
    }
}

fn arc_spec(
    board: &PcbBoard,
    layer: PcbLayer,
    operands: &OperandValues,
) -> Result<ArcSpec, PlanRefusal> {
    let net = named_net(board, operands)?;
    if net.is_some() && !layer.is_copper() {
        let reason = "only an arc on a copper layer has a net";
        return Err(reason.to_string().into());
    }
    let end_cap = (text(operands, "end_cap").map(end_cap_named)).transpose()?;
    Ok(ArcSpec {
        width_mm: width(operands)?,
        net,
        end_cap: end_cap.unwrap_or_default(),
    })
}

/// The operand `width`, a line's width in mm.
pub(super) fn width(operands: &OperandValues) -> Result<Option<f64>, String> {
    text(operands, "width")
        .map(|raw| {
            operand_mm(raw).ok_or_else(|| format!("`width` is in mm and above zero, not `{raw}`"))
        })
        .transpose()
}
