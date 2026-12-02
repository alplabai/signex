//! Mockup row 219 (#3437): the lock icon of a row another user holds fits the
//! grid row, and its tooltip names the holder on one line, in Graphite Light and
//! Graphite Dark.

use iced::widget::container;
use iced::{Length, Size, Widget};
use signex_i18n::{I18n, UserText};
use signex_widgets::text;

use super::BROWSER_TEXT_SIZE;
use super::grid::tip_card;
use super::lock_mark::{LOCK_ICON_SIDE, LOCK_SLOT_W, beside, mark, tip_label};
use super::window::BROWSER_ROW_HEIGHT;
use crate::layout_probe::{lay_out_texts, root_size};
use crate::library::messages::LibraryMessage;
use signex_types::theme::{ThemeId, theme_tokens};

const HOLDER: &str = "Ada Lovelace";
/// The Internal PN column's width (`layout::graphite_columns`).
const INTERNAL_PN_W: f32 = 140.0;
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// The tooltip says who holds the row.
#[test]
fn the_tooltip_names_the_holder() {
    let i18n = I18n::en_us();
    let words = tip_label(HOLDER, &i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(words, format!("Being edited by {HOLDER}"));
}

/// The icon sits in its slot and is shorter than a grid row.
#[test]
fn the_icon_fits_the_row_in_light_and_dark() {
    let i18n = I18n::en_us();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let size = root_size(mark(HOLDER, &tokens, &i18n), Size::new(300.0, 100.0));
        assert!(
            size.width <= LOCK_SLOT_W + 0.5 && size.height <= BROWSER_ROW_HEIGHT,
            "{id:?}: the icon is {size:?} in a {BROWSER_ROW_HEIGHT} px row"
        );
        assert!(LOCK_ICON_SIDE < BROWSER_ROW_HEIGHT);
    }
}

/// A typical Internal PN still fits on one line beside the icon in the
/// Internal PN column, and the icon takes the cell's right end.
#[test]
fn an_internal_pn_fits_beside_the_icon_in_light_and_dark() {
    let i18n = I18n::en_us();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let pn = "R-0402-10K-1%";
        let cell = container(
            text(UserText::new(pn))
                .size(BROWSER_TEXT_SIZE)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Length::Fill)
        .boxed();
        let row: iced::Element<'_, LibraryMessage> =
            container(beside(cell, Some(mark(HOLDER, &tokens, &i18n))))
                .width(Length::Fixed(INTERNAL_PN_W))
                .into();
        let texts = lay_out_texts(row, Size::new(400.0, 100.0));
        let pn_at = texts
            .iter()
            .find(|t| t.text == pn)
            .unwrap_or_else(|| panic!("{id:?}: no Internal PN in {texts:?}"))
            .bounds;
        assert!(
            pn_at.x + pn_at.width <= INTERNAL_PN_W - LOCK_SLOT_W,
            "{id:?}: {pn} is cut by the icon: {pn_at:?}"
        );
    }
}

/// The tooltip card is one line and not taller than a grid row.
#[test]
fn the_tooltip_card_is_one_line_in_light_and_dark() {
    let i18n = I18n::en_us();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let card = || tip_card(tip_label(HOLDER, &i18n), &tokens);
        let texts = lay_out_texts(card().into(), Size::new(400.0, 100.0));
        assert_eq!(texts.len(), 1, "{id:?}: {texts:?}");
        let size = root_size(card().into(), Size::new(400.0, 100.0));
        assert!(
            size.height <= BROWSER_ROW_HEIGHT,
            "{id:?}: the card is {size:?}, a row is {BROWSER_ROW_HEIGHT} px"
        );
    }
}
