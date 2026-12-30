//! The curve shapes of a symbol body from their geometry (#2838): the Bezier
//! tool's last click and the `symbol_draw_*` commands make the same graphic
//! here, with the tool's stroke and no fill, on the part and body the draft
//! has active.

use signex_library::{SymbolGraphic, SymbolGraphicKind};

use super::PartView;
use crate::app::SymbolDraft;

/// The stroke a curve tool's click gives a new shape (mm).
const CURVE_STROKE_MM: f64 = 0.15;

/// Why [`curve_graphic`] made nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeRefusal {
    /// Not a Bezier, Elliptical Arc, Round Rectangle or Pie.
    NotACurve,
    /// The shape has no visible size, sweeps no angle, or holds a number
    /// that is not finite.
    Degenerate,
}

impl ShapeRefusal {
    /// The refusal as a command answers it.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::NotACurve => {
                "only a Bezier, elliptical arc, round rectangle or pie is drawn here"
            }
            Self::Degenerate => "the shape has no visible size or sweeps no angle",
        }
    }
}

fn is_curve(kind: &SymbolGraphicKind) -> bool {
    matches!(
        kind,
        SymbolGraphicKind::Bezier { .. }
            | SymbolGraphicKind::Pie { .. }
            | SymbolGraphicKind::EllipticalArc { .. }
            | SymbolGraphicKind::RoundRectangle { .. }
    )
}

/// `kind` as it is stored: the arc and pie angles in `[0, 360)`, read
/// counter-clockwise from the start to the end (the end may be the smaller
/// number: the sweep wraps through 0), and a round rectangle's radius held
/// to half its short side. The click gestures order a dragged pair before
/// they get here (`normalize_arc_commit_deg`).
fn committed(mut kind: SymbolGraphicKind) -> SymbolGraphicKind {
    if let SymbolGraphicKind::Pie {
        start_deg, end_deg, ..
    }
    | SymbolGraphicKind::EllipticalArc {
        start_deg, end_deg, ..
    } = &mut kind
    {
        *start_deg = start_deg.rem_euclid(360.0) + 0.0;
        *end_deg = end_deg.rem_euclid(360.0) + 0.0;
    }
    kind.clamp_corner_radius();
    kind
}

/// Whether the committed `kind` draws nothing. The Pie, Elliptical Arc and
/// Round Rectangle read the shared curve model's test (#1267); a Bezier
/// whose four points sit on one spot draws nothing either.
fn is_degenerate(kind: &SymbolGraphicKind) -> bool {
    match kind {
        SymbolGraphicKind::Bezier { points } => {
            let eps = signex_library::CHAIN_ENDPOINT_EPSILON_MM;
            !points.iter().flatten().all(|n| n.is_finite())
                || points.iter().all(|&p| dist_sq(p, points[0]) <= eps * eps)
        }
        other => other
            .curve_shape()
            .is_none_or(|shape| shape.is_degenerate()),
    }
}

/// The square of the distance from `a` to `b`.
pub(crate) fn dist_sq(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}

/// `kind` as a new graphic of the part and body `view` shows, so it only
/// draws there, as the render and hit-test filter reads it. No fill.
pub(crate) fn new_graphic(
    view: PartView,
    kind: SymbolGraphicKind,
    stroke_width: f64,
) -> SymbolGraphic {
    SymbolGraphic {
        body_style: view.body_tag(),
        kind,
        stroke_width,
        fill: None,
        part_number: view.part,
        unfilled: false,
    }
}

/// The curve `kind` as the graphic `draft` gets. Refused for another kind or
/// a shape that draws nothing.
pub(crate) fn curve_graphic(
    draft: &SymbolDraft,
    kind: SymbolGraphicKind,
) -> Result<SymbolGraphic, ShapeRefusal> {
    if !is_curve(&kind) {
        return Err(ShapeRefusal::NotACurve);
    }
    let kind = committed(kind);
    if is_degenerate(&kind) {
        return Err(ShapeRefusal::Degenerate);
    }
    Ok(new_graphic(PartView::of(draft), kind, CURVE_STROKE_MM))
}
