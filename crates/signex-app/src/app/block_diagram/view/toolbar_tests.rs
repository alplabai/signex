//! #3182 (mockup row 171): the Show GND label reads in the toolbar's text
//! ink in Graphite Light and Dark. Drawn by the headless renderer on the
//! toolbar's fill, whose default text colour is white as the window's is.

use iced::widget::container;
use iced::{Background, Element, Length, Size, Theme};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::Look;
use super::toolbar::{show_ground, toolbar_checkbox_style};
use crate::app::block_diagram::TabEvent;
use crate::layout_probe::draw_pixels;
use crate::styles::ti;

const AREA: Size = Size::new(160.0, 32.0);

/// `element` on the toolbar's fill of `id`.
fn on_toolbar(id: ThemeId, element: Element<'_, TabEvent>) -> Vec<u8> {
    let fill = ti(theme_tokens(id).toolbar_bg);
    let bar = container(element)
        .padding(6.0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        });
    draw_pixels(bar.into(), AREA)
}

/// The luminance (0..=255) of each drawn pixel.
fn lumas(rgba: &[u8]) -> Vec<f32> {
    rgba.chunks_exact(4)
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect()
}

fn luma(c: iced::Color) -> f32 {
    255.0 * (0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b)
}

#[test]
fn the_show_gnd_label_takes_the_toolbar_text_ink() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let ink = ti(tokens.text);
        let status = iced::widget::checkbox::Status::Active { is_checked: false };
        let style = toolbar_checkbox_style(&Theme::Dark, status, ink);
        assert_eq!(style.text_color, Some(ink), "{id:?}");
    }
}

#[test]
fn the_show_gnd_label_is_drawn_dark_on_light_and_light_on_dark() {
    let i18n = I18n::en_us();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n: &*i18n,
        };
        let drawn = lumas(&on_toolbar(id, show_ground(look, false)));
        let bar = luma(ti(tokens.toolbar_bg));
        let ink = luma(ti(tokens.text));
        // The pixel farthest from the bar is the label's ink side: within
        // about a third of the bar-to-ink distance of the ink.
        let far = drawn
            .iter()
            .copied()
            .max_by(|a, b| (a - bar).abs().total_cmp(&(b - bar).abs()))
            .expect("pixels");
        assert!(
            (far - ink).abs() < (bar - ink).abs() * 0.35,
            "{id:?}: the label's ink {far} is not the text ink {ink} (bar {bar})"
        );
    }
}
