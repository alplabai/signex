//! Mockup row 219 (#3437): the read-only banner of a row another user holds
//! names the holder on one line and fits the editor's least width, in
//! Graphite Light and Graphite Dark.

use iced::Size;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, theme_tokens};

use super::{MIN_EDITOR_W, lock_banner};
use crate::layout_probe::{lay_out_texts, root_size};

const HOLDER: &str = "Ada Lovelace";

#[test]
fn the_banner_names_the_holder_on_one_line_in_light_and_dark() {
    let i18n = I18n::en_us();
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let window = Size::new(MIN_EDITOR_W, 400.0);
        let texts = lay_out_texts(lock_banner::view(HOLDER, &tokens, &i18n), window);
        assert_eq!(texts.len(), 1, "{id:?}: {texts:?}");
        let words = texts[0].text.replace(['\u{2068}', '\u{2069}'], "");
        assert_eq!(
            words,
            format!("{HOLDER} is editing this component. It is open read-only."),
            "{id:?}"
        );
        let at = texts[0].bounds;
        assert!(
            at.x >= 0.0 && at.x + at.width <= window.width,
            "{id:?}: the sentence is cut: {at:?}"
        );
        let size = root_size(lock_banner::view(HOLDER, &tokens, &i18n), window);
        assert!(
            size.height < 2.0 * lock_banner::BANNER_ICON_SIDE + 16.0,
            "{id:?}: the banner wrapped onto several lines: {size:?}"
        );
    }
}
