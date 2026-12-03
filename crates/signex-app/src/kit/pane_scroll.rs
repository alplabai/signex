//! A scrolling pane whose scrollbar sits beside its content, never over it
//! (#3473, #3480).

use iced::Theme;
use iced::widget::Widget;
use iced::widget::scrollable::{self, Scrollable};
use signex_types::theme::ThemeTokens;

use crate::styles::{ChromeMetrics, Spacing, scrollbar_style};

const SP: Spacing = Spacing::DEFAULT;
const METRICS: ChromeMetrics = ChromeMetrics::DEFAULT;

/// Gap between the content and the scrollbar.
const GAP: f32 = SP.xs;

/// Width a [`pane_scroll`] keeps beside its content for the scrollbar and
/// its gap. A fixed-width pane adds it to its content width.
pub(crate) const PANE_SCROLL_ROOM: f32 = METRICS.scroller + 2.0 * METRICS.scroller_gutter + GAP;

/// `content` in a vertical scroller with the thin Graphite scrollbar beside
/// it. The content always keeps a [`PANE_SCROLL_ROOM`] gutter on its right
/// and the bar draws inside that gutter. An embedded bar reserves its room
/// only while the content overflows, so the content would shift, or run
/// under the bar, as it starts to scroll.
pub(crate) fn pane_scroll<'a, M: 'a>(
    content: impl Widget<M, Theme, iced::Renderer> + 'a,
    tokens: &ThemeTokens,
) -> Scrollable<'a, M> {
    let gutter = iced::Padding {
        right: PANE_SCROLL_ROOM,
        ..iced::Padding::ZERO
    };
    let content = iced::widget::container(content.boxed())
        .padding(gutter)
        .width(iced::Length::Fill)
        .boxed();
    let bar = signex_widgets::theme_ext::thin_scrollbar(&METRICS);
    iced::widget::scrollable(content)
        .direction(scrollable::Direction::Vertical(bar))
        .style(scrollbar_style(tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::{Id, Space, container};
    use iced::{Element, Length, Size};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// Width the content of a `pane_w` by `pane_h` pane gets when it is
    /// `content_h` tall.
    fn content_width(pane_w: f32, pane_h: f32, content_h: f32) -> f32 {
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let id = Id::new("kit.pane_scroll.content");
        let content = container(Space::new().height(content_h))
            .id(id.clone())
            .width(Length::Fill);
        let pane: Element<'_, ()> = pane_scroll(content, &tokens)
            .width(pane_w)
            .height(pane_h)
            .boxed();
        crate::layout_probe::lay_out_containers(pane, Size::new(pane_w, pane_h))
            .into_iter()
            .find(|(found, _)| *found == id)
            .map(|(_, bounds)| bounds.width)
            .expect("the content")
    }

    /// #3473: on a pane short enough to scroll, the content ends
    /// [`PANE_SCROLL_ROOM`] before the pane's right edge, clear of the
    /// scrollbar.
    #[test]
    fn a_short_pane_keeps_its_content_clear_of_the_scrollbar() {
        let w = content_width(300.0, 120.0, 600.0);
        assert!((w - (300.0 - PANE_SCROLL_ROOM)).abs() < 0.5, "{w}");
    }

    /// Content that fits keeps the same gutter, so it neither runs under
    /// the bar nor shifts once the pane starts to scroll.
    #[test]
    fn fitting_content_keeps_the_same_gutter() {
        let fits = content_width(300.0, 600.0, 120.0);
        let scrolls = content_width(300.0, 120.0, 600.0);
        assert!((fits - (300.0 - PANE_SCROLL_ROOM)).abs() < 0.5, "{fits}");
        assert!((fits - scrolls).abs() < 0.5, "{fits} vs {scrolls}");
    }

    /// The room is the thin scrollbar's full width plus the gap.
    #[test]
    fn the_room_is_the_scrollbar_and_its_gap() {
        let room = METRICS.scrollbar_width() + SP.xs;
        assert!((PANE_SCROLL_ROOM - room).abs() < 1e-3, "{PANE_SCROLL_ROOM}");
    }
}
