//! The pictures of the symbol's image graphics (#4367), over the symbol
//! body. In the Symbol Editor a picture is upright in its box; it turns and
//! flips only with a placed part. The picture comes from the app's image
//! cache, read from the library's `assets/images/`; a missing one draws the
//! sheet image's placeholder. See docs/SCHEMATIC_IMAGES.md, "Images in
//! library symbols".

use super::super::*;
use crate::app::images::{ImageEntry, ImageKey};
use iced::widget::canvas;

impl SymbolCanvas<'_> {
    pub(in crate::library::editor::symbol::canvas) fn draw_pictures(
        &self,
        frame: &mut canvas::Frame,
    ) {
        let Some(pictures) = self.pictures else {
            return;
        };
        let (cache, warn) = (pictures.cache, pictures.warn);
        let cam = self.camera;
        let (scale, ox, oy) = (cam.scale, cam.offset.x, cam.offset.y);
        // Library space is y up: the box's top edge is at its larger y.
        let w2s =
            |x: f64, y: f64| iced::Point::new(ox + (x as f32) * scale, oy - (y as f32) * scale);
        for g in &self.symbol.graphics {
            let SymbolGraphicKind::Image(image) = &g.kind else {
                continue;
            };
            if !state::graphic_on_part(g, self.view) {
                continue;
            }
            let (lo, hi) = image.bounds();
            let top_left = w2s(lo.x, hi.y);
            let bottom_right = w2s(hi.x, lo.y);
            let rect = Rectangle::new(
                top_left,
                iced::Size::new(bottom_right.x - top_left.x, bottom_right.y - top_left.y),
            );
            match cache.entry(&ImageKey::in_library(image, pictures.library)) {
                Some(ImageEntry::Raster(handle)) => frame.draw_image(
                    rect,
                    canvas::Image::new(handle.clone()).opacity(image.alpha()),
                ),
                Some(ImageEntry::Vector(handle)) => frame.draw_svg(
                    rect,
                    iced::advanced::svg::Svg::new(handle.clone()).opacity(image.alpha()),
                ),
                Some(ImageEntry::Missing) => {
                    crate::canvas::draw_image_placeholder(frame, rect, &image.file, warn);
                }
                Some(ImageEntry::Loading) | None => {}
            }
        }
    }
}
