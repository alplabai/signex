//! The routing tools and the Via tool from their operands (#2470): what the
//! command line runs to route a board net by net through the interactive
//! router, on the board `document` names. The points count from the board
//! origin with Y up; a point also takes a pad as `<designator>.<pad>`. The
//! route is planned and landed by `handlers::pcb_tool::route_order` as one
//! undo step, and answered with the tracks, vias and pads it made and the
//! DRC findings that copper made (`copper_findings`), once that check lands
//! off the UI thread (#4114). See `docs/CLI.md`, "Routing a board".

use std::collections::BTreeSet;
use std::path::Path;

use iced::Task;
use serde_json::{Value, json};
use signex_engine::pcb::route::{
    GlossEffort, LoopRemoval, PadAt, RouteGloss, RouteMode, pads_touched,
};
use signex_i18n::{Translatable, ids};
use signex_types::corner::{CornerMode, CornerRule};
use signex_types::format::{mm_as_stored_nm, parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::{PcbBoard, Point, Segment, Via};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_stack::board_copper_layers;
use uuid::Uuid;

use super::board_layers::{board_copper_layer, board_copper_names};
use super::copper_findings::{self, CheckFailure, CheckedAnswer, CopperCheck};
use super::operand_handlers::refused;
use super::operand_mm::operand_mm;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::agent::CheckedEdit;
use crate::app::handlers::pcb_tool::{
    NetOrder, RouteCheck, RouteLanded, RouteMade, RouteOrder, ViaLanded, ViaOrder, tool_refusal,
};
use crate::app::pcb_tools::BoardPlaceTool;
use crate::keymap::AppCommandId;

use super::Ran;

fn disabled(reason: Translatable) -> Ran {
    (CommandOutcome::Disabled { reason }, Task::none())
}

/// `place_board_track document=.. start=.. end=.. [through=..] [layer=..]
/// [width=..] [net=..] [corner=..] [dry_run=..]`.
pub(super) fn place_board_track(app: &mut Signex, args: &CommandArgs) -> Ran {
    route(app, args, (BoardPlaceTool::Track, "place_board_track"))
}

/// `place_board_quick_route`, as `place_board_track`: straight legs at the
/// rule width, other nets not avoided.
pub(super) fn place_board_quick_route(app: &mut Signex, args: &CommandArgs) -> Ran {
    route(
        app,
        args,
        (BoardPlaceTool::QuickRoute, "place_board_quick_route"),
    )
}

/// `place_board_route`, as `place_board_track` with `mode=walkaround|shove`.
pub(super) fn place_board_route(app: &mut Signex, args: &CommandArgs) -> Ran {
    route(
        app,
        args,
        (BoardPlaceTool::InteractiveRouting, "place_board_route"),
    )
}

/// `place_board_diff_pair document=.. net=.. start=.. end=.. [through=..]
/// [layer=..] [corner=..] [dry_run=..]`.
pub(super) fn place_board_diff_pair(app: &mut Signex, args: &CommandArgs) -> Ran {
    route(
        app,
        args,
        (BoardPlaceTool::DiffPairRouting, "place_board_diff_pair"),
    )
}

/// `place_board_multi_route document=.. nets=a,b,.. start=.. end=..
/// [through=..] [layer=..] [corner=..] [dry_run=..]`.
pub(super) fn place_board_multi_route(app: &mut Signex, args: &CommandArgs) -> Ran {
    route(
        app,
        args,
        (BoardPlaceTool::MultiRoute, "place_board_multi_route"),
    )
}

/// The order `route_net`'s operands ask for on `board` (#4118): the net
/// by name, and the layer and width every connection takes when given.
pub(super) fn net_order(board: &PcbBoard, args: &CommandArgs) -> Result<NetOrder, Translatable> {
    let refuse = |why: Translatable| tool_refusal(BoardPlaceTool::InteractiveRouting, why);
    // `net` is a required operand: the parser refuses a call without it.
    let name = text(args, "net").unwrap_or_default();
    let net = net_number(board, name.trim()).map_err(refuse)?;
    let layer = (text(args, "layer").map(|name| board_copper_layer(board, name)))
        .transpose()
        .map_err(refuse)?;
    let width_mm = (text(args, "width").map(|value| length("width", value)))
        .transpose()
        .map_err(refuse)?;
    Ok(NetOrder {
        net,
        layer,
        width_mm,
        dry_run: flag(args, "dry_run"),
    })
}

/// The route command `id` with the tool `tool`: it lands at once and is
/// answered once the check of its copper lands (`copper_findings`).
fn route(app: &mut Signex, args: &CommandArgs, (tool, id): (BoardPlaceTool, &str)) -> Ran {
    let command = match copper_findings::checked_command(id) {
        Ok(command) => command,
        Err(refusal) => return refusal,
    };
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let order = match route_order(board, args, tool) {
        Ok(order) => order,
        Err(why) => return disabled(why),
    };
    let RouteLanded {
        made,
        removed,
        glossed,
        gloss_skipped,
        check,
    } = match app.run_route_order(&path, &order) {
        Ok(landed) => landed,
        Err(why) => return disabled(why),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let mut answer = route_answer(board, &path, &order, &made);
    let check = route_drc(&path, check, board, &made);
    let removed: Vec<String> = removed.iter().map(|id| id.uuid().to_string()).collect();
    answer["removed"] = json!(removed);
    let ids = |uuids: &[Uuid]| uuids.iter().map(Uuid::to_string).collect::<Vec<_>>();
    answer["glossed"] = json!(ids(&glossed));
    answer["glossed_away"] = json!(ids(&made.draft.glossed_away));
    if let Some(skip) = gloss_skipped {
        answer["gloss_skipped"] = json!(skip);
    }
    let edit = route_edit((&command, args), &path, answer);
    copper_findings::answer_route(app, edit, check)
}

/// What a route or via command's answer waits on: the command run with
/// `args` on the board at `path`, and its `answer` so far.
fn route_edit<'a>(
    (command, args): (&'a AppCommandId, &'a CommandArgs),
    path: &'a Path,
    answer: Value,
) -> CheckedEdit<'a> {
    CheckedEdit {
        command,
        args,
        board: path,
        answer,
        shape: CheckedAnswer::Route,
    }
}

/// `place_board_via document=.. at=.. [net=..] [layers=..]
/// [via_diameter=..] [via_drill=..] [dry_run=..]`.
pub(super) fn place_board_via(app: &mut Signex, args: &CommandArgs) -> Ran {
    let command = match copper_findings::checked_command("place_board_via") {
        Ok(command) => command,
        Err(refusal) => return refusal,
    };
    let path = match app.editable_named_board(args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let order = match via_order(board, args) {
        Ok(order) => order,
        Err(why) => return disabled(why),
    };
    let ViaLanded {
        via,
        revision,
        preview,
    } = match app.run_via_order(&path, &order) {
        Ok(placed) => placed,
        Err(why) => return disabled(why),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused("the board is not open");
    };
    let answer = json!({
        "document": path.display().to_string(),
        "dry_run": order.dry_run,
        "revision": revision,
        "vias": [via_json(board, &via)],
    });
    let found = via_drc(app, &path, board, preview.as_ref(), &via);
    let edit = route_edit((&command, args), &path, answer);
    copper_findings::answer_route(app, edit, found)
}

/// The check of a route's copper: on the board after it (as a dry run
/// would leave it), with the rules it was planned with; compared with the
/// board before it only when it pushed existing tracks. Why not, when the
/// dry run's board could not be made.
fn route_drc(
    path: &Path,
    check: RouteCheck,
    board: &PcbBoard,
    made: &RouteMade,
) -> Result<CopperCheck, CheckFailure> {
    let RouteCheck {
        rules,
        before,
        preview,
    } = check;
    let after = copper_findings::checked_board(board, preview.as_ref())?;
    Ok(CopperCheck::new(
        path,
        rules,
        before,
        after,
        route_copper(made),
    ))
}

/// The check of a new via: on the board after it (as a dry run would leave
/// it). The via is new copper, so no check before it is needed.
fn via_drc(
    app: &Signex,
    path: &Path,
    board: &PcbBoard,
    preview: Option<&Result<PcbBoard, String>>,
    via: &Via,
) -> Result<CopperCheck, CheckFailure> {
    let after = copper_findings::checked_board(board, preview)?;
    let rules = copper_findings::board_rules(app, path, after)?;
    let copper = BTreeSet::from([via.uuid.to_string()]);
    Ok(CopperCheck::new(path, rules, None, after, copper))
}

/// The ids of the copper a route made or moved, as a finding's `items`
/// writes them: its tracks and vias, and the tracks of other nets it
/// pushed, which keep their ids.
fn route_copper(made: &RouteMade) -> BTreeSet<String> {
    let draft = &made.draft;
    let tracks = draft.tracks.iter().map(|track| track.uuid);
    let vias = draft.vias.iter().map(|via| via.uuid);
    let pushed = draft.shoved.iter().map(|track| track.uuid);
    tracks
        .chain(vias)
        .chain(pushed)
        .map(|id| id.to_string())
        .collect()
}

/// The route the operands of `tool` ask for on `board`.
fn route_order(
    board: &PcbBoard,
    args: &CommandArgs,
    tool: BoardPlaceTool,
) -> Result<RouteOrder, Translatable> {
    let refuse = |why: Translatable| tool_refusal(tool, why);
    let mut points = vec![board_point(board, args, "start").map_err(refuse)?];
    points.extend(through(board, args).map_err(refuse)?);
    points.push(board_point(board, args, "end").map_err(refuse)?);
    let layer = (text(args, "layer").map(|name| board_copper_layer(board, name)))
        .transpose()
        .map_err(refuse)?;
    let width_mm = (text(args, "width").map(|value| length("width", value)))
        .transpose()
        .map_err(refuse)?;
    let net = (text(args, "net").map(|name| net_number(board, name)))
        .transpose()
        .map_err(refuse)?;
    let nets = match text(args, "nets") {
        Some(names) => net_list(board, names).map_err(refuse)?,
        None => Vec::new(),
    };
    // Left out, the tool's own default: a straight leg, then a 45° one
    // (#3495), so a run from operands is the clicked run.
    let corner = (text(args, "corner").map(corner_rule))
        .transpose()
        .map_err(refuse)?
        .unwrap_or(CornerRule::BOARD_ROUTING_DEFAULT);
    let mode = (text(args, "mode").map(route_mode))
        .transpose()
        .map_err(refuse)?
        .unwrap_or_default();
    let loops = loop_operands(args, tool).map_err(refuse)?;
    let gloss = gloss_operands(args, tool).map_err(refuse)?;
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
        dry_run: flag(args, "dry_run"),
    })
}

/// How the order glosses (#3498): `gloss_route` and `gloss_pushed`, each
/// `off`, `weak` or `strong`, off unless given, never the person's
/// setting. Track never glosses and refuses them.
fn gloss_operands(args: &CommandArgs, tool: BoardPlaceTool) -> Result<RouteGloss, Translatable> {
    let names = ["gloss_route", "gloss_pushed"];
    if tool == BoardPlaceTool::Track && names.iter().any(|name| args.operand(name).is_some()) {
        return Err(Translatable::new(ids::ROUTE_PAGE_GLOSS_TRACK));
    }
    let effort = |name: &'static str| match args.operand(name) {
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
fn loop_operands(args: &CommandArgs, tool: BoardPlaceTool) -> Result<LoopRemoval, Translatable> {
    let given = |name: &str| args.operand(name).is_some();
    if tool == BoardPlaceTool::Track && LOOP_OPERANDS.iter().any(|name| given(name)) {
        return Err(Translatable::new(ids::ROUTE_PAGE_LOOPS_TRACK));
    }
    let on = |name: &'static str| on_off(name, args.operand(name));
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
fn via_order(board: &PcbBoard, args: &CommandArgs) -> Result<ViaOrder, Translatable> {
    let refuse = |why: Translatable| tool_refusal(BoardPlaceTool::Via, why);
    let at = board_point(board, args, "at").map_err(refuse)?;
    let net = (text(args, "net").map(|name| net_number(board, name)))
        .transpose()
        .map_err(refuse)?;
    let span = (text(args, "layers").map(|names| via_span(board, names)))
        .transpose()
        .map_err(refuse)?;
    let size = |name: &'static str| {
        text(args, name)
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
        dry_run: flag(args, "dry_run"),
    })
}

use super::operand_str as text;

fn flag(args: &CommandArgs, name: &str) -> bool {
    matches!(args.operand(name), Some(OperandValue::Bool(true)))
}

/// The board point the operand `name` gives: a coordinate from the board
/// origin with Y up, or the centre of the pad `<designator>.<pad>`.
fn board_point(board: &PcbBoard, args: &CommandArgs, name: &str) -> Result<Point, Translatable> {
    match args.operand(name) {
        Some(OperandValue::Point(x, y)) => {
            storable_point(board.options.origin.from_user(Point::new(*x, *y)))
        }
        Some(OperandValue::PinRef { designator, pin }) => pad_point(board, designator, pin),
        _ => Err(Translatable::new(ids::PCB_ROUTE_ORDER_POINTS)),
    }
}

/// `p` (a board point) when the board file can store it (#2985); the
/// outline's corners are checked the same way (#4092).
pub(crate) fn storable_point(p: Point) -> Result<Point, Translatable> {
    let fits = mm_as_stored_nm(p.x).is_some() && mm_as_stored_nm(p.y).is_some();
    fits.then_some(p)
        .ok_or_else(|| Translatable::new(ids::PCB_ROUTE_ORDER_RANGE))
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
fn through(board: &PcbBoard, args: &CommandArgs) -> Result<Vec<Point>, Translatable> {
    let Some(list) = text(args, "through").filter(|list| !list.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let origin = board.options.origin;
    let points =
        super::mm_points(list).ok_or_else(|| Translatable::new(ids::PCB_ROUTE_ORDER_POINTS))?;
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

/// How each leg bends: a corner mode by the names `route_options` takes
/// too, [`CornerMode::from_command_name`] (#4105, #4161). A refusal lists
/// [`CornerMode::TOKENS`].
pub(super) fn corner_rule(name: &str) -> Result<CornerRule, Translatable> {
    let mode = CornerMode::from_command_name(name).ok_or_else(corner_refusal)?;
    Ok(CornerRule {
        mode,
        is_flipped: false,
    })
}

/// Why a corner name was refused, naming every mode's token.
fn corner_refusal() -> Translatable {
    let [rest @ .., last] = CornerMode::TOKENS;
    Translatable::new(ids::PCB_ROUTE_ORDER_CORNER)
        .arg("modes", rest.join(", "))
        .arg("last", last)
}

fn route_mode(name: &str) -> Result<RouteMode, Translatable> {
    match name.trim() {
        "walkaround" => Ok(RouteMode::Walkaround),
        "shove" => Ok(RouteMode::Shove),
        _ => Err(Translatable::new(ids::PCB_ROUTE_ORDER_MODE)),
    }
}

/// A net by name; `null` for no net.
pub(super) fn net_value(board: &PcbBoard, net: u32) -> Value {
    (board.nets.iter())
        .find(|n| n.number == net && net != 0)
        .map_or(Value::Null, |n| json!(n.name))
}

/// A board point as the status bar shows it, `[x, y]` from the origin.
fn user_point(board: &PcbBoard, at: Point) -> Value {
    let shown = board.options.origin.to_user(at);
    json!([shown.x, shown.y])
}

fn track_json(board: &PcbBoard, track: &Segment) -> Value {
    json!({
        "id": track.uuid.to_string(),
        "start": user_point(board, track.start),
        "end": user_point(board, track.end),
        "width_mm": track.width,
        "layer": track.layer,
        "net": net_value(board, track.net),
    })
}

fn via_json(board: &PcbBoard, via: &Via) -> Value {
    json!({
        "id": via.uuid.to_string(),
        "at": user_point(board, via.position),
        "layers": via.layers,
        "via_type": via.via_type,
        "diameter_mm": via.diameter,
        "drill_mm": via.drill,
        "net": net_value(board, via.net),
    })
}

/// What a route made, as `docs/CLI.md` "Routing a board" lists it.
fn route_answer(board: &PcbBoard, path: &Path, order: &RouteOrder, made: &RouteMade) -> Value {
    let draft = &made.draft;
    json!({
        "document": path.display().to_string(),
        "dry_run": order.dry_run,
        "revision": made.revision,
        "layer": pcb_layer_token(PcbLayer::Copper(made.layer)),
        "width_mm": made.width_mm,
        "nets": made.nets.iter().map(|net| net_value(board, *net)).collect::<Vec<_>>(),
        "tracks": draft.tracks.iter().map(|t| track_json(board, t)).collect::<Vec<_>>(),
        "vias": draft.vias.iter().map(|v| via_json(board, v)).collect::<Vec<_>>(),
        "pushed": draft.shoved.iter().map(|t| t.uuid.to_string()).collect::<Vec<_>>(),
        "joined_pads": joined_pads(board, made),
    })
}

/// Every pad the route's copper lands on (#4106), as `{"pad", "net"}`: a pad
/// of no net the route joins answers the net it joins (a dry run leaves
/// the board's pad without it), every other pad its own net.
fn joined_pads(board: &PcbBoard, made: &RouteMade) -> Vec<Value> {
    let joined_net = |pad: &PadAt| {
        (made.joined.iter())
            .find(|(joined, _)| joined.pad == pad.pad)
            .map(|(_, net)| *net)
    };
    (pads_touched(board, &made.draft).iter())
        .map(|pad| {
            json!({
                "pad": pad.label(),
                "net": net_value(board, joined_net(pad).unwrap_or(pad.net)),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "board_route_loop_operand_tests.rs"]
mod loop_operand_tests;

#[cfg(test)]
#[path = "route_drc_answer_tests.rs"]
mod drc_answer_tests;

#[cfg(test)]
#[path = "route_joined_pads_tests.rs"]
mod joined_pads_tests;

#[cfg(test)]
#[path = "route_corner_tests.rs"]
mod corner_tests;

#[cfg(test)]
#[path = "route_drc_coverage_tests.rs"]
mod drc_coverage_tests;

#[cfg(test)]
#[path = "route_drc_golden.rs"]
mod drc_golden_tests;
