//! The flag a port (a global or hierarchical label) draws (#4060): one
//! geometry the canvas, its hit box, the placement preview, the exports and
//! the cross-reference marks all read, so they cannot differ. The stored
//! direction (`Label::shape`) sets which ends are pointed. Rules:
//! docs/RENDERING_RULES.md, "Port flags".

use super::{Label, SCHEMATIC_TEXT_MM};

/// Half the flag's height, in ems of the label text.
pub const PORT_FLAG_HALF_HEIGHT_EM: f64 = 0.62;
/// How far a pointed end reaches past the flat body, in ems.
pub const PORT_FLAG_POINT_EM: f64 = 0.52;
/// Space between the body's flat sides and the text, in ems.
pub const PORT_FLAG_PAD_EM: f64 = 0.325;
/// The flag's fill: the wire colour at this opacity over the paper.
pub const PORT_FLAG_TINT_ALPHA: f32 = 0.12;

/// The flag fill as an opaque colour: `wire` laid at
/// [`PORT_FLAG_TINT_ALPHA`] over `paper` (each channel 0.0 to 1.0).
pub fn port_flag_tint(wire: (f32, f32, f32), paper: (f32, f32, f32)) -> (f32, f32, f32) {
    let mix = |w: f32, p: f32| p + (w - p) * PORT_FLAG_TINT_ALPHA;
    (
        mix(wire.0, paper.0),
        mix(wire.1, paper.1),
        mix(wire.2, paper.2),
    )
}

/// How one end of a port flag is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortFlagEnd {
    Flat,
    Pointed,
}

/// The ends of a port flag for the stored direction `shape`: `(at the wire,
/// far end)`. Passive, unset and unknown directions are flat at both ends.
pub fn port_flag_ends(shape: &str) -> (PortFlagEnd, PortFlagEnd) {
    use PortFlagEnd::{Flat, Pointed};
    let shape = shape.trim();
    let is = |name: &str| shape.eq_ignore_ascii_case(name);
    if is("input") {
        (Pointed, Flat)
    } else if is("output") {
        (Flat, Pointed)
    } else if is("bidirectional") || is("tri_state") {
        (Pointed, Pointed)
    } else {
        (Flat, Flat)
    }
}

/// The glyph height a label's flag is sized from: its own size, never below
/// the schematic default.
pub fn port_flag_glyph_mm(label: &Label) -> f64 {
    label.font_size.max(SCHEMATIC_TEXT_MM)
}

/// The em, in mm, of `label`'s text drawn in `family` (already resolved).
pub fn port_flag_em_mm(label: &Label, family: Option<&str>) -> f64 {
    port_flag_glyph_mm(label) / f64::from(crate::font::mm_per_em(family))
}

/// A port flag in the label's local frame: the anchor at the origin, +x the
/// direction the label extends, +y down.
#[derive(Debug, Clone, PartialEq)]
pub struct PortFlag {
    /// The closed outline. Vertex 0 is the wire end and sits on the anchor:
    /// the tip of a pointed end, the middle of a flat one.
    pub outline: Vec<(f64, f64)>,
    /// Where the text starts along +x, vertically centred: the body's
    /// padding past its wire-side edge, so the text is centred in the body.
    pub text_start: f64,
    /// How far the flag reaches along +x from the anchor.
    pub length: f64,
}

impl PortFlag {
    /// The flag of a port with direction `shape` around text `text_mm` wide,
    /// in a face whose em is `em_mm`.
    pub fn new(shape: &str, text_mm: f64, em_mm: f64) -> Self {
        let (wire_end, far_end) = port_flag_ends(shape);
        let half_h = em_mm * PORT_FLAG_HALF_HEIGHT_EM;
        let point = em_mm * PORT_FLAG_POINT_EM;
        let pad = em_mm * PORT_FLAG_PAD_EM;
        let start = if wire_end == PortFlagEnd::Pointed {
            point
        } else {
            0.0
        };
        let end = start + text_mm + 2.0 * pad;
        let mut outline = vec![(0.0, 0.0), (start, -half_h), (end, -half_h)];
        let length = if far_end == PortFlagEnd::Pointed {
            outline.push((end + point, 0.0));
            end + point
        } else {
            end
        };
        outline.extend([(end, half_h), (start, half_h)]);
        Self {
            outline,
            text_start: start + pad,
            length,
        }
    }

    /// [`PortFlag::new`] for `label`'s stored direction.
    pub fn of_label(label: &Label, text_mm: f64, em_mm: f64) -> Self {
        Self::new(&label.shape, text_mm, em_mm)
    }

    /// The outline in sheet mm for `label`'s anchor and rotation.
    pub fn world_outline(&self, label: &Label) -> Vec<(f64, f64)> {
        self.outline
            .iter()
            .map(|&p| port_flag_to_world(label, p))
            .collect()
    }
}

/// How a flag's text is turned to read normally: `(rotation_deg,
/// right_aligned)`, rotation clockwise on the y-down sheet. The flag's own
/// rotation is kept as stored where it reads left to right or bottom to top;
/// otherwise (180° and 90°) the text turns half a revolution, in `[0, 360)`,
/// and is right-aligned at the same start, so it covers the same body.
pub fn port_flag_text_turn(rotation: f64) -> (f64, bool) {
    let (sin, cos) = rotation.to_radians().sin_cos();
    let readable = cos > 1e-9 || (cos.abs() <= 1e-9 && sin < 0.0);
    if readable {
        (rotation, false)
    } else {
        ((rotation + 180.0).rem_euclid(360.0), true)
    }
}

/// A point of `label`'s local flag frame in sheet mm.
pub fn port_flag_to_world(label: &Label, (x, y): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = label.rotation.to_radians().sin_cos();
    (
        label.position.x + x * cos - y * sin,
        label.position.y + x * sin + y * cos,
    )
}

#[cfg(test)]
#[path = "port_flag_tests.rs"]
mod tests;
