//! The pictures of placed images (#1116, mockup row 204). An image behind
//! the circuit draws above the paper and under the content, one above the
//! circuit over the content. The picture comes from the app's image cache,
//! read in a `Task`; a missing file draws a hatched placeholder with its
//! path in the warning ink. Drawn every frame: the renderer keeps the
//! decoded picture by its handle, so a pan or zoom costs no decode. The
//! pictures of placed library parts (#4367) draw above the circuit, turned
//! and flipped with the part (docs/SCHEMATIC_IMAGES.md, "Images in library
//! symbols").

use super::super::*;
use crate::app::images::{ImageEntry, ImageKey};
use signex_types::schematic::{
    DrawingPlacement, NOT_FITTED_PAPER_SHARE, NotFittedStyle, PlacedSymbolImage, SchDrawing,
    SchImage, not_fitted_cross,
};

/// The pictures one placed part draws, in its not-fitted look.
struct PartPictures<'a> {
    pictures: Vec<PlacedSymbolImage<'a>>,
    /// The share of each picture's own alpha it draws at.
    opacity: f32,
    /// The not-fitted cross drawn over the pictures, when its style crosses.
    cross: Option<
        [(
            signex_types::schematic::Point,
            signex_types::schematic::Point,
        ); 2],
    >,
}

/// Spacing of the placeholder's hatch lines, in screen pixels.
const HATCH_SPACING_PX: f32 = 8.0;
/// Width of the placeholder's dashed outline, in screen pixels.
const PLACEHOLDER_OUTLINE_PX: f32 = 1.5;
/// Dash and gap of the placeholder's outline, in screen pixels.
const PLACEHOLDER_DASH_PX: [f32; 2] = [6.0, 4.0];
/// Size of the placeholder's path text, in screen pixels.
const PLACEHOLDER_TEXT_PX: f32 = 11.0;
/// Alphas of the placeholder's wash and hatch over the warning ink.
const PLACEHOLDER_WASH_ALPHA: f32 = 0.08;
const PLACEHOLDER_HATCH_ALPHA: f32 = 0.35;

impl SchematicCanvas<'_> {
    /// The pictures of `sheet`'s images placed at `placement`; `None` when
    /// it has none.
    pub(in crate::canvas) fn draw_images(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        sheet: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        placement: DrawingPlacement,
    ) -> Option<canvas::Geometry> {
        let sheet = sheet?;
        let mut images = sheet
            .drawings
            .iter()
            .filter_map(|d| match d {
                SchDrawing::Image(image) if sheet.drawing_placement(image.uuid) == placement => {
                    Some(image)
                }
                _ => None,
            })
            .peekable();
        // The pictures of the placed parts draw above the circuit (#4367).
        let parts = match placement {
            DrawingPlacement::Above => self.part_pictures(sheet),
            DrawingPlacement::Behind => Vec::new(),
        };
        if images.peek().is_none() && parts.is_empty() {
            return None;
        }
        let cam = self.camera();
        let view = Rectangle::with_size(bounds.size());
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        for image in images {
            let (lo, hi) = image.bounds();
            let a = cam.world_to_screen(iced::Point::new(lo.x as f32, lo.y as f32), bounds);
            let b = cam.world_to_screen(iced::Point::new(hi.x as f32, hi.y as f32), bounds);
            let rect = Rectangle::new(
                iced::Point::new(a.x.min(b.x), a.y.min(b.y)),
                iced::Size::new((b.x - a.x).abs(), (b.y - a.y).abs()),
            );
            if !rect.intersects(&view) {
                continue;
            }
            let entry = self
                .prefs
                .image_cache
                .and_then(|cache| cache.entry(&ImageKey::of(image)));
            match entry {
                Some(ImageEntry::Raster(handle)) => frame.draw_image(
                    rect,
                    canvas::Image::new(handle.clone()).opacity(image.alpha()),
                ),
                Some(ImageEntry::Vector(handle)) => frame.draw_svg(
                    rect,
                    iced::advanced::svg::Svg::new(handle.clone()).opacity(image.alpha()),
                ),
                Some(ImageEntry::Missing) => self.draw_image_placeholder(&mut frame, rect, image),
                Some(ImageEntry::Loading) | None => {}
            }
        }
        for part in &parts {
            for placed in &part.pictures {
                self.draw_symbol_picture(&mut frame, bounds, view, placed, part.opacity);
            }
            if let Some(cross) = part.cross {
                self.draw_cross_over_picture(&mut frame, bounds, cross);
            }
        }
        Some(frame.into_geometry())
    }

    /// The pictures of `sheet`'s placed parts, part by part, in the look of
    /// the not-fitted style (#4373) as the export prints them: none for a
    /// style that draws no body, dimmed by the paper share for a greyed one,
    /// and the cross drawn again over them for a crossing one.
    fn part_pictures<'a>(
        &self,
        sheet: &'a crate::schematic_runtime::SchematicRenderSnapshot,
    ) -> Vec<PartPictures<'a>> {
        // Asked every frame: a sheet whose bodies hold no picture answers
        // without looking at its parts.
        if !sheet.lib_symbols.values().any(|lib| lib.has_images()) {
            return Vec::new();
        }
        let mut parts = Vec::new();
        for sym in &sheet.symbols {
            let look =
                (self.slot.not_fitted.contains(&sym.uuid)).then_some(self.slot.not_fitted_style);
            if look.is_some_and(|look| !look.draws_body()) {
                continue;
            }
            let pictures = sheet.part_images(sym);
            if pictures.is_empty() {
                continue;
            }
            let opacity = if look.is_some_and(NotFittedStyle::greys) {
                1.0 - NOT_FITTED_PAPER_SHARE
            } else {
                1.0
            };
            let cross = look
                .filter(|look| look.crosses())
                .and_then(|_| sheet.body_of(sym))
                .and_then(|lib| not_fitted_cross(lib, sym));
            parts.push(PartPictures {
                pictures,
                opacity,
                cross,
            });
        }
        parts
    }

    /// The not-fitted cross of a part drawn again over its picture, in the
    /// error ink, at the width the scene draws it
    /// (`schematic_runtime::not_fitted_cross_width_mm`) under the scene's
    /// stroke law and floor (`signex_types::schematic::stroke_px`).
    fn draw_cross_over_picture(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        cross: [(
            signex_types::schematic::Point,
            signex_types::schematic::Point,
        ); 2],
    ) {
        let cam = self.camera();
        let width_mm =
            crate::schematic_runtime::not_fitted_cross_width_mm(&self.prefs.schematic_defaults);
        let width_px = signex_types::schematic::stroke_px(
            width_mm,
            cam.scale,
            self.prefs.device_px_per_logical_px,
        );
        let stroke = canvas::Stroke::default()
            .with_color(crate::render_config::to_iced(
                &self.prefs.canvas_colors.erc_error,
            ))
            .with_width(width_px);
        let screen = |p: signex_types::schematic::Point| {
            cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds)
        };
        for (a, b) in cross {
            frame.stroke(&canvas::Path::line(screen(a), screen(b)), stroke);
        }
    }

    /// One picture of a placed part, turned with the part and, for a part
    /// placed mirrored, from the flipped picture the cache holds for it, at
    /// `opacity` of its own alpha. A missing file draws the placeholder over
    /// the picture's screen box.
    fn draw_symbol_picture(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        view: Rectangle,
        placed: &PlacedSymbolImage<'_>,
        opacity: f32,
    ) {
        let cam = self.camera();
        let [tl, tr, br, bl] = placed
            .corners()
            .map(|p| cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds));
        let (x0, x1) = (
            tl.x.min(tr.x).min(br.x).min(bl.x),
            tl.x.max(tr.x).max(br.x).max(bl.x),
        );
        let (y0, y1) = (
            tl.y.min(tr.y).min(br.y).min(bl.y),
            tl.y.max(tr.y).max(br.y).max(bl.y),
        );
        let screen_box =
            Rectangle::new(iced::Point::new(x0, y0), iced::Size::new(x1 - x0, y1 - y0));
        if !screen_box.intersects(&view) {
            return;
        }
        let image = placed.image;
        let (rect, rotation) = Rectangle::with_vertices(tl, tr, bl);
        let entry = self
            .prefs
            .image_cache
            .and_then(|cache| cache.entry(&ImageKey::shown(image, placed.mirrored)));
        let alpha = image.alpha() * opacity;
        match entry {
            Some(ImageEntry::Raster(handle)) => frame.draw_image(
                rect,
                canvas::Image::new(handle.clone())
                    .rotation(rotation)
                    .opacity(alpha),
            ),
            Some(ImageEntry::Vector(handle)) => frame.draw_svg(
                rect,
                iced::advanced::svg::Svg::new(handle.clone())
                    .rotation(rotation)
                    .opacity(alpha),
            ),
            Some(ImageEntry::Missing) => self.draw_image_placeholder(frame, screen_box, image),
            Some(ImageEntry::Loading) | None => {}
        }
    }

    /// [`draw_image_placeholder`] in this canvas's warning ink.
    fn draw_image_placeholder(&self, frame: &mut canvas::Frame, rect: Rectangle, image: &SchImage) {
        draw_image_placeholder(frame, rect, &image.file, self.prefs.graphite.warn);
    }
}

/// A missing image: its screen box `rect` washed and hatched in `ink`, a
/// dashed outline, and its path `file` when the box has room for it. The
/// Symbol Editor draws a missing symbol picture with it too (#4367).
pub(crate) fn draw_image_placeholder(
    frame: &mut canvas::Frame,
    rect: Rectangle,
    file: &str,
    ink: Color,
) {
    frame.fill_rectangle(
        rect.position(),
        rect.size(),
        Color {
            a: PLACEHOLDER_WASH_ALPHA,
            ..ink
        },
    );
    let (w, h) = (rect.width, rect.height);
    let hatch = canvas::Path::new(|path| {
        // Lines along x + y = t, from the top or right edge to the left
        // or bottom edge.
        let mut t = HATCH_SPACING_PX;
        while t < w + h {
            let start = if t <= w {
                iced::Point::new(rect.x + t, rect.y)
            } else {
                iced::Point::new(rect.x + w, rect.y + (t - w))
            };
            let end = if t <= h {
                iced::Point::new(rect.x, rect.y + t)
            } else {
                iced::Point::new(rect.x + (t - h), rect.y + h)
            };
            path.move_to(start);
            path.line_to(end);
            t += HATCH_SPACING_PX;
        }
    });
    frame.stroke(
        &hatch,
        canvas::Stroke::default().with_color(Color {
            a: PLACEHOLDER_HATCH_ALPHA,
            ..ink
        }),
    );
    let mut outline = canvas::Stroke::default()
        .with_color(ink)
        .with_width(PLACEHOLDER_OUTLINE_PX);
    outline.line_dash = canvas::LineDash {
        segments: &PLACEHOLDER_DASH_PX,
        offset: 0,
    };
    frame.stroke(
        &canvas::Path::rectangle(rect.position(), rect.size()),
        outline,
    );
    if h > PLACEHOLDER_TEXT_PX * 2.0 {
        frame.fill_text(canvas::Text {
            content: file.to_string(),
            position: rect.center(),
            max_width: w,
            color: ink,
            size: iced::Pixels(PLACEHOLDER_TEXT_PX),
            font: crate::render_config::IOSEVKA,
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    }
}
