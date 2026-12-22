//! The look of a pressable list row: the `selected` fill while it is the
//! current one, the hover token while the pointer is over it, nothing
//! otherwise. No edge; square by default, so the row fills its band, or
//! with corners of a given radius. It is the table's `RowFace::Plain` face.

use iced::Theme;
use iced::widget::button;
use signex_types::theme::ThemeTokens;

use super::table::{RowFace, face_style};

/// The corner radius of [`style`]: none, a square row.
pub const DEFAULT_RADIUS: f32 = 0.0;

/// Style of a row button; `selected` paints the `selected` fill. Square
/// corners ([`DEFAULT_RADIUS`]).
pub fn style(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    style_with_radius(tokens, selected, DEFAULT_RADIUS)
}

/// [`style`] with its fill's corners rounded to `radius` px; the fills and
/// inks are the same.
pub fn style_with_radius(
    tokens: &ThemeTokens,
    selected: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    face_style(tokens, RowFace::Plain { radius }, selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::ti;
    use crate::styles::tokens::resolve;
    use iced::Background;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// Selected paints the `selected` fill whatever the pointer does; a
    /// row at rest paints nothing and a hover paints the hover token.
    #[test]
    fn a_row_is_selected_hovered_or_bare() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let on = |selected, status| style(&t, selected)(&Theme::Dark, status).background;
            for status in [button::Status::Active, button::Status::Hovered] {
                assert_eq!(on(true, status), Some(Background::Color(r.selected)));
            }
            assert_eq!(on(false, button::Status::Active), None, "{id:?}");
            assert_eq!(
                on(false, button::Status::Hovered),
                Some(Background::Color(ti(t.hover))),
                "{id:?}"
            );
        }
    }

    const STATUSES: [button::Status; 4] = [
        button::Status::Active,
        button::Status::Hovered,
        button::Status::Pressed,
        button::Status::Disabled,
    ];

    /// The default row stays square in every state, selected or not.
    #[test]
    fn a_row_button_is_square_by_default() {
        assert_eq!(DEFAULT_RADIUS, 0.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            for selected in [false, true] {
                for status in STATUSES {
                    let face = style(&t, selected)(&Theme::Dark, status);
                    assert_eq!(face.border.radius, 0.0.into(), "{id:?} {status:?}");
                }
            }
        }
    }

    /// A set radius rounds the corners and changes nothing else: the fill,
    /// the ink and the rest of the edge are the square row's.
    #[test]
    fn a_row_button_takes_a_corner_radius() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            for selected in [false, true] {
                for status in STATUSES {
                    let square = style(&t, selected)(&Theme::Dark, status);
                    let rounded = style_with_radius(&t, selected, 6.0)(&Theme::Dark, status);
                    assert_eq!(rounded.border.radius, 6.0.into(), "{id:?} {status:?}");
                    assert_eq!(rounded.background, square.background, "{id:?} {status:?}");
                    assert_eq!(rounded.text_color, square.text_color, "{id:?} {status:?}");
                    assert_eq!(rounded.border.width, square.border.width);
                    assert_eq!(rounded.border.color, square.border.color);
                }
            }
        }
    }
}
