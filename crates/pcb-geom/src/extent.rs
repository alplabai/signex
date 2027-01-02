//! Where board items sit, by identity: the box a cross probe frames and a
//! read-only viewer highlights (#3071). Board mm, from the model.

use signex_types::pcb::{Footprint, Pad, PcbBoard, Point};
use uuid::Uuid;

use crate::{
    ItemRef, PickKind, PointNm, footprint_copper_drawing, footprint_text, pad_world_center,
    placed_free_text,
};

/// `[min_x, min_y, max_x, max_y]` in board mm over `items`: a footprint's
/// origin and pads, a pad's centre, a track's ends, a via's centre, an
/// area's outline. `None` when none of them is on the board.
pub fn items_extent(board: &PcbBoard, items: &[ItemRef]) -> Option<[f64; 4]> {
    let mut points: Vec<Point> = Vec::new();
    for item in items {
        points.extend(item_points(board, *item));
    }
    let first = points.first()?;
    let start = [first.x, first.y, first.x, first.y];
    Some(points.iter().fold(start, |[x0, y0, x1, y1], p| {
        [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)]
    }))
}

fn item_points(board: &PcbBoard, item: ItemRef) -> Vec<Point> {
    let mut points = Vec::new();
    match item {
        ItemRef::Footprint(id) => {
            if let Some(fp) = board.footprints.iter().find(|f| f.uuid == id) {
                points.push(fp.position);
                points.extend(fp.pads.iter().filter_map(|pad| pad_centre(fp, pad)));
            }
        }
        ItemRef::Pad { footprint, pad } => {
            let found = board.footprints.iter().find(|f| f.uuid == footprint);
            let centre = found.and_then(|fp| {
                let pad = fp.pads.iter().find(|p| p.uuid == pad)?;
                pad_centre(fp, pad)
            });
            points.extend(centre);
        }
        ItemRef::Track(id) => {
            for s in board.segments.iter().filter(|s| s.uuid == id) {
                points.extend([s.start, s.end]);
            }
        }
        ItemRef::Via(id) => {
            let vias = board.vias.iter().filter(|v| v.uuid == id);
            points.extend(vias.map(|v| v.position));
        }
        ItemRef::Zone { zone, .. } => {
            for z in board.zones.iter().filter(|z| z.uuid == zone) {
                points.extend(z.outline.iter().copied());
            }
        }
        ItemRef::Text(id) => {
            let texts = board.texts.iter().filter(|t| t.uuid == id);
            points.extend(texts.map(|t| t.position));
        }
        ItemRef::Arc(id) => {
            for a in board.free.arcs.iter().filter(|a| a.uuid == id) {
                points.extend([a.start, a.mid, a.end]);
            }
        }
        ItemRef::FreePad(id) => {
            let pads = board.free.pads.iter().filter(|p| p.uuid == id);
            points.extend(pads.map(|p| p.position));
        }
        ItemRef::Dimension(id) => {
            for d in board.free.dimensions.iter().filter(|d| d.uuid == id) {
                points.extend([d.start, d.end]);
            }
        }
        ItemRef::Graphic { graphic, .. } => {
            for g in board.graphics.iter().filter(|g| g.uuid == graphic) {
                points.extend([g.start, g.end, g.center].into_iter().flatten());
            }
        }
        ItemRef::FootprintText { footprint, field } => {
            let placed = board
                .footprints
                .iter()
                .filter(|fp| fp.uuid == footprint)
                .filter_map(|fp| footprint_text(fp, field)?.ok());
            points.extend(placed.map(|text| text.placement.anchor.to_mm()));
        }
        ItemRef::FreeText { footprint, index } => {
            points.extend(placed_free_text(board, footprint, index).map(|text| text.position));
        }
        ItemRef::Room(id) => {
            for r in board.rooms.iter().filter(|r| r.uuid == id) {
                points.extend(r.outline.corners());
            }
        }
        ItemRef::FootprintGraphic { footprint, index } => {
            let drawing = footprint_copper_drawing(board, footprint, index);
            for shape in drawing.into_iter().flat_map(|d| d.shapes) {
                let bounds = shape.aabb();
                points.extend([bounds.min.to_mm(), bounds.max.to_mm()]);
            }
        }
    }
    points
}

/// Where `pad` of `footprint` sits on the board, in mm.
fn pad_centre(footprint: &Footprint, pad: &Pad) -> Option<Point> {
    pad_world_center(footprint, pad).ok().map(PointNm::to_mm)
}

/// The items of `board` the uuids in `ids` name, whatever their kind: a
/// footprint, a pad of a footprint, a track, a via, a drawn area, a string,
/// a free arc or pad, a dimension, a drawing or a room. A uuid the board
/// does not hold names nothing.
pub fn items_named(board: &PcbBoard, ids: &[Uuid]) -> Vec<ItemRef> {
    let mut items = Vec::new();
    for &id in ids {
        for fp in &board.footprints {
            if fp.uuid == id {
                items.push(ItemRef::Footprint(id));
            }
            let pads = fp.pads.iter().filter(|pad| pad.uuid == id);
            items.extend(pads.map(|pad| ItemRef::Pad {
                footprint: fp.uuid,
                pad: pad.uuid,
            }));
        }
        let segments = board.segments.iter().filter(|s| s.uuid == id);
        items.extend(segments.map(|_| ItemRef::Track(id)));
        let vias = board.vias.iter().filter(|v| v.uuid == id);
        items.extend(vias.map(|_| ItemRef::Via(id)));
        for zone in board.zones.iter().filter(|z| z.uuid == id) {
            let kind = PickKind::of_zone(zone).unwrap_or(PickKind::Other);
            items.push(ItemRef::Zone { zone: id, kind });
        }
        let texts = board.texts.iter().filter(|t| t.uuid == id);
        items.extend(texts.map(|_| ItemRef::Text(id)));
        let arcs = board.free.arcs.iter().filter(|a| a.uuid == id);
        items.extend(arcs.map(|_| ItemRef::Arc(id)));
        let free_pads = board.free.pads.iter().filter(|p| p.uuid == id);
        items.extend(free_pads.map(|_| ItemRef::FreePad(id)));
        let dimensions = board.free.dimensions.iter().filter(|d| d.uuid == id);
        items.extend(dimensions.map(|_| ItemRef::Dimension(id)));
        for graphic in board.graphics.iter().filter(|g| g.uuid == id) {
            let kind = graphic.kind().map_or(PickKind::Other, PickKind::of_graphic);
            items.push(ItemRef::Graphic { graphic: id, kind });
        }
        let rooms = board.rooms.iter().filter(|r| r.uuid == id);
        items.extend(rooms.map(|_| ItemRef::Room(id)));
    }
    items.dedup();
    items
}
