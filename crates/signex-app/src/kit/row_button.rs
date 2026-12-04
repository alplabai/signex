//! The look of a pressable list row: the `selected` fill while it is the
//! current one, the hover token while the pointer is over it, nothing
//! otherwise. No edge, no radius: the row fills its band. It is the table's
//! square `RowFace::Plain` face.

use iced::Theme;
use iced::widget::button;
use signex_types::theme::ThemeTokens;

use super::table::{RowFace, face_style};

/// Style of a row button; `selected` paints the `selected` fill.
pub fn style(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    face_style(tokens, RowFace::Plain { radius: 0.0 }, selected)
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
}
