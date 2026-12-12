//! A fixed strip (a table header) over a [`super::pane_scroll`] that ends
//! where the pane's rows end. The pane keeps the scrollbar's room only while
//! it overflows (#3844), which only layout knows, so the strip takes that
//! room at layout time too: it lines up with the rows whether they fit or
//! scroll.

use iced::Widget as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Id, Operation, Tree, operation};
use iced::advanced::{Shell, Widget, mouse, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Theme, Vector};

use super::metrics::PANE_SCROLL_ROOM;

/// `strip` above `pane`. Pad the strip with [`super::inset::pane_edges`];
/// while the first scrollable in `pane` overflows downward, the strip ends
/// [`PANE_SCROLL_ROOM`] earlier, as the rows do. Only that first scrollable
/// is checked: one after it or inside it never narrows the strip.
pub fn headed_pane<'a, M: 'a>(strip: Element<'a, M>, pane: Element<'a, M>) -> Element<'a, M> {
    HeadedPane {
        children: [strip, pane],
    }
    .boxed()
}

struct HeadedPane<'a, M> {
    children: [Element<'a, M>; 2],
}

impl<M> widget::Meta for HeadedPane<'_, M> {}

/// Whether the first scrollable met overflows its viewport; the ones met
/// after it are not checked.
struct Overflows(Option<bool>);

/// Whether a scrollable whose content is `content` tall in `bounds` shows
/// its vertical bar: iced's own test, which is private (`Scrollable::layout`,
/// `is_scrollbar_visible`), with no tolerance, so the strip narrows exactly
/// when iced's embedded gutter takes the room.
fn overflows(content: Size, bounds: Rectangle) -> bool {
    content.height > bounds.height
}

impl Operation for Overflows {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.0.is_none() {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        _translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        if self.0.is_none() {
            self.0 = Some(overflows(content, bounds));
        }
    }
}

impl<M> Widget<M, Theme, iced::Renderer> for HeadedPane<'_, M> {
    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.children);
    }

    fn size(&self) -> Size<Length> {
        Size {
            width: Length::Fill,
            height: self.children[1].size().height,
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) {
        let [strip, pane] = &mut self.children;
        let loose = limits.loose();
        strip.layout(&mut tree.children[0], renderer, &loose);
        let strip_h = tree.children[0].size.height;
        pane.layout(
            &mut tree.children[1],
            renderer,
            &limits.shrink(Size::new(0.0, strip_h)),
        );
        let pane_size = tree.children[1].size;
        let mut overflows = Overflows(None);
        pane.operate(
            &mut tree.children[1],
            Layout::new(pane_size),
            &Rectangle::with_size(pane_size),
            renderer,
            &mut overflows,
        );
        if overflows.0 == Some(true) {
            let narrower = loose.shrink(Size::new(PANE_SCROLL_ROOM, 0.0));
            strip.layout(&mut tree.children[0], renderer, &narrower);
        }
        tree.children[0].translation = Vector::ZERO;
        tree.children[1].translation = Vector::new(0.0, strip_h);
        tree.size = Size::new(
            pane_size.width.max(tree.children[0].size.width),
            strip_h + pane_size.height,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.traverse(&mut |operation| {
            for (child, (layout, state)) in self
                .children
                .iter_mut()
                .zip(layout.iter_mut(&mut tree.children))
            {
                child.operate(state, layout, viewport, renderer, operation);
            }
        });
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
        for (child, (layout, tree)) in self
            .children
            .iter_mut()
            .zip(layout.iter_mut(&mut tree.children))
        {
            child.update(tree, event, layout, cursor, renderer, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.children
            .iter()
            .zip(layout.iter(&tree.children))
            .map(|(child, (layout, tree))| {
                child.mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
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
        for (child, (layout, tree)) in self.children.iter().zip(layout.iter(&tree.children)) {
            child.draw(tree, renderer, theme, style, layout, cursor, viewport);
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
    ) -> Vec<overlay::Element<'b, M, Theme, iced::Renderer>> {
        overlay::from_children(
            &mut self.children,
            tree,
            layout,
            renderer,
            viewport,
            translation,
            window,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strip narrows exactly when iced shows the bar: content as tall
    /// as the viewport fits, a hundredth of a pixel more overflows.
    #[test]
    fn a_pane_overflows_only_past_its_viewport() {
        let bounds = Rectangle::new(iced::Point::new(0.0, 40.0), Size::new(200.0, 300.0));
        let tall = |height| Size::new(200.0, height);
        assert!(!overflows(tall(299.0), bounds));
        assert!(!overflows(tall(300.0), bounds));
        assert!(overflows(tall(300.01), bounds));
        assert!(overflows(tall(300.4), bounds), "no tolerance below a pixel");
    }
}
