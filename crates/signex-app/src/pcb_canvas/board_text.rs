//! Footprint designator and comment texts on the board (#2368). Rules:
//! `docs/RENDERING_RULES.md`, "pcb-footprint-text".
//!
//! A canvas layer of its own, above the board content on both mounts, so
//! the CPU and GPU mounts draw the same text and a bottom-side text can be
//! mirrored, which the GPU glyph atlas cannot do.

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::text as advanced_text;
use iced::advanced::widget::{self, Tree};
use iced::advanced::{Widget, renderer};
use iced::widget::canvas;
use iced::{
    Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector, alignment,
    mouse,
};
use signex_gfx::primitive::text::{
    LINE_HEIGHT_EM, TextRaster, TextSizePolicy, text_px, text_raster,
};
use signex_renderer::pcb::{BoardPaint, DIMMED_ALPHA, FootprintTextInput, TextFace};
use signex_types::pcb_dimension_style::BoardFont;
use signex_types::pcb_layer::PcbLayer;
use signex_types::schematic::HAlign;

use super::layer_style::painted_layer_colour;
use super::{BoardCamera, PcbCanvas};
use crate::app::Message;
use crate::renderer_scene_canvas::ATLAS_TEXT_LIMIT_PX;

/// The CPU and GPU mounts' footprint texts: retained across a pan, like the
/// board content, and drawn under the pan's translation (#3946). No
/// `update`: it never takes an event.
pub struct BoardTextLayer<'a> {
    canvas: &'a PcbCanvas,
    device_px_per_logical_px: f32,
}

impl<'a> BoardTextLayer<'a> {
    /// The texts of `canvas` on a display of `device_px_per_logical_px`.
    pub fn new(canvas: &'a PcbCanvas, device_px_per_logical_px: f32) -> Self {
        Self {
            canvas,
            device_px_per_logical_px,
        }
    }
}

impl PcbCanvas {
    /// The footprint texts for a `viewport`-sized layer and the translation
    /// to draw them under: kept across a pan, painted again for anything
    /// else. Empty without texts.
    pub(super) fn board_texts(
        &self,
        renderer: &Renderer,
        viewport: Size,
        device_px_per_logical_px: f32,
    ) -> (Vec<canvas::Geometry>, Vector) {
        self.retained(
            &self.texts,
            viewport,
            device_px_per_logical_px,
            |camera, clip, wanted| {
                let snapshot = self.renderer_snapshot.as_ref()?;
                if snapshot.texts.is_empty() {
                    return None;
                }
                let mut frame = canvas::Frame::with_bounds(renderer, clip);
                paint_texts(
                    &mut frame,
                    &snapshot.texts,
                    &snapshot.paint,
                    &camera,
                    wanted,
                );
                // A text out of `wanted` is left out, so the layer covers
                // only `wanted`.
                Some((vec![frame.into_geometry()], false))
            },
        )
    }
}

impl widget::Meta for BoardTextLayer<'_> {}

impl Widget<Message, Theme, Renderer> for BoardTextLayer<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, Length::Fill);
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let (layers, shift) =
            self.canvas
                .board_texts(renderer, bounds.size(), self.device_px_per_logical_px);
        // One clipped layer; the texts reach past the viewport.
        renderer.with_layer(bounds, |renderer| {
            renderer.with_translation(
                Vector::new(bounds.x + shift.x, bounds.y + shift.y),
                |renderer| {
                    for layer in layers {
                        renderer.draw_geometry(layer);
                    }
                },
            );
        });
    }
}

impl<'a> From<BoardTextLayer<'a>> for Element<'a, Message> {
    fn from(layer: BoardTextLayer<'a>) -> Self {
        layer._boxed()
    }
}

/// Paint `texts` at `camera` onto `frame`, leaving out what cannot reach
/// `view`. Each text is justified on its anchor in its own frame, turned by
/// its angle and the view's turn, and mirrored on the bottom side, in its
/// layer's colour in `paint` (#2363).
pub(super) fn paint_texts(
    frame: &mut canvas::Frame,
    texts: &[FootprintTextInput],
    paint: &BoardPaint,
    camera: &BoardCamera,
    view: Rectangle,
) {
    let mut colours: Vec<(PcbLayer, Color)> = Vec::new();
    let turn = camera.rotation().degrees();
    // Seen from below (#2394) a text turns the other way and its mirror
    // flips, as its board geometry does.
    let from_below = camera.rotation().is_mirrored();
    for (text, placed, content) in drawn_texts(texts, camera, view) {
        let color = colour_of(&mut colours, paint, text.layer);
        let glyphs = canvas::Text {
            content: content.to_string(),
            position: Point::ORIGIN,
            color,
            size: iced::Pixels(placed.size_px),
            line_height: iced::widget::text::LineHeight::Relative(LINE_HEIGHT_EM),
            font: font_of(text.face),
            align_x: align_of(text.justify),
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        };
        let (rotation, mirrored) = if from_below {
            (-text.rotation_deg, !text.mirrored)
        } else {
            (text.rotation_deg, text.mirrored)
        };
        let angle = (rotation + turn).rem_euclid(360.0);
        frame.with_save(|inner| {
            inner.translate(Vector::new(placed.anchor.x, placed.anchor.y));
            if angle != 0.0 {
                inner.rotate(Radians(angle.to_radians()));
            }
            if mirrored || text.face.stretch != 1.0 {
                let flip = if mirrored { -1.0 } else { 1.0 };
                inner.scale_nonuniform(Vector::new(flip * text.face.stretch, 1.0));
            }
            inner.fill_text(glyphs);
        });
    }
}

/// A text's anchor on screen and its em in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ScreenText {
    pub(super) anchor: Point,
    pub(super) size_px: f32,
}

/// Where `text` lands on screen at `camera`: `None` when it is too small or
/// too large to draw, or cannot reach `view`. True size: board text is
/// geometry, so it is not held to a readable size when zoomed out.
pub(super) fn place(
    text: &FootprintTextInput,
    camera: &BoardCamera,
    view: Rectangle,
) -> Option<ScreenText> {
    let size_px = text_px(text.size_mm, camera.scale(), TextSizePolicy::UNCLAMPED);
    if text_raster(size_px, ATLAS_TEXT_LIMIT_PX) == TextRaster::Skip {
        return None;
    }
    let anchor = camera.world_to_screen(Point::new(text.position[0], text.position[1]));
    let placed = ScreenText { anchor, size_px };
    view.intersects(&extent(text, placed)).then_some(placed)
}

/// A screen box that holds `text` at `placed` whatever its angle.
fn extent(text: &FootprintTextInput, placed: ScreenText) -> Rectangle {
    // Generous: a monospace em is wider than its glyph advance.
    let reach = placed.size_px * (text.content.chars().count() as f32 + 1.0);
    Rectangle::new(
        Point::new(placed.anchor.x - reach, placed.anchor.y - reach),
        Size::new(2.0 * reach, 2.0 * reach),
    )
}

/// The texts painted into a layer covering `view`, each with its place and
/// the content drawn. A text past the glyph atlas limit is drawn as vector
/// outlines, so it spends the same per-frame oversize budget as sheet text
/// (#2728): texts in the viewport ahead of those in the pan margin, past the
/// count left out, past the length bound cut.
pub(super) fn drawn_texts<'t>(
    texts: &'t [FootprintTextInput],
    camera: &BoardCamera,
    view: Rectangle,
) -> Vec<(&'t FootprintTextInput, ScreenText, &'t str)> {
    use crate::oversize_text::{OversizeBudget, Reach, viewport_of};

    let placed: Vec<Option<ScreenText>> =
        texts.iter().map(|text| place(text, camera, view)).collect();
    let viewport = viewport_of(view);
    let oversize: Vec<Option<(&str, Reach)>> = texts
        .iter()
        .zip(&placed)
        .map(|(text, placed)| {
            let placed = (*placed)?;
            if text_raster(placed.size_px, ATLAS_TEXT_LIMIT_PX) != TextRaster::Oversize {
                return None;
            }
            let reach = if viewport.intersects(&extent(text, placed)) {
                Reach::Viewport
            } else {
                Reach::Margin
            };
            Some((text.content.as_str(), reach))
        })
        .collect();
    let admitted = OversizeBudget::default().admit_all(&oversize);
    texts
        .iter()
        .zip(placed)
        .zip(oversize.iter().zip(admitted))
        .filter_map(|((text, placed), (oversize, admitted))| {
            let content = match oversize {
                Some(_) => admitted?,
                None => text.content.as_str(),
            };
            Some((text, placed?, content))
        })
        .collect()
}

/// The canvas font of `face` (#2868): Iosevka or the interface face, bold
/// and italic as set.
pub(super) fn font_of(face: TextFace) -> iced::Font {
    let base = match face.font {
        BoardFont::Mono => crate::render_config::IOSEVKA,
        BoardFont::Sans => crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT),
    };
    iced::Font {
        weight: if face.bold {
            iced::font::Weight::Bold
        } else {
            base.weight
        },
        style: if face.italic {
            iced::font::Style::Italic
        } else {
            base.style
        },
        ..base
    }
}

/// The anchor end of a text's line: applied before the mirror, so a
/// mirrored text runs the other way from its anchor, as its strokes do.
pub(super) fn align_of(justify: HAlign) -> advanced_text::Alignment {
    match justify {
        HAlign::Left => advanced_text::Alignment::Left,
        HAlign::Center => advanced_text::Alignment::Center,
        HAlign::Right => advanced_text::Alignment::Right,
    }
}

fn colour_of(colours: &mut Vec<(PcbLayer, Color)>, paint: &BoardPaint, layer: PcbLayer) -> Color {
    if let Some(&(_, colour)) = colours.iter().find(|(l, _)| *l == layer) {
        return colour;
    }
    let colour = text_colour(paint, layer);
    colours.push((layer, colour));
    colour
}

/// A text's colour on `layer`, faint under Show only unrouted (#2821).
fn text_colour(paint: &BoardPaint, layer: PcbLayer) -> Color {
    let colour = painted_layer_colour(paint, layer);
    if paint.is_board_dimmed() {
        Color {
            a: colour.a * DIMMED_ALPHA,
            ..colour
        }
    } else {
        colour
    }
}

#[cfg(test)]
#[path = "board_text_tests.rs"]
mod tests;
