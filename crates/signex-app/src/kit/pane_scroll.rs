//! The vertical scroller of every pane: the thin Graphite scrollbar
//! (mockup `::-webkit-scrollbar`: a pill thumb in `line-strong`, `ink4` on
//! hover, no rail), embedded. iced floats its default bar over the right
//! edge, which hid controls and cut hints; a spacing makes the bar take its
//! own gutter, so the content is laid out in the width that is left.

use iced::widget::scrollable::Direction;
use iced::widget::{Scrollable, scrollable};
use iced::{Element, Length};
use signex_types::theme::ThemeTokens;

use super::metrics::PANE_SCROLL_GUTTER;
use crate::styles::{scrollbar_style, thin_scrollbar};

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

/// [`pane_scroll`] for content wider than the pane too (a table): both bars
/// take their own gutter, so neither floats over the last column or row.
pub fn pane_scroll_both<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    scrollable(content.into())
        .direction(Direction::Both {
            vertical: thin_scrollbar().spacing(PANE_SCROLL_GUTTER),
            horizontal: thin_scrollbar().spacing(PANE_SCROLL_GUTTER),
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
}
