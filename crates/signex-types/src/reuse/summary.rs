//! What a snippet holds, as the Snippets panel shows it on its card (#3141):
//! its part, wire and net label counts and a thumbnail of its wires and
//! parts. Pure: the caller reads the sheet.

use crate::schematic::{LabelType, Point, SchematicSheet};

/// Most wires and parts a thumbnail draws; a larger snippet is drawn from
/// its first ones.
pub const THUMBNAIL_MAX_ITEMS: usize = 200;

/// Half the side of the box a part is drawn as in a thumbnail, in mm.
const PART_HALF_SIDE_MM: f64 = 2.54;

/// A snippet's counts and thumbnail.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnippetSummary {
    /// Parts, power ports left out.
    pub parts: usize,
    pub wires: usize,
    /// Net, global and hierarchical labels.
    pub net_labels: usize,
    pub thumbnail: SnippetThumbnail,
}

/// A snippet's wires and parts scaled into the unit square (y down, the
/// longer side spanning 0..1, the shorter one centred).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnippetThumbnail {
    /// Each wire as its two ends.
    pub wires: Vec<[(f32, f32); 2]>,
    /// Each part as the corners of its box: left, top, right, bottom.
    pub parts: Vec<[f32; 4]>,
}

impl SnippetThumbnail {
    pub fn is_empty(&self) -> bool {
        self.wires.is_empty() && self.parts.is_empty()
    }
}

/// The summary of the snippet `sheet`.
pub fn summarize(sheet: &SchematicSheet) -> SnippetSummary {
    let parts: Vec<Point> = sheet
        .symbols
        .iter()
        .filter(|symbol| !symbol.is_power)
        .map(|symbol| symbol.position)
        .collect();
    let net_labels = sheet
        .labels
        .iter()
        .filter(|label| label.label_type != LabelType::Power)
        .count();
    let wires: Vec<(Point, Point)> = sheet
        .wires
        .iter()
        .map(|wire| (wire.start, wire.end))
        .collect();
    SnippetSummary {
        parts: parts.len(),
        wires: wires.len(),
        net_labels,
        thumbnail: thumbnail(&wires, &parts),
    }
}

/// The wires and the part boxes, scaled together into the unit square.
fn thumbnail(wires: &[(Point, Point)], parts: &[Point]) -> SnippetThumbnail {
    let wires: Vec<(Point, Point)> = wires
        .iter()
        .copied()
        .filter(|(a, b)| finite(*a) && finite(*b))
        .take(THUMBNAIL_MAX_ITEMS)
        .collect();
    let boxes: Vec<[f64; 4]> = parts
        .iter()
        .copied()
        .filter(|p| finite(*p))
        .take(THUMBNAIL_MAX_ITEMS)
        .map(|p| {
            [
                p.x - PART_HALF_SIDE_MM,
                p.y - PART_HALF_SIDE_MM,
                p.x + PART_HALF_SIDE_MM,
                p.y + PART_HALF_SIDE_MM,
            ]
        })
        .collect();
    let corners = wires
        .iter()
        .flat_map(|(a, b)| [(a.x, a.y), (b.x, b.y)])
        .chain(boxes.iter().flat_map(|b| [(b[0], b[1]), (b[2], b[3])]));
    let Some(bounds) = bounds_of(corners) else {
        return SnippetThumbnail::default();
    };
    let scale = Scale::of(bounds);
    SnippetThumbnail {
        wires: wires
            .iter()
            .map(|(a, b)| [scale.apply(a.x, a.y), scale.apply(b.x, b.y)])
            .collect(),
        parts: boxes
            .iter()
            .map(|b| {
                let (l, t) = scale.apply(b[0], b[1]);
                let (r, bottom) = scale.apply(b[2], b[3]);
                [l, t, r, bottom]
            })
            .collect(),
    }
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// Min x, min y, max x, max y of `points`; `None` when there are none.
fn bounds_of(points: impl Iterator<Item = (f64, f64)>) -> Option<[f64; 4]> {
    points.fold(None, |acc, (x, y)| {
        Some(match acc {
            None => [x, y, x, y],
            Some([l, t, r, b]) => [l.min(x), t.min(y), r.max(x), b.max(y)],
        })
    })
}

/// World mm to the unit square: the longer side spans 0..1.
struct Scale {
    origin: (f64, f64),
    factor: f64,
    offset: (f64, f64),
}

impl Scale {
    fn of([l, t, r, b]: [f64; 4]) -> Self {
        let (w, h) = (r - l, b - t);
        let side = w.max(h);
        let factor = if side > 0.0 { 1.0 / side } else { 0.0 };
        Self {
            origin: (l, t),
            factor,
            offset: ((1.0 - w * factor) / 2.0, (1.0 - h * factor) / 2.0),
        }
    }

    fn apply(&self, x: f64, y: f64) -> (f32, f32) {
        (
            ((x - self.origin.0) * self.factor + self.offset.0) as f32,
            ((y - self.origin.1) * self.factor + self.offset.1) as f32,
        )
    }
}
