//! The rotated-letter scene of the pixel goldens (#3590).

use crate::pipeline::glyph::GlyphStage;
use crate::pipeline::glyph_mesh::{OutlineCommand, REF_EM_PX};
use crate::pipeline::mesh::PixelRect;
use crate::primitive::glyph::{GlyphFrame, GlyphText};
use crate::primitive::text::TextSizePolicy;

const LETTER: char = 'R';

/// From the anchor to the pen, so that the anchor is the letter's middle.
const LETTER_PEN_EM: [f32; 2] = [-0.25, 0.3675];

/// A whole `size` square target.
pub(super) fn letters_frame(size: u32, scale_px_per_mm: f32, antialias: bool) -> GlyphFrame {
    GlyphFrame {
        bounds: PixelRect {
            x: 0.0,
            y: 0.0,
            width: size as f32,
            height: size as f32,
        },
        target_px: [size, size],
        offset_px: [0.0, 0.0],
        scale_px_per_mm,
        size: TextSizePolicy::UNCLAMPED,
        antialias,
    }
}

/// An "R" at 0, 90, 180 and 270 degrees, and a translucent one at 37 degrees
/// on top, in the middle.
pub(super) fn stage_rotated_letters(stage: &mut GlyphStage<char>, outline: &[OutlineCommand]) {
    let letter = stage.intern(&LETTER, || outline.into());
    let white = [1.0, 1.0, 1.0, 1.0];
    let red = [0.9, 0.2, 0.2, 1.0];
    for (anchor_mm, degrees, color) in [
        ([2.7, 2.7], 0.0_f32, white),
        ([8.0, 2.7], 90.0, red),
        ([2.7, 8.0], 180.0, red),
        ([8.0, 8.0], 270.0, white),
        ([5.3, 5.3], 37.0, [0.2, 0.7, 0.9, 0.5]),
    ] {
        let text = GlyphText {
            anchor_mm,
            rotation: degrees.to_radians(),
            em_mm: 4.0,
            color,
        };
        stage.push(&text, [(letter, LETTER_PEN_EM)]);
    }
}

/// The scene's letter, out of `font`.
pub(super) fn letter_outline(font: &[u8]) -> Result<Vec<OutlineCommand>, String> {
    let face = ttf_parser::Face::parse(font, 0).map_err(|err| format!("bad font: {err}"))?;
    let mut outline = FontOutline {
        scale: REF_EM_PX / f32::from(face.units_per_em()),
        commands: Vec::new(),
    };
    face.glyph_index(LETTER)
        .and_then(|id| face.outline_glyph(id, &mut outline))
        .ok_or_else(|| format!("the font has no outline for {LETTER}"))?;
    Ok(outline.commands)
}

/// Collects an outline, scaled to [`REF_EM_PX`] and flipped to y down.
struct FontOutline {
    scale: f32,
    commands: Vec<OutlineCommand>,
}

impl FontOutline {
    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, -y * self.scale]
    }
}

impl ttf_parser::OutlineBuilder for FontOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(OutlineCommand::MoveTo(self.point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(OutlineCommand::LineTo(self.point(x, y)));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.commands.push(OutlineCommand::QuadTo {
            control: self.point(x1, y1),
            to: self.point(x, y),
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.commands.push(OutlineCommand::CubicTo {
            control_a: self.point(x1, y1),
            control_b: self.point(x2, y2),
            to: self.point(x, y),
        });
    }

    fn close(&mut self) {
        self.commands.push(OutlineCommand::Close);
    }
}
