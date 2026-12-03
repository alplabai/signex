//! Draw a widget on whole pixels.
//!
//! Layout runs in fractions (a 4.36 px gap, a 15.125 px line), so a 1 px rule
//! lands between two pixel rows and is drawn as two blurred ones. This wraps a
//! widget and draws it shifted by the rounding of its own top-left corner, so
//! a quad that starts on the corner's pixel edge stays on pixel edges. The
//! layout, the events and the cursor are the child's own: the shift is under
//! half a pixel and only the drawing sees it.

use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Layout, Renderer as _, Shell, overlay, renderer};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// `content`, drawn with its top-left corner on a whole pixel.
pub(crate) fn pixel_snap<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    PixelSnap { content }._boxed()
}

/// How far to move something at (`x`, `y`) so that it starts on a whole pixel.
fn shift_to_whole_pixel(at: iced::Point) -> Vector {
    Vector::new(at.x.round() - at.x, at.y.round() - at.y)
}

struct PixelSnap<'a, Message> {
    content: Element<'a, Message>,
}

impl<Message> widget::Meta for PixelSnap<'_, Message> {}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for PixelSnap<'_, Message> {
    fn tag(&self) -> widget::tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> widget::tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) {
        self.content.layout(tree, renderer, limits);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content
            .operate(tree, layout, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: Cursor,
        viewport: &Rectangle,
    ) {
        let shift = shift_to_whole_pixel(layout.bounds().position());
        renderer.with_translation(shift, |renderer| {
            self.content
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}
