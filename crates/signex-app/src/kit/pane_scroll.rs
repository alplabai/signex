//! The vertical scroller of every pane: the thin Graphite scrollbar
//! (mockup `::-webkit-scrollbar`: a pill thumb in `line-strong`, `ink4` on
//! hover, no rail) beside the content, never over it (#3473, #3480). The
//! content always keeps a [`PANE_SCROLL_ROOM`] gutter on its right and the
//! bar floats inside that gutter. iced's embedded bar reserves its room
//! only while the content overflows, so the content would shift, or run
//! under the bar, as it starts to scroll.

use iced::widget::scrollable::Direction;
use iced::widget::{Scrollable, container, scrollable};
use iced::{Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;

use crate::styles::{ChromeMetrics, Spacing, scrollbar_style, thin_scrollbar};

const SP: Spacing = Spacing::DEFAULT;
const METRICS: ChromeMetrics = ChromeMetrics::DEFAULT;

/// Gap between the content and the scrollbar.
const GAP: f32 = SP.xs;

/// Width a [`pane_scroll`] keeps beside its content for the scrollbar and
/// its gap. A fixed-width pane adds it to its content width.
pub const PANE_SCROLL_ROOM: f32 = METRICS.scroller + 2.0 * METRICS.scroller_gutter + GAP;

/// `content` in a full-size vertical scroller with the thin bar beside it.
pub fn pane_scroll<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    let content: Element<'a, M> = container(content.into())
        .padding(Padding {
            right: PANE_SCROLL_ROOM,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .boxed();
    scrollable(content)
        .direction(Direction::Vertical(thin_scrollbar()))
        .style(scrollbar_style(tokens))
        .width(Length::Fill)
        .height(Length::Fill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::metrics::PANE_SCROLL_GUTTER;
    use crate::layout_probe::{find, lay_out_texts};
    use iced::Size;
    use iced::widget::{Id, Space, column};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::text;

    const WINDOW: iced::Size = iced::Size::new(400.0, 300.0);

    fn body() -> Element<'static, ()> {
        column![
            text(UserText::new("row")).width(Length::Fill).boxed(),
            Space::new().height(900).boxed()
        ]
        .boxed()
    }

    fn row_width(view: Element<'static, ()>) -> f32 {
        find(&lay_out_texts(view, WINDOW), "row").bounds.width
    }

    /// With content taller than the window the bar shows, and the content is
    /// laid out clear of it: narrower than the window by the thumb and the
    /// gutter. A plain scrollable is the control case.
    #[test]
    fn content_stays_clear_of_the_scrollbar() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let plain = row_width(scrollable(body()).width(Length::Fill).into());
            assert!(plain > 390.0, "{id:?} control case: {plain}");
            let pane = row_width(pane_scroll(&t, body()).into());
            let bar = ChromeMetrics::DEFAULT.scroller + PANE_SCROLL_GUTTER;
            assert!(
                pane <= WINDOW.width - bar,
                "{id:?}: content under the bar, {pane}"
            );
        }
    }

    /// Width the content of a `pane_w` by `pane_h` pane gets when it is
    /// `content_h` tall.
    fn content_width(pane_w: f32, pane_h: f32, content_h: f32) -> f32 {
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let id = Id::new("kit.pane_scroll.content");
        let content = container(Space::new().height(content_h))
            .id(id.clone())
            .width(Length::Fill);
        let pane: Element<'_, ()> = pane_scroll(&tokens, content)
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
