//! The Interactive Routing preview (#3497, mockup row 223): a top view of
//! the track entering its via, and the via's side view (cross-section) on
//! the board's real layer stack. Both are line art in the `property_
//! illustration` style of mockup rows 95 and 96, fed by plain data: the
//! surface reads the stack, the via style and the field values, the kit
//! lays them out. The side view drills the style's span and draws a pad on
//! every layer it spans, unused inner layers included (Caner, 2026-12-03).

use iced::{Color, Element, Point, Rectangle, Size};
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;
use signex_widgets::property_illustration::{
    Anchor, Callout, Cap, Fill, Illustration, Ink, Paint, Part, Primitive, Stroke, Style,
    TextLabel, TextRole, Tint, Weight, inert_illustration,
};

use super::metrics::{
    ROUTE_TOP_VIEW_EM, ROUTE_TOP_VIEW_H, ROUTE_TOP_VIEW_W, VIA_SECTION_VIEW_EM, VIA_SECTION_VIEW_H,
    VIA_SECTION_VIEW_W,
};
use crate::styles::TypeScale;

mod protection;

pub use protection::{RULE_OPENING_MM, SectionProtection};

/// The drawn width of the largest via ring, in view units.
const VIA_DRAWN: f32 = 44.0;
/// The first and last copper row of the side view, in view units.
const ROWS_Y: (f32, f32) = (22.0, 92.0);
/// The closest two copper rows are drawn, so a thin build-up stays readable.
const MIN_ROW_GAP: f32 = 7.0;
/// The side view's left and right edge, and the gap copper keeps from a
/// barrel it does not ring.
const SECTION_X: (f32, f32) = (30.0, 214.0);
const COPPER_GAP: f32 = 4.0;
/// Half the drawn thickness of a pad.
const PAD_HALF_H: f32 = 2.0;
/// How much narrower a micro via's barrel is at its bottom.
const MICRO_TAPER: f32 = 0.55;

/// One copper layer of the stack, top first.
#[derive(Debug, Clone)]
pub struct SectionCopper {
    /// Its short name, `L1`.
    pub name: Label<'static>,
    pub colour: Color,
    /// The dielectric under it, mm (0 under the last).
    pub dielectric_below_mm: f64,
}

/// What the side view shows.
#[derive(Debug, Clone)]
pub struct ViaSectionSpec {
    pub copper: Vec<SectionCopper>,
    /// The first and last copper layer the via spans, 0-based, top first.
    pub span: (usize, usize),
    /// Rows of the span whose ring was removed (#3499), 0-based, top
    /// first: drawn as the bare barrel. A via style has none; a placed via
    /// or through-hole pad sets them (#3618).
    pub bare_rows: Vec<usize>,
    /// The muted caption on each bare row, "ring removed" (mockup row 96b).
    pub bare_label: Option<Label<'static>>,
    /// The mask, tent, fill, plug and caps on each face (`protection`);
    /// `None` draws none, as for a selection whose vias differ.
    pub protection: Option<SectionProtection>,
    pub diameter_mm: f64,
    pub hole_mm: f64,
    /// A laser via: a tapered, filled barrel.
    pub is_micro: bool,
    /// Two vias side by side (a differential pair).
    pub is_pair: bool,
    /// Set by a rule: drawn muted.
    pub read_only: bool,
    pub diameter_label: Label<'static>,
    pub hole_label: Label<'static>,
    pub depth_label: Label<'static>,
    pub caption: Label<'static>,
}

/// Where the side view puts things, in view units.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionGeometry {
    /// Each copper row's y, top first.
    pub rows_y: Vec<f32>,
    /// The rows that carry a pad: every row of the span but its bare ones.
    pub pads: Vec<usize>,
    /// The drilled barrel's top and bottom y.
    pub barrel: (f32, f32),
    /// Half the pad width and half the hole, at one scale.
    pub pad_half: f32,
    pub hole_half: f32,
    /// Each via's centre x.
    pub via_x: Vec<f32>,
}

/// The side view's layout for `spec`.
pub fn section_geometry(spec: &ViaSectionSpec) -> SectionGeometry {
    let rows = spec.copper.len().max(2);
    let gaps: Vec<f64> = (0..rows - 1)
        .map(|i| {
            spec.copper
                .get(i)
                .map_or(0.0, |c| c.dielectric_below_mm.max(0.0))
        })
        .collect();
    let total: f64 = gaps.iter().sum();
    let height = ROWS_Y.1 - ROWS_Y.0;
    let count = (rows - 1) as f32;
    let floor = MIN_ROW_GAP.min(height / count);
    // Every gap gets the readable minimum; the rest is shared by thickness.
    let spare = height - floor * count;
    let mut rows_y = vec![ROWS_Y.0];
    for g in &gaps {
        let share = if total > 0.0 {
            (g / total) as f32
        } else {
            1.0 / count
        };
        let last = *rows_y.last().unwrap_or(&ROWS_Y.0);
        rows_y.push(last + floor + spare * share);
    }
    let top = spec.span.0.min(rows - 1);
    let bottom = spec.span.1.clamp(top, rows - 1);
    let largest = spec.diameter_mm.max(spec.hole_mm).max(f64::EPSILON);
    let scale = VIA_DRAWN as f64 / largest;
    let pad_half = (spec.diameter_mm * scale / 2.0) as f32;
    let hole_half = (spec.hole_mm * scale / 2.0) as f32;
    let middle = (SECTION_X.0 + SECTION_X.1) / 2.0;
    let via_x = if spec.is_pair {
        let pitch = 2.0 * pad_half + 2.0 * COPPER_GAP + VIA_DRAWN / 2.0;
        vec![middle - pitch / 2.0, middle + pitch / 2.0]
    } else {
        vec![middle]
    };
    SectionGeometry {
        barrel: (rows_y[top] - PAD_HALF_H, rows_y[bottom] + PAD_HALF_H),
        rows_y,
        pads: (top..=bottom)
            .filter(|row| !spec.bare_rows.contains(row))
            .collect(),
        pad_half,
        hole_half,
        via_x,
    }
}

/// The side view as line art.
pub fn via_section_illustration(spec: &ViaSectionSpec) -> Illustration {
    let g = section_geometry(spec);
    let muted = spec.read_only;
    let mut parts = Vec::new();
    let (first, last) = (g.rows_y[0], *g.rows_y.last().unwrap_or(&ROWS_Y.1));
    parts.push(Part::new(
        rect(SECTION_X.0, first, SECTION_X.1 - SECTION_X.0, last - first),
        filled(Paint::Ink(Ink::Faint), Tint::Wash),
    ));
    for (row, &y) in g.rows_y.iter().enumerate() {
        let copper = spec.copper.get(row);
        let colour = copper.map_or(Paint::Ink(Ink::Secondary), |c| Paint::Document(c.colour));
        if let Some(c) = copper {
            parts.push(note(
                Point::new(SECTION_X.0 - 4.0, y + 3.0),
                c.name.clone(),
                Anchor::End,
            ));
        }
        let plane = line_style(colour, muted);
        let rung = g.pads.contains(&row);
        let mut x = SECTION_X.0;
        for &vx in &g.via_x {
            let reach = if rung { g.pad_half } else { g.hole_half };
            let in_barrel = rung || (y > g.barrel.0 && y < g.barrel.1);
            if in_barrel {
                parts.push(Part::new(line(x, y, vx - reach - COPPER_GAP, y), plane));
                x = vx + reach + COPPER_GAP;
            }
            if rung {
                parts.push(Part::new(
                    rect(
                        vx - g.pad_half,
                        y - PAD_HALF_H,
                        2.0 * g.pad_half,
                        2.0 * PAD_HALF_H,
                    ),
                    edge_filled(colour, Tint::Strong, muted),
                ));
            }
        }
        parts.push(Part::new(line(x, y, SECTION_X.1, y), plane));
        // A row outside the span is never bare (mockup row 96b).
        let is_bare = spec.bare_rows.contains(&row) && y > g.barrel.0 && y < g.barrel.1;
        if let Some(label) = spec.bare_label.as_ref().filter(|_| is_bare) {
            parts.push(note(
                Point::new(SECTION_X.1 - 2.0, y - 2.0),
                label.clone(),
                Anchor::End,
            ));
        }
    }
    parts.extend(protection::parts(spec, &g));
    for &vx in &g.via_x {
        parts.extend(barrel(&g, vx, spec.is_micro, muted));
    }
    let vx = g.via_x[0];
    let top = g.barrel.0 - 8.0;
    parts.push(Part::callout(
        Callout::new(
            Point::new(vx - g.pad_half, top),
            Point::new(vx + g.pad_half, top),
        )
        .label(spec.diameter_label.clone())
        .label_at(Point::new(vx, top - 4.0), Anchor::Middle),
    ));
    let below = g.barrel.1 + 8.0;
    parts.push(Part::callout(
        Callout::new(
            Point::new(vx - g.hole_half, below),
            Point::new(vx + g.hole_half, below),
        )
        .label(spec.hole_label.clone())
        .label_at(Point::new(vx, below + 11.0), Anchor::Middle),
    ));
    let side = SECTION_X.1 + 10.0;
    parts.push(Part::callout(
        Callout::new(Point::new(side, g.barrel.0), Point::new(side, g.barrel.1))
            .label(spec.depth_label.clone())
            .label_at(
                Point::new(side + 4.0, (g.barrel.0 + g.barrel.1) / 2.0),
                Anchor::Start,
            ),
    ));
    parts.push(note(
        Point::new(6.0, VIA_SECTION_VIEW_H - 4.0),
        spec.caption.clone(),
        Anchor::Start,
    ));
    Illustration::new(VIA_SECTION_VIEW_W, VIA_SECTION_VIEW_H)
        .height_em(VIA_SECTION_VIEW_EM)
        .parts(parts)
}

/// The drilled barrel at `vx`: two walls, or a tapered, filled laser hole.
fn barrel(g: &SectionGeometry, vx: f32, is_micro: bool, muted: bool) -> Vec<Part> {
    let (top, bottom) = g.barrel;
    let wall = if muted {
        Style::outline(Ink::Faint, Weight::Regular)
    } else {
        Style::edge()
    };
    if is_micro {
        let bottom_half = g.hole_half * MICRO_TAPER;
        let outline = vec![
            Point::new(vx - g.hole_half, top),
            Point::new(vx + g.hole_half, top),
            Point::new(vx + bottom_half, bottom),
            Point::new(vx - bottom_half, bottom),
        ];
        let style = wall.with_fill(Paint::Ink(Ink::Secondary), Tint::Body);
        return vec![Part::new(
            Primitive::Polyline {
                points: outline,
                is_closed: true,
            },
            style,
        )];
    }
    [vx - g.hole_half, vx + g.hole_half]
        .into_iter()
        .map(|x| Part::new(line(x, top, x, bottom), wall))
        .collect()
}

/// The side view, drawn full width.
pub fn via_section<'a, M: 'a>(tokens: &ThemeTokens, spec: &ViaSectionSpec) -> Element<'a, M> {
    inert_illustration(
        via_section_illustration(spec),
        tokens,
        TypeScale::DEFAULT.caption,
    )
}

/// What the top view shows.
#[derive(Debug, Clone)]
pub struct RouteTopSpec {
    pub width_mm: f64,
    pub via_diameter_mm: f64,
    pub hole_mm: f64,
    /// The copper gap of a differential pair: two tracks and two vias.
    pub gap_mm: Option<f64>,
    /// The active layer's colour.
    pub colour: Color,
    pub width_label: Label<'static>,
    pub diameter_label: Label<'static>,
    pub hole_label: Label<'static>,
    pub gap_label: Option<Label<'static>>,
    /// The net and layer, under the drawing.
    pub caption: Label<'static>,
}

/// Where the top view puts things, in view units.
#[derive(Debug, Clone, PartialEq)]
pub struct TopGeometry {
    /// Half the track width, the via ring and the hole, at one scale.
    pub track_half: f32,
    pub via_half: f32,
    pub hole_half: f32,
    /// Each track's centre line y, and its via's centre.
    pub tracks_y: Vec<f32>,
    pub vias: Vec<Point>,
}

/// The top view's layout for `spec`.
pub fn top_geometry(spec: &RouteTopSpec) -> TopGeometry {
    let largest = spec.via_diameter_mm.max(spec.width_mm).max(f64::EPSILON);
    let scale = (VIA_DRAWN as f64) / largest;
    let track_half = (spec.width_mm * scale / 2.0) as f32;
    let via_half = (spec.via_diameter_mm * scale / 2.0) as f32;
    let hole_half = (spec.hole_mm * scale / 2.0) as f32;
    let cy = ROUTE_TOP_VIEW_H / 2.0 - 6.0;
    let cx = ROUTE_TOP_VIEW_W * 0.62;
    let (tracks_y, vias) = match spec.gap_mm {
        Some(gap) => {
            let pitch = ((spec.width_mm + gap.max(0.0)) * scale) as f32;
            let ys = vec![cy - pitch / 2.0, cy + pitch / 2.0];
            let stagger = 2.0 * via_half + 6.0;
            let vias = vec![Point::new(cx, ys[0]), Point::new(cx + stagger, ys[1])];
            (ys, vias)
        }
        None => (vec![cy], vec![Point::new(cx, cy)]),
    };
    TopGeometry {
        track_half,
        via_half,
        hole_half,
        tracks_y,
        vias,
    }
}

/// The top view as line art.
pub fn route_top_illustration(spec: &RouteTopSpec) -> Illustration {
    let g = top_geometry(spec);
    let colour = Paint::Document(spec.colour);
    let mut parts = Vec::new();
    for (&y, via) in g.tracks_y.iter().zip(&g.vias) {
        parts.push(Part::new(
            Primitive::Band {
                points: vec![Point::new(14.0, y), Point::new(via.x, y)],
                width: 2.0 * g.track_half,
                cap: Cap::Round,
            },
            Style::edge().with_fill(colour, Tint::Body),
        ));
        parts.push(Part::new(
            Primitive::Circle {
                center: *via,
                radius: g.via_half,
            },
            Style::edge().with_fill(colour, Tint::Strong),
        ));
        parts.push(Part::new(
            Primitive::Circle {
                center: *via,
                radius: g.hole_half,
            },
            Style::edge().with_fill(Paint::Ink(Ink::Panel), Tint::Solid),
        ));
    }
    let first_y = g.tracks_y[0];
    let wx = 40.0;
    parts.push(Part::callout(
        Callout::new(
            Point::new(wx, first_y - g.track_half),
            Point::new(wx, first_y + g.track_half),
        )
        .label(spec.width_label.clone())
        .label_at(
            Point::new(wx - 4.0, first_y - g.track_half - 6.0),
            Anchor::Start,
        ),
    ));
    if let (Some(gap), Some(&second)) = (spec.gap_label.clone(), g.tracks_y.get(1)) {
        let gx = 80.0;
        parts.push(Part::callout(
            Callout::new(
                Point::new(gx, first_y + g.track_half),
                Point::new(gx, second - g.track_half),
            )
            .label(gap)
            .label_at(
                Point::new(gx + 4.0, (first_y + second) / 2.0),
                Anchor::Start,
            ),
        ));
    }
    let via = g.vias[0];
    let top = via.y - g.via_half - 8.0;
    parts.push(Part::callout(
        Callout::new(
            Point::new(via.x - g.via_half, top),
            Point::new(via.x + g.via_half, top),
        )
        .label(spec.diameter_label.clone())
        .label_at(Point::new(via.x, top - 4.0), Anchor::Middle),
    ));
    let last = *g.vias.last().unwrap_or(&via);
    let below = last.y + g.via_half + 8.0;
    parts.push(Part::callout(
        Callout::new(
            Point::new(last.x - g.hole_half, below),
            Point::new(last.x + g.hole_half, below),
        )
        .label(spec.hole_label.clone())
        .label_at(Point::new(last.x, below + 11.0), Anchor::Middle),
    ));
    parts.push(note(
        Point::new(6.0, ROUTE_TOP_VIEW_H - 4.0),
        spec.caption.clone(),
        Anchor::Start,
    ));
    Illustration::new(ROUTE_TOP_VIEW_W, ROUTE_TOP_VIEW_H)
        .height_em(ROUTE_TOP_VIEW_EM)
        .parts(parts)
}

/// The top view, drawn full width.
pub fn route_top_view<'a, M: 'a>(tokens: &ThemeTokens, spec: &RouteTopSpec) -> Element<'a, M> {
    inert_illustration(
        route_top_illustration(spec),
        tokens,
        TypeScale::DEFAULT.caption,
    )
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Primitive {
    Primitive::Rect {
        rect: Rectangle::new(Point::new(x, y), Size::new(w.max(0.0), h.max(0.0))),
    }
}

fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> Primitive {
    Primitive::Line {
        from: Point::new(x0, y0),
        to: Point::new(x1.max(x0), y1),
    }
}

fn note(at: Point, text: Label<'static>, anchor: Anchor) -> Part {
    Part::label(
        TextLabel {
            at,
            text,
            anchor,
            role: TextRole::Note,
        },
        Ink::Tertiary,
    )
}

fn filled(paint: Paint, tint: Tint) -> Style {
    Style {
        stroke: None,
        fill: Some(Fill { paint, tint }),
    }
}

fn edge_filled(paint: Paint, tint: Tint, muted: bool) -> Style {
    let edge = if muted {
        Style::outline(Ink::Faint, Weight::Thin)
    } else {
        Style::edge()
    };
    let tint = if muted { Tint::Light } else { tint };
    edge.with_fill(paint, tint)
}

fn line_style(paint: Paint, muted: bool) -> Style {
    Style {
        stroke: Some(Stroke {
            paint: if muted { Paint::Ink(Ink::Faint) } else { paint },
            weight: Weight::Regular,
            is_dashed: false,
        }),
        fill: None,
    }
}

#[cfg(test)]
#[path = "route_drawing_tests.rs"]
mod tests;
