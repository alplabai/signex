//! The Via illustration (mockup row 96): a top view of the via on the shown
//! layer (Diameter, Drill, the mask opening or the tent), headed by the
//! drill pair and protection type and footed by the fill. The side view
//! through the board's stack is the kit's, under it (`side_view`, #3618).
//! Line art on the panel ground; the callouts carry the field names below
//! it.

use iced::Point;
use signex_i18n::{Localized, ids, t};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_stack::StackMode;
use signex_types::pcb_via_protection::{PlugSide, ViaFill, ViaProtection};
use signex_widgets::Label;
use signex_widgets::property_illustration::{
    Anchor, Callout, FieldId, Illustration, Ink, Leader, Metrics, Paint, Part, Primitive, Style,
    TextLabel, TextRole, Tint, label_width_em,
};

use super::super::rows::Look;
use super::super::{TS, ViaFacts};
use super::{UNITS_PER_EM, VIEW_W, canvas_sized, layer_paint as paint};
use crate::kit::{RULE_OPENING_MM, drawing_text};
use crate::styles::board_palette::BoardPalette;

/// The fields the callouts are linked to.
pub(in crate::panels::pcb_primitive_properties) const TYPE: FieldId = FieldId::new("via-type");
pub(in crate::panels::pcb_primitive_properties) const SPAN: FieldId = FieldId::new("via-span");
pub(in crate::panels::pcb_primitive_properties) const DIAMETER: FieldId =
    FieldId::new("via-diameter");
pub(in crate::panels::pcb_primitive_properties) const DRILL: FieldId = FieldId::new("via-drill");
pub(in crate::panels::pcb_primitive_properties) const PROTECTION: FieldId =
    FieldId::new("via-protection");
pub(in crate::panels::pcb_primitive_properties) const TENT: FieldId = FieldId::new("via-tent");
/// The mask opening: drawn only while a side has one.
const OPENING: FieldId = FieldId::new("via-mask-expansion");

/// The tent's rim past the copper, how far a dimension line stands off the
/// view, and how far its extension lines run past it, in view units.
const TENT_RIM: f32 = 3.0;
const DIMENSION_OFF: f32 = 9.0;
const EXTENSION_PAST: f32 = 3.0;

/// What the drawing reads off the facts.
struct Shape {
    /// Copper rows, the span's first and last row, and the row shown in
    /// the top view.
    rows: usize,
    span: (usize, usize),
    shown: usize,
    /// Diameter on each row, in mm.
    diameters: Vec<f64>,
    hole: f64,
    expansion: f64,
    hole_edge: bool,
    protection: ViaProtection,
}

impl Shape {
    fn of(f: &ViaFacts) -> Self {
        let rows = f.layers.len().max(2);
        let index = |layer: Option<CopperLayer>| {
            layer.and_then(|l| f.layers.iter().position(|c| c.layer == l))
        };
        let top = index(f.span_ends.0.as_ref().map(|c| c.layer)).unwrap_or(0);
        let bottom = index(f.span_ends.1.as_ref().map(|c| c.layer)).unwrap_or(rows - 1);
        let diameter = f.diameter.unwrap_or(0.6);
        let row_size = |i: usize| {
            let layer = f.layers.get(i).map(|c| c.layer);
            f.layer_sizes
                .iter()
                .find(|r| Some(r.layer) == layer)
                .and_then(|r| r.x)
                .unwrap_or(diameter)
        };
        let simple = f.mode != Some(StackMode::TopMiddleBottom) && f.mode != Some(StackMode::Full);
        let shown = if simple {
            top
        } else {
            index(f.view_layer)
                .or_else(|| index(f.layer_sizes.first().map(|r| r.layer)))
                .unwrap_or(top)
        };
        let manual = |m: Option<signex_types::pcb::MaskExpansion>| m.and_then(|m| m.manual_mm());
        let side = if shown + 1 == rows { f.bottom } else { f.top };
        Self {
            rows,
            span: (top.min(bottom), top.max(bottom)),
            shown,
            diameters: (0..rows).map(row_size).collect(),
            hole: f.hole.unwrap_or(diameter / 2.0),
            // While the rule decides the drawing shows an opening, not a value.
            expansion: manual(side.expansion).unwrap_or(RULE_OPENING_MM).max(0.0),
            hole_edge: f.from_hole_edge == Some(true),
            // Vias that differ draw as ones with no settings: covered (#4469).
            protection: f.protection.unwrap_or(ViaProtection::COVERED),
        }
    }

    fn in_span(&self, row: usize) -> bool {
        (self.span.0..=self.span.1).contains(&row)
    }

    fn tented(&self, row: usize) -> bool {
        if row + 1 == self.rows {
            self.protection.tented_bottom
        } else {
            self.protection.tented_top
        }
    }

    fn largest(&self) -> f64 {
        self.diameters.iter().copied().fold(self.hole, f64::max)
    }
}

/// The via illustration for `f`: top to bottom, the header's band, the
/// Diameter label's band, the top view, the Drill label's band, then a band
/// each for the view's name and the fill. A band is one line of its text
/// (`kit::drawing_text`), so no drawing sits under text.
///
/// `available` is the panel's width in px. A panel wider than the view box
/// widens it at the same scale; a narrower one fits it smaller, so its text
/// is larger against it. The bands and the header's choice of the full or
/// short type name are measured with the text at that fit; with no width
/// known, at the narrowest fit (`kit::drawing_text`).
pub(in crate::panels::pcb_primitive_properties) fn illustration(
    look: Look<'_>,
    f: &ViaFacts,
    available: Option<f32>,
) -> Illustration {
    let frame = Frame::of(available);
    let shape = Shape::of(f);
    let surface = (shape.shown == 0 || shape.shown + 1 == shape.rows) && shape.in_span(shape.shown);
    let opening = surface && !shape.tented(shape.shown);
    let text = frame.text;
    let (note_h, clear) = (text.line_height(TextRole::Note), text.clearance());
    // Two labels' bands stand a label gap apart; the fit pass's clearance is
    // only their floor, and a band that close moves at the narrowest fit.
    let gap = text.label_gap();
    let header_y = clear + note_h / 2.0;
    let (mut parts, below, caption) =
        top_view(look, f, &shape, surface, frame, header_y + note_h / 2.0);
    let caption_y = below + gap + note_h / 2.0;
    let fill_y = caption_y + note_h + gap;
    parts.extend(notes(
        look,
        f,
        &shape,
        frame,
        caption,
        [header_y, caption_y, fill_y],
    ));
    canvas_sized(frame.width, fill_y + note_h / 2.0 + clear)
        .feature(OPENING, opening)
        .parts(parts)
}

/// The view box's width and the text metrics, in view units, for a panel
/// `available` px wide.
#[derive(Clone, Copy)]
struct Frame {
    width: f32,
    text: Metrics,
}

impl Frame {
    fn of(available: Option<f32>) -> Self {
        match available.filter(|w| *w > 0.0) {
            Some(px) => {
                // The view units the panel holds at the drawing's full scale.
                let held = px * UNITS_PER_EM / TS.caption;
                let width = held.max(VIEW_W);
                Self {
                    width,
                    text: Metrics::new(UNITS_PER_EM * width / held),
                }
            }
            None => Self {
                width: VIEW_W,
                text: drawing_text(TS.caption),
            },
        }
    }
}

/// The top view under `band_top`, and the bottom of its lowest label.
fn top_view(
    look: Look<'_>,
    f: &ViaFacts,
    shape: &Shape,
    surface: bool,
    frame: Frame,
    band_top: f32,
) -> (Vec<Part>, f32, Label<'static>) {
    let text = frame.text;
    let (caption_h, gap) = (text.line_height(TextRole::Caption), text.label_gap());
    let scale = 48.0 / (shape.largest() + 2.0 * shape.expansion);
    let copper = (shape.diameters[shape.shown] / 2.0 * scale) as f32;
    let hole = (shape.hole / 2.0 * scale) as f32;
    let reach = if shape.hole_edge { hole } else { copper };
    let opening = reach + ((shape.expansion * scale) as f32).max(2.5);
    let outer = opening.max(copper + TENT_RIM);
    // The Diameter label's band, then its dimension line with the extension
    // lines running past it, then the view.
    let diameter_label = band_top + gap + caption_h;
    let top = diameter_label + gap / 2.0 + EXTENSION_PAST;
    let cx = frame.width / 2.0;
    let cy = top + DIMENSION_OFF + outer;
    let centre = Point::new(cx, cy);
    let tent = surface && shape.tented(shape.shown);
    let p = shape.protection;
    let shown_layer = f.layers.get(shape.shown).map(|c| c.layer);
    let colour = match (f.mode, shown_layer) {
        (Some(StackMode::TopMiddleBottom | StackMode::Full), Some(l)) => paint(PcbLayer::Copper(l)),
        _ => Paint::Document(BoardPalette::new().multi_layer),
    };
    let mut parts = Vec::new();
    parts.push(
        Part::new(circle(centre, opening), Style::dashed())
            .linked(OPENING)
            .requires(OPENING),
    );
    parts
        .push(Part::new(circle(centre, copper), edge_filled(colour, Tint::Light)).linked(DIAMETER));
    let plugged_here = p.fill == ViaFill::Plugged
        && (p.plug_from == PlugSide::Both
            || (p.plug_from == PlugSide::Top) == (shape.shown + 1 != shape.rows));
    let hole_style = if p.capped && p.fill.is_filled() && surface {
        edge_filled(colour, Tint::Strong)
    } else if p.fill.is_filled() || plugged_here {
        edge_filled(fill_paint(p.fill), Tint::Strong)
    } else {
        edge_filled(Paint::Ink(Ink::Panel), Tint::Solid)
    };
    parts.push(Part::new(circle(centre, hole), hole_style).linked(DRILL));
    if tent {
        parts.push(
            Part::new(
                circle(centre, copper + TENT_RIM),
                edge_filled(mask_paint(), Tint::Body),
            )
            .linked(TENT),
        );
    }
    parts.push(
        Part::callout(
            Callout::new(Point::new(cx - copper, top), Point::new(cx + copper, top))
                .label(word(look, ids::PCB_PRIM_DIAMETER))
                .label_at(Point::new(cx, diameter_label), Anchor::Middle)
                .extension(
                    Point::new(cx - copper, cy),
                    Point::new(cx - copper, top - EXTENSION_PAST),
                )
                .extension(
                    Point::new(cx + copper, cy),
                    Point::new(cx + copper, top - EXTENSION_PAST),
                ),
        )
        .linked(DIAMETER),
    );
    let below = cy + outer + DIMENSION_OFF;
    // The Drill label's band starts past the extension lines.
    let drill_label = below + EXTENSION_PAST + gap / 2.0 + caption_h;
    parts.push(
        Part::callout(
            Callout::new(Point::new(cx - hole, below), Point::new(cx + hole, below))
                .label(word(look, ids::PCB_PRIM_DRILL))
                .label_at(Point::new(cx, drill_label), Anchor::Middle)
                .extension(
                    Point::new(cx - hole, cy),
                    Point::new(cx - hole, below + EXTENSION_PAST),
                )
                .extension(
                    Point::new(cx + hole, cy),
                    Point::new(cx + hole, below + EXTENSION_PAST),
                ),
        )
        .linked(DRILL),
    );
    // The Expansion label stands right of the view, level with the point
    // its leader starts at.
    let at = Point::new(
        cx + opening * std::f32::consts::FRAC_1_SQRT_2,
        cy + opening * std::f32::consts::FRAC_1_SQRT_2,
    );
    parts.push(
        Part::leader(Leader {
            at,
            label_at: Point::new(cx + outer + gap, at.y),
            label: word(look, ids::PCB_PRIM_EXPANSION),
            anchor: Anchor::Start,
        })
        .linked(OPENING)
        .requires(OPENING),
    );
    let caption = match (f.mode, shown_layer) {
        (Some(StackMode::TopMiddleBottom | StackMode::Full), Some(l)) => {
            // The board's copper, as the facts list it: the stack name (#2569).
            let order = signex_types::pcb_copper_order::CopperOrder::from_layers(
                f.layers.iter().map(|choice| choice.layer),
            );
            Label::from(crate::pcb_canvas::layer_style::copper_name(
                &look.ctx.i18n,
                &order,
                l,
            ))
        }
        _ => word(look, ids::PCB_PRIM_TOP_VIEW),
    };
    (parts, drill_label, caption)
}

/// The header (drill pair and protection type), the view's name and the
/// fill note, each on its own line at the `[header, caption, fill]` centres.
fn notes(
    look: Look<'_>,
    f: &ViaFacts,
    shape: &Shape,
    frame: Frame,
    caption: Label<'static>,
    [header_y, caption_y, fill_y]: [f32; 3],
) -> Vec<Part> {
    let left = frame.text.label_gap();
    let p = shape.protection;
    let header = |class: Localized| match &f.drill_pair {
        Some(pair) => t!(
            look.ctx.i18n,
            ids::PCB_PRIM_VIA_SECTION_HEADER,
            "pair" => pair.clone(),
            "class" => class.into_string()
        ),
        None => class,
    };
    // The type's full name when its line fits the view as this panel draws
    // it, else its short name; the Protection section names it in full.
    let full = Label::from(header(
        look.t(super::super::via_protection::class_label(p.class())),
    ));
    let room = frame.width - 2.0 * left;
    let fits = label_width_em(full.as_str(), TextRole::Note) * frame.text.text_size <= room;
    let header: Label<'static> = if fits {
        full
    } else {
        header(super::super::via_protection::class_short(
            &look.ctx.i18n,
            p.class(),
        ))
        .into()
    };
    vec![
        note(Point::new(left, header_y), header, Anchor::Start).linked_all([SPAN, PROTECTION]),
        note(Point::new(left, caption_y), caption, Anchor::Start).linked(TYPE),
        note(
            Point::new(left, fill_y),
            fill_summary(look, p).into(),
            Anchor::Start,
        )
        .linked(PROTECTION),
    ]
}

/// "Fill: None", "Fill: Resin · capped".
fn fill_summary(look: Look<'_>, p: ViaProtection) -> Localized {
    let fill = look.t(match p.fill {
        ViaFill::None => ids::PCB_PRIM_NONE,
        ViaFill::Plugged => ids::PCB_PRIM_FILL_PLUG,
        ViaFill::Resin => ids::PCB_PRIM_FILL_RESIN,
        ViaFill::Conductive => ids::PCB_PRIM_FILL_CONDUCTIVE,
    });
    let id = if p.capped && p.fill.is_filled() {
        ids::PCB_PRIM_FILL_CAPPED_SUMMARY
    } else {
        ids::PCB_PRIM_FILL_SUMMARY
    };
    t!(look.ctx.i18n, id, "fill" => fill.into_string())
}

fn word(look: Look<'_>, id: signex_i18n::MessageId) -> Label<'static> {
    Label::from(look.t(id))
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

fn circle(center: Point, radius: f32) -> Primitive {
    Primitive::Circle { center, radius }
}

fn mask_paint() -> Paint {
    paint(PcbLayer::Technical(TechnicalLayer::SolderMaskTop))
}

/// What fills a filled or plugged hole: conductive paste reads as copper.
fn fill_paint(fill: ViaFill) -> Paint {
    match fill {
        ViaFill::Conductive => paint(PcbLayer::Copper(CopperLayer::Top)),
        _ => Paint::Ink(Ink::Tertiary),
    }
}

fn edge_filled(paint: Paint, tint: Tint) -> Style {
    Style::edge().with_fill(paint, tint)
}
