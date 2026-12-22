//! The vertical scroller of every pane: the thin Graphite scrollbar
//! (mockup `::-webkit-scrollbar`: a pill thumb in `line-strong`, `ink4` on
//! hover, no rail) beside the content, never over it (#3473, #3480). Every
//! pane body starts the panel's side inset in from the left and ends the
//! same inset in from the right; while it overflows, the bar takes its room
//! ([`PANE_SCROLL_ROOM`]) beside that inset as an embedded gutter, so a body
//! that fits has equal side insets (Caner, 2026-12-11, #3844).

use iced::widget::scrollable::Direction;
use iced::widget::{Scrollable, container, scrollable};
use iced::{Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

pub use super::metrics::PANE_SCROLL_ROOM;
use super::metrics::{PANE_SCROLL_GUTTER, PANEL_SIDE_INSET};
use crate::styles::{scrollbar_style, thin_scrollbar, thin_vertical};

/// `content` in a full-size vertical scroller with the thin bar, padded by
/// the side inset on both sides; while it overflows the bar takes
/// [`PANE_SCROLL_ROOM`] at the right.
pub fn pane_scroll<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    pane_scroll_styled(content, scrollbar_style(tokens))
}

/// [`pane_scroll`] with the bar styled from the iced theme, for a body that
/// has no tokens at hand.
pub fn pane_scroll_styled<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    style: impl Fn(&Theme, scrollable::Status) -> scrollable::Style + 'a,
) -> Scrollable<'a, M> {
    let content: Element<'a, M> = container(content.into())
        .width(Length::Fill)
        .padding(Padding {
            left: PANEL_SIDE_INSET,
            right: PANEL_SIDE_INSET,
            ..Padding::ZERO
        })
        .boxed();
    // iced's embedded gutter is the bar, its margins and the spacing.
    let gap = PANE_SCROLL_ROOM - crate::styles::ChromeMetrics::DEFAULT.scrollbar_width();
    scrollable(content)
        .direction(Direction::Vertical(thin_scrollbar().spacing(gap)))
        .style(style)
        .width(Length::Fill)
        .height(Length::Fill)
}

/// `content` in a full-size vertical scroller that keeps [`PANE_SCROLL_ROOM`]
/// at its right whether or not the bar shows (LP3 #3518), with no side
/// inset: for a popup whose card keeps its own padding and whose content
/// must not move when it starts to scroll. The bar floats inside the room.
pub fn pane_scroll_room<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
) -> Scrollable<'a, M> {
    let content: Element<'a, M> = container(content.into())
        .width(Length::Fill)
        .padding(Padding {
            right: PANE_SCROLL_ROOM,
            ..Padding::ZERO
        })
        .boxed();
    scrollable(content)
        .direction(Direction::Vertical(thin_scrollbar()))
        .style(scrollbar_style(tokens))
        .width(Length::Fill)
        .height(Length::Fill)
}

/// `content` in a full-size vertical scroller whose bar takes its own gutter
/// beside the content while it shows. For a dialog body, a popup or a
/// flyout, which keep their own padding; a dock panel body uses
/// [`pane_scroll`].
pub fn pane_scroll_embedded<'a, M: 'a>(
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

/// `content` as tall as it is, up to `max`; past that it scrolls under the
/// thin floating bar. Content that fits shows no bar and takes no extra room.
pub fn capped_scroll<'a, M: 'a>(
    tokens: &ThemeTokens,
    content: impl Into<Element<'a, M>>,
    max: f32,
) -> Element<'a, M> {
    container(
        scrollable(content.into())
            .direction(thin_vertical())
            .style(scrollbar_style(tokens))
            .width(Length::Fill)
            .height(Length::Shrink),
    )
    .height(Length::Fit.max(max))
    .boxed()
}

/// What a floating bar covers: [`PANE_SCROLL_ROOM`].
pub fn bar_clearance() -> f32 {
    PANE_SCROLL_ROOM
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

    fn row_box(view: Element<'static, ()>) -> iced::Rectangle {
        find(&lay_out_texts(view, WINDOW), "row").bounds
    }

    /// Content taller than the window (the bar shows) and content shorter
    /// (it does not) start one side inset in from the left. The tall one ends
    /// the side inset and the bar's room before the right edge; the short one
    /// ends the side inset before it, so its side insets match (#3844). A
    /// plain scrollable is the control case.
    #[test]
    fn content_stays_clear_of_the_scrollbar() {
        let short = || -> Element<'static, ()> {
            column![text(UserText::new("row")).width(Length::Fill).boxed()].boxed()
        };
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let plain = row_width(scrollable(body()).width(Length::Fill).boxed());
            assert!(plain > 390.0, "{id:?} control case: {plain}");
            let tall = row_box(pane_scroll(&t, body()).boxed());
            let low = row_box(pane_scroll(&t, short()).boxed());
            for (name, b, room) in [("tall", tall, PANE_SCROLL_ROOM), ("short", low, 0.0)] {
                assert!(
                    (b.x - PANEL_SIDE_INSET).abs() < 0.5,
                    "{id:?}: {name} starts at {}",
                    b.x
                );
                let end = WINDOW.width - PANEL_SIDE_INSET - room;
                assert!(
                    (b.x + b.width - end).abs() < 0.5,
                    "{id:?}: {name} ends at {}, not {end}: {b:?}",
                    b.x + b.width
                );
            }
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
        let pane: Element<'_, ()> = pane_scroll(&tokens, content.boxed())
            .width(pane_w)
            .height(pane_h)
            .boxed();
        crate::layout_probe::lay_out_containers(pane, Size::new(pane_w, pane_h))
            .into_iter()
            .find(|(found, _)| *found == id)
            .map(|(_, bounds)| bounds.width)
            .expect("the content")
    }

    /// The content width of a `pane_w` pane that scrolls: the pane less the
    /// side inset on both sides (K0) and the bar's room (#3473).
    fn inner(pane_w: f32) -> f32 {
        pane_w - 2.0 * PANEL_SIDE_INSET - PANE_SCROLL_ROOM
    }

    /// #3473: on a pane short enough to scroll, the content ends
    /// [`PANE_SCROLL_ROOM`] plus the side inset before the pane's right
    /// edge, clear of the scrollbar.
    #[test]
    fn a_short_pane_keeps_its_content_clear_of_the_scrollbar() {
        let w = content_width(300.0, 120.0, 600.0);
        assert!((w - inner(300.0)).abs() < 0.5, "{w}");
    }

    /// #3844: content that fits keeps no room for a bar that is not there:
    /// it is the pane less the side inset on both sides, the bar's room
    /// wider than content that scrolls.
    #[test]
    fn fitting_content_has_equal_side_insets() {
        let fits = content_width(300.0, 600.0, 120.0);
        let scrolls = content_width(300.0, 120.0, 600.0);
        assert!(
            (fits - (300.0 - 2.0 * PANEL_SIDE_INSET)).abs() < 0.5,
            "{fits}"
        );
        assert!(
            (fits - scrolls - PANE_SCROLL_ROOM).abs() < 0.5,
            "{fits} vs {scrolls}"
        );
    }

    /// The room is the thin scrollbar's full width plus the gap.
    #[test]
    fn the_room_is_the_scrollbar_and_its_gap() {
        let room = crate::styles::ChromeMetrics::DEFAULT.scrollbar_width()
            + crate::styles::Spacing::DEFAULT.xs;
        assert!((PANE_SCROLL_ROOM - room).abs() < 1e-3, "{PANE_SCROLL_ROOM}");
    }
}
