//! The overbars of a scene's texts, as scene lines (#4317).
//!
//! A text's [`TextItem::overbars`] name the stretches of its shown text drawn
//! under a bar. The bar is not a glyph: it is a line over the advance the
//! canvas lays those characters out with, so the CPU replay, the GPU line
//! pipeline and the scene SVG all draw it the same way.
//!
//! A text's bars are laid out once, in em from its anchor, by
//! [`OverbarLayouts`]: a canvas keeps one, so a zoom, a pan rebuild or a
//! redraw only scales and places them. Each scene then gets them in world
//! millimetres, at the em its replay draws the text at.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use iced::advanced::graphics::text::{Paragraph, Version};
use iced::advanced::text::{Alignment, Paragraph as _, Text};
use iced::alignment::Vertical;
use iced::{Font, Pixels, Size};
use signex_gfx::pipeline::glyph_mesh::REF_EM_PX;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::text::{TextItem, TextSizePolicy, text_px_in};
use signex_gfx::scene::Scene;
use signex_types::markup::runs::{OVERBAR_RISE_EM, OVERBAR_STROKE_EM};

use crate::renderer_scene_canvas::rotated_text::canvas_text;

/// One overbar from the text's anchor, unrotated, in em, y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OverbarEm {
    pub(crate) from: [f32; 2],
    pub(crate) to: [f32; 2],
}

/// How a scene's texts are drawn, as far as their bars depend on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OverbarView {
    /// Whether world y runs up on screen (the Symbol Editor) rather than
    /// down (a sheet). Text is laid out y down on screen either way.
    is_y_up: bool,
    scale_px_per_mm: f32,
    size: TextSizePolicy,
}

impl OverbarView {
    /// A sheet: y down, text at its true size at every zoom.
    pub(crate) const SHEET: Self = Self {
        is_y_up: false,
        scale_px_per_mm: 1.0,
        size: TextSizePolicy::UNCLAMPED,
    };

    /// The em of `text` in world millimetres, as the replay sizes it.
    fn em_mm(&self, text: &TextItem) -> f32 {
        let scale = self.scale_px_per_mm.max(f32::MIN_POSITIVE);
        text_px_in(text.size_mm, scale, self.size, text.family.as_deref()) / scale
    }
}

/// The most texts whose bars are kept; the cache is emptied when full.
const MAX_LAYOUTS: usize = 4096;

/// Everything of a text but its size, place and colour that its bars depend
/// on: what is drawn, which stretches are barred, the face and alignment.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LayoutKey {
    content: String,
    overbars: Vec<Range<usize>>,
    font: Font,
    align_x: Alignment,
    align_y: Vertical,
}

/// The bars of the texts a canvas has drawn, in em, laid out once each.
#[derive(Debug, Default)]
pub(crate) struct OverbarLayouts {
    bars: HashMap<LayoutKey, Arc<[OverbarEm]>>,
    /// The fonts the bars were laid out with: a font loaded since can move
    /// any of them.
    fonts: Option<Version>,
    /// How many texts were laid out, for the tests.
    laid_out: u64,
}

impl OverbarLayouts {
    /// `scene`, of a sheet, with a line over every overbar of its texts.
    pub(crate) fn sheet_lines(&mut self, scene: Scene) -> Scene {
        self.with_lines(scene, OverbarView::SHEET)
    }

    /// [`Self::sheet_lines`] for a scene whose world y runs up on screen,
    /// drawn at `scale_px_per_mm` with its texts sized by `size`.
    pub(crate) fn y_up_lines(
        &mut self,
        scene: Scene,
        scale_px_per_mm: f32,
        size: TextSizePolicy,
    ) -> Scene {
        let view = OverbarView {
            is_y_up: true,
            scale_px_per_mm,
            size,
        };
        self.with_lines(scene, view)
    }

    /// How many texts were laid out since this was made.
    #[cfg(test)]
    pub(crate) fn laid_out(&self) -> u64 {
        self.laid_out
    }

    /// `scene` with a line over every overbar of its texts added to its
    /// lines. A scene without overbars is returned as it is.
    fn with_lines(&mut self, mut scene: Scene, view: OverbarView) -> Scene {
        if scene.texts.iter().all(|text| text.overbars.is_empty()) {
            return scene;
        }
        self.use_fonts(crate::scene_glyph_shader::font_version());
        let mut bars = Vec::new();
        for text in scene.texts.iter().filter(|text| !text.overbars.is_empty()) {
            let em = self.bars_em(text);
            bars.extend(overbar_lines(text, &em, view));
        }
        scene.lines.extend(bars);
        scene
    }

    fn use_fonts(&mut self, version: Version) {
        if self.fonts != Some(version) {
            self.bars = HashMap::new();
            self.fonts = Some(version);
        }
    }

    /// The bars of `text` in em, laid out only the first time.
    fn bars_em(&mut self, text: &TextItem) -> Arc<[OverbarEm]> {
        let reference = canvas_text(text, String::new(), REF_EM_PX);
        let key = LayoutKey {
            content: text.content.clone(),
            overbars: text.overbars.clone(),
            font: reference.font,
            align_x: reference.align_x,
            align_y: reference.align_y,
        };
        if let Some(bars) = self.bars.get(&key) {
            return Arc::clone(bars);
        }
        if self.bars.len() >= MAX_LAYOUTS {
            // Replaced, not cleared, so that the table's memory goes too.
            self.bars = HashMap::new();
        }
        let bars: Arc<[OverbarEm]> = overbars_em(text).into();
        self.laid_out += 1;
        self.bars.insert(key, Arc::clone(&bars));
        bars
    }
}

/// The overbars `bars` (in em) of `text` in world millimetres, turned with
/// the text about its anchor, in its colour.
fn overbar_lines(text: &TextItem, bars: &[OverbarEm], view: OverbarView) -> Vec<LineSegment> {
    let em_mm = view.em_mm(text);
    let (sin, cos) = text.rotation.sin_cos();
    let down = if view.is_y_up { -1.0 } else { 1.0 };
    // Turned on screen, where the replay turns the text, then into the world.
    let place = |[u, v]: [f32; 2]| {
        [
            text.position[0] + (u * cos - v * sin) * em_mm,
            text.position[1] + down * (u * sin + v * cos) * em_mm,
        ]
    };
    bars.iter()
        .map(|bar| LineSegment {
            p0: place(bar.from),
            p1: place(bar.to),
            width: OVERBAR_STROKE_EM * em_mm,
            color: text.color,
            style: 0,
            _pad: 0,
        })
        .collect()
}

/// The overbars of `text`, one per overbar range and line, over the glyphs
/// whose characters fall in the range, in em from its anchor. Laid out at
/// [`REF_EM_PX`] and divided by it, as the glyph meshes are: a layout is
/// linear in the size. Placed as the canvas places the text
/// (`canvas::Text::visit_glyphs`): the block is aligned by its laid-out size,
/// each bar sits [`OVERBAR_RISE_EM`] above its line's baseline. Takes the
/// font system's lock, as any layout does.
fn overbars_em(text: &TextItem) -> Vec<OverbarEm> {
    if text.overbars.is_empty() {
        return Vec::new();
    }
    let reference = canvas_text(text, String::new(), REF_EM_PX);
    let paragraph = Paragraph::with_text(Text {
        content: text.content.as_str(),
        bounds: Size::new(reference.max_width, f32::INFINITY),
        size: Pixels(REF_EM_PX),
        line_height: reference.line_height,
        font: reference.font,
        align_x: reference.align_x,
        align_y: reference.align_y,
        shaping: reference.shaping,
        wrapping: reference.wrapping,
        ellipsis: reference.ellipsis,
        hint_factor: None,
    });
    let left = match reference.align_x {
        Alignment::Center => -paragraph.min_width() / 2.0,
        Alignment::Right => -paragraph.min_width(),
        _ => 0.0,
    };
    let top = match reference.align_y {
        Vertical::Top => 0.0,
        Vertical::Center => -paragraph.min_height() / 2.0,
        Vertical::Bottom => -paragraph.min_height(),
    };

    let buffer = paragraph.buffer();
    let line_starts: Vec<usize> = buffer
        .lines
        .iter()
        .scan(0usize, |at, line| {
            let start = *at;
            *at += line.text().len() + line.ending().as_str().len();
            Some(start)
        })
        .collect();
    let mut bars = Vec::new();
    for run in buffer.layout_runs() {
        let line_start = line_starts.get(run.line_i).copied().unwrap_or(0);
        let y = top + run.line_y - OVERBAR_RISE_EM * REF_EM_PX;
        for range in &text.overbars {
            let span = run
                .glyphs
                .iter()
                .filter(|glyph| {
                    line_start + glyph.start >= range.start && line_start + glyph.end <= range.end
                })
                .map(|glyph| (glyph.x, glyph.x + glyph.w))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
            if let Some((x0, x1)) = span {
                bars.push(OverbarEm {
                    from: [(left + x0) / REF_EM_PX, y / REF_EM_PX],
                    to: [(left + x1) / REF_EM_PX, y / REF_EM_PX],
                });
            }
        }
    }
    bars
}

#[cfg(test)]
#[expect(
    clippy::single_range_in_vec_init,
    reason = "each expected list holds one overbar's byte range, not the numbers in it"
)]
mod tests;
