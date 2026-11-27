//! Where a block diagram's marks go: block outlines by shape, port
//! anchors and a connection's arrow head. A connection's route and its
//! label point are the model's (`BlockDiagram::route`), the ones the canvas
//! draws (#3181). Diagram mm, y down.

use signex_types::block_diagram::{Block, BlockPort, BlockShape, PortSide};
use signex_types::schematic::Point;

/// Segments per quarter turn of a rounded corner.
const CORNER_STEPS: usize = 4;
/// Segments around an ellipse.
const ELLIPSE_STEPS: usize = 48;
/// A rounded corner's radius as a share of the block's shorter side.
const CORNER_SHARE: f64 = 0.15;
/// The shortest arrow head, mm; a thick line gets a longer one.
const MIN_ARROW_MM: f64 = 2.0;
/// Points closer than this are one point.
const SAME_MM: f64 = 1e-9;

/// The block's outline as a closed ring, by its shape.
pub(super) fn block_outline(block: &Block) -> Vec<Point> {
    let (x, y) = (block.position.x, block.position.y);
    let (w, h) = (block.width_mm, block.height_mm);
    match block.shape {
        BlockShape::Rectangle => vec![
            Point::new(x, y),
            Point::new(x + w, y),
            Point::new(x + w, y + h),
            Point::new(x, y + h),
        ],
        BlockShape::RoundedRectangle => {
            let r = w.min(h) * CORNER_SHARE;
            // Corner centres clockwise from the top right, each with the
            // angle its arc starts at (y down, so -90° points up).
            let corners = [
                (x + w - r, y + r, -90.0_f64),
                (x + w - r, y + h - r, 0.0),
                (x + r, y + h - r, 90.0),
                (x + r, y + r, 180.0),
            ];
            corners
                .into_iter()
                .flat_map(|(cx, cy, start)| {
                    (0..=CORNER_STEPS).map(move |i| {
                        let t = (start + 90.0 * i as f64 / CORNER_STEPS as f64).to_radians();
                        Point::new(cx + r * t.cos(), cy + r * t.sin())
                    })
                })
                .collect()
        }
        BlockShape::Ellipse => {
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            (0..ELLIPSE_STEPS)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / ELLIPSE_STEPS as f64;
                    Point::new(cx + w / 2.0 * t.cos(), cy + h / 2.0 * t.sin())
                })
                .collect()
        }
        BlockShape::Hexagon => {
            let k = (h / 2.0).min(w / 4.0);
            vec![
                Point::new(x, y + h / 2.0),
                Point::new(x + k, y),
                Point::new(x + w - k, y),
                Point::new(x + w, y + h / 2.0),
                Point::new(x + w - k, y + h),
                Point::new(x + k, y + h),
            ]
        }
    }
}

/// Where `port` sits on `block`'s edge, and the unit step from there into
/// the block. An offset past the edge's end sits at that end.
pub(super) fn port_anchor(block: &Block, port: &BlockPort) -> (Point, Point) {
    let (x, y) = (block.position.x, block.position.y);
    let (w, h) = (block.width_mm, block.height_mm);
    let along = |len: f64| port.offset_mm.clamp(0.0, len);
    match port.side {
        PortSide::Left => (Point::new(x, y + along(h)), Point::new(1.0, 0.0)),
        PortSide::Right => (Point::new(x + w, y + along(h)), Point::new(-1.0, 0.0)),
        PortSide::Top => (Point::new(x + along(w), y), Point::new(0.0, 1.0)),
        PortSide::Bottom => (Point::new(x + along(w), y + h), Point::new(0.0, -1.0)),
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// The filled arrow head at the end of `path`, its tip on the last point;
/// `None` for a path with no length.
pub(super) fn arrow_head(path: &[Point], width_mm: f64) -> Option<Vec<Point>> {
    let [.., from, tip] = path else {
        return None;
    };
    let len = distance(*from, *tip);
    if len <= SAME_MM {
        return None;
    }
    let (ux, uy) = ((tip.x - from.x) / len, (tip.y - from.y) / len);
    let long = (width_mm * 4.0).max(MIN_ARROW_MM).min(len);
    let half = long * 0.4;
    let base = Point::new(tip.x - ux * long, tip.y - uy * long);
    Some(vec![
        *tip,
        Point::new(base.x - uy * half, base.y + ux * half),
        Point::new(base.x + uy * half, base.y - ux * half),
    ])
}

/// `route` drawn once per point: a point on top of the one before is left
/// out, so the arrow head has a last segment with length.
pub(super) fn without_repeats(route: Vec<Point>) -> Vec<Point> {
    let mut path: Vec<Point> = Vec::with_capacity(route.len());
    for point in route {
        if path
            .last()
            .is_none_or(|last| distance(*last, point) > SAME_MM)
        {
            path.push(point);
        }
    }
    path
}
