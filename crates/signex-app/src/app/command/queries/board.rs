//! The board queries (#2403): `measure_board`, `query_board_nets` and the
//! board half of `find_similar_items`. Each reads the one board it names, through the same
//! domain functions as the Measure tool, the Net Inspector and the Find
//! Similar dialog, answers with data and changes nothing. Shapes:
//! `docs/CLI.md`, "Board queries".

use std::path::Path;

use pcb_geom::{ItemRef, NetReport, Span};
use serde_json::{Value, json};
use signex_engine::criteria_for_fields;
use signex_engine::pcb::similar;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::similar_items::criteria_json;
use super::{Answer, text_operand};
use crate::app::Signex;
use crate::app::command::footprint_ids::footprint_by_designator;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document::DocumentKey;

/// The item of `board` whose uuid is `text`: a footprint, pad, track, via
/// or drawn area.
fn item_by_id(board: &PcbBoard, text: &str) -> Result<ItemRef, String> {
    let id = uuid::Uuid::parse_str(text.trim())
        .map_err(|_| format!("`{}` is not an id (a hyphenated uuid)", text.trim()))?;
    item_by_uuid(board, id)
}

fn item_by_uuid(board: &PcbBoard, id: uuid::Uuid) -> Result<ItemRef, String> {
    pcb_geom::item_by_uuid(board, id).ok_or_else(|| format!("nothing on the board has the id {id}"))
}

/// The uuid an agent acts on for `item`: a pad's own, not its footprint's.
fn item_id(item: ItemRef) -> String {
    match item {
        ItemRef::Pad { pad: id, .. }
        | ItemRef::Footprint(id)
        | ItemRef::Track(id)
        | ItemRef::Via(id)
        | ItemRef::Zone { zone: id, .. }
        | ItemRef::Text(id)
        | ItemRef::Arc(id)
        | ItemRef::FreePad(id)
        | ItemRef::Dimension(id)
        | ItemRef::Graphic { graphic: id, .. }
        | ItemRef::Room(id) => id.to_string(),
        ItemRef::FootprintText { footprint, field } => format!("{footprint}/{}", field.id()),
        // A footprint's copper drawing (#2912), named as a DRC finding names it.
        ItemRef::FootprintGraphic { .. } => signex_drc::findings::item_id(&item),
    }
}

fn point_operand(args: &CommandArgs, name: &str) -> Option<Point> {
    match args.operand(name) {
        Some(OperandValue::Point(x, y)) => Some(Point::new(*x, *y)),
        _ => None,
    }
}

/// A span as the agent reads it: `from` and `to` from the board origin, Y
/// up (#2384), like every other board readout.
fn span_json(kind: &str, document: &str, board: &PcbBoard, span: &Span) -> Value {
    let origin = board.options.origin;
    let (from, to) = (origin.to_user(span.from), origin.to_user(span.to));
    json!({
        "document": document,
        "kind": kind,
        "distance_mm": span.distance_mm,
        "dx_mm": span.dx_mm,
        "dy_mm": span.dy_mm,
        "from": [from.x, from.y],
        "to": [to.x, to.y],
    })
}

/// One `query_board_nets` row.
fn net_json(report: &NetReport) -> Value {
    json!({
        "net": report.net,
        "name": report.name,
        "routed_length_mm": report.routed_length_mm,
        "tracks": report.tracks,
        "vias": report.vias,
        "pads": report.pads,
        "unrouted": report.unrouted,
        "routed": report.is_routed(),
    })
}

impl Signex {
    /// The loaded board `document` names, and its name.
    fn named_board(&self, args: &CommandArgs) -> Result<(&PcbBoard, String), String> {
        named_board(self, args)
    }

    /// `measure_board document= start= end=`: point to point; `ids=a,b`:
    /// edge to edge between two items; `ids=a`: one item's place, box and
    /// outline gap (#4107).
    pub(super) fn measure_board(&self, args: &CommandArgs) -> Answer {
        measure_board(self, args)
    }

    /// `query_board_nets document= [net=]`: every net of the board, or the
    /// one named, with its routed length, members and routed state.
    pub(super) fn query_board_nets(&self, args: &CommandArgs) -> Answer {
        query_board_nets(self, args)
    }

    /// The board half of `find_similar_items document= id= [fields=]`: the
    /// objects of the board that agree with the item `id` on each property
    /// `fields` lists (`kind` when left out), as Find Similar Objects
    /// selects them.
    pub(super) fn find_similar_on_board(&self, args: &CommandArgs) -> Answer {
        find_similar_on_board(self, args)
    }
}

fn named_board<'app>(
    app: &'app Signex,
    args: &CommandArgs,
) -> Result<(&'app PcbBoard, String), String> {
    let (board, _, name) = named_board_at(app, args)?;
    Ok((board, name))
}

/// [`named_board`] with the board's path.
pub(super) fn named_board_at<'app>(
    app: &'app Signex,
    args: &CommandArgs,
) -> Result<(&'app PcbBoard, std::path::PathBuf, String), String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err("a board query needs the operand `document`".into());
    };
    let entry = app.resolve_document_target(target)?;
    let Some(DocumentKey::Pcb(path)) = &entry.key else {
        return Err(format!("{} is not an open board", entry.name));
    };
    let board = app
        .document_state
        .pcb_board(path)
        .ok_or_else(|| format!("{} is not loaded", entry.name))?;
    Ok((board, path.clone(), entry.name.clone()))
}

fn measure_board(app: &Signex, args: &CommandArgs) -> Answer {
    let (board, path, name) = named_board_at(app, args)?;
    if let Some((items, given)) = measured_items(app, &path, board, args)? {
        // One part given: that item alone (#4107). An item named twice is
        // still one item, not two.
        if let ([item], 1) = (items.as_slice(), given) {
            return measure_item(&name, board, *item);
        }
        let [a, b] = items.as_slice() else {
            return Err("`ids` names two items, comma separated".into());
        };
        let span = pcb_geom::edge_gap(board, *a, *b)
            .ok_or("an item has no geometry the board can measure")?;
        return Ok(span_json("edge_to_edge", &name, board, &span));
    }
    let (Some(start), Some(end)) = (point_operand(args, "start"), point_operand(args, "end"))
    else {
        return Err("`measure_board` needs `start` and `end`, or `ids`".into());
    };
    // `start` and `end` count from the board origin, Y up, as typed
    // board points do elsewhere.
    let origin = board.options.origin;
    let span = Span::between(origin.from_user(start), origin.from_user(end));
    Ok(span_json("point_to_point", &name, board, &span))
}

/// The comma parts of an `ids` list, trimmed, empty ones skipped.
fn list_parts(text: &str) -> impl Iterator<Item = &str> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

/// The items `ids` names (#4107), each once in the order given, and how
/// many parts the list was given with; `None` when `ids` was not given.
fn measured_items(
    app: &Signex,
    path: &Path,
    board: &PcbBoard,
    args: &CommandArgs,
) -> Result<Option<(Vec<ItemRef>, usize)>, String> {
    let parts: Vec<String> = match args.operand("ids") {
        None => return Ok(None),
        Some(OperandValue::Targets(ids)) => ids.iter().map(Uuid::to_string).collect(),
        Some(OperandValue::Text(text)) => list_parts(text).map(str::to_string).collect(),
        Some(_) => return Err("`ids` lists items by uuid, designator or pad reference".into()),
    };
    let given = (args.operand_texts().get("ids")).map_or(parts.len(), |t| list_parts(t).count());
    let mut items = Vec::new();
    for part in &parts {
        let item = item_by_ref(app, path, board, part)?;
        if !items.contains(&item) {
            items.push(item);
        }
    }
    Ok(Some((items, given)))
}

/// The item one `ids` part names: a uuid, a designator (its footprint) or
/// a pad reference `<designator>.<pad number>` (`J1.A6`).
fn item_by_ref(app: &Signex, path: &Path, board: &PcbBoard, part: &str) -> Result<ItemRef, String> {
    if let Ok(id) = Uuid::parse_str(part) {
        return item_by_uuid(board, id);
    }
    let why = match footprint_by_designator(app, path, part) {
        Ok(footprint) => return Ok(ItemRef::Footprint(footprint)),
        Err(why) => why,
    };
    let Some((designator, number)) = part.split_once('.') else {
        return Err(format!("`ids`: {why}"));
    };
    let footprint = footprint_by_designator(app, path, designator)
        .map_err(|_| format!("`ids`: {why}; nor is {part} a pad of a component"))?;
    let pads: Vec<Uuid> = (board.footprints.iter())
        .filter(|f| f.uuid == footprint)
        .flat_map(|f| f.pads.iter().filter(|p| p.number == number).map(|p| p.uuid))
        .collect();
    match pads[..] {
        [pad] => Ok(ItemRef::Pad { footprint, pad }),
        [] => Err(format!("`ids`: {part} names no pad on this board")),
        _ => Err(format!(
            "`ids`: {part} names more than one pad on this board"
        )),
    }
}

/// The uuid an item's box is found by; `None` for a footprint's text or
/// drawing, which is measured with its footprint.
fn item_uuid(item: ItemRef) -> Option<Uuid> {
    match item {
        ItemRef::Pad { pad: id, .. }
        | ItemRef::Footprint(id)
        | ItemRef::Track(id)
        | ItemRef::Via(id)
        | ItemRef::Zone { zone: id, .. }
        | ItemRef::Text(id)
        | ItemRef::Arc(id)
        | ItemRef::FreePad(id)
        | ItemRef::Dimension(id)
        | ItemRef::Graphic { graphic: id, .. }
        | ItemRef::Room(id) => Some(id),
        ItemRef::FootprintText { .. } | ItemRef::FootprintGraphic { .. } => None,
    }
}

/// One item measured (#4107): where it is, the box around it and its gap
/// to the nearest board outline edge, all in the edit frame. A footprint is
/// at its origin, any other item at the centre of its box; `to_outline` is
/// `null` on a board with no outline.
fn measure_item(document: &str, board: &PcbBoard, item: ItemRef) -> Answer {
    let unmeasured = "the item has no geometry the board can measure";
    let id = item_uuid(item).ok_or(unmeasured)?;
    let rect = pcb_geom::item_box(board, id).ok_or(unmeasured)?;
    let origin = board.options.origin;
    let (a, b) = (
        origin.to_user(rect.min.to_mm()),
        origin.to_user(rect.max.to_mm()),
    );
    let (min, max) = ([a.x.min(b.x), a.y.min(b.y)], [a.x.max(b.x), a.y.max(b.y)]);
    let at = match item {
        ItemRef::Footprint(id) => (board.footprints.iter())
            .find(|f| f.uuid == id)
            .map(|f| origin.to_user(f.position)),
        _ => None,
    };
    let at = at.map_or([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0], |p| {
        [p.x, p.y]
    });
    let to_outline = pcb_geom::outline_gap(board, item).map(|span| {
        let (from, to) = (origin.to_user(span.from), origin.to_user(span.to));
        json!({"distance_mm": span.distance_mm, "from": [from.x, from.y], "to": [to.x, to.y]})
    });
    let mut answer = json!({
        "document": document,
        "kind": "item",
        "id": item_id(item),
        "at": at,
        "size_mm": [max[0] - min[0], max[1] - min[1]],
        "bounds": {"min": min, "max": max},
        "to_outline": to_outline,
    });
    if let ItemRef::Pad { footprint, pad } = item {
        let found = board.footprints.iter().find(|f| f.uuid == footprint);
        let number = found.and_then(|f| f.pads.iter().find(|p| p.uuid == pad));
        if let (Some(f), Some(p)) = (found, number) {
            answer["pad"] = json!(format!("{}.{}", f.reference, p.number));
        }
    }
    Ok(answer)
}

fn query_board_nets(app: &Signex, args: &CommandArgs) -> Answer {
    let (board, path, name) = named_board_at(app, args)?;
    let wanted = match text_operand(args, "net").map(str::trim) {
        Some(net) => Some(
            pcb_geom::net_named(board, net)
                .ok_or_else(|| format!("{name} has no net named {net}"))?,
        ),
        None => None,
    };
    // The pours keep the edge gaps the canvas and the check keep (#4389).
    let gaps = app.document_state.board_pour_edge_gaps(&path, board);
    let nets: Vec<Value> = pcb_geom::net_reports_keeping_edges(board, &gaps)
        .iter()
        .filter(|r| wanted.is_none_or(|w| r.net == w))
        .map(net_json)
        .collect();
    Ok(json!({ "document": name, "count": nets.len(), "nets": nets }))
}

fn find_similar_on_board(app: &Signex, args: &CommandArgs) -> Answer {
    let (board, name) = app.named_board(args)?;
    let seed = item_by_id(board, text_operand(args, "id").unwrap_or_default())?;
    let values = similar::properties_of(board, seed);
    let criteria = criteria_for_fields(&values, text_operand(args, "fields"))?;
    let items = similar::find_similar(board, &criteria);
    Ok(json!({
        "document": name,
        "kind": "pcb",
        "seed": similar::describe(board, seed),
        "criteria": criteria_json(&criteria),
        "count": items.len(),
        "ids": items.into_iter().map(item_id).collect::<Vec<_>>(),
    }))
}
