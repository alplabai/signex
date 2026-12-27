//! What a directive draws besides a region's outline, in each Display style
//! (#3397): Box, Tag or Glyph only. One lowering for the canvas, SVG, PDF and
//! print, so every output draws the same marks. No style draws a port shape;
//! a stem's junction dot is a sheet junction the engine adds
//! (`signex_engine`, `stem_dots`), never part of these marks. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`, "Drawing".

use super::directive::{DirectiveDisplay, SchDirective, diff_pair_halves};
use super::directive_flag::{
    DIRECTIVE_FLAG_PAD_MM, DIRECTIVE_FLAG_TEXT_MM, directive_flag, directive_flag_line_origin,
};
use super::{Aabb, Point};

/// One line of directive text: its top-left corner, its text and whether it
/// is bold. Fixed English, like every sheet output.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectiveText {
    pub origin: Point,
    pub text: String,
    pub bold: bool,
}

/// The marks of one directive, in sheet mm.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DirectiveDrawing {
    /// Closed outlines filled with the paper and stroked in the directive
    /// colour (a Tag's pill, a Glyph only square); drawn over the wire.
    pub plates: Vec<Vec<Point>>,
    /// Solid strokes: a stem, a box, a glyph.
    pub strokes: Vec<(Point, Point)>,
    pub texts: Vec<DirectiveText>,
    /// The directive's own colour (#4358), drawn instead of the theme's
    /// directive colour; `None` draws in the theme's.
    pub color: Option<crate::theme::Color>,
}

impl DirectiveDrawing {
    /// The box around every mark; `None` when nothing is drawn.
    pub fn bounds(&self) -> Option<Aabb> {
        let points = (self.plates.iter().flatten())
            .chain(self.strokes.iter().flat_map(|(a, b)| [a, b]))
            .copied();
        let mut out: Option<Aabb> = None;
        for p in points {
            let one = Aabb::new(p.x, p.y, p.x, p.y);
            out = Some(out.map_or(one, |b| b.union(&one)));
        }
        out
    }
}

/// A Tag's height and a Glyph only square's side, in mm.
const TAG_H_MM: f64 = 2.1;
/// The width of a kind glyph inside a Tag or a square.
const KIND_GLYPH_MM: f64 = 1.05;
/// The gap between a Tag's kind glyph and its text.
const TAG_GAP_MM: f64 = 0.5;
/// The advance of one Tag character, as generous as a flag's.
const TAG_CHAR_MM: f64 = DIRECTIVE_FLAG_TEXT_MM * 0.66;
/// How far a Net Blanket's Tag or square sits in from its outline's corner.
const BLANKET_INSET_MM: f64 = 2.54;
/// The unit of the coupled-pair glyph: the glyph is 15 units wide.
const PAIR_UNIT_MM: f64 = 0.18;
/// Straight pieces per curve of the coupled-pair glyph.
const CURVE_STEPS: usize = 6;

/// The marks `directive` draws in its Display style, besides a region's
/// own outline. `net` is the net the directive sits on, when known; a
/// pair's Tag names its pair and half from it. `glyph_scale` (at least 1)
/// enlarges the coupled-pair glyph so it stays readable when zoomed out.
pub fn directive_drawing(
    directive: &SchDirective,
    net: Option<&str>,
    glyph_scale: f64,
) -> DirectiveDrawing {
    let mut out = DirectiveDrawing {
        color: directive.color(),
        ..DirectiveDrawing::default()
    };
    let at = directive.anchor();
    match (directive, directive.display()) {
        (SchDirective::CompileMask { .. }, _) => {}
        (SchDirective::DiffPair { .. }, DirectiveDisplay::Box | DirectiveDisplay::Glyph) => {
            pair_glyph(&mut out, at, glyph_scale.max(1.0));
        }
        (SchDirective::DiffPair { .. }, DirectiveDisplay::Tag) => {
            let text = pair_tag_text(directive, net);
            tag(&mut out, at, Kind::Pair, text);
        }
        (_, DirectiveDisplay::Box) => boxed(&mut out, directive),
        (SchDirective::NetParameters { .. }, DirectiveDisplay::Tag) => {
            let text = directive.net_class().unwrap_or("Net Parameters");
            tag(&mut out, at, Kind::Class, text.to_string());
        }
        (SchDirective::NetParameters { .. }, DirectiveDisplay::Glyph) => {
            square(&mut out, at);
        }
        (SchDirective::Blanket { .. }, style) => {
            let (Some(class), Some(r)) = (directive.net_class(), directive.region()) else {
                return out;
            };
            if style == DirectiveDisplay::Tag {
                let w = tag_width(class);
                let start = Point::new(r.max_x - BLANKET_INSET_MM - w, r.min_y);
                tag(&mut out, start, Kind::Class, class.to_string());
            } else {
                let centre = Point::new(r.max_x - BLANKET_INSET_MM - TAG_H_MM * 0.5, r.min_y);
                square(&mut out, centre);
            }
        }
    }
    out
}

/// The Box style: the flag on its stem (a Net Parameters directive) or
/// under the outline (a Net Blanket), as `directive_flag` lays it out.
fn boxed(out: &mut DirectiveDrawing, directive: &SchDirective) {
    let Some(flag) = directive_flag(directive) else {
        return;
    };
    out.strokes.extend(flag.stem);
    out.strokes.extend(rect_edges(&flag.rect));
    for (i, line) in flag.lines.iter().enumerate() {
        out.texts.push(DirectiveText {
            origin: directive_flag_line_origin(&flag, i),
            text: line.clone(),
            bold: i == 0,
        });
    }
}

/// What a Tag shows.
#[derive(Clone, Copy)]
enum Kind {
    /// A net class: three short bars.
    Class,
    /// A differential pair: two opposed arrows.
    Pair,
}

/// A pair's Tag text: `USB +` / `USB −` from the net it sits on, else its
/// class, else `Diff Pair`.
fn pair_tag_text(directive: &SchDirective, net: Option<&str>) -> String {
    if let Some(net) = net
        && let Some(halves) = diff_pair_halves(net, true)
    {
        let sign = if net == halves.positive {
            "+"
        } else {
            "\u{2212}"
        };
        return format!("{} {sign}", halves.name);
    }
    directive
        .diff_pair_class()
        .unwrap_or("Diff Pair")
        .to_string()
}

fn tag_width(text: &str) -> f64 {
    2.0 * DIRECTIVE_FLAG_PAD_MM
        + KIND_GLYPH_MM
        + TAG_GAP_MM
        + text.chars().count() as f64 * TAG_CHAR_MM
}

/// A pill on the line through `start` (its left end), centred on it, with
/// the kind glyph and `text`.
fn tag(out: &mut DirectiveDrawing, start: Point, kind: Kind, text: String) {
    let w = tag_width(&text);
    let r = TAG_H_MM * 0.5;
    let (left, right, cy) = (start.x + r, start.x + w - r, start.y);
    let mut pill = Vec::new();
    for i in 0..=CURVE_STEPS {
        let a = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / CURVE_STEPS as f64;
        pill.push(Point::new(right + r * a.cos(), cy + r * a.sin()));
    }
    for i in 0..=CURVE_STEPS {
        let a = std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * i as f64 / CURVE_STEPS as f64;
        pill.push(Point::new(left + r * a.cos(), cy + r * a.sin()));
    }
    out.plates.push(pill);
    let gx = start.x + DIRECTIVE_FLAG_PAD_MM;
    kind_glyph(out, kind, gx, cy);
    out.texts.push(DirectiveText {
        origin: Point::new(
            gx + KIND_GLYPH_MM + TAG_GAP_MM,
            cy - DIRECTIVE_FLAG_TEXT_MM * 0.5,
        ),
        text,
        bold: false,
    });
}

/// A Glyph only square centred on `centre`, with the class glyph inside.
fn square(out: &mut DirectiveDrawing, centre: Point) {
    let h = TAG_H_MM * 0.5;
    let (x0, y0, x1, y1) = (centre.x - h, centre.y - h, centre.x + h, centre.y + h);
    out.plates.push(vec![
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ]);
    kind_glyph(out, Kind::Class, centre.x - KIND_GLYPH_MM * 0.5, centre.y);
}

/// The kind glyph, its left edge at `x`, centred on `cy`.
fn kind_glyph(out: &mut DirectiveDrawing, kind: Kind, x: f64, cy: f64) {
    let w = KIND_GLYPH_MM;
    match kind {
        Kind::Class => {
            for dy in [-0.35, 0.0, 0.35] {
                out.strokes
                    .push((Point::new(x, cy + dy), Point::new(x + w, cy + dy)));
            }
        }
        Kind::Pair => {
            let (up, down, head) = (cy - 0.3, cy + 0.3, 0.3);
            out.strokes.extend([
                (Point::new(x, up), Point::new(x + w, up)),
                (Point::new(x + w, up), Point::new(x + w - head, up - head)),
                (Point::new(x + w, down), Point::new(x, down)),
                (Point::new(x, down), Point::new(x + head, down + head)),
            ]);
        }
    }
}

/// The coupled-pair glyph at `foot`: a short slanted tail up from the wire
/// to two short lines that bulge apart into a small lens and rejoin. No
/// frame, no text, no dot.
fn pair_glyph(out: &mut DirectiveDrawing, foot: Point, scale: f64) {
    let u = PAIR_UNIT_MM * scale;
    let p = |x: f64, y: f64| Point::new(foot.x + x * u, foot.y + y * u);
    out.strokes.push((p(0.0, 0.0), p(3.0, -6.0)));
    for (y, bulge) in [(-8.0, -3.0), (-6.0, 3.0)] {
        out.strokes.push((p(3.0, y), p(6.0, y)));
        let controls = [(6.0, y), (7.5, y + bulge), (10.5, y + bulge), (12.0, y)];
        let mut last = p(6.0, y);
        for i in 1..=CURVE_STEPS {
            let (x, yy) = cubic(controls, i as f64 / CURVE_STEPS as f64);
            let next = p(x, yy);
            out.strokes.push((last, next));
            last = next;
        }
        out.strokes.push((p(12.0, y), p(15.0, y)));
    }
}

/// A point of the cubic Bezier through `c` at `t`.
fn cubic(c: [(f64, f64); 4], t: f64) -> (f64, f64) {
    let s = 1.0 - t;
    let (a, b, d, e) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
    (
        a * c[0].0 + b * c[1].0 + d * c[2].0 + e * c[3].0,
        a * c[0].1 + b * c[1].1 + d * c[2].1 + e * c[3].1,
    )
}

/// The four edges of `r`.
fn rect_edges(r: &Aabb) -> [(Point, Point); 4] {
    let corners = [
        Point::new(r.min_x, r.min_y),
        Point::new(r.max_x, r.min_y),
        Point::new(r.max_x, r.max_y),
        Point::new(r.min_x, r.max_y),
    ];
    [0, 1, 2, 3].map(|i| (corners[i], corners[(i + 1) % 4]))
}
