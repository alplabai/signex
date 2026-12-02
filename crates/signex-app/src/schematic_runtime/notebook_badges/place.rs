//! Where a Notebook badge stands on its part or label (#3210, mockup row
//! 197): at the first corner of the target's box whose badge covers no
//! part (its pins and pin names are inside its box), no net label and no
//! badge placed before it; the top-right corner when none is free. The
//! choice is made once for the sheet, at the sheet's fit zoom, so it does
//! not change while panning or zooming. See `docs/NOTEBOOK_ANNOTATIONS.md`,
//! "Notebook badges".

use signex_renderer::schematic::AnnotationFlagMetrics;
use signex_types::schematic::Aabb;

use super::metrics;

/// The canvas size, logical px, the placement assumes the sheet is fitted
/// into: the badges are sized for that zoom while the corners are chosen.
const FIT_CANVAS_PX: (f64, f64) = (1000.0, 700.0);
/// The zoom used when the sheet's paper has no usable size.
const FALLBACK_SCALE: f32 = 4.0;

/// A corner of the target's box, in the order they are tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BadgeCorner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

const CORNERS: [BadgeCorner; 4] = [
    BadgeCorner::TopRight,
    BadgeCorner::TopLeft,
    BadgeCorner::BottomRight,
    BadgeCorner::BottomLeft,
];

/// The zoom, screen px per mm, at which a `paper` sheet (width, height mm)
/// fills the assumed canvas: badges are placed at the size they have there.
pub(crate) fn placement_scale(paper: (f64, f64)) -> f32 {
    let (w, h) = paper;
    let scale = (FIT_CANVAS_PX.0 / w).min(FIT_CANVAS_PX.1 / h);
    if scale.is_finite() && scale > 0.0 {
        scale as f32
    } else {
        FALLBACK_SCALE
    }
}

/// The pole's foot of a badge at `corner` of `target`, sized by `m`: the
/// badge sits outside the box, touching it at that corner.
pub(crate) fn foot_at(corner: BadgeCorner, target: &Aabb, m: &AnnotationFlagMetrics) -> [f32; 2] {
    let (width, pole) = (f64::from(m.pennant_width_mm), f64::from(m.pole_mm));
    // A left badge ends one stroke short of the target's left edge, as a
    // right one starts one stroke inside its right edge: ending exactly on
    // the edge put the pennant a rounding error over a neighbour flush with
    // that edge, so the corner never read as free.
    let left = target.min_x - width - f64::from(m.stroke_mm);
    let (x, y) = match corner {
        BadgeCorner::TopRight => (target.max_x, target.min_y),
        BadgeCorner::TopLeft => (left, target.min_y),
        BadgeCorner::BottomRight => (target.max_x, target.max_y + pole),
        BadgeCorner::BottomLeft => (left, target.max_y + pole),
    };
    [x as f32, y as f32]
}

/// The world box a badge with its pole's foot at `foot` covers: the pole
/// and the pennant.
pub(crate) fn badge_box(foot: [f32; 2], m: &AnnotationFlagMetrics) -> Aabb {
    let [x, y] = foot.map(f64::from);
    Aabb::new(
        x - f64::from(m.stroke_mm),
        y - f64::from(m.pole_mm),
        x + f64::from(m.pennant_width_mm),
        y,
    )
}

/// One target to place a badge on: its box and, in `obstacles`, its own
/// entry (which its badge may touch).
pub(crate) struct Target {
    pub bbox: Aabb,
    pub own: Option<usize>,
}

/// The corner of each target, in order, at zoom `scale`. A badge takes the
/// first corner whose box overlaps no obstacle but its own target and no
/// badge placed before it, else the top-right corner.
pub(crate) fn choose_corners(
    targets: &[Target],
    obstacles: &[Aabb],
    scale: f32,
) -> Vec<BadgeCorner> {
    let m = metrics(scale);
    let mut taken: Vec<Aabb> = Vec::with_capacity(targets.len());
    let mut corners = Vec::with_capacity(targets.len());
    for target in targets {
        let free = |corner: BadgeCorner| {
            let area = badge_box(foot_at(corner, &target.bbox, &m), &m);
            let covers_obstacle = obstacles
                .iter()
                .enumerate()
                .any(|(i, o)| Some(i) != target.own && o.overlaps_interior(&area));
            !covers_obstacle && !taken.iter().any(|t| t.overlaps_interior(&area))
        };
        let corner = CORNERS
            .into_iter()
            .find(|&c| free(c))
            .unwrap_or(BadgeCorner::TopRight);
        taken.push(badge_box(foot_at(corner, &target.bbox, &m), &m));
        corners.push(corner);
    }
    corners
}
