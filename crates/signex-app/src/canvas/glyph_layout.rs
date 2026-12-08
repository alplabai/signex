//! Where the glyphs of a rotated text go, laid out once at [`REF_EM_PX`] and
//! scaled on the GPU (#3590).
//!
//! **Font lock.** A layout takes iced's global font-system write lock. It runs
//! while a widget draws, where the canvas lays its own text out and nothing
//! holds the lock; never in another text's layout or a primitive's `prepare`.
#![allow(dead_code, reason = "#3590: the next unit mounts it")]

use std::collections::HashMap;
use std::sync::Arc;

use iced::advanced::graphics::geometry::path::lyon_path::Event;
use iced::advanced::graphics::geometry::{Glyph, GlyphKey, Path};
use iced::advanced::graphics::text::Version;
use iced::widget::canvas;
use signex_gfx::pipeline::glyph_mesh::{OutlineCommand, REF_EM_PX};
use signex_gfx::primitive::text::TextItem;

use crate::renderer_scene_canvas::rotated_text::canvas_text;

/// The most texts kept; the cache is emptied when full.
const MAX_LAYOUTS: usize = 4096;

/// How far, in pixels at [`REF_EM_PX`], a pen may be from where scaling puts
/// it. Doubling the size doubles every `f32` of a linear layout exactly, so
/// this only has to be below any real difference.
const LINEAR_TOLERANCE_PX: f32 = 1.0e-4;

/// One glyph of a text.
#[derive(Debug, Clone)]
pub(crate) struct LaidGlyph {
    /// Names the outline. Every layout has one size and iced drops the
    /// subpixel bins, so it does not vary with zoom, size or position.
    pub(crate) key: GlyphKey,
    /// From the text's anchor, unrotated, in em.
    pub(crate) pen_em: [f32; 2],
    pub(crate) outline: Arc<[OutlineCommand]>,
}

#[derive(Debug, Clone)]
pub(crate) enum TextLayout {
    Meshes(Arc<[LaidGlyph]>),
    /// Only the canvas draws it right: it has bitmap glyphs (colour emoji), or
    /// does not scale linearly. The fork places combining marks by an offset
    /// in em it adds as pixels, so those move with the size.
    Canvas,
}

/// Everything of a text but its content that its layout depends on.
type Face = (
    iced::Font,
    iced::advanced::text::Alignment,
    iced::alignment::Vertical,
);

pub(crate) struct GlyphLayouts {
    faces: HashMap<Face, HashMap<String, TextLayout>>,
    /// Texts in `faces`.
    len: usize,
    limit: usize,
    outlines: HashMap<GlyphKey, Arc<[OutlineCommand]>>,
    fonts: Option<Version>,
}

impl Default for GlyphLayouts {
    fn default() -> Self {
        Self::with_limit(MAX_LAYOUTS)
    }
}

impl GlyphLayouts {
    fn with_limit(limit: usize) -> Self {
        Self {
            faces: HashMap::new(),
            len: 0,
            limit,
            outlines: HashMap::new(),
            fonts: None,
        }
    }

    /// Take the fonts to be those of `version`: a font loaded since can change
    /// any layout.
    pub(crate) fn use_fonts(&mut self, version: Version) {
        if self.fonts != Some(version) {
            self.clear();
            self.fonts = Some(version);
        }
    }

    /// The layout of `text`, at any size, rotation or position.
    pub(crate) fn layout(&mut self, text: &TextItem) -> TextLayout {
        let mut reference = canvas_text(text, String::new(), REF_EM_PX);
        let face = face_of(&reference);
        let known = self.faces.get(&face);
        if let Some(layout) = known.and_then(|texts| texts.get(&text.content)) {
            return layout.clone();
        }
        if self.len >= self.limit {
            self.clear();
        }
        reference.content.clone_from(&text.content);
        let layout = self.lay_out(reference);
        self.insert(face, text.content.clone(), layout.clone());
        layout
    }

    /// Lay `text`, whose size is [`REF_EM_PX`], out.
    fn lay_out(&mut self, mut text: canvas::Text) -> TextLayout {
        let outlines = &mut self.outlines;
        let mut glyphs = Vec::new();
        let mut pens = Vec::new();
        let mut has_bitmaps = false;
        text.visit_glyphs(|glyph| match glyph {
            Glyph::Outline(outline) => {
                let pen = [outline.offset.x, outline.offset.y];
                let commands = outlines
                    .entry(outline.key)
                    .or_insert_with(|| outline_commands(&outline.local_path()));
                glyphs.push(LaidGlyph {
                    key: outline.key,
                    pen_em: pen.map(|v| v / REF_EM_PX),
                    outline: Arc::clone(commands),
                });
                pens.push(pen);
            }
            Glyph::Pixel(..) => has_bitmaps = true,
        });
        if has_bitmaps {
            return TextLayout::Canvas;
        }

        text.size = iced::Pixels(2.0 * REF_EM_PX);
        let mut doubled = Vec::with_capacity(pens.len());
        text.visit_glyphs(|glyph| {
            if let Glyph::Outline(outline) = glyph {
                doubled.push([outline.offset.x, outline.offset.y]);
            }
        });
        if is_linear(&pens, &doubled) {
            TextLayout::Meshes(glyphs.into())
        } else {
            TextLayout::Canvas
        }
    }

    fn clear(&mut self) {
        // Replaced, not cleared, so that the tables' memory goes too.
        *self = Self {
            fonts: self.fonts,
            ..Self::with_limit(self.limit)
        };
    }

    #[cfg(test)]
    pub(crate) fn pin(&mut self, text: &TextItem, layout: TextLayout) {
        let reference = canvas_text(text, String::new(), REF_EM_PX);
        self.insert(face_of(&reference), text.content.clone(), layout);
    }

    fn insert(&mut self, face: Face, content: String, layout: TextLayout) {
        let texts = self.faces.entry(face).or_default();
        if texts.insert(content, layout).is_none() {
            self.len += 1;
        }
    }
}

fn face_of(text: &canvas::Text) -> Face {
    (text.font, text.align_x, text.align_y)
}

/// Whether the pens at twice a size are twice the pens at that size.
fn is_linear(pens: &[[f32; 2]], doubled: &[[f32; 2]]) -> bool {
    pens.len() == doubled.len()
        && pens
            .as_flattened()
            .iter()
            .zip(doubled.as_flattened())
            .all(|(pen, double)| (double / 2.0 - pen).abs() <= LINEAR_TOLERANCE_PX)
}

/// The commands of a glyph's path. A fill closes every contour anyway.
fn outline_commands(path: &Path) -> Arc<[OutlineCommand]> {
    path.raw()
        .iter()
        .map(|event| match event {
            Event::Begin { at } => OutlineCommand::MoveTo(at.to_array()),
            Event::Line { to, .. } => OutlineCommand::LineTo(to.to_array()),
            Event::Quadratic { ctrl, to, .. } => OutlineCommand::QuadTo {
                control: ctrl.to_array(),
                to: to.to_array(),
            },
            Event::Cubic {
                ctrl1, ctrl2, to, ..
            } => OutlineCommand::CubicTo {
                control_a: ctrl1.to_array(),
                control_b: ctrl2.to_array(),
                to: to.to_array(),
            },
            Event::End { .. } => OutlineCommand::Close,
        })
        .collect()
}

#[cfg(test)]
mod tests;
