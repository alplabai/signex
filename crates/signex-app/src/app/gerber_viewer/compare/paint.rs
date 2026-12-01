//! What Compare with board draws on the board view (mockup row 193d), over
//! the layers: the source board as white outlines with its keep-outs pink,
//! a dashed yellow box where copper is missing, a cyan box around extra
//! copper, an orange ring on a drill whose size differs, and a ring on the
//! selected difference. The canvas calls `draw` after the layers and `fade`
//! while it draws them.

use iced::widget::canvas::{Frame, LineDash, Path, Stroke};
use iced::{Color, Point, Size};
use pcb_geom::PointNm;
use signex_gerber::{Difference, DifferenceKind};

use super::colours::{self, BOARD, KEEPOUT, colour};
use super::state::CompareState;
use crate::app::gerber_viewer::canvas::BoardFit;
use crate::app::gerber_viewer::state::OpenPackage;

/// How strong the files draw while Differences only is on.
const FADE: f32 = 0.22;
/// The board's outlines, against the marks.
const BOARD_ALPHA: f32 = 0.85;
const COPPER_ALPHA: f32 = 0.35;
/// Points per quarter turn of a round shape of the board's copper.
const ROUND_STEPS: usize = 6;
/// A drill ring's reach past the hole, as a factor of its radius.
const RING_REACH: f64 = 1.3;

/// The strength the package's own layers draw at: full, or faded while
/// Differences only is on.
pub fn fade(open: &OpenPackage) -> f32 {
    match open.compare.as_ref() {
        Some(compare) if compare.differences_only => FADE,
        _ => 1.0,
    }
}

/// The overlay, the marks and the selection ring, in that order. `slop` is
/// the view's own pixel unit (a click's reach), `dash` its dash and gap.
pub fn draw(
    open: &OpenPackage,
    frame: &mut Frame,
    fit: &BoardFit,
    slop: f32,
    accent: Color,
    dash: [f32; 2],
) {
    let Some(compare) = open.compare.as_ref() else {
        return;
    };
    if compare.overlay {
        draw_board(compare, frame, fit, slop);
    }
    for (place, difference) in compare.differences().iter().enumerate() {
        if compare.is_marked(place) {
            draw_mark(frame, fit, slop, dash, difference);
        }
    }
    if let Some(difference) = compare.selected_difference() {
        let (centre, radius) = reach(fit, difference);
        let ring = Path::circle(centre, radius.max(slop * 1.5) + slop);
        let stroke = Stroke::default().with_color(accent).with_width(slop / 2.0);
        frame.stroke(&ring, stroke);
    }
}

fn draw_board(compare: &CompareState, frame: &mut Frame, fit: &BoardFit, slop: f32) {
    let Some(comparison) = compare.comparison.as_deref() else {
        return;
    };
    let overlay = &comparison.overlay;
    let thin = Stroke::default().with_width(slop / 5.0);
    let white = |alpha: f32| {
        thin.with_color(Color {
            a: alpha,
            ..colour(BOARD)
        })
    };
    for (_, shapes) in &overlay.copper {
        for shape in shapes {
            frame.stroke(&polygon(fit, &shape.ring(ROUND_STEPS)), white(COPPER_ALPHA));
        }
    }
    let outline = Stroke::default().with_width(slop / 3.0).with_color(Color {
        a: BOARD_ALPHA,
        ..colour(BOARD)
    });
    for ring in &overlay.outline {
        frame.stroke(&polygon(fit, ring), outline);
    }
    let keepout = Stroke::default()
        .with_width(slop / 3.0)
        .with_color(colour(KEEPOUT));
    for ring in &overlay.keepouts {
        frame.stroke(&polygon(fit, ring), keepout);
    }
}

/// The mark of one difference, in the colour of its kind.
fn draw_mark(frame: &mut Frame, fit: &BoardFit, slop: f32, dash: [f32; 2], d: &Difference) {
    let tone = colours::tone(d.kind);
    let stroke = Stroke::default()
        .with_color(colour(tone.canvas))
        .with_width(slop / 3.0);
    let (centre, radius) = reach(fit, d);
    match d.kind {
        DifferenceKind::MissingCopper => {
            let dashed = Stroke {
                line_dash: LineDash {
                    segments: &dash,
                    offset: 0,
                },
                ..stroke
            };
            frame.stroke(&boxed(fit, slop, d), dashed);
        }
        DifferenceKind::ExtraCopper => frame.stroke(&boxed(fit, slop, d), stroke),
        DifferenceKind::DrillSizeMismatch => {
            let ring = Path::circle(centre, radius.max(slop));
            frame.stroke(&ring, stroke.with_width(slop / 2.0));
        }
        DifferenceKind::NotReadable => frame.stroke(&Path::circle(centre, slop), stroke),
        // A file with no board layer is drawn, not compared: no mark.
        DifferenceKind::UnmatchedLayer => {}
    }
}

/// A box on the canvas around the difference's extent, at least a few
/// pixels across.
fn boxed(fit: &BoardFit, slop: f32, d: &Difference) -> Path {
    let (lo, hi) = d.extent.unwrap_or((d.at, d.at));
    let (a, b) = (fit.to_screen(lo), fit.to_screen(hi));
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    let (width, height) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    let (width, height) = (width.max(slop), height.max(slop));
    let pad = slop / 2.0;
    Path::rectangle(
        Point::new(left - pad, top - pad),
        Size::new(width + 2.0 * pad, height + 2.0 * pad),
    )
}

/// Where a difference sits on the canvas and how far it reaches: the middle
/// of its extent (or its point) and the radius that holds it; a hole's
/// radius is its larger size, with a margin.
fn reach(fit: &BoardFit, d: &Difference) -> (Point, f32) {
    let (lo, hi) = d.extent.unwrap_or((d.at, d.at));
    let middle = PointNm::new((lo.x + hi.x) / 2, (lo.y + hi.y) / 2);
    let nm = if d.kind == DifferenceKind::DrillSizeMismatch {
        let larger = d.size_in_file_nm.max(d.size_on_board_nm).unwrap_or(0);
        larger as f64 / 2.0 * RING_REACH
    } else {
        let (dx, dy) = ((hi.x - lo.x) as f64, (hi.y - lo.y) as f64);
        dx.hypot(dy) / 2.0
    };
    (fit.to_screen(middle), (nm * fit.scale) as f32)
}

/// The closed outline of a ring of points on the canvas.
fn polygon(fit: &BoardFit, ring: &[PointNm]) -> Path {
    Path::new(|builder| {
        let mut points = ring.iter().map(|p| fit.to_screen(*p));
        if let Some(first) = points.next() {
            builder.move_to(first);
            for point in points {
                builder.line_to(point);
            }
            builder.close();
        }
    })
}
