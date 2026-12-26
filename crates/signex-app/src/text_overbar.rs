//! The overbars of a scene's texts, as scene lines (#4317).
//!
//! A text's [`TextItem::overbars`] name the stretches of its shown text drawn
//! under a bar. The bar is not a glyph: it is a line over the advance the
//! canvas lays those characters out with, so the CPU replay, the GPU line
//! pipeline and the scene SVG all draw it the same way. The layout is taken
//! at [`REF_EM_PX`] and scaled, as the glyph meshes are (layout is linear in
//! the size), to the em the replay draws the text at.

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Paragraph as _, Text};
use iced::alignment::Vertical;
use iced::{Pixels, Size};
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

/// `scene`, of a sheet, with a line over every overbar of its texts.
pub(crate) fn with_overbar_lines(scene: Scene) -> Scene {
    with_overbar_lines_in(scene, OverbarView::SHEET)
}

/// [`with_overbar_lines`] for a scene whose world y runs up on screen, drawn
/// at `scale_px_per_mm` with its texts sized by `size`.
pub(crate) fn with_overbar_lines_y_up(
    scene: Scene,
    scale_px_per_mm: f32,
    size: TextSizePolicy,
) -> Scene {
    let view = OverbarView {
        is_y_up: true,
        scale_px_per_mm,
        size,
    };
    with_overbar_lines_in(scene, view)
}

/// `scene` with a line over every overbar of its texts added to its lines. A
/// scene without overbars is returned as it is.
fn with_overbar_lines_in(mut scene: Scene, view: OverbarView) -> Scene {
    let bars: Vec<LineSegment> = scene
        .texts
        .iter()
        .filter(|text| !text.overbars.is_empty())
        .flat_map(|text| overbar_lines(text, view))
        .collect();
    scene.lines.extend(bars);
    scene
}

/// The overbars of `text` in world millimetres, turned with the text about
/// its anchor, in its colour.
pub(crate) fn overbar_lines(text: &TextItem, view: OverbarView) -> Vec<LineSegment> {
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
    overbars_em(text)
        .into_iter()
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
/// whose characters fall in the range. Placed as the canvas places the text
/// (`canvas::Text::visit_glyphs`): the block is aligned by its laid-out size,
/// each bar sits [`OVERBAR_RISE_EM`] above its line's baseline.
pub(crate) fn overbars_em(text: &TextItem) -> Vec<OverbarEm> {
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
        iced::advanced::text::Alignment::Center => -paragraph.min_width() / 2.0,
        iced::advanced::text::Alignment::Right => -paragraph.min_width(),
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
mod tests;
