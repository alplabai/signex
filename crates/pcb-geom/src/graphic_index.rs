//! Board drawings in the selection index (#2424): each drawing is the
//! capsules of its stroke along its outline, placed by
//! [`board_graphic_placement`], so a click picks the stroke the board draws.
//! A text frame's box is also taken from inside.

use signex_types::pcb::BoardGraphic;
use signex_types::pcb_graphic::BoardGraphicKind;

use crate::free::ARC_CHORD_ERROR_MM;
use crate::graphic::{GraphicShape, PlacedGraphic, board_graphic_placement};
use crate::index::{Area, IndexedItem, ItemRef, Rejected};
use crate::pick_filter::PickKind;
use crate::rect::RectNm;
use crate::region::Polygon;
use crate::shape::Shape;
use crate::units::{GeomError, PointNm};

/// The largest turn one indexed chord of an arc or circle spans, degrees.
const CHORD_DEG: f64 = 10.0;
/// The smallest turn a chord of a copper curve spans, degrees: 3600 chords
/// a turn at most, however large the curve.
const MIN_COPPER_CHORD_DEG: f64 = 0.1;

/// The outline a drawing is picked on: its points, and whether the last
/// joins the first.
struct Outline {
    points: Vec<PointNm>,
    closed: bool,
}

/// Index `graphic` when it is a kind the Graphics tools draw. A drawing
/// whose identity another drawing already has, or whose geometry cannot
/// convert, is listed as refused.
pub(crate) fn add_graphic(
    graphic: &BoardGraphic,
    areas: &mut Vec<Area>,
    items: &mut Vec<IndexedItem>,
    rejected: &mut Vec<Rejected>,
) {
    let Some(kind) = graphic.kind() else {
        return;
    };
    let item = ItemRef::Graphic {
        graphic: graphic.uuid,
        kind: PickKind::of_graphic(kind),
    };
    let taken = areas
        .iter()
        .any(|a| matches!(a.item, ItemRef::Graphic { graphic: id, .. } if id == graphic.uuid));
    if taken {
        rejected.push(Rejected {
            item,
            error: GeomError::DuplicateItem,
        });
        return;
    }
    let entries = outline(graphic).and_then(|found| {
        let Some((outline, radius, filled)) = found else {
            return Ok(None);
        };
        let pieces = pieces(&outline);
        let entries = pieces
            .into_iter()
            .map(|(a, b)| IndexedItem::new(item, Shape::Capsule { a, b, radius }))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some((outline, entries, filled)))
    });
    match entries {
        Ok(Some((outline, entries, filled))) => {
            let Some(bounds) = RectNm::bounding(outline.points.iter().copied()) else {
                return;
            };
            areas.push(Area {
                item,
                edges: entries.len(),
                // A filled drawing is picked inside too, as it is drawn
                // (#4326); an unfilled one by its stroke only.
                inside: kind == BoardGraphicKind::TextFrame || filled,
                region: Polygon::new(outline.points, Vec::new()),
                bounds,
                copper: None,
            });
            items.extend(entries);
        }
        Ok(None) => {}
        Err(error) => rejected.push(Rejected { item, error }),
    }
}

/// The pieces of `outline`: each point to the next, and back to the first
/// when it is closed.
fn pieces(outline: &Outline) -> Vec<(PointNm, PointNm)> {
    let points = &outline.points;
    let mut pieces: Vec<(PointNm, PointNm)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    if outline.closed && points.len() > 2 {
        pieces.push((points[points.len() - 1], points[0]));
    }
    if points.len() == 1 {
        pieces.push((points[0], points[0]));
    }
    pieces
}

/// The outline of `graphic`, its stroke's half width and whether it is
/// drawn filled with an area ([`crate::solid_area`]); `None` for a drawing
/// missing the points its kind needs.
fn outline(graphic: &BoardGraphic) -> Result<Option<(Outline, i64, bool)>, GeomError> {
    let Some(placed) = board_graphic_placement(graphic)? else {
        return Ok(None);
    };
    let filled = crate::graphic::solid_area(&placed).is_some();
    Ok(placed_outline(&placed, |_| CHORD_DEG).map(|outline| (outline, placed.width / 2, filled)))
}

/// The stroke of a placed drawing as capsules, one per piece of its
/// outline (an arc or circle in chords): what the design-rule check
/// measures a silkscreen drawing's stroke by; a filled drawing's area is
/// [`crate::solid_area`] besides (#4326). Empty for a text, which has no
/// outline here.
pub fn graphic_strokes(placed: &PlacedGraphic) -> Vec<Shape> {
    strokes(placed, |_| CHORD_DEG)
}

/// [`graphic_strokes`] of a drawing on copper (#2883), an arc or circle in
/// chords within [`ARC_CHORD_ERROR_MM`] of the curve, as a copper arc is
/// read.
pub fn copper_graphic_strokes(placed: &PlacedGraphic) -> Vec<Shape> {
    strokes(placed, copper_chord_deg)
}

fn strokes(placed: &PlacedGraphic, chord_deg: impl Fn(i64) -> f64) -> Vec<Shape> {
    let Some(outline) = placed_outline(placed, chord_deg) else {
        return Vec::new();
    };
    let radius = placed.width / 2;
    pieces(&outline)
        .into_iter()
        .map(|(a, b)| Shape::Capsule { a, b, radius })
        .collect()
}

/// The widest turn a chord of a copper curve of `radius` nm spans so it
/// strays at most [`ARC_CHORD_ERROR_MM`] from the curve; never above
/// [`CHORD_DEG`].
fn copper_chord_deg(radius: i64) -> f64 {
    let error = ARC_CHORD_ERROR_MM * 1e6;
    let r = radius.abs() as f64;
    if r <= error {
        return CHORD_DEG;
    }
    (2.0 * (1.0 - error / r).acos())
        .to_degrees()
        .clamp(MIN_COPPER_CHORD_DEG, CHORD_DEG)
}

fn placed_outline(placed: &PlacedGraphic, chord_deg: impl Fn(i64) -> f64) -> Option<Outline> {
    let outline = match placed.shape.clone() {
        GraphicShape::Line { a, b } => Outline {
            points: vec![a, b],
            closed: false,
        },
        GraphicShape::Arc {
            center,
            radius: r,
            start_deg,
            sweep_deg,
        } => Outline {
            points: arc_points(center, r, start_deg, sweep_deg, chord_deg(r)),
            closed: false,
        },
        GraphicShape::Circle { center, radius: r } => {
            let mut points = arc_points(center, r, 0.0, 360.0, chord_deg(r));
            points.pop();
            Outline {
                points,
                closed: true,
            }
        }
        GraphicShape::Polygon { points } => Outline {
            points,
            closed: true,
        },
        GraphicShape::Text(_) => return None,
    };
    Some(outline)
}

/// Points along an arc, at most `chord_deg` apart, both ends included.
fn arc_points(
    center: PointNm,
    radius: i64,
    start_deg: f64,
    sweep_deg: f64,
    chord_deg: f64,
) -> Vec<PointNm> {
    let most = (360.0 / MIN_COPPER_CHORD_DEG) as usize;
    let chords = ((sweep_deg.abs() / chord_deg).ceil() as usize).clamp(1, most);
    (0..=chords)
        .map(|i| {
            let t = (start_deg + sweep_deg * i as f64 / chords as f64).to_radians();
            PointNm::new(
                center.x + (radius as f64 * t.cos()).round() as i64,
                center.y + (radius as f64 * t.sin()).round() as i64,
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "graphic_index_tests.rs"]
mod tests;
