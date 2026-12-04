//! The header band of a dialog card (mockup `.dh`) and the title bar a
//! borderless dialog window draws in place of the OS one: the paper fill
//! with a `line-soft` rule along the bottom, the heading at a 16 px inset
//! and the neutral close button 8 px from the right edge.
//!
//! The dialog shells (`app/view/dialogs/header.rs`, `title_bar.rs`) build
//! the heading and the window wiring; the band, its sizes and its close are
//! the kit's.

use iced::widget::{Row, container};
use iced::{Alignment, Background, Border, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, raw, text};

use crate::styles::radii::Radii;
use crate::styles::tokens::{muted_text, resolve};
use crate::styles::{Spacing, TypeScale, chrome_px, is_dialog_window, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Height of a dialog header (44 px at the default base).
pub const HEIGHT: f32 = chrome_px(44.0 * 11.0 / 12.0);
/// Height of a tall dialog header: Preferences, or a subtitle on a second
/// line (52 px at the default base).
pub const TALL_HEIGHT: f32 = chrome_px(52.0 * 11.0 / 12.0);
/// Edge of the neutral close button (28 px at the default base).
pub const CLOSE_SIZE: f32 = chrome_px(28.0 * 11.0 / 12.0);
/// The heading's inset from the left edge, and from the right edge when
/// there is no close button (16 px at the default base).
pub const PAD_EDGE: f32 = chrome_px(16.0 * 11.0 / 12.0);
/// The close button's inset from the right edge (8 px at the default base).
pub const PAD_CLOSE: f32 = chrome_px(8.0 * 11.0 / 12.0);

/// The neutral close button: a quiet square with a cross, ghost hover.
pub fn close_button<'a, M: Clone + 'a>(tokens: &ThemeTokens, message: M) -> Element<'a, M> {
    button(
        // raw: a close glyph, not language.
        text(raw("\u{00D7}"))
            .size(TS.heading)
            .color(muted_text(tokens))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(Padding::ZERO)
    .width(Length::Fixed(CLOSE_SIZE))
    .height(Length::Fixed(CLOSE_SIZE))
    .on_press(message)
    .style(super::button::ghost(tokens))
    .boxed()
}

/// The padding of a header band: [`PAD_EDGE`] at the left, and at the right
/// [`PAD_CLOSE`] beside a close button, else [`PAD_EDGE`].
pub fn padding(has_close: bool) -> Padding {
    Padding {
        left: PAD_EDGE,
        right: if has_close { PAD_CLOSE } else { PAD_EDGE },
        ..Padding::ZERO
    }
}

/// The look of a card's header band: the paper fill over a 1 px `line-soft`
/// rule along the bottom. In the main window its upper corners follow the
/// card's; in a dialog window of its own it is square.
pub fn style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (paper, rule, corner) = (
        ti(tokens.paper),
        resolve(tokens).line_soft,
        Radii::GRAPHITE.dialog,
    );
    move |theme: &Theme| {
        let radius = if is_dialog_window(theme) {
            iced::border::Radius::default()
        } else {
            iced::border::Radius::default()
                .top_left(corner)
                .top_right(corner)
        };
        let mut border = Border {
            color: rule,
            radius,
            ..Border::default()
        };
        border.bottom = iced::border::Side::default().width(1.0);
        container::Style {
            background: Some(Background::Color(paper)),
            border,
            ..container::Style::default()
        }
    }
}

/// The look of a dialog window's own title bar: [`style`]'s fill and rule,
/// square, since the window is the frame.
pub fn window_bar_style(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (paper, rule) = (ti(tokens.paper), resolve(tokens).line_soft);
    move |_: &Theme| {
        let mut border = Border {
            color: rule,
            ..Border::default()
        };
        border.bottom = iced::border::Side::default().width(1.0);
        container::Style {
            background: Some(Background::Color(paper)),
            border,
            ..container::Style::default()
        }
    }
}

/// A card's header band, `height` px tall ([`HEIGHT`] or [`TALL_HEIGHT`]):
/// `heading` taking the free width (clipped, so a long subtitle never
/// pushes the close down), then `trailing`, then the close button sending
/// `on_close`; no close when `on_close` is `None` (a dialog that must be
/// answered).
pub fn header_bar<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    heading: Element<'a, M>,
    trailing: Option<Element<'a, M>>,
    on_close: Option<M>,
    height: f32,
) -> Element<'a, M> {
    let heading = container(heading)
        .width(Length::Fill)
        .clip(true)
        .align_y(iced::alignment::Vertical::Center);
    let mut line = Row::<Element<'a, M>>::new()
        .spacing(SP.l)
        .align_y(Alignment::Center)
        .push(heading.boxed());
    if let Some(extra) = trailing {
        line = line.push(extra);
    }
    let has_close = on_close.is_some();
    if let Some(on_close) = on_close {
        line = line.push(close_button(tokens, on_close));
    }
    container(line)
        .padding(padding(has_close))
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .align_y(iced::alignment::Vertical::Center)
        .style(style(tokens))
        .boxed()
}

/// A dialog window's title bar around `line` (the mark, the title and the
/// close): [`HEIGHT`] tall, the line inset `SP.l` at both ends, on
/// [`window_bar_style`].
pub fn window_bar<'a, M: 'a>(tokens: &ThemeTokens, line: Element<'a, M>) -> Element<'a, M> {
    container(line)
        .padding(super::inset::horizontal(SP.l))
        .width(Length::Fill)
        .height(Length::Fixed(HEIGHT))
        .align_y(iced::alignment::Vertical::Center)
        .style(window_bar_style(tokens))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts, messages_on_click_at, root_size};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    fn heading<'a>(s: &'static str) -> Element<'a, u8> {
        text(UserText::new(s)).boxed()
    }

    /// The band is as tall as asked, the heading starts at the edge inset
    /// and the close sends its message from 8 px off the right edge.
    #[test]
    fn the_band_insets_its_heading_and_its_close() {
        let window = iced::Size::new(400.0, 200.0);
        for id in THEMES {
            let t = theme_tokens(id);
            let size = root_size(
                header_bar(&t, heading("Rename"), None, Some(1), HEIGHT),
                window,
            );
            assert!((size.height - HEIGHT).abs() < 0.5, "{id:?} {size:?}");
            let laid = lay_out_texts(
                header_bar(&t, heading("Rename"), None, Some(1), HEIGHT),
                window,
            );
            assert!(
                (find(&laid, "Rename").bounds.x - PAD_EDGE).abs() < 0.5,
                "{id:?}"
            );
            let at = iced::Point::new(window.width - PAD_CLOSE - CLOSE_SIZE / 2.0, HEIGHT / 2.0);
            let sent = messages_on_click_at(
                header_bar(&t, heading("Rename"), None, Some(1), HEIGHT),
                window,
                None,
                at,
            );
            assert_eq!(sent, vec![1u8], "{id:?}");
        }
        assert_eq!(padding(true).right, PAD_CLOSE);
        assert_eq!(padding(false).right, PAD_EDGE);
        assert_eq!(padding(false).top, 0.0);
    }

    /// The card band is paper over a bottom rule with the card's upper
    /// corners; the window bar is the same, square.
    #[test]
    fn the_band_is_paper_over_a_bottom_rule() {
        for id in THEMES {
            let t = theme_tokens(id);
            let card = style(&t)(&Theme::Dark);
            let window = window_bar_style(&t)(&Theme::Dark);
            for s in [&card, &window] {
                assert_eq!(s.background, Some(Background::Color(ti(t.paper))), "{id:?}");
                assert_eq!(s.border.color, resolve(&t).line_soft, "{id:?}");
                assert_eq!(s.border.bottom.width, Some(1.0), "{id:?}");
                assert_eq!(s.border.width, 0.0, "{id:?}");
            }
            assert_eq!(
                card.border.radius.top_left,
                Radii::GRAPHITE.dialog,
                "{id:?}"
            );
            assert_eq!(card.border.radius.bottom_left, 0.0, "{id:?}");
            assert_eq!(
                window.border.radius,
                iced::border::Radius::default(),
                "{id:?}"
            );
            let bar = root_size(
                window_bar(&t, heading("Exit")),
                iced::Size::new(400.0, 200.0),
            );
            assert!((bar.height - HEIGHT).abs() < 0.5, "{id:?}");
        }
    }
}
