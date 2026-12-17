//! The square icon button of mockup v16's `.ib`: a 24 px ghost button with a
//! glyph tinted in the secondary ink, or the faint ink while it is inert.

use iced::widget::button::{Status, Style};
use iced::widget::svg::{self, Handle};
use iced::widget::{container, svg as svg_widget};
use iced::{Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use super::button::ghost;
use super::metrics::{ICON_BUTTON_GLYPH, ICON_BUTTON_SIZE};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// A 24 px icon button; inert (faint glyph) without `on_press`.
pub fn icon_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    glyph: Handle,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ink = if on_press.is_some() {
        ti(tokens.text_secondary)
    } else {
        resolve(tokens).ink4
    };
    let icon = svg_widget(glyph)
        .width(ICON_BUTTON_GLYPH)
        .height(ICON_BUTTON_GLYPH)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        });
    icon_button_of(tokens, icon, on_press)
}

/// The same 24 px button around an icon the caller already built (a glyph
/// with its own tint); inert without `on_press`.
pub fn icon_button_of<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    icon: svg::Svg<'a>,
    on_press: Option<M>,
) -> Element<'a, M> {
    icon_button_styled(
        icon,
        on_press,
        ghost(tokens),
        Length::Fixed(ICON_BUTTON_SIZE),
    )
}

/// The kit's icon glyph, at [`ICON_BUTTON_GLYPH`], tinted by its own svg.
pub fn icon_glyph<'a>(glyph: Handle) -> svg::Svg<'a> {
    svg_widget(glyph)
        .width(ICON_BUTTON_GLYPH)
        .height(ICON_BUTTON_GLYPH)
}

/// The icon button with a look of the caller's (a tile that stays pressed
/// while its tool is armed) and a height of the caller's: `Fill` to match
/// the field beside it in a row. [`ICON_BUTTON_SIZE`] wide at least.
pub fn icon_button_styled<'a, M: Clone + 'a>(
    icon: svg::Svg<'a>,
    on_press: Option<M>,
    style: impl Fn(&Theme, Status) -> Style + 'a,
    height: Length,
) -> Element<'a, M> {
    let face = container(icon)
        .center_x(Length::Fill)
        .center_y(Length::Fill);
    signex_widgets::button(face)
        .width(ICON_BUTTON_SIZE)
        .height(height)
        .padding(0)
        .style(style)
        .on_press_maybe(on_press)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The button is a 24 px square in both Graphite themes.
    #[test]
    fn the_icon_button_is_a_square_of_the_kit_size() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let button = icon_button::<()>(&t, crate::icons::icon_chrome_arrow_up(id), Some(()));
            let size = root_size(button, iced::Size::new(200.0, 100.0));
            assert_eq!(
                (size.width, size.height),
                (ICON_BUTTON_SIZE, ICON_BUTTON_SIZE)
            );
        }
    }
    /// #3986: the kit glyph is the shared icon size, not the label's.
    #[test]
    fn the_icon_glyph_is_the_shared_icon_size() {
        let glyph = icon_glyph(crate::icons::icon_dd_cross_probe(ThemeId::GraphiteDark));
        let size = root_size::<()>(boxed(glyph), iced::Size::new(200.0, 100.0));
        assert_eq!(
            (size.width, size.height),
            (ICON_BUTTON_GLYPH, ICON_BUTTON_GLYPH)
        );
    }

    /// The glyph in a shrinking container, as [`icon_button_of`] holds it.
    fn boxed<'a, M: 'a>(glyph: svg::Svg<'a>) -> Element<'a, M> {
        container(glyph).boxed()
    }

    /// #3986: a `Fill` button beside a dropdown in a shrinking row, as the
    /// PCB Properties rows hold it, is as tall as the dropdown, and the row
    /// no taller.
    #[test]
    fn a_fill_icon_button_is_as_tall_as_the_dropdown_beside_it() {
        let options = vec!["GND".to_string(), "VCC".to_string()];
        let list: Element<'_, ()> =
            iced::widget::pick_list(Some("GND".to_string()), options, |s: &String| s.clone())
                .padding(8.0)
                .on_select(|_| ())
                .boxed();
        let glyph = icon_glyph(crate::icons::icon_dd_cross_probe(ThemeId::GraphiteDark));
        let button = icon_button_styled(
            glyph,
            Some(()),
            |_: &Theme, _| Style::default(),
            Length::Fill,
        );
        let line: Element<'_, ()> =
            iced::widget::Row::with_children([container(list).width(Length::Fill).boxed(), button])
                .spacing(8.0)
                .align_y(iced::Alignment::Center)
                .height(Length::Shrink)
                .boxed();
        let window = iced::Size::new(300.0, 400.0);
        let frames = crate::layout_probe::lay_out_frames(line, window);
        // The row, the dropdown's container, then the button.
        let (line, list, button) = (frames[0], frames[1], frames[2]);
        assert!(list.height < 100.0, "a dropdown's height: {list:?}");
        assert_eq!(button.height, list.height, "{frames:?}");
        assert_eq!(line.height, list.height, "the row no taller: {frames:?}");
        assert!(button.width >= ICON_BUTTON_SIZE);
    }
}
