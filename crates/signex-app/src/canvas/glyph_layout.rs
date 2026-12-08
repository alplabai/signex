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
        self.fonts = Some(version);
    }

    /// The layout of `text`, at any size, rotation or position.
    pub(crate) fn layout(&mut self, _text: &TextItem) -> TextLayout {
        TextLayout::Canvas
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
        if self.len >= self.limit {
            self.clear();
        }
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
fn is_linear(_pens: &[[f32; 2]], _doubled: &[[f32; 2]]) -> bool {
    false
}

#[cfg(test)]
mod tests;
