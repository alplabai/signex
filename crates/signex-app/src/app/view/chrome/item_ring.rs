//! The round title bar item's look: its hover and open fill as a circle of
//! its side, and while its popover is open a ring in the theme's selected
//! colour just outside that circle. The ring takes no layout room: it is
//! drawn over the gap around the item, so the item stays its side wide and
//! its neighbours stay where they are.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::widget::{self, Operation, Tree};
use iced::advanced::{Shell, Widget, mouse, overlay, renderer};
use iced::{Background, Border, Color, Element, Event, Length, Rectangle, Size, Theme, Vector};

/// Width of the open ring, outside the item's circle.
pub(super) const RING_W: f32 = 2.0;

/// Corner radius that makes an item of `side` a circle.
pub(super) fn circle_radius(side: f32) -> f32 {
    side / 2.0
}

/// Bounds of the ring around an item laid out at `bounds`: `RING_W` out
/// on every side.
pub(super) fn ring_bounds(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x - RING_W,
        y: bounds.y - RING_W,
        width: bounds.width + 2.0 * RING_W,
        height: bounds.height + 2.0 * RING_W,
    }
}

/// `content` with a ring in `ring`'s colour just outside its bounds while
/// it is `Some`, none while `None`. Wraps either way, so the widget tree
/// is the same open or closed and the content keeps its state. Lays out
/// as `content`.
pub(super) fn ringed<'a, M: 'a>(content: Element<'a, M>, ring: Option<Color>) -> Element<'a, M> {
    Ringed {
        content,
        color: ring,
    }
    ._boxed()
}

struct Ringed<'a, M> {
    content: Element<'a, M>,
    color: Option<Color>,
}

impl<M> widget::Meta for Ringed<'_, M> {}

impl<M> Widget<M, Theme, iced::Renderer> for Ringed<'_, M> {
    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.size = tree.children[0].size;
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .operate(&mut tree.children[0], layout, viewport, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let Some(color) = self.color else {
            return;
        };
        let ring = ring_bounds(layout.bounds());
        renderer.fill_quad(
            renderer::Quad {
                bounds: ring,
                border: Border {
                    color,
                    width: RING_W,
                    radius: circle_radius(ring.width.min(ring.height)).into(),
                    ..Border::default()
                },
                ..renderer::Quad::default()
            },
            Background::Color(Color::TRANSPARENT),
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
            window,
        )
    }
}
