//! The toggle chip of mockup v16's `.chip`: on, off or disabled, with an
//! optional count. The looks are [`crate::styles::chip_style`]; the pill,
//! its sizes and the count are `signex_widgets::chips`.

use iced::Element;
use iced::widget::svg;
use signex_i18n::I18n;
use signex_types::theme::ThemeTokens;
use signex_widgets::Label;
use signex_widgets::chips::{ChipMetrics, ChipStyle};

use crate::styles::{TypeScale, chip_style};

/// The colours of every chip.
pub fn style(tokens: &ThemeTokens) -> ChipStyle {
    chip_style(tokens)
}

/// The sizes of every chip, from the body text size.
pub fn metrics() -> ChipMetrics {
    ChipMetrics::from_text_size(TypeScale::DEFAULT.body)
}

/// A chip with a label and an optional count. Without `on_press` it is
/// disabled: faded and inert.
pub fn chip<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    label: impl Into<Label<'a>>,
    count: Option<u32>,
    is_on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    signex_widgets::chips::chip(
        label,
        count,
        is_on,
        style(tokens),
        metrics(),
        i18n,
        on_press,
    )
}

/// A [`chip`] led by a monochrome glyph, tinted with the chip's ink, so it
/// follows the same on, off and disabled colours as [`chip`].
pub fn icon_chip<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    glyph: svg::Handle,
    label: impl Into<Label<'a>>,
    count: Option<u32>,
    is_on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    signex_widgets::chips::icon_chip(
        glyph,
        label,
        count,
        is_on,
        style(tokens),
        metrics(),
        i18n,
        on_press,
    )
}

/// A [`chip`] with no count.
pub fn plain_chip<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    label: impl Into<Label<'a>>,
    is_on: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    signex_widgets::chips::plain_chip(label, is_on, style(tokens), metrics(), on_press)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use crate::styles::ti;
    use crate::styles::tokens::resolve;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    /// Off is the field fill and the border token; on is the `selected` fill
    /// with no edge, never the copper wash.
    #[test]
    fn a_chip_is_field_off_and_selected_on() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let s = style(&t);
            assert_eq!(s.fill, r.field, "{id:?}");
            assert_eq!(s.edge, ti(t.border), "{id:?}");
            assert_eq!(s.on_fill, r.selected, "{id:?}");
            assert_ne!(s.on_fill, r.accent_soft, "{id:?}");
        }
    }

    fn glyph() -> svg::Handle {
        svg::Handle::from_memory(&b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..])
    }

    /// An icon chip is one pill high in every state and wider than the
    /// same chip without the icon.
    #[test]
    fn an_icon_chip_is_one_pill_high_and_wider_than_a_chip() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        let i18n = I18n::en_us();
        let area = iced::Size::new(300.0, 100.0);
        let plain = root_size(
            chip(&t, &i18n, UserText::new("Nets"), None, false, Some(())),
            area,
        );
        for (is_on, press) in [(false, Some(())), (true, Some(())), (false, None)] {
            let e = icon_chip(
                &t,
                &i18n,
                glyph(),
                UserText::new("Nets"),
                None,
                is_on,
                press,
            );
            let size = root_size(e, area);
            assert!((size.height - 22.0).abs() < 0.5, "{is_on} {size:?}");
            assert!(size.width > plain.width + 4.0, "{is_on} {size:?} {plain:?}");
        }
    }

    /// The icon chip takes its colours from the same `style` as `chip`: the
    /// kit has one mapping, so the app's `ChipStyle` is what it is built with.
    #[test]
    fn an_icon_chip_uses_the_kits_one_chip_style() {
        for id in THEMES {
            let t = theme_tokens(id);
            assert_eq!(style(&t).on_fill, resolve(&t).selected, "{id:?}");
            assert_eq!(style(&t).fill, resolve(&t).field, "{id:?}");
        }
    }

    /// The pill is 22 px tall with 8 px side padding, as `.chip`.
    #[test]
    fn the_sizes_match_the_mockup() {
        let m = metrics();
        assert!((m.height - super::super::metrics::CHIP_HEIGHT).abs() < 0.01);
        assert!((m.pad_h - super::super::metrics::CHIP_PAD_X).abs() < 0.01);
    }

    /// A chip lays out one pill high, on, off and disabled.
    #[test]
    fn a_chip_is_one_pill_high_in_every_state() {
        let t = theme_tokens(ThemeId::GraphiteLight);
        for (is_on, press) in [(false, Some(())), (true, Some(())), (false, None)] {
            let e = plain_chip(&t, UserText::new("Nets"), is_on, press);
            let size = root_size(e, iced::Size::new(300.0, 100.0));
            assert!((size.height - 22.0).abs() < 0.5, "{is_on} {size:?}");
        }
    }
}
