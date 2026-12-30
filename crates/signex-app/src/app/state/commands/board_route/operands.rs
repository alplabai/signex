//! The operands of the route commands, the via and the footprint move,
//! read. Points count from the board origin with Y up; a route's or a via's
//! point also takes a pad as `<designator>.<pad>`.

use signex_engine::pcb::route::{GlossEffort, LoopRemoval, RouteGloss, RouteMode};
use signex_i18n_ids::{Arg, MessageId, Translatable, ids};
use signex_types::corner::{CornerMode, CornerRule};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_stack::board_copper_layers;

use super::order::RouteOrder;
use super::route_tool::RouteTool;
use super::via::{VIA_TOOL, ViaOrder};
use crate::app::core::operand_mm::operand_mm;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::{mm_points, storable_point};
use crate::app::state::commands::board_layers::{board_copper_layer, board_copper_names};
use crate::app::state::queries::{flag, text};

/// Why the tool named `tool` did nothing: `why` after the tool's name, as the
/// click's Messages line says it.
pub(crate) fn tool_refusal(tool: MessageId, why: impl Into<Arg>) -> Translatable {
    Translatable::new(ids::PCB_ROUTE_REFUSED)
        .arg("tool", Translatable::new(tool))
        .arg("why", why)
}

/// The route the operands of `tool` ask for on `board`.
pub(super) fn route_order(
    board: &PcbBoard,
    operands: &OperandValues,
    tool: RouteTool,
) -> Result<RouteOrder, Translatable> {
    let refuse = |why: Translatable| tool_refusal(tool.name(), why);
    let mut points = vec![board_point(board, operands, "start").map_err(refuse)?];
    points.extend(through(board, operands).map_err(refuse)?);
    points.push(board_point(board, operands, "end").map_err(refuse)?);
    let layer = (text(operands, "layer").map(|name| board_copper_layer(board, name)))
        .transpose()
        .map_err(refuse)?;
    let width_mm = (text(operands, "width").map(|value| length("width", value)))
        .transpose()
        .map_err(refuse)?;
    let net = (text(operands, "net").map(|name| net_number(board, name)))
        .transpose()
        .map_err(refuse)?;
    let nets = match text(operands, "nets") {
        Some(names) => net_list(board, names).map_err(refuse)?,
        None => Vec::new(),
    };
    // Left out, the tool's own default: a straight leg, then a 45° one
    // (#3495), so a run from operands is the clicked run.
    let corner = (text(operands, "corner").map(corner_rule))
        .transpose()
        .map_err(refuse)?
        .unwrap_or(CornerRule::BOARD_ROUTING_DEFAULT);
    let mode = (text(operands, "mode").map(route_mode))
        .transpose()
        .map_err(refuse)?
        .unwrap_or_default();
    let loops = loop_operands(operands, tool).map_err(refuse)?;
    let gloss = gloss_operands(operands, tool).map_err(refuse)?;
    Ok(RouteOrder {
        tool,
        points,
        layer,
        width_mm,
        net,
        nets,
        corner,
        mode,
        loops,
        gloss,
        dry_run: flag(operands, "dry_run").unwrap_or_default(),
    })
}

/// How the order glosses (#3498): `gloss_route` and `gloss_pushed`, each
/// `off`, `weak` or `strong`, off unless given, never the person's
/// setting. Track never glosses and refuses them.
fn gloss_operands(operands: &OperandValues, tool: RouteTool) -> Result<RouteGloss, Translatable> {
    let names = ["gloss_route", "gloss_pushed"];
    if tool == RouteTool::Track && names.iter().any(|name| operands.contains_key(*name)) {
        return Err(Translatable::new(ids::ROUTE_PAGE_GLOSS_TRACK));
    }
    let effort = |name: &'static str| match operands.get(name) {
        None => Ok(GlossEffort::Off),
        Some(OperandValue::Text(text)) => GlossEffort::from_token(text)
            .ok_or_else(|| Translatable::new(ids::ROUTE_PAGE_GLOSS_EFFORT).arg("operand", name)),
        Some(_) => Err(Translatable::new(ids::ROUTE_PAGE_GLOSS_EFFORT).arg("operand", name)),
    };
    Ok(RouteGloss {
        route: effort("gloss_route")?,
        pushed: effort("gloss_pushed")?,
    })
}

/// The operands that name loop removal (#3498).
const LOOP_OPERANDS: [&str; 3] = ["remove_loops", "loop_vias", "net_antennas"];

/// What the order's own operands ask loop removal to do: each off unless
/// given, never the person's switches (an agent or script passes them on
/// each call). Track takes none of them: it never removes a loop.
pub(crate) fn loop_operands(
    operands: &OperandValues,
    tool: RouteTool,
) -> Result<LoopRemoval, Translatable> {
    let given = |name: &str| operands.contains_key(name);
    if tool == RouteTool::Track && LOOP_OPERANDS.iter().any(|name| given(name)) {
        return Err(Translatable::new(ids::ROUTE_PAGE_LOOPS_TRACK));
    }
    let on = |name: &'static str| on_off(name, operands.get(name));
    Ok(LoopRemoval {
        remove: on("remove_loops")?,
        with_vias: on("loop_vias")?,
        net_antennas: on("net_antennas")?,
    })
}

/// A switch operand's value: off when left out; `on` or `true`, `off` or
/// `false` as text, or a value already typed as a flag (as `dry_run` is),
/// so a typed `true` is never read as left out. Anything else is refused.
fn on_off(operand: &'static str, value: Option<&OperandValue>) -> Result<bool, Translatable> {
    let refused = || Translatable::new(ids::ROUTE_PAGE_LOOPS_ON_OFF).arg("operand", operand);
    match value {
        None => Ok(false),
        Some(OperandValue::Bool(on)) => Ok(*on),
        Some(OperandValue::Text(text)) => match text.trim() {
            "on" | "true" => Ok(true),
            "off" | "false" => Ok(false),
            _ => Err(refused()),
        },
        Some(_) => Err(refused()),
    }
}

/// The via the operands of `place_board_via` ask for on `board`.
pub(super) fn via_order(
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<ViaOrder, Translatable> {
    let refuse = |why: Translatable| tool_refusal(VIA_TOOL, why);
    let at = board_point(board, operands, "at").map_err(refuse)?;
    let net = (text(operands, "net").map(|name| net_number(board, name)))
        .transpose()
        .map_err(refuse)?;
    let span = (text(operands, "layers").map(|names| via_span(board, names)))
        .transpose()
        .map_err(refuse)?;
    let size = |name: &'static str| {
        text(operands, name)
            .map(|value| length(name, value))
            .transpose()
            .map_err(refuse)
    };
    Ok(ViaOrder {
        at,
        net,
        span,
        diameter_mm: size("via_diameter")?,
        drill_mm: size("via_drill")?,
        dry_run: flag(operands, "dry_run").unwrap_or_default(),
    })
}

/// The board point the operand `name` gives: a coordinate from the board
/// origin with Y up, or the centre of the pad `<designator>.<pad>`.
fn board_point(
    board: &PcbBoard,
    operands: &OperandValues,
    name: &str,
) -> Result<Point, Translatable> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => {
            storable_point(board.options.origin.from_user(Point::new(*x, *y)))
        }
        Some(OperandValue::PinRef { designator, pin }) => pad_point(board, designator, pin),
        _ => Err(Translatable::new(ids::PCB_ROUTE_ORDER_POINTS)),
    }
}

/// The centre of the one pad `pin` of the part `designator`.
fn pad_point(board: &PcbBoard, designator: &str, pin: &str) -> Result<Point, Translatable> {
    let label = format!("{designator}.{pin}");
    let hits: Vec<_> = (board.footprints.iter())
        .filter(|footprint| footprint.reference == designator)
        .flat_map(|footprint| {
            (footprint.pads.iter())
                .filter(|pad| pad.number == pin)
                .map(move |pad| (footprint, pad))
        })
        .collect();
    match hits[..] {
        [(footprint, pad)] => pcb_geom::pad_world_center(footprint, pad)
            .map(|centre| centre.to_mm())
            .map_err(|_| Translatable::new(ids::PCB_ROUTE_ORDER_PAD).arg("pad", label)),
        [] => Err(Translatable::new(ids::PCB_ROUTE_ORDER_PAD).arg("pad", label)),
        _ => Err(Translatable::new(ids::PCB_ROUTE_ORDER_PAD_MANY).arg("pad", label)),
    }
}

/// The corners `through` lists, `x,y;x,y`, as board points.
fn through(board: &PcbBoard, operands: &OperandValues) -> Result<Vec<Point>, Translatable> {
    let Some(list) = text(operands, "through").filter(|list| !list.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let origin = board.options.origin;
    let points = mm_points(list).ok_or_else(|| Translatable::new(ids::PCB_ROUTE_ORDER_POINTS))?;
    points
        .into_iter()
        .map(|p| storable_point(origin.from_user(p)))
        .collect()
}

/// The two copper layers of the board a via joins, `TopCopper,Inner2Copper`.
fn via_span(board: &PcbBoard, names: &str) -> Result<(CopperLayer, CopperLayer), Translatable> {
    let copper = board_copper_layers(&board.layers);
    let layers: Option<Vec<CopperLayer>> = (names.split(','))
        .map(|name| parse_pcb_layer(name.trim()).and_then(PcbLayer::copper))
        .collect();
    match layers.as_deref() {
        Some(&[a, b]) if a != b && copper.contains(&a) && copper.contains(&b) => Ok((a, b)),
        _ => {
            Err(Translatable::new(ids::PCB_ROUTE_ORDER_SPAN)
                .arg("layers", board_copper_names(board)))
        }
    }
}

/// A length in mm above zero that the board file can store (#2985): a
/// size past its range would make every later Save fail.
fn length(operand: &'static str, value: &str) -> Result<f64, Translatable> {
    operand_mm(value)
        .ok_or_else(|| Translatable::new(ids::PCB_ROUTE_ORDER_LENGTH).arg("operand", operand))
}

/// The number of the board net named `name`.
fn net_number(board: &PcbBoard, name: &str) -> Result<u32, Translatable> {
    (board.nets.iter())
        .find(|net| net.name == name)
        .map(|net| net.number)
        .ok_or_else(|| Translatable::new(ids::BOARD_NET_UNKNOWN).arg("net", name.to_string()))
}

/// The nets `names` lists, comma separated, each once; two or more.
fn net_list(board: &PcbBoard, names: &str) -> Result<Vec<u32>, Translatable> {
    let mut nets = Vec::new();
    for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        let net = net_number(board, name)?;
        if !nets.contains(&net) {
            nets.push(net);
        }
    }
    if nets.len() < 2 {
        return Err(Translatable::new(ids::PCB_ROUTE_ORDER_NETS));
    }
    Ok(nets)
}

/// How each leg bends: a corner mode as `route_options` names it (`90`,
/// `45_start`, `45_end`, `any_angle`; #4105), or `free` for any angle.
pub(crate) fn corner_rule(name: &str) -> Result<CornerRule, Translatable> {
    let mode = match CornerMode::from_token(name) {
        Some(mode) => mode,
        None if name.trim() == "free" => CornerMode::FreeAngle,
        None => return Err(Translatable::new(ids::PCB_ROUTE_ORDER_CORNER)),
    };
    Ok(CornerRule {
        mode,
        is_flipped: false,
    })
}

fn route_mode(name: &str) -> Result<RouteMode, Translatable> {
    match name.trim() {
        "walkaround" => Ok(RouteMode::Walkaround),
        "shove" => Ok(RouteMode::Shove),
        _ => Err(Translatable::new(ids::PCB_ROUTE_ORDER_MODE)),
    }
}
