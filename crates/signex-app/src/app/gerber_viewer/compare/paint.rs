//! What Compare with board draws on the board view (mockup row 193d), over
//! the layers: the source board as white outlines with its keep-outs
//! hatched pink, missing copper as its own shape (a missing track along its
//! path) in yellow dashes, extra copper as its own cyan shape, an orange
//! ring on a drill whose size differs, and a rounded dashed box in its
//! kind's colour round the selected difference. The canvas calls `draw`
//! after the layers into its cached picture, `fade` while it draws them,
//! and `labels` over the cached picture for the words (the selected kind,
//! each keep-out's name).

use iced::widget::canvas::{self, Frame, LineDash, Path, Stroke};
use iced::{Color, Pixels, Point, Size};
use pcb_geom::{PointNm, Shape};
use signex_gerber::{Difference, DifferenceKind};

use super::colours::{self, BOARD, KEEPOUT, colour};
use super::hatch::hatch;
use super::state::CompareState;
use crate::app::gerber_viewer::canvas::{BoardFit, shape_path};
use crate::app::gerber_viewer::state::OpenPackage;

/// How strong the files draw while Differences only is on.
const FADE: f32 = 0.22;
/// The board's outlines, against the marks.
const BOARD_ALPHA: f32 = 0.85;
const COPPER_ALPHA: f32 = 0.35;
/// Extra copper's fill, under its outline.
const EXTRA_FILL_ALPHA: f32 = 0.35;
/// A keep-out's wash, under its hatch.
const KEEPOUT_FILL_ALPHA: f32 = 0.12;
/// Points per quarter turn of a round shape of the board's copper.
const ROUND_STEPS: usize = 6;
/// A drill ring's reach past the hole, as a factor of its radius.
const RING_REACH: f64 = 1.3;
/// A keep-out's hatch: the gap between its lines, in slops.
const HATCH_SLOPS: f32 = 1.5;

/// The words drawn on the board while comparing, from the catalog.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notes {
    /// The selected difference's kind: "Missing copper".
    pub selected: Option<String>,
    /// By place in the overlay's keep-outs: "Keep-Out K1 · Bottom".
    pub keepouts: Vec<String>,
}

/// The strength the package's own layers draw at: full, or faded while
/// Differences only is on.
pub fn fade(open: &OpenPackage) -> f32 {
    match open.compare.as_ref() {
        Some(compare) if compare.differences_only => FADE,
        _ => 1.0,
    }
}

/// The overlay, the marks and the selection box, in that order. `slop` is
/// the view's own pixel unit (a click's reach), `dash` its dash and gap.
pub fn draw(open: &OpenPackage, frame: &mut Frame, fit: &BoardFit, slop: f32, dash: [f32; 2]) {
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
        let (top_left, size) = selection_box(fit, slop, difference);
        let edge = Path::new(|b| b.rounded_rectangle(top_left, size, slop.into()));
        let stroke = Stroke::default()
            .with_color(colour(colours::tone(difference.kind).canvas))
            .with_width(slop / 4.0);
        frame.stroke(&edge, dashed(stroke, &dash));
    }
}

/// The selected kind over its box and each keep-out's name over its
/// top-left corner, drawn over the cached picture so a language change
/// needs no redraw of the layers.
pub fn labels(open: &OpenPackage, frame: &mut Frame, fit: &BoardFit, notes: &Notes, slop: f32) {
    let Some(compare) = open.compare.as_ref() else {
        return;
    };
    let size = slop * 3.0;
    if let (Some(difference), Some(words)) = (compare.selected_difference(), &notes.selected) {
        let (top_left, _) = selection_box(fit, slop, difference);
        let at = Point::new(top_left.x, top_left.y - size * 0.7);
        let ink = colour(colours::tone(difference.kind).canvas);
        put_text(frame, at, words, ink, size);
    }
    let Some(comparison) = compare.comparison.as_deref() else {
        return;
    };
    if !compare.overlay {
        return;
    }
    for (keepout, words) in comparison.overlay.keepouts.iter().zip(&notes.keepouts) {
        let points: Vec<Point> = keepout.ring.iter().map(|p| fit.to_screen(*p)).collect();
        let left = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        let top = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        if left.is_finite() && top.is_finite() {
            let at = Point::new(left, top - size * 0.7);
            put_text(frame, at, words, colour(KEEPOUT), size);
        }
    }
}

fn put_text(frame: &mut Frame, at: Point, words: &str, ink: Color, size: f32) {
    frame.fill_text(canvas::Text {
        content: words.to_string(),
        position: at,
        color: ink,
        size: Pixels(size),
        align_y: iced::alignment::Vertical::Center,
        ..canvas::Text::default()
    });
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
    let pink = colour(KEEPOUT);
    let edge = Stroke::default().with_width(slop / 3.0).with_color(pink);
    let line = Stroke::default().with_width(slop / 5.0).with_color(pink);
    for keepout in &overlay.keepouts {
        let area = polygon(fit, &keepout.ring);
        frame.fill(
            &area,
            Color {
                a: KEEPOUT_FILL_ALPHA,
                ..pink
            },
        );
        let points: Vec<Point> = keepout.ring.iter().map(|p| fit.to_screen(*p)).collect();
        for (a, b) in hatch(&points, slop * HATCH_SLOPS, frame.size()) {
            frame.stroke(&Path::line(a, b), line);
        }
        frame.stroke(&area, edge);
    }
}

/// `stroke` dashed with `dash`.
fn dashed<'a>(stroke: Stroke<'a>, dash: &'a [f32]) -> Stroke<'a> {
    Stroke {
        line_dash: LineDash {
            segments: dash,
            offset: 0,
        },
        ..stroke
    }
}

/// The mark of one difference, in the colour of its kind: the copper's own
/// shapes where it has them, else a box round its extent.
fn draw_mark(frame: &mut Frame, fit: &BoardFit, slop: f32, dash: [f32; 2], d: &Difference) {
    let ink = colour(colours::tone(d.kind).canvas);
    let stroke = Stroke::default().with_color(ink).with_width(slop / 3.0);
    let (centre, radius) = reach(fit, d);
    match d.kind {
        DifferenceKind::MissingCopper if !d.shapes.is_empty() => {
            for shape in &d.shapes {
                draw_missing(frame, fit, slop, dash, ink, shape);
            }
        }
        DifferenceKind::MissingCopper => frame.stroke(&boxed(fit, slop, d), dashed(stroke, &dash)),
        DifferenceKind::ExtraCopper if !d.shapes.is_empty() => {
            let wash = Color {
                a: EXTRA_FILL_ALPHA,
                ..ink
            };
            for shape in &d.shapes {
                let path = shape_path(fit, shape);
                frame.fill(&path, wash);
                frame.stroke(&path, stroke);
            }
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

/// One shape of missing copper: a track as a thick dashed line along its
/// path, as wide as the track (never thinner than half a slop); any other
/// shape as its dashed outline.
fn draw_missing(
    frame: &mut Frame,
    fit: &BoardFit,
    slop: f32,
    dash: [f32; 2],
    ink: Color,
    shape: &Shape,
) {
    if let Shape::Capsule { a, b, radius } = *shape {
        let width = ((2 * radius) as f64 * fit.scale) as f32;
        let width = width.max(slop / 2.0);
        // Dashes grow with the line, so a wide track still reads dashed.
        let grow = (width / (slop / 3.0)).max(1.0);
        let pattern = [dash[0] * grow, dash[1] * grow];
        let line = Stroke::default().with_color(ink).with_width(width);
        frame.stroke(
            &Path::line(fit.to_screen(a), fit.to_screen(b)),
            dashed(line, &pattern),
        );
        return;
    }
    let line = Stroke::default().with_color(ink).with_width(slop / 3.0);
    frame.stroke(&shape_path(fit, shape), dashed(line, &dash));
}

/// A box on the canvas around the difference's extent, at least a few
/// pixels across.
fn boxed(fit: &BoardFit, slop: f32, d: &Difference) -> Path {
    let (top_left, size) = extent_box(fit, slop, d, slop / 2.0);
    Path::rectangle(top_left, size)
}

/// The selection's box: the extent with a slop of room on each side.
fn selection_box(fit: &BoardFit, slop: f32, d: &Difference) -> (Point, Size) {
    extent_box(fit, slop, d, slop * 1.5)
}

/// The difference's extent on the canvas, at least a slop across, grown by
/// `pad` on each side.
fn extent_box(fit: &BoardFit, slop: f32, d: &Difference, pad: f32) -> (Point, Size) {
    let (lo, hi) = d.extent.unwrap_or((d.at, d.at));
    let (a, b) = (fit.to_screen(lo), fit.to_screen(hi));
    let (left, top) = (a.x.min(b.x), a.y.min(b.y));
    let (width, height) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    let (width, height) = (width.max(slop), height.max(slop));
    (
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
