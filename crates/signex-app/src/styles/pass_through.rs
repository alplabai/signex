//! A wrapper that hands a widget everything as it is, apart from what its
//! [`Hook`] changes: where it is drawn ([`super::pixel_snap`]) or the pointer
//! it asks for (`crate::chrome::text_pointer`). The layout, the events and
//! the tree are always the child's own.

use iced::advanced::layout::Limits;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Layout, Overlay, Shell, overlay, renderer};
use iced::mouse::{self, Cursor};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// What a [`pass_through`] wrapper changes about the widget it wraps.
pub(crate) trait Hook: Copy + 'static {
    /// Whether the hook's [`Hook::interaction`] also applies to the overlays
    /// the wrapped widget opens (dropdowns, menus) and theirs.
    const COVERS_OVERLAYS: bool = false;

    /// Draw the wrapped widget at `layout` through `draw`; as it is by default.
    fn draw(
        &self,
        _layout: Layout,
        renderer: &mut iced::Renderer,
        draw: impl FnOnce(&mut iced::Renderer),
    ) {
        draw(renderer);
    }

    /// The pointer shown when the wrapped widget asks for `asked`.
    fn interaction(&self, asked: mouse::Interaction) -> mouse::Interaction {
        asked
    }
}

/// `content`, changed only by `hook`.
pub(crate) fn pass_through<'a, Message: 'a, H: Hook>(
    content: Element<'a, Message>,
    hook: H,
) -> Element<'a, Message> {
    PassThrough { content, hook }._boxed()
}

struct PassThrough<'a, Message, H> {
    content: Element<'a, Message>,
    hook: H,
}

impl<Message, H> widget::Meta for PassThrough<'_, Message, H> {}

impl<Message, H: Hook> Widget<Message, iced::Theme, iced::Renderer>
    for PassThrough<'_, Message, H>
{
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
        self.hook.interaction(
            self.content
                .mouse_interaction(tree, layout, cursor, viewport, renderer),
        )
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
        self.hook.draw(layout, renderer, |renderer| {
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
        let overlays = self
            .content
            .overlay(tree, layout, renderer, viewport, translation, window);
        if H::COVERS_OVERLAYS {
            hooked(overlays, self.hook)
        } else {
            overlays
        }
    }
}

/// `overlays`, each with `hook` applied to the pointer it asks for.
fn hooked<'b, Message: 'b, H: Hook>(
    overlays: Vec<overlay::Element<'b, Message, iced::Theme, iced::Renderer>>,
    hook: H,
) -> Vec<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
    overlays
        .into_iter()
        .map(|content| overlay::Element::new(Box::new(HookedOverlay { content, hook })))
        .collect()
}

struct HookedOverlay<'b, Message, H> {
    content: overlay::Element<'b, Message, iced::Theme, iced::Renderer>,
    hook: H,
}

impl<Message, H: Hook> Overlay<Message, iced::Theme, iced::Renderer>
    for HookedOverlay<'_, Message, H>
{
    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        cursor: Cursor,
    ) {
        self.content
            .as_overlay()
            .draw(renderer, theme, style, cursor);
    }

    fn operate(&mut self, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        self.content.as_overlay_mut().operate(renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        cursor: Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, Message>,
    ) {
        self.content
            .as_overlay_mut()
            .update(event, cursor, renderer, shell);
    }

    fn mouse_interaction(&self, cursor: Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        self.hook.interaction(
            self.content
                .as_overlay()
                .mouse_interaction(cursor, renderer),
        )
    }

    fn overlay<'c>(
        &'c mut self,
        renderer: &iced::Renderer,
    ) -> Vec<overlay::Element<'c, Message, iced::Theme, iced::Renderer>> {
        let hook = self.hook;
        hooked(self.content.as_overlay_mut().overlay(renderer), hook)
    }

    fn index(&self) -> f32 {
        self.content.as_overlay().index()
    }
}
