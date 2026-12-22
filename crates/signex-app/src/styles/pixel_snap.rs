//! Draw a widget on whole pixels.
//!
//! Layout runs in fractions (a 4.36 px gap, a 15.125 px line), so a 1 px rule
//! lands between two pixel rows and is drawn as two blurred ones. This wraps a
//! widget and draws it shifted by the rounding of its own top-left corner, so
//! a quad that starts on the corner's pixel edge stays on pixel edges. The
//! layout, the events and the cursor are the child's own: the shift is under
//! half a pixel and only the drawing sees it.

use iced::advanced::{Layout, Renderer as _};
use iced::{Element, Vector};

use super::pass_through::{Hook, pass_through};

/// `content`, drawn with its top-left corner on a whole pixel.
pub(crate) fn pixel_snap<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    pass_through(content, PixelSnap)
}

/// How far to move something at (`x`, `y`) so that it starts on a whole pixel.
fn shift_to_whole_pixel(at: iced::Point) -> Vector {
    Vector::new(at.x.round() - at.x, at.y.round() - at.y)
}

#[derive(Debug, Clone, Copy)]
struct PixelSnap;

impl Hook for PixelSnap {
    fn draw(
        &self,
        layout: Layout,
        renderer: &mut iced::Renderer,
        draw: impl FnOnce(&mut iced::Renderer),
    ) {
        let shift = shift_to_whole_pixel(layout.bounds().position());
        renderer.with_translation(shift, draw);
    }
}
