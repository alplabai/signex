//! The vertical scroller of every pane: the thin Graphite scrollbar
//! (mockup `::-webkit-scrollbar`: a pill thumb in `line-strong`, `ink4` on
//! hover, no rail), embedded. iced floats its default bar over the right
//! edge, which hid controls and cut hints; a spacing makes the bar take its
//! own gutter, so the content is laid out in the width that is left.

use iced::widget::scrollable::Direction;
use iced::widget::{Scrollable, container, scrollable};
use iced::{Element, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;

use super::metrics::PANE_SCROLL_GUTTER;
use crate::styles::{ChromeMetrics, scrollbar_style, thin_scrollbar};

/// `content` in a full-size vertical scroller with the embedded thin bar.
pub fn pane_scroll<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    scrollable(content.into())
        .direction(Direction::Vertical(
            thin_scrollbar().spacing(PANE_SCROLL_GUTTER),
        ))
        .style(scrollbar_style(tokens))
        .width(Length::Fill)
        .height(Length::Fill)
}

/// `content` in a full-width sideways scroller, as tall as its content, with
/// the embedded thin bar: the bar takes its own gutter under the last row
/// instead of floating over it.
pub fn pane_scroll_x<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    scrollable(content.into())
        .direction(Direction::Horizontal(
            thin_scrollbar().spacing(PANE_SCROLL_GUTTER),
        ))
        .style(scrollbar_style(tokens))
        .width(Length::Fill)
}

/// What a floating bar covers: the thumb and the gutter.
pub fn bar_clearance() -> f32 {
    ChromeMetrics::DEFAULT.scroller + PANE_SCROLL_GUTTER
}

/// [`pane_scroll`] for content wider than the pane too (a table). iced
/// reserves a bar gutter only for a one-way scroller, so here the bars
/// float and the content ends in [`bar_clearance`] of empty space on the
/// right and at the bottom: scrolled to the end, the last column and the
/// last row sit clear of the bars. A header scrolling with it adds the
/// same clearance to its width, so both reach the same offset.
pub fn pane_scroll_both<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    let clear = bar_clearance();
    let content: Element<'a, M> = container(content.into())
        .padding(Padding {
            right: clear,
            bottom: clear,
            ..Padding::ZERO
        })
        .boxed();
    scrollable(content)
        .direction(Direction::Both {
            vertical: thin_scrollbar(),
            horizontal: thin_scrollbar(),
        })
        .style(scrollbar_style(tokens))
        .width(Length::Fill)
        .height(Length::Fill)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use crate::styles::ChromeMetrics;
    use iced::Widget as _;
    use iced::widget::{Space, column};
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

    /// A wide, tall block in the two-way scroller: scrolled to its far end,
    /// its right edge ends at the viewport edge less the bar clearance. A
    /// plain scrollable is the control case (no clearance).
    #[test]
    fn the_two_way_scroller_ends_clear_of_the_bars() {
        const WIDE: f32 = 1000.0;
        let block = || -> Element<'static, ()> { Space::new().width(WIDE).height(900).boxed() };
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let scroll_of = |view: Element<'static, ()>| {
                crate::layout_probe::lay_out_scrollables(view, WINDOW)
                    .into_iter()
                    .next()
                    .expect("a scrollable")
            };
            let plain = scroll_of(
                scrollable(block())
                    .direction(Direction::Both {
                        vertical: thin_scrollbar(),
                        horizontal: thin_scrollbar(),
                    })
                    .boxed(),
            );
            let pane = scroll_of(pane_scroll_both(&t, block()).boxed());
            // Right edge of the block at the end of the scroll, in viewport
            // coordinates: its width less how far the content scrolls.
            let end = |s: &crate::layout_probe::LaidOutScroll, block_w: f32| {
                s.bounds.width - (s.content.width - block_w)
            };
            assert!(
                (end(&plain, WIDE) - WINDOW.width).abs() < 0.5,
                "{id:?} {plain:?}"
            );
            let limit = pane.bounds.width - bar_clearance() + 0.5;
            assert!(end(&pane, WIDE) <= limit, "{id:?} {pane:?}");
        }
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
            let plain = row_width(scrollable(body()).width(Length::Fill).boxed());
            assert!(plain > 390.0, "{id:?} control case: {plain}");
            let pane = row_width(pane_scroll(&t, body()).boxed());
            let bar = ChromeMetrics::DEFAULT.scroller + PANE_SCROLL_GUTTER;
            assert!(
                pane <= WINDOW.width - bar,
                "{id:?}: content under the bar, {pane}"
            );
        }
    }
}
