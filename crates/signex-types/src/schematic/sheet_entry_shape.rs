//! How a plain sheet entry (one with no harness type) is drawn, on the canvas
//! and on paper alike (#4073): a tab across the sheet symbol's edge, pointing
//! by its direction, with its name inside the symbol past the tab. One
//! geometry for both, so the two cannot drift.

use super::{ChildSheet, HAlign, Point, SheetPin};

/// How far the tab reaches into the sheet symbol.
pub const PLAIN_SHEET_ENTRY_TAB_LENGTH_MM: f64 = 2.54;
/// Half the tab's height across the edge.
pub const PLAIN_SHEET_ENTRY_TAB_HALF_HEIGHT_MM: f64 = 0.635;
/// The gap between the tab's inner end and the name.
const NAME_GAP_MM: f64 = 0.5;

/// The edge of the sheet symbol an entry sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetEdge {
    Left,
    Right,
    Top,
    Bottom,
}

/// What a plain sheet entry draws: its tab outline, and where and how its
/// name is written. A top or bottom entry's name reads bottom to top
/// (rotated -90 degrees in the y-down sheet frame), as vertical label text
/// does.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetEntryShape {
    pub edge: SheetEdge,
    pub outline: Vec<Point>,
    pub name_at: Point,
    pub name_rotation_deg: f64,
    pub name_h_align: HAlign,
}

/// The edge of `sheet` nearest `p`.
pub fn sheet_edge_of(sheet: &ChildSheet, p: Point) -> SheetEdge {
    let (x0, y0) = (sheet.position.x, sheet.position.y);
    let (x1, y1) = (x0 + sheet.size.0, y0 + sheet.size.1);
    let (left, right) = (x0.min(x1), x0.max(x1));
    let (top, bottom) = (y0.min(y1), y0.max(y1));
    let candidates = [
        ((p.x - left).abs(), SheetEdge::Left),
        ((p.x - right).abs(), SheetEdge::Right),
        ((p.y - top).abs(), SheetEdge::Top),
        ((p.y - bottom).abs(), SheetEdge::Bottom),
    ];
    candidates
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(SheetEdge::Left, |(_, edge)| edge)
}

/// The shape of `pin`, a plain entry of `sheet`.
pub fn sheet_entry_shape(sheet: &ChildSheet, pin: &SheetPin) -> SheetEntryShape {
    let edge = sheet_edge_of(sheet, pin.position);
    let (l, h) = (
        PLAIN_SHEET_ENTRY_TAB_LENGTH_MM,
        PLAIN_SHEET_ENTRY_TAB_HALF_HEIGHT_MM,
    );
    // In tab coordinates: `u` runs from the edge into the symbol, `v` along
    // the edge.
    let local: Vec<(f64, f64)> = match pin.direction.trim().to_ascii_lowercase().as_str() {
        // Into the child sheet: the point is inside.
        "input" => vec![(0.0, -h), (l - h, -h), (l, 0.0), (l - h, h), (0.0, h)],
        // Out of it: the point is on the edge.
        "output" => vec![(0.0, 0.0), (h, -h), (l, -h), (l, h), (h, h)],
        "bidirectional" => vec![
            (0.0, 0.0),
            (h, -h),
            (l - h, -h),
            (l, 0.0),
            (l - h, h),
            (h, h),
        ],
        _ => vec![(0.0, -h), (l, -h), (l, h), (0.0, h)],
    };
    let p = pin.position;
    let (nx, ny) = match edge {
        SheetEdge::Left => (1.0, 0.0),
        SheetEdge::Right => (-1.0, 0.0),
        SheetEdge::Top => (0.0, 1.0),
        SheetEdge::Bottom => (0.0, -1.0),
    };
    // `v` is the inward normal turned a quarter.
    let at = |u: f64, v: f64| Point::new(p.x + u * nx - v * ny, p.y + u * ny + v * nx);
    let outline = local.into_iter().map(|(u, v)| at(u, v)).collect();
    let name_at = at(l + NAME_GAP_MM, 0.0);
    let (name_rotation_deg, name_h_align) = match edge {
        SheetEdge::Left => (0.0, HAlign::Left),
        SheetEdge::Right => (0.0, HAlign::Right),
        SheetEdge::Top => (-90.0, HAlign::Right),
        SheetEdge::Bottom => (-90.0, HAlign::Left),
    };
    SheetEntryShape {
        edge,
        outline,
        name_at,
        name_rotation_deg,
        name_h_align,
    }
}

#[cfg(test)]
#[path = "sheet_entry_shape_tests.rs"]
mod tests;
