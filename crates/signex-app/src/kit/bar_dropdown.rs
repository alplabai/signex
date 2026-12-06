//! An Active Bar dropdown card placed under its trigger by its laid-out
//! width (#3328). A card sized by its content (labels, translations, font
//! size) has no width until layout, so the placement runs in `layout`: the
//! card is laid out first, then [`BarSpan::panel_x`] moves it left as far as
//! keeps it on the canvas. No width estimate is involved.

use iced::advanced::layout::{Layout, Limits};
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Shell, overlay, renderer};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

use crate::active_bar::BarSpan;

/// `card` under the trigger at window x `trigger_x`, its top at `top`, kept
/// on `span` by its laid-out width.
pub(crate) struct BarDropdown<'a, Message> {
    card: Element<'a, Message>,
    span: BarSpan,
    trigger_x: f32,
    top: f32,
}

/// [`BarDropdown`] of `card` under the trigger at `trigger_x` on `span`.
pub(crate) fn bar_dropdown<'a, Message: 'a>(
    card: Element<'a, Message>,
    span: BarSpan,
    trigger_x: f32,
    top: f32,
) -> BarDropdown<'a, Message> {
    BarDropdown {
        card,
        span,
        trigger_x,
        top,
    }
}

impl<Message> widget::Meta for BarDropdown<'_, Message> {}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for BarDropdown<'_, Message> {
    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.card));
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &Limits) {
        // The card gets the full limits, as `Translate` gives them, so a
        // card near the right edge is not squeezed before it is moved.
        let card = &mut tree.children[0];
        self.card.layout(card, renderer, limits);
        let x = self.span.panel_x(self.trigger_x, card.size.width);
        card.translation = Vector::new(x, self.top);
        let card_size = card.size;
        tree.size = limits.resolve(Length::Fill, Length::Fill, card_size);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some((card_layout, card_tree)) = layout.iter_mut(&mut tree.children).next() {
            self.card
                .operate(card_tree, card_layout, viewport, renderer, operation);
        }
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
        if let Some((card_layout, card_tree)) = layout.iter_mut(&mut tree.children).next() {
            self.card.update(
                card_tree,
                event,
                card_layout,
                cursor,
                renderer,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let Some((card_layout, card_tree)) = layout.iter(&tree.children).next() else {
            return mouse::Interaction::default();
        };
        self.card
            .mouse_interaction(card_tree, card_layout, cursor, viewport, renderer)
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
        // The outer viewport passes straight through, as `Translate` does.
        if let Some((card_layout, card_tree)) = layout.iter(&tree.children).next() {
            self.card.draw(
                card_tree,
                renderer,
                theme,
                style,
                card_layout,
                cursor,
                viewport,
            );
        }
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
        let Some((card_layout, card_tree)) = layout.iter_mut(&mut tree.children).next() else {
            return Vec::new();
        };
        self.card.overlay(
            card_tree,
            card_layout,
            renderer,
            viewport,
            translation,
            window,
        )
    }
}

impl<'a, Message: 'a> From<BarDropdown<'a, Message>> for Element<'a, Message> {
    fn from(dropdown: BarDropdown<'a, Message>) -> Self {
        iced::advanced::Widget::_boxed(dropdown)
    }
}

#[cfg(test)]
#[path = "bar_dropdown_tests.rs"]
mod tests;
