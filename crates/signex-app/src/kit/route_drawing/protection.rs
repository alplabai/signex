//! A via's protection in its side view, face by face (mockup rows 96, 96b
//! and 223; IPC-4761, #2576): the solder mask over each outer face the via
//! reaches, closed over a tented face and opened round the ring (or the
//! hole's edge) by the expansion over an open one; a face the via does not
//! reach keeps a faint, closed mask. A filled hole is filled through (a
//! conductive fill reads as copper), a plug sits on its side, and a
//! filled, capped via has a copper cap over each face it reaches.

use iced::Color;
use signex_types::pcb_via_protection::{PlugSide, ViaFill, ViaProtection};
use signex_widgets::property_illustration::{Ink, Paint, Part, Stroke, Style, Tint, Weight};

use super::{
    CAP_H, PAD_HALF_H, SectionGeometry, ViaSectionSpec, drawn_scale, edge_filled, filled, line,
    rect, row_diameter,
};

/// The mask opening drawn while the rule decides, mm: the drawing shows an
/// opening, not the rule's value.
pub const RULE_OPENING_MM: f64 = 0.05;
/// How deep a plug from one side goes, and each of two, as a share of the
/// hole's depth.
const PLUG_ONE: f32 = 0.45;
const PLUG_EACH: f32 = 0.32;

/// What the side view draws on a via's faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionProtection {
    pub protection: ViaProtection,
    /// The mask opening's reach past the ring (or the hole's edge) on the
    /// top and the bottom face, mm.
    pub expansion_mm: (f64, f64),
    /// The opening is measured from the hole's edge, not the ring.
    pub from_hole_edge: bool,
    /// The solder mask's colour on the top and the bottom face.
    pub mask: (Color, Color),
}

/// The protection's parts for `spec` laid out as `g`.
pub(super) fn parts(spec: &ViaSectionSpec, g: &SectionGeometry) -> Vec<Part> {
    let Some(sp) = spec.protection else {
        return Vec::new();
    };
    let p = sp.protection;
    let rows = g.rows_y.len();
    let top = spec.span.0.min(rows - 1);
    let bottom = spec.span.1.clamp(top, rows - 1);
    let colour_of = |row: usize| {
        spec.copper
            .get(row)
            .map_or(Paint::Ink(Ink::Secondary), |c| Paint::Document(c.colour))
    };
    let links = &spec.links;
    let protecting = |part: Part| part.linked_all(links.protection.iter().cloned());
    let masking = |part: Part| part.linked_all(links.mask.iter().cloned());
    let mut parts = Vec::new();
    for &vx in &g.via_x {
        parts.extend(hole(g, vx, p, colour_of(top)).into_iter().map(protecting));
    }
    let (first, last) = (g.rows_y[0], g.rows_y[rows - 1]);
    let faces = [
        (top == 0, first - PAD_HALF_H, g.mask_y.0, 0),
        (bottom + 1 == rows, last + PAD_HALF_H, g.mask_y.1, rows - 1),
    ];
    for (is_top, (reaches, edge, y, row)) in [true, false].into_iter().zip(faces) {
        let capped = reaches && p.capped && p.fill.is_filled();
        if capped {
            let y = if is_top { edge - CAP_H } else { edge };
            let half = g.ring_half.get(row).copied().unwrap_or(g.pad_half);
            for &vx in &g.via_x {
                parts.push(protecting(Part::new(
                    rect(vx - half, y, 2.0 * half, CAP_H),
                    edge_filled(colour_of(row), Tint::Strong, spec.read_only),
                )));
            }
        }
        let tented = if is_top {
            p.tented_top
        } else {
            p.tented_bottom
        };
        let expansion = if is_top {
            sp.expansion_mm.0
        } else {
            sp.expansion_mm.1
        };
        let colour = if is_top { sp.mask.0 } else { sp.mask.1 };
        let opening = (reaches && !tented).then(|| opening_half(spec, sp, expansion, row));
        let lines = mask(g, y, reaches && !spec.read_only, colour, opening);
        parts.extend(lines.into_iter().map(masking));
    }
    parts
}

/// The fill through the hole at `vx`, or the plug on its side.
fn hole(g: &SectionGeometry, vx: f32, p: ViaProtection, top_copper: Paint) -> Vec<Part> {
    let (top, bottom) = g.barrel;
    let depth = bottom - top;
    let at = |y: f32, h: f32| rect(vx - g.hole_half, y, 2.0 * g.hole_half, h);
    let mut parts = Vec::new();
    if p.fill.is_filled() {
        let paint = match p.fill {
            ViaFill::Conductive => top_copper,
            _ => Paint::Ink(Ink::Tertiary),
        };
        parts.push(Part::new(at(top, depth), filled(paint, Tint::Strong)));
    }
    if p.fill == ViaFill::Plugged {
        let share = if p.plug_from == PlugSide::Both {
            PLUG_EACH
        } else {
            PLUG_ONE
        };
        let plug = depth * share;
        let style = filled(Paint::Ink(Ink::Tertiary), Tint::Strong);
        if p.plug_from != PlugSide::Bottom {
            parts.push(Part::new(at(top, plug), style));
        }
        if p.plug_from != PlugSide::Top {
            parts.push(Part::new(at(bottom - plug, plug), style));
        }
    }
    parts
}

/// Half the mask opening round a via on the face of copper row `row`, in
/// view units: round that row's ring, or the hole.
fn opening_half(spec: &ViaSectionSpec, sp: SectionProtection, expansion: f64, row: usize) -> f32 {
    let edge = if sp.from_hole_edge {
        spec.hole_mm
    } else {
        row_diameter(spec, row)
    };
    ((edge / 2.0 + expansion.max(0.0)) * drawn_scale(spec)) as f32
}

/// The mask line of one face at `y`: open by `opening` round each via, or
/// closed; faint over a face no via reaches.
fn mask(
    g: &SectionGeometry,
    y: f32,
    reaches: bool,
    colour: Color,
    opening: Option<f32>,
) -> Vec<Part> {
    let style = Style {
        stroke: Some(Stroke {
            paint: if reaches {
                Paint::Document(colour)
            } else {
                Paint::Ink(Ink::Faint)
            },
            weight: Weight::Heavy,
            is_dashed: false,
        }),
        fill: None,
    };
    let (left, right) = g.section_x;
    let Some(half) = opening else {
        return vec![Part::new(line(left, y, right, y), style)];
    };
    let mut parts = Vec::new();
    let mut x = left;
    for &vx in &g.via_x {
        parts.push(Part::new(line(x, y, vx - half, y), style));
        x = vx + half;
    }
    parts.push(Part::new(line(x, y, right, y), style));
    parts
}
