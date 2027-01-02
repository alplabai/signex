//! `measure_board` (#2403): reads the one board it names, through the same
//! domain functions as the Measure tool. Shapes: `docs/CLI.md`, "Board
//! queries".

use std::path::Path;

use pcb_geom::{ItemRef, Span};
use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::{
    CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, item_by_uuid, item_id,
    named_board,
};
use crate::app::state::commands::footprints::footprint_by_designator;

fn point_operand(operands: &OperandValues, name: &str) -> Option<Point> {
    match operands.get(name) {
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

/// `measure_board document= start= end=`: point to point; `ids=a,b`:
/// edge to edge between two items; `ids=a`: one item's place, box and
/// outline gap (#4107). The router gives `ids` as it was typed
/// (`command/footprint_ids.rs`), so an item named twice is told from one.
pub(super) fn measure_board(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let (board, path, name) = named_board(docs, call, operands.get("document"))?;
    if let Some((items, given)) = measured_items(docs, &path, board, operands)? {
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
        return Ok(span_json("edge_to_edge", &name, board, &span).into());
    }
    let (Some(start), Some(end)) = (
        point_operand(operands, "start"),
        point_operand(operands, "end"),
    ) else {
        return Err("`measure_board` needs `start` and `end`, or `ids`".into());
    };
    // `start` and `end` count from the board origin, Y up, as typed
    // board points do elsewhere.
    let origin = board.options.origin;
    let span = Span::between(origin.from_user(start), origin.from_user(end));
    Ok(span_json("point_to_point", &name, board, &span).into())
}

/// The items `ids` names (#4107), each once in the order given, and how
/// many parts the list was given with; `None` when `ids` was not given.
fn measured_items(
    docs: &DocumentState,
    path: &Path,
    board: &PcbBoard,
    operands: &OperandValues,
) -> Result<Option<(Vec<ItemRef>, usize)>, String> {
    let parts: Vec<String> = match operands.get("ids") {
        None => return Ok(None),
        Some(OperandValue::Targets(ids)) => ids.iter().map(Uuid::to_string).collect(),
        Some(OperandValue::Text(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_string)
            .collect(),
        Some(_) => return Err("`ids` lists items by uuid, designator or pad reference".into()),
    };
    let mut items = Vec::new();
    for part in &parts {
        let item = item_by_ref(docs, path, board, part)?;
        if !items.contains(&item) {
            items.push(item);
        }
    }
    Ok(Some((items, parts.len())))
}

/// The item one `ids` part names: a uuid, a designator (its footprint) or
/// a pad reference `<designator>.<pad number>` (`J1.A6`).
fn item_by_ref(
    docs: &DocumentState,
    path: &Path,
    board: &PcbBoard,
    part: &str,
) -> Result<ItemRef, String> {
    if let Ok(id) = Uuid::parse_str(part) {
        return item_by_uuid(board, id);
    }
    let why = match footprint_by_designator(docs, path, part) {
        Ok(footprint) => return Ok(ItemRef::Footprint(footprint)),
        Err(why) => why,
    };
    let Some((designator, number)) = part.split_once('.') else {
        return Err(format!("`ids`: {why}"));
    };
    let footprint = footprint_by_designator(docs, path, designator)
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
        ItemRef::FootprintText { .. }
        | ItemRef::FreeText { .. }
        | ItemRef::FootprintGraphic { .. } => None,
    }
}

/// One item measured (#4107): where it is, the box around it and its gap
/// to the nearest board outline edge, all in the edit frame. A footprint is
/// at its origin, any other item at the centre of its box; `to_outline` is
/// `null` on a board with no outline.
fn measure_item(document: &str, board: &PcbBoard, item: ItemRef) -> QueryAnswer {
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
    Ok(answer.into())
}
