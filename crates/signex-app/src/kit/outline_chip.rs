//! The outlined chip: the kind chip's shape with no fill, a hairline in the
//! strong line colour and the faintest ink. It marks an absent value ("No
//! class") next to the filled chips that mark a present one.

use iced::alignment::Vertical;
use iced::widget::container;
use iced::widget::text::Wrapping;
use iced::{Border, Element, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::ChipMetrics;
use signex_widgets::{Label, text};

use super::inset;
use crate::styles::HAIRLINE;
use crate::styles::tokens::resolve;

/// A pill of `metrics`' kind height holding `label`, outlined and unfilled.
pub fn outline_chip<'a, M: 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    metrics: ChipMetrics,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (edge, ink) = (r.line_strong, r.ink4);
    let radius = ChipMetrics::pill_radius(metrics.kind_height);
    container(
        text(label)
            .size(metrics.caption_size)
            .color(ink)
            .wrapping(Wrapping::None),
    )
    .height(metrics.kind_height)
    .padding(inset::horizontal(metrics.pad_h))
    .align_y(Vertical::Center)
    .style(move |_: &Theme| container::Style {
        background: None,
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use crate::styles::TypeScale;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The chip is as tall as a kind chip and wider than its text by the
    /// side padding, in both themes.
    #[test]
    fn the_outline_chip_is_a_kind_chip_tall() {
        let metrics = ChipMetrics::from_text_size(TypeScale::DEFAULT.body);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let chip = outline_chip::<()>(&tokens, UserText::new("No class"), metrics);
            let size = root_size(chip, iced::Size::new(300.0, 100.0));
            assert!((size.height - metrics.kind_height).abs() < 0.5, "{id:?}");
            assert!(size.width > 2.0 * metrics.pad_h, "{id:?}");
        }
    }
}
