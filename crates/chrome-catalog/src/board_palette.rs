//! Board canvas palette and line-art inks, to check against the mockup
//! (#2523). Board colours are the same in both themes; the line-art inks
//! follow the selected chrome theme. Both are read from the palette types
//! the app draws with (#2562), so this page cannot drift from the canvas.

use iced::Widget;
use iced::widget::{Space, column, container, row};
use iced::{Background, Border, Color, Element, Length, Theme};
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};
use signex_widgets::board_palette::{BoardPalette, BoardSwatch, LineArtPalette, LineArtRole};
use signex_widgets::theme_ext::{Spacing, TypeScale};
use signex_widgets::{Label, raw, text};

use crate::catalog::Message;
use crate::theme;

/// Sample text for this page: fixture content, not catalog copy. The one
/// `raw` site of the page.
fn sample_text(text: impl Into<String>) -> Label<'static> {
    raw(text.into())
}

/// The body text size the catalog samples are sized from.
const BODY: f32 = TypeScale::DEFAULT.body;
/// A swatch chip, one text line square.
const CHIP: f32 = BODY;
const GAP: f32 = Spacing::DEFAULT.m;
const PAD: f32 = Spacing::DEFAULT.l;

pub(crate) fn view<'a>(tokens: &ThemeTokens) -> Element<'a, Message> {
    column![board_legend(), line_art(tokens)]
        .spacing(GAP)
        .boxed()
}

/// The sample name a legend entry is shown under.
fn swatch_name(swatch: BoardSwatch) -> &'static str {
    match swatch {
        BoardSwatch::TopCopper => "Top",
        BoardSwatch::BottomCopper => "Bottom",
        BoardSwatch::MidLayer1 => "Mid 1",
        BoardSwatch::MidLayer2 => "Mid 2",
        BoardSwatch::SolderMask => "Mask",
        BoardSwatch::Paste => "Paste",
        BoardSwatch::Courtyard => "Courtyard",
        BoardSwatch::Fab => "Fab",
        BoardSwatch::Body3d => "3D Body",
        BoardSwatch::KeepOut => "Keep-Out",
        BoardSwatch::BoardEdge => "Board edge",
    }
}

/// The sample name a line-art ink is shown under.
fn role_name(role: LineArtRole) -> &'static str {
    match role {
        LineArtRole::Outline => "Outline",
        LineArtRole::Detail => "Detail",
        LineArtRole::Mark => "Mark",
        LineArtRole::Guide => "Guide",
        LineArtRole::Callout => "Callout",
    }
}

/// The chips the legend shows: each entry's name, its colour and, for a
/// sided pair, its bottom colour, in the app's legend order.
fn legend_entries(palette: &BoardPalette) -> Vec<(&'static str, Color, Option<Color>)> {
    palette
        .legend()
        .into_iter()
        .map(|(swatch, top, bottom)| (swatch_name(swatch), top, bottom))
        .collect()
}

/// The board legend on the board canvas ground; a sided pair shows its
/// darker bottom chip after the top.
fn board_legend<'a>() -> Element<'a, Message> {
    let palette = BoardPalette::new();
    let ground = palette.canvas;
    let label = theme::color(theme_tokens(ThemeId::GraphiteDark).text);
    let chips = legend_entries(&palette)
        .into_iter()
        .map(|(name, top, bottom)| {
            let mut pair = row![chip(top)].spacing(GAP / 4.0);
            if let Some(bottom) = bottom {
                pair = pair.push(chip(bottom));
            }
            column![pair, text(sample_text(name)).size(BODY).color(label)]
                .spacing(GAP / 2.0)
                .boxed()
        });
    container(row(chips).spacing(PAD).wrap())
        .padding(PAD)
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(ground)),
            ..container::Style::default()
        })
        .boxed()
}

/// The line-art inks of the selected chrome theme, strongest first.
fn line_art<'a>(tokens: &ThemeTokens) -> Element<'a, Message> {
    let inks = LineArtPalette::from_tokens(tokens);
    let label = theme::color(tokens.text);
    let chips = LineArtRole::ALL.into_iter().map(|role| {
        row![
            stroke(inks.stroke(role)),
            text(sample_text(role_name(role))).size(BODY).color(label)
        ]
        .spacing(GAP / 2.0)
        .boxed()
    });
    row(chips).spacing(PAD).boxed()
}

fn chip<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(CHIP)
        .height(CHIP)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            ..container::Style::default()
        })
        .boxed()
}

/// A line-art sample: an outlined square in the ink, on no fill.
fn stroke<'a>(color: Color) -> Element<'a, Message> {
    container(Space::new())
        .width(CHIP)
        .height(CHIP)
        .style(move |_: &Theme| container::Style {
            border: Border {
                width: 1.0,
                color,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page lists exactly the app's swatches, in the app's order and
    /// colours, each under its own name.
    #[test]
    fn the_page_lists_exactly_the_apps_swatches() {
        let palette = BoardPalette::new();
        let shown = legend_entries(&palette);
        assert_eq!(shown.len(), BoardSwatch::ALL.len());
        for (swatch, (name, top, bottom)) in BoardSwatch::ALL.into_iter().zip(shown) {
            assert_eq!(name, swatch_name(swatch));
            assert_eq!(top, palette.swatch(swatch), "{swatch:?}");
            let app_bottom = swatch.bottom_layer().map(|l| palette.layer(l));
            assert_eq!(bottom, app_bottom, "{swatch:?}");
        }
        let mut names: Vec<&str> = BoardSwatch::ALL.into_iter().map(swatch_name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), BoardSwatch::ALL.len(), "one name per swatch");
    }
}
