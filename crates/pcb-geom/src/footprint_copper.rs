//! A footprint's own drawings on copper (Caner, 2026-11-25, #2912): an
//! antenna feed, a net tie's bridge, a copper logo. Each is copper in the
//! footprint's frame, placed like its pads (mirrored on the bottom side),
//! and takes the net of the first of its own footprint's pads it touches,
//! so that contact is no short. The design rule check, the pour fill, the
//! router and the Gerber all read this one derivation. Rules:
//! `docs/architecture/pcb-drc.md`, "Footprint copper drawings".

use signex_types::pcb::{Footprint, FpGraphic, PCB_DEFAULT_TEXT_SIZE_MM, PcbBoard};
use signex_types::schematic::HAlign;
use uuid::Uuid;

use crate::copper::{CopperItem, layer_mask, pad_layers, pad_pieces};
use crate::drawn_copper::{DrawnCopperFault, pen_strokes};
use crate::graphic::{GraphicShape, PlacedGraphic, footprint_graphic_placement, is_polygon_token};
use crate::graphic_index::copper_graphic_strokes;
use crate::index::ItemRef;
use crate::shape::Shape;
use crate::shape_polygon::ccw_ring;
use crate::stroke_font::text_strokes;

/// The `graphic_type` tokens a footprint drawing on copper can be, besides
/// the polygon tokens.
const KINDS: [&str; 6] = ["line", "arc", "circle", "rect", "text_frame", "text"];

impl ItemRef {
    /// The footprint an item is or is part of: a footprint, its pad, its
    /// designator or comment, its copper drawing; `None` for a board item.
    pub fn owner_footprint(self) -> Option<Uuid> {
        match self {
            Self::Pad { footprint, .. }
            | Self::Footprint(footprint)
            | Self::FootprintText { footprint, .. }
            | Self::FootprintGraphic { footprint, .. } => Some(footprint),
            _ => None,
        }
    }
}

/// One footprint drawing on copper, on the board.
#[derive(Debug, Clone, PartialEq)]
pub struct FootprintCopperDrawing {
    /// Its place in the footprint's `graphics`.
    pub index: usize,
    /// The net of the first own pad it touches; 0 when it touches none.
    pub net: u32,
    /// The copper layer it is on, as a [`layer_mask`].
    pub layers: u32,
    /// Its copper, piece by piece.
    pub shapes: Vec<Shape>,
}

/// Every drawing of `footprint` on a copper layer that converts to copper,
/// in the order of its `graphics`. One that does not convert
/// ([`footprint_graphic_copper`]) is left out whole and named by
/// [`footprint_copper_faults`].
pub fn footprint_copper_drawings(footprint: &Footprint) -> Vec<FootprintCopperDrawing> {
    let mut out = Vec::new();
    for (index, layers, copper) in on_copper(footprint) {
        let Ok(shapes) = copper else {
            continue;
        };
        out.push(FootprintCopperDrawing {
            index,
            net: contact_net(footprint, layers, &shapes),
            layers,
            shapes,
        });
    }
    out
}

/// Every drawing of `footprint` on a copper layer that gives no copper, by
/// its place in `graphics`, with why: copper the design rule check does not
/// see and the Gerber leaves out, so both name it.
pub fn footprint_copper_faults(footprint: &Footprint) -> Vec<(usize, DrawnCopperFault)> {
    on_copper(footprint)
        .filter_map(|(index, _, copper)| copper.err().map(|fault| (index, fault)))
        .collect()
}

/// Each drawing of `footprint` on a copper layer: its place, its layer mask
/// and its copper or why it has none.
fn on_copper(
    footprint: &Footprint,
) -> impl Iterator<Item = (usize, u32, Result<Vec<Shape>, DrawnCopperFault>)> + '_ {
    footprint
        .graphics
        .iter()
        .enumerate()
        .filter_map(move |(index, graphic)| {
            let layers = layer_mask(std::iter::once(graphic.layer.as_str()));
            (layers != 0).then(|| (index, layers, footprint_graphic_copper(footprint, graphic)))
        })
}

/// Every footprint's copper drawings as copper items, one per piece, each
/// with the identity [`ItemRef::FootprintGraphic`] and its drawing's net.
pub fn footprint_drawn_copper(board: &PcbBoard) -> Vec<CopperItem> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for drawing in footprint_copper_drawings(footprint) {
            let item = ItemRef::FootprintGraphic {
                footprint: footprint.uuid,
                index: u32::try_from(drawing.index).unwrap_or(u32::MAX),
            };
            out.extend(drawing.shapes.into_iter().map(|shape| CopperItem {
                item,
                net: drawing.net,
                layers: drawing.layers,
                shape,
                pad_center: None,
            }));
        }
    }
    out
}

/// The footprint and the drawing an [`ItemRef::FootprintGraphic`] names;
/// `None` when the board holds neither.
pub fn footprint_graphic(
    board: &PcbBoard,
    footprint: Uuid,
    index: u32,
) -> Option<(&Footprint, &FpGraphic)> {
    let fp = board.footprints.iter().find(|fp| fp.uuid == footprint)?;
    let graphic = fp.graphics.get(usize::try_from(index).ok()?)?;
    Some((fp, graphic))
}

/// The copper drawing an [`ItemRef::FootprintGraphic`] names, placed and
/// netted; `None` when it is not on the board, not on copper or does not
/// convert.
pub fn footprint_copper_drawing(
    board: &PcbBoard,
    footprint: Uuid,
    index: u32,
) -> Option<FootprintCopperDrawing> {
    let (fp, _) = footprint_graphic(board, footprint, index)?;
    let index = usize::try_from(index).ok()?;
    footprint_copper_drawings(fp)
        .into_iter()
        .find(|drawing| drawing.index == index)
}

/// A footprint drawing's copper on the board, were it on a copper layer:
/// its stroke; a solid rectangle, polygon or circle also its area; a text
/// the strokes of its glyphs. All or nothing, as for a board drawing.
pub fn footprint_graphic_copper(
    footprint: &Footprint,
    graphic: &FpGraphic,
) -> Result<Vec<Shape>, DrawnCopperFault> {
    let kind = graphic.graphic_type.as_str();
    if !KINDS.contains(&kind) && !is_polygon_token(kind) {
        return Err(DrawnCopperFault::UnknownKind);
    }
    let placed =
        footprint_graphic_placement(footprint, graphic)?.ok_or(DrawnCopperFault::MissingPoints)?;
    if let GraphicShape::Text(at) = &placed.shape {
        let size = if graphic.font_size.is_finite() && graphic.font_size > 0.0 {
            graphic.font_size
        } else {
            PCB_DEFAULT_TEXT_SIZE_MM
        };
        let strokes = text_strokes(&graphic.text, at, size, HAlign::Center)?;
        return Ok(pen_strokes(strokes, size)?);
    }
    let mut shapes = copper_graphic_strokes(&placed);
    shapes.extend(solid_area(&placed));
    Ok(shapes)
}

/// The area a solid drawing covers besides its stroke, as the Gerber fills
/// it: a circle as a disc out to the stroke's outer edge, a rectangle or a
/// polygon of three points or more as its outline grown by half the stroke.
fn solid_area(placed: &PlacedGraphic) -> Option<Shape> {
    if !placed.filled {
        return None;
    }
    let half = placed.width / 2;
    match &placed.shape {
        GraphicShape::Circle { center, radius } => Some(Shape::Disc {
            center: *center,
            radius: radius + half,
        }),
        GraphicShape::Polygon { points } if points.len() >= 3 => Some(Shape::Polygon {
            ring: ccw_ring(points.clone()),
            radius: half,
        }),
        _ => None,
    }
}

/// The net of the first pad of `footprint`, in pad order, whose copper on
/// `layers` touches one of `shapes`; 0 when none of a numbered net does.
/// A drawing that touches pads of two nets takes the first: on a net tie
/// that is its bridge, on any other part the design rule check reports the
/// short to the other pad.
fn contact_net(footprint: &Footprint, layers: u32, shapes: &[Shape]) -> u32 {
    footprint
        .pads
        .iter()
        .find_map(|pad| {
            let net = pad.net.as_ref().map_or(0, |n| n.number);
            let reach = pad_layers(footprint, pad) & layers;
            if net == 0 || reach == 0 {
                return None;
            }
            let pieces = pad_pieces(footprint, pad).ok()?;
            let touches = pieces.iter().any(|(mask, piece)| {
                mask & reach != 0 && shapes.iter().any(|shape| shape.overlaps(piece))
            });
            touches.then_some(net)
        })
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "footprint_copper_tests.rs"]
mod tests;
