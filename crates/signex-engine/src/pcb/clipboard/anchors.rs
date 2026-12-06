//! The points a copied item is placed by (#3508): what the copy's centre is
//! taken from, and what a Duplicate replay compares to find an item already
//! where the copy would land.

use signex_types::pcb::{BoardGraphic, BoardText, Pad, PcbBoard, Point, Zone};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::LinearDimension;

use crate::pcb::items::BoardItem;

/// The points of `item`.
pub(super) fn item_anchors(item: &BoardItem) -> Vec<Point> {
    match item {
        BoardItem::Footprint(fp) => vec![fp.position],
        BoardItem::Segment(segment) => vec![segment.start, segment.end],
        BoardItem::Via(via) => vec![via.position],
        BoardItem::Zone(zone) => zone_anchors(zone),
        BoardItem::Text(text) => text_anchors(text),
        BoardItem::Arc(arc) => arc_anchors(arc),
        BoardItem::FreePad(pad) => pad_anchors(pad),
        BoardItem::Dimension(dimension) => dimension_anchors(dimension),
        BoardItem::Graphic(graphic) => graphic_anchors(graphic),
    }
}

/// Whether `board` holds an item of `item`'s kind on the same points, to
/// 1 µm, and the same layers; a string also has the same text. Distinct
/// items at one place are not a copy. Footprints, tracks and vias have
/// their own rules in `BoardClipboard::lands_on_a_copy` and are never asked
/// here.
pub(super) fn lands_on_its_kind(board: &PcbBoard, item: &BoardItem) -> bool {
    let keys = |points: &[Point]| points.iter().map(signex_net::pt_key).collect::<Vec<_>>();
    let wanted = keys(&item_anchors(item));
    let same = |points: Vec<Point>| keys(&points) == wanted;
    let free = &board.free;
    match item {
        BoardItem::Zone(zone) => {
            (board.zones.iter()).any(|other| other.layer == zone.layer && same(zone_anchors(other)))
        }
        BoardItem::Text(text) => board.texts.iter().any(|other| {
            other.layer == text.layer && other.text == text.text && same(text_anchors(other))
        }),
        BoardItem::Arc(arc) => {
            (free.arcs.iter()).any(|other| other.layer == arc.layer && same(arc_anchors(other)))
        }
        BoardItem::FreePad(pad) => {
            (free.pads.iter()).any(|other| other.layers == pad.layers && same(pad_anchors(other)))
        }
        BoardItem::Dimension(dimension) => (free.dimensions.iter())
            .any(|other| other.layer == dimension.layer && same(dimension_anchors(other))),
        BoardItem::Graphic(graphic) => (board.graphics.iter())
            .any(|other| other.layer == graphic.layer && same(graphic_anchors(other))),
        BoardItem::Footprint(_) | BoardItem::Segment(_) | BoardItem::Via(_) => false,
    }
}

fn zone_anchors(zone: &Zone) -> Vec<Point> {
    zone.outline.clone()
}

fn text_anchors(text: &BoardText) -> Vec<Point> {
    vec![text.position]
}

fn arc_anchors(arc: &TrackArc) -> Vec<Point> {
    vec![arc.start, arc.mid, arc.end]
}

fn pad_anchors(pad: &Pad) -> Vec<Point> {
    vec![pad.position]
}

/// Every point of a dimension: `start`, `end`, then an angular vertex, a
/// datum origin and the listed points (#2906), so two baselines sharing a
/// base and a first point but not the rest are not one copy.
fn dimension_anchors(dimension: &LinearDimension) -> Vec<Point> {
    [dimension.start, dimension.end]
        .into_iter()
        .chain(dimension.vertex)
        .chain(dimension.origin)
        .chain(dimension.points.iter().copied())
        .collect()
}

fn graphic_anchors(graphic: &BoardGraphic) -> Vec<Point> {
    [graphic.start, graphic.end, graphic.center]
        .into_iter()
        .flatten()
        .chain(graphic.points.iter().copied())
        .collect()
}
