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
    Anchor, Callout, Cap, FieldId, Fill, Illustration, IllustrationHover, IllustrationMsg, Ink,
    Metrics, Paint, Part, Primitive, Stroke, Style, TextLabel, TextRole, Tint, Weight,
    inert_illustration, label_width_em, property_illustration,
};

use super::metrics::{
    NARROWEST_DRAWING_FIT, ROUTE_TOP_VIEW_EM, ROUTE_TOP_VIEW_H, ROUTE_TOP_VIEW_W,
    VIA_SECTION_VIEW_EM, VIA_SECTION_VIEW_H, VIA_SECTION_VIEW_W,
};
use crate::styles::TypeScale;

mod protection;

pub use protection::{RULE_OPENING_MM, SectionProtection};

/// The drawn width of the largest via ring, in view units.
const VIA_DRAWN: f32 = 44.0;
/// The height the copper rows share, in view units; a stack too tall for
/// it grows the view.
const ROWS_H: f32 = 70.0;
/// The closest two copper rows are drawn, so a thin build-up stays readable;
/// at least a row name's line apart.
const MIN_ROW_GAP: f32 = 7.0;
/// The gap copper keeps from a barrel it does not ring.
const COPPER_GAP: f32 = 4.0;
/// Half the drawn thickness of a pad, a cap's thickness, and the mask
/// line's gap past the cap, in view units.
const PAD_HALF_H: f32 = 2.0;
const CAP_H: f32 = 3.0;
const MASK_GAP: f32 = 1.0;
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
    /// The Diameter the dimension line measures, and every ring's size
    /// unless `row_diameters_mm` gives each row its own.
    pub diameter_mm: f64,
    /// Each copper row's ring size, top first, as `copper`: a via sized per
    /// layer (Top-Middle-Bottom or Full). `None` sizes every ring by
    /// `diameter_mm`.
    pub row_diameters_mm: Option<Vec<f64>>,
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
    /// The fields each kind of part shows, so hovering a field lights them
    /// (#3618); the default links none.
    pub links: SectionLinks,
}

/// The fields the side view's parts are linked to, by what the part is.
/// The surface names the fields; the kit only knows the parts.
#[derive(Debug, Clone, Default)]
pub struct SectionLinks {
    /// The copper ring on each row, and the Diameter dimension.
    pub ring: Vec<FieldId>,
    /// The barrel's walls; the first is the Drill dimension's.
    pub barrel: Vec<FieldId>,
    /// The depth dimension.
    pub depth: Vec<FieldId>,
    /// The solder mask lines of both faces.
    pub mask: Vec<FieldId>,
    /// The fill, the plugs and the caps.
    pub protection: Vec<FieldId>,
}

/// Where the side view puts things, in view units. Top to bottom: the
/// caption's band, the Diameter label's band and its dimension line, the
/// top face's mask, the copper rows (named left, the depth right), the
/// bottom face's mask, the Drill dimension line and its label's band. Every
/// band is a line of its text (`drawing_text`), so no drawing sits under
/// text.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionGeometry {
    /// Each copper row's y, top first.
    pub rows_y: Vec<f32>,
    /// The rows that carry a pad: every row of the span but its bare ones.
    pub pads: Vec<usize>,
    /// The drilled barrel's top and bottom y.
    pub barrel: (f32, f32),
    /// Half the Diameter and half the hole, at one scale.
    pub pad_half: f32,
    pub hole_half: f32,
    /// Half each row's ring, at the same scale.
    pub ring_half: Vec<f32>,
    /// Each via's centre x.
    pub via_x: Vec<f32>,
    /// The copper rows' left and right x: the row names stand left of
    /// them, the depth right.
    pub section_x: (f32, f32),
    /// The top and the bottom face's mask line.
    pub mask_y: (f32, f32),
    /// The caption's centre, the Diameter label's foot and dimension line,
    /// the Drill dimension line and its label's foot.
    pub caption_y: f32,
    pub diameter_y: (f32, f32),
    pub hole_y: (f32, f32),
    /// The depth dimension line's x.
    pub depth_x: f32,
    /// The view's height.
    pub height: f32,
}

/// The text metrics, in view units, of a property drawing whose labels are
/// drawn at `caption_px`, at its narrowest fit (`NARROWEST_DRAWING_FIT` px
/// per view unit): the size the widget draws a label at, measured against
/// the drawing as the fit scales it. What a text band is sized from.
pub fn drawing_text(caption_px: f32) -> Metrics {
    Metrics::new(caption_px / NARROWEST_DRAWING_FIT)
}

/// The width of `label` drawn in `role` with `text`, in view units.
fn width(label: &Label<'_>, role: TextRole, text: &Metrics) -> f32 {
    label_width_em(label.as_str(), role) * text.text_size
}

/// The side view's layout for `spec`.
pub fn section_geometry(spec: &ViaSectionSpec) -> SectionGeometry {
    // The labels are drawn at the caption size `via_section` hands the
    // widget.
    let text = drawing_text(TypeScale::DEFAULT.caption);
    let note_h = text.line_height(TextRole::Note);
    let caption_h = text.line_height(TextRole::Caption);
    let (gap, clear) = (text.label_gap(), text.clearance());
    let rows = spec.copper.len().max(2);
    // Across: the row names, the rows, the depth dimension and its label.
    let names = spec
        .copper
        .iter()
        .map(|c| width(&c.name, TextRole::Note, &text))
        .fold(0.0, f32::max);
    let left = gap + names + gap / 2.0;
    let depth = width(&spec.depth_label, TextRole::Caption, &text);
    let right = VIA_SECTION_VIEW_W - gap - depth - gap / 2.0 - gap;
    // Down: the caption's band, the Diameter label's band, its line. Two
    // labels' bands stand a label gap apart: the fit pass's clearance is
    // their floor, and a band only that far off sits on it at the narrowest
    // fit, so the pass would move the label.
    let caption_y = clear + note_h / 2.0;
    let diameter_label = caption_y + note_h / 2.0 + gap + caption_h;
    let diameter_line = diameter_label + gap / 2.0;
    // A face keeps its pad, cap and mask, and a bare outer row's caption,
    // off the next band.
    let face = (PAD_HALF_H + CAP_H + MASK_GAP).max(note_h / 2.0 + clear);
    let first = diameter_line + gap / 2.0 + face;
    // Every gap fits a row name's line and a label gap; the rest is shared
    // by thickness.
    let floor = MIN_ROW_GAP.max(note_h + gap);
    let count = (rows - 1) as f32;
    let height = ROWS_H.max(floor * count);
    let gaps: Vec<f64> = (0..rows - 1)
        .map(|i| {
            spec.copper
                .get(i)
                .map_or(0.0, |c| c.dielectric_below_mm.max(0.0))
        })
        .collect();
    let total: f64 = gaps.iter().sum();
    let spare = height - floor * count;
    let mut rows_y = vec![first];
    for g in &gaps {
        let share = if total > 0.0 {
            (g / total) as f32
        } else {
            1.0 / count
        };
        let last = *rows_y.last().unwrap_or(&first);
        rows_y.push(last + floor + spare * share);
    }
    let last = *rows_y.last().unwrap_or(&first);
    let hole_line = last + face + gap / 2.0;
    let hole_label = hole_line + gap / 2.0 + caption_h;
    let top = spec.span.0.min(rows - 1);
    let bottom = spec.span.1.clamp(top, rows - 1);
    let scale = drawn_scale(spec);
    let pad_half = (spec.diameter_mm * scale / 2.0) as f32;
    let hole_half = (spec.hole_mm * scale / 2.0) as f32;
    let ring_half: Vec<f32> = (0..rows_y.len())
        .map(|row| (row_diameter(spec, row) * scale / 2.0) as f32)
        .collect();
    let widest = ring_half.iter().copied().fold(pad_half, f32::max);
    // A bare row's caption stands right of the via, in the rows.
    let bare = spec
        .bare_label
        .as_ref()
        .filter(|_| !spec.bare_rows.is_empty())
        .map_or(0.0, |l| width(l, TextRole::Note, &text) + gap);
    let middle = (left + right - bare) / 2.0;
    let via_x = if spec.is_pair {
        let pitch = 2.0 * widest + 2.0 * COPPER_GAP + VIA_DRAWN / 2.0;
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
        ring_half,
        via_x,
        section_x: (left, right),
        mask_y: (first - face, last + face),
        caption_y,
        diameter_y: (diameter_label, diameter_line),
        hole_y: (hole_line, hole_label),
        depth_x: right + gap,
        height: hole_label + clear,
    }
}

/// The ring size of copper row `row`, mm: its own, else the Diameter.
fn row_diameter(spec: &ViaSectionSpec, row: usize) -> f64 {
    (spec.row_diameters_mm.as_ref())
        .and_then(|rows| rows.get(row).copied())
        .unwrap_or(spec.diameter_mm)
}

/// View units per mm: the largest of the Diameter, every row's ring and
/// the hole drawn `VIA_DRAWN` across, so nothing leaves the view.
fn drawn_scale(spec: &ViaSectionSpec) -> f64 {
    let rings = spec.row_diameters_mm.iter().flatten().copied();
    let largest = rings
        .fold(spec.diameter_mm.max(spec.hole_mm), f64::max)
        .max(f64::EPSILON);
    f64::from(VIA_DRAWN) / largest
}

/// The side view as line art.
pub fn via_section_illustration(spec: &ViaSectionSpec) -> Illustration {
    let g = section_geometry(spec);
    let text = drawing_text(TypeScale::DEFAULT.caption);
    let gap = text.label_gap();
    let muted = spec.read_only;
    let (left, right) = g.section_x;
    let mut parts = vec![note(
        Point::new(gap, g.caption_y),
        spec.caption.clone(),
        Anchor::Start,
    )];
    let (first, last) = (g.rows_y[0], *g.rows_y.last().unwrap_or(&g.rows_y[0]));
    parts.push(Part::new(
        rect(left, first, right - left, last - first),
        filled(Paint::Ink(Ink::Faint), Tint::Wash),
    ));
    for (row, &y) in g.rows_y.iter().enumerate() {
        let copper = spec.copper.get(row);
        let colour = copper.map_or(Paint::Ink(Ink::Secondary), |c| Paint::Document(c.colour));
        if let Some(c) = copper {
            parts.push(note(
                Point::new(left - gap / 2.0, y),
                c.name.clone(),
                Anchor::End,
            ));
        }
        let plane = line_style(colour, muted);
        let rung = g.pads.contains(&row);
        let ring_half = g.ring_half.get(row).copied().unwrap_or(g.pad_half);
        let mut x = left;
        for &vx in &g.via_x {
            let reach = if rung { ring_half } else { g.hole_half };
            let in_barrel = rung || (y > g.barrel.0 && y < g.barrel.1);
            if in_barrel {
                parts.push(Part::new(line(x, y, vx - reach - COPPER_GAP, y), plane));
                x = vx + reach + COPPER_GAP;
            }
            if rung {
                parts.push(
                    Part::new(
                        rect(
                            vx - ring_half,
                            y - PAD_HALF_H,
                            2.0 * ring_half,
                            2.0 * PAD_HALF_H,
                        ),
                        edge_filled(colour, Tint::Strong, muted),
                    )
                    .linked_all(spec.links.ring.iter().cloned()),
                );
            }
        }
        // A row outside the span is never bare (mockup row 96b). A bare
        // row's caption stands at its right end, the copper stopping short.
        let is_bare = spec.bare_rows.contains(&row) && y > g.barrel.0 && y < g.barrel.1;
        let label = spec.bare_label.as_ref().filter(|_| is_bare);
        let end = label.map_or(right, |l| {
            right - gap / 2.0 - width(l, TextRole::Note, &text) - gap / 2.0
        });
        parts.push(Part::new(line(x, y, end, y), plane));
        if let Some(label) = label {
            parts.push(note(
                Point::new(right - gap / 2.0, y),
                label.clone(),
                Anchor::End,
            ));
        }
    }
    parts.extend(protection::parts(spec, &g));
    let links = &spec.links;
    for &vx in &g.via_x {
        let walls = barrel(&g, vx, spec.is_micro, muted);
        parts.extend(
            walls
                .into_iter()
                .map(|w| w.linked_all(links.barrel.iter().cloned())),
        );
    }
    let vx = g.via_x[0];
    let (diameter_label, diameter_line) = g.diameter_y;
    parts.push(
        Part::callout(
            Callout::new(
                Point::new(vx - g.pad_half, diameter_line),
                Point::new(vx + g.pad_half, diameter_line),
            )
            .label(spec.diameter_label.clone())
            .label_at(Point::new(vx, diameter_label), Anchor::Middle),
        )
        .linked_all(links.ring.iter().cloned()),
    );
    let (hole_line, hole_label) = g.hole_y;
    parts.push(
        Part::callout(
            Callout::new(
                Point::new(vx - g.hole_half, hole_line),
                Point::new(vx + g.hole_half, hole_line),
            )
            .label(spec.hole_label.clone())
            .label_at(Point::new(vx, hole_label), Anchor::Middle),
        )
        .linked_all(links.barrel.first().cloned()),
    );
    // The depth's label is centred on its line, right of it.
    let middle = (g.barrel.0 + g.barrel.1) / 2.0;
    let caption_h = text.line_height(TextRole::Caption);
    parts.push(
        Part::callout(
            Callout::new(
                Point::new(g.depth_x, g.barrel.0),
                Point::new(g.depth_x, g.barrel.1),
            )
            .label(spec.depth_label.clone())
            .label_at(
                Point::new(g.depth_x + gap / 2.0, middle + caption_h / 2.0),
                Anchor::Start,
            ),
        )
        .linked_all(links.depth.iter().cloned()),
    );
    let units_per_em = VIA_SECTION_VIEW_H / VIA_SECTION_VIEW_EM;
    Illustration::new(VIA_SECTION_VIEW_W, g.height)
        .height_em(g.height / units_per_em)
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

/// [`via_section`] lighting the parts `hover` points at, by the spec's
/// `links`; its messages go to the surface's [`IllustrationHover`].
pub fn via_section_linked<'a>(
    tokens: &ThemeTokens,
    spec: &ViaSectionSpec,
    hover: &IllustrationHover,
) -> Element<'a, IllustrationMsg> {
    property_illustration(
        via_section_illustration(spec),
        hover,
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
