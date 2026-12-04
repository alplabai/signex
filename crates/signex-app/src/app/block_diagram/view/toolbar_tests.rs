//! #3182 (mockup row 171): the Show GND label reads in the toolbar's text
//! ink in Graphite Light and Dark. Drawn by the headless renderer on the
//! toolbar's fill, whose default text colour is white as the window's is.
//! Only the pixels right of the box are read: the box keeps the form
//! checkbox's look, drawn with the probe's fixed theme.

use iced::widget::container;
use iced::{Background, Element, Length, Size, Theme, Widget as _};
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::toolbar::{show_ground, toolbar_checkbox_style};
use super::{Look, TS};
use crate::app::block_diagram::TabEvent;
use crate::layout_probe::draw_pixels;
use crate::styles::ti;

const AREA: Size = Size::new(160.0, 32.0);
const PADDING: f32 = 6.0;

/// `element` on the toolbar's fill of `id`.
fn on_toolbar(id: ThemeId, element: Element<'_, TabEvent>) -> Vec<u8> {
    let fill = ti(theme_tokens(id).toolbar_bg);
    let bar = container(element)
        .padding(PADDING)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            ..container::Style::default()
        });
    draw_pixels(bar.boxed(), AREA)
}

/// The luminance (0..=255) of each drawn pixel right of the checkbox's
/// box: the bar and the label, never the box.
fn label_lumas(rgba: &[u8]) -> Vec<f32> {
    let width = AREA.width as usize;
    let past_box = (PADDING + TS.body).ceil() as usize + 1;
    rgba.chunks_exact(4 * width)
        .flat_map(|row| row.as_chunks::<4>().0.iter().skip(past_box))
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect()
}

fn luma(c: iced::Color) -> f32 {
    255.0 * (0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b)
}

#[test]
fn the_show_gnd_box_keeps_the_form_checkbox_look() {
    let ink = iced::Color::from_rgb(0.1, 0.2, 0.3);
    for theme in [Theme::Light, Theme::Dark] {
        for is_checked in [false, true] {
            let status = iced::widget::checkbox::Status::Active { is_checked };
            let form = crate::panels::form_look::checkbox_style(&theme, status);
            let toolbar = toolbar_checkbox_style(&theme, status, ink);
            assert_eq!(toolbar.background, form.background, "{theme:?}");
            assert_eq!(toolbar.border, form.border, "{theme:?}");
            assert_eq!(toolbar.icon_color, form.icon_color, "{theme:?}");
            assert_eq!(toolbar.text_color, Some(ink), "{theme:?}");
        }
    }
}

#[test]
fn the_show_gnd_label_is_drawn_dark_on_light_and_light_on_dark() {
    let i18n = I18n::en_us();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let look = Look {
            tokens: &tokens,
            i18n: &i18n,
        };
        let drawn = label_lumas(&on_toolbar(id, show_ground(look, false)));
        let bar = luma(ti(tokens.toolbar_bg));
        let ink = luma(ti(tokens.text));
        // The label pixel farthest from the bar is its ink: within about a
        // third of the bar-to-ink distance of the theme's text ink. A label
        // left in the window's white fails on the light bar.
        let far = drawn
            .iter()
            .copied()
            .max_by(|a, b| (a - bar).abs().total_cmp(&(b - bar).abs()))
            .expect("pixels");
        assert!(
            (far - bar).abs() > (bar - ink).abs() * 0.5,
            "{id:?}: no label drawn right of the box (farthest {far}, bar {bar})"
        );
        assert!(
            (far - ink).abs() < (bar - ink).abs() * 0.35,
            "{id:?}: the label's ink {far} is not the text ink {ink} (bar {bar})"
        );
    }
}
