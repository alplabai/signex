//! Graphite dialog shell parts: the themed scrim, the corner radius, the
//! 44 px / 52 px header with a subtitle slot, and the neutral close button.
//! Legacy themes keep the old strip and the red-hover X (`widgets.rs`).

use iced::widget::{column, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, raw, text};

use crate::styles::{self, Radii, Spacing, TypeScale, chrome_px, ti, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Header height of a Graphite dialog (44 px at the default base).
pub(crate) const DIALOG_HEADER_H: f32 = chrome_px(44.0 * 11.0 / 12.0);
/// Header height of the Preferences dialog (52 px at the default base).
pub(crate) const PREFERENCES_HEADER_H: f32 = chrome_px(52.0 * 11.0 / 12.0);
/// Header height of a [`graphite_header_stacked`] dialog, the subtitle on a
/// second line (52 px at the default base).
pub(crate) const STACKED_HEADER_H: f32 = PREFERENCES_HEADER_H;

/// The one modal scrim: the theme's scrim token.
pub(crate) fn dialog_scrim(theme_tokens: &ThemeTokens) -> Color {
    tokens::resolve(theme_tokens).scrim
}

/// Container style of a full-window scrim.
pub(crate) fn scrim_style(
    theme_tokens: &ThemeTokens,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let colour = dialog_scrim(theme_tokens);
    move |_| container::Style {
        background: Some(Background::Color(colour)),
        ..container::Style::default()
    }
}

/// Outer corner radius of a dialog card.
pub(crate) fn dialog_corner(_theme_tokens: &ThemeTokens) -> f32 {
    Radii::GRAPHITE.dialog
}

/// Neutral close button: a quiet 28 px square with a cross, ghost hover.
pub(crate) fn neutral_close_button<'a, M: Clone + 'a>(
    theme_tokens: &ThemeTokens,
    message: M,
) -> Element<'a, M> {
    let side = chrome_px(28.0 * 11.0 / 12.0);
    button(
        // raw: a close glyph, not language.
        text(raw("\u{00D7}"))
            .size(TS.heading)
            .color(tokens::muted_text(theme_tokens))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .width(Length::Fixed(side))
    .height(Length::Fixed(side))
    .on_press(message)
    .style(styles::ghost_button(theme_tokens))
    .boxed()
}

/// Graphite dialog header: title, optional subtitle, free space, an
/// optional trailing control, then the neutral close. `height` is
/// [`DIALOG_HEADER_H`] or [`PREFERENCES_HEADER_H`].
pub(crate) fn graphite_header<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Option<Element<'a, M>>,
    on_close: M,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    graphite_header_closing(
        title,
        subtitle,
        trailing,
        Some(on_close),
        height,
        theme_tokens,
    )
}

/// [`graphite_header`] whose close button is left out when `on_close` is
/// `None` (a dialog that must be answered).
pub(crate) fn graphite_header_closing<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: Option<String>,
    trailing: Option<Element<'a, M>>,
    on_close: Option<M>,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = tokens::resolve(theme_tokens);
    let mut heading = row![
        text(rendered(title.into()))
            .size(TS.heading)
            .color(ti(theme_tokens.text))
            .boxed()
    ]
    .spacing(SP.l)
    .align_y(Alignment::Center);
    if let Some(sub) = subtitle {
        // One line: a long path is clipped by the heading, never wrapped.
        heading = heading.push(
            text(rendered(sub))
                .size(TS.label)
                .color(r.ink3)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    header_bar(heading.boxed(), trailing, on_close, height, theme_tokens)
}

/// A Graphite header with the subtitle on a second line under the title, in
/// the caption size (mockup rows 81, 82). `height` is [`STACKED_HEADER_H`].
pub(crate) fn graphite_header_stacked<'a, M: Clone + 'a>(
    title: impl Into<String>,
    subtitle: String,
    on_close: Option<M>,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = tokens::resolve(theme_tokens);
    let heading = column![
        text(rendered(title.into()))
            .size(TS.heading)
            .color(ti(theme_tokens.text))
            .boxed(),
        text(rendered(subtitle))
            .size(TS.caption)
            .color(r.ink4)
            .boxed(),
    ];
    header_bar(heading.boxed(), None, on_close, height, theme_tokens)
}

#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;

/// A title or subtitle the caller already rendered (a `t!` result or
/// user text), passed through as it is.
fn rendered<'a>(already_rendered: String) -> Label<'a> {
    raw(already_rendered)
}

/// The header band: `heading`, free space, `trailing`, the close button.
fn header_bar<'a, M: Clone + 'a>(
    heading: Element<'a, M>,
    trailing: Option<Element<'a, M>>,
    on_close: Option<M>,
    height: f32,
    theme_tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = tokens::resolve(theme_tokens);
    // The heading takes the free width and clips, so a long subtitle never
    // pushes the close button down.
    let heading = container(heading)
        .width(Length::Fill)
        .clip(true)
        .align_y(iced::alignment::Vertical::Center);
    let mut line = row![heading].spacing(SP.l).align_y(Alignment::Center);
    if let Some(extra) = trailing {
        line = line.push(extra);
    }
    // Mockup `.dh`: 16 px left; the close button sits 8 px from the edge.
    let has_close = on_close.is_some();
    if let Some(on_close) = on_close {
        line = line.push(neutral_close_button(theme_tokens, on_close));
    }
    let edge = chrome_px(16.0 * 11.0 / 12.0);
    let pad = iced::Padding {
        top: 0.0,
        right: if has_close {
            chrome_px(8.0 * 11.0 / 12.0)
        } else {
            edge
        },
        bottom: 0.0,
        left: edge,
    };
    let (paper, rule, corner) = (
        ti(theme_tokens.paper),
        r.line_soft,
        dialog_corner(theme_tokens),
    );
    container(line)
        .padding(pad)
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .align_y(iced::alignment::Vertical::Center)
        .style(move |theme: &Theme| {
            let flat = styles::is_dialog_window(theme);
            let mut border = Border {
                color: rule,
                radius: if flat {
                    iced::border::Radius::default()
                } else {
                    iced::border::Radius::default()
                        .top_left(corner)
                        .top_right(corner)
                },
                ..Border::default()
            };
            border.bottom = iced::border::Side::default().width(1.0);
            container::Style {
                background: Some(Background::Color(paper)),
                border,
                ..container::Style::default()
            }
        })
        .boxed()
}
