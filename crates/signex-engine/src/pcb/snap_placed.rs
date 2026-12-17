//! The board's footprints placed for snapping, kept while the board does not
//! change (#3946). Placing every pad and drawing of every part was most of a
//! snap on a large board, and a snap runs on each pointer move of a tool.
//! What depends on the query or the pointer (scope, shown layers, net,
//! nearest point) is still decided per snap, in the order of a fresh scan.

use pcb_geom::{
    Placement, PointNm, Shape, Side, footprint_graphic_placement, layer_bit, pad_layers, pad_shape,
    pad_world_center,
};
use signex_types::pcb::{Footprint, PadType, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::snap_curves::{Curve, graphic_curves};

/// Points per quarter turn of a round pad edge, as a fresh scan takes them.
const EDGE_STEPS: usize = 8;

/// Every footprint of one board, its pads and drawings in board space.
#[derive(Debug, Clone)]
pub struct PlacedParts {
    /// The footprint list it was built from, to refuse another board's.
    source: (usize, usize),
    pub(super) footprints: Vec<PlacedFootprint>,
}

#[derive(Debug, Clone)]
pub(super) struct PlacedFootprint {
    pub(super) uuid: Uuid,
    /// The copper bit of its side: its origin snaps when that is in scope.
    pub(super) origin_bit: u32,
    pub(super) position: Point,
    pub(super) pads: Vec<PlacedPad>,
    /// `None` when the footprint cannot be placed: a scan leaves its
    /// drawings out then.
    pub(super) graphics: Option<Vec<PlacedGraphic>>,
}

#[derive(Debug, Clone)]
pub(super) struct PlacedPad {
    pub(super) net: u32,
    pub(super) through: bool,
    pub(super) layers: u32,
    pub(super) center: Option<Point>,
    pub(super) shape: Option<PlacedShape>,
}

#[derive(Debug, Clone)]
pub(super) struct PlacedShape {
    /// The corners, for a rectangle or polygon pad.
    pub(super) vertices: Option<Vec<Point>>,
    /// The edge, for its point nearest the pointer.
    pub(super) ring: Vec<Point>,
}

#[derive(Debug, Clone)]
pub(super) struct PlacedGraphic {
    pub(super) layer: String,
    pub(super) center: Option<Point>,
    pub(super) curves: Vec<Curve>,
}

impl PlacedParts {
    /// The footprints of `board`, placed.
    pub fn of(board: &PcbBoard) -> Self {
        Self {
            source: source(board),
            footprints: board.footprints.iter().map(placed_footprint).collect(),
        }
    }

    /// Whether these are `board`'s own: built from its footprint list as it
    /// is. Another board, a copy included, gets a fresh scan.
    pub fn fits(&self, board: &PcbBoard) -> bool {
        self.source == source(board)
    }
}

fn source(board: &PcbBoard) -> (usize, usize) {
    (board.footprints.as_ptr() as usize, board.footprints.len())
}

fn placed_footprint(footprint: &Footprint) -> PlacedFootprint {
    let side = match Side::of_layer(&footprint.layer) {
        Side::Top => CopperLayer::Top,
        Side::Bottom => CopperLayer::Bottom,
    };
    let pads = footprint
        .pads
        .iter()
        .map(|pad| PlacedPad {
            net: pad.net.as_ref().map_or(0, |net| net.number),
            through: matches!(pad.pad_type, PadType::Thru | PadType::NpThru),
            layers: pad_layers(footprint, pad),
            center: pad_world_center(footprint, pad).ok().map(|c| c.to_mm()),
            shape: pad_shape(footprint, pad).ok().map(|shape| PlacedShape {
                vertices: matches!(shape, Shape::Rect { .. } | Shape::Polygon { .. })
                    .then(|| shape.outline(0).into_iter().map(PointNm::to_mm).collect()),
                ring: shape
                    .ring(EDGE_STEPS)
                    .into_iter()
                    .map(PointNm::to_mm)
                    .collect(),
            }),
        })
        .collect();
    let graphics = Placement::of_footprint(footprint).ok().map(|placement| {
        footprint
            .graphics
            .iter()
            .map(|graphic| PlacedGraphic {
                layer: graphic.layer.clone(),
                center: graphic
                    .center
                    .and_then(|c| PointNm::from_mm(c, "graphic.center").ok())
                    .map(|local| placement.to_world(local).to_mm()),
                curves: match footprint_graphic_placement(footprint, graphic) {
                    Ok(Some(placed)) => graphic_curves(&placed.shape),
                    _ => Vec::new(),
                },
            })
            .collect()
    });
    PlacedFootprint {
        uuid: footprint.uuid,
        origin_bit: 1 << layer_bit(side),
        position: footprint.position,
        pads,
        graphics,
    }
}

#[cfg(test)]
#[path = "snap_placed_tests.rs"]
mod tests;
