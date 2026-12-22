//! A bound of the range filter bar is the editors' joined measurement slot
//! with the unit menu's Prefix section (#2573), not a separate prefix
//! picker.

use std::collections::BTreeMap;

use iced::Size;
use signex_i18n::I18n;
use signex_types::quantity::{SiPrefix, Unit};
use signex_types::theme::{ThemeId, theme_tokens};

use super::RangeFilters;
use super::view::{FilterColumn, range_filter_bar};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::library::messages::{RangeBound, RangeFilterMsg};

const WINDOW: Size = Size::new(1400.0, 900.0);
const KEY: &str = "value";

fn filter_on(unit: Unit) -> RangeFilters {
    let mut filters = RangeFilters::default();
    filters.apply(RangeFilterMsg::ColumnPicked {
        key: KEY.into(),
        unit,
    });
    filters
}

fn kilo_ohm_filter() -> RangeFilters {
    let mut filters = filter_on(Unit::Ohm);
    filters.apply(RangeFilterMsg::NumberEdited {
        key: KEY.into(),
        bound: RangeBound::Low,
        text: "1".into(),
    });
    filters.apply(RangeFilterMsg::PrefixPicked {
        key: KEY.into(),
        bound: RangeBound::Low,
        prefix: SiPrefix::Kilo,
    });
    filters
}

fn columns(unit: Unit) -> Vec<FilterColumn> {
    vec![FilterColumn {
        key: KEY.into(),
        label: "value".into(),
        unit,
    }]
}

fn opened(bound: RangeBound) -> RangeFilterMsg {
    RangeFilterMsg::PrefixMenuOpened {
        key: KEY.into(),
        bound,
    }
}

/// Old: a prefix pick list beside the number. New: the slot's right
/// segment reads prefix and unit joined, and a press opens its menu.
#[test]
fn a_bound_face_names_prefix_and_unit_and_opens_its_menu() {
    let (tokens, i18n) = (theme_tokens(ThemeId::GraphiteLight), I18n::en_us());
    let filters = kilo_ohm_filter();
    let cols = columns(Unit::Ohm);
    let bar = || {
        range_filter_bar(&filters, &cols, &BTreeMap::new(), &tokens, &i18n, |m| m).expect("a bar")
    };
    let texts: Vec<String> = lay_out_texts(bar(), WINDOW)
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(texts.iter().any(|t| t == "kΩ"), "{texts:?}");
    assert_eq!(
        messages_on_click(bar(), WINDOW, "kΩ"),
        vec![opened(RangeBound::Low)]
    );
}

/// A unit that takes no prefix keeps the plain unit as the segment.
#[test]
fn a_unit_without_prefixes_is_a_plain_label() {
    let (tokens, i18n) = (theme_tokens(ThemeId::GraphiteLight), I18n::en_us());
    let filters = filter_on(Unit::Percent);
    let cols = columns(Unit::Percent);
    let bar = || {
        range_filter_bar(&filters, &cols, &BTreeMap::new(), &tokens, &i18n, |m| m).expect("a bar")
    };
    let texts: Vec<String> = lay_out_texts(bar(), WINDOW)
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(texts.iter().any(|t| t == "%"), "{texts:?}");
    assert!(messages_on_click(bar(), WINDOW, "%").is_empty());
}

#[test]
fn the_menu_closes_on_a_pick_a_dismiss_or_when_the_filter_goes() {
    let mut filters = kilo_ohm_filter();
    filters.apply(opened(RangeBound::Low));
    assert_eq!(filters.open_prefix_menu(KEY), Some(RangeBound::Low));
    assert_eq!(filters.open_prefix_menu("power"), None);
    filters.apply(RangeFilterMsg::PrefixPicked {
        key: KEY.into(),
        bound: RangeBound::Low,
        prefix: SiPrefix::Mega,
    });
    assert_eq!(filters.open_prefix_menu(KEY), None);
    assert_eq!(filters.get(KEY).unwrap().low.prefix, SiPrefix::Mega);

    filters.apply(opened(RangeBound::Low));
    filters.apply(RangeFilterMsg::PrefixMenuDismissed);
    assert_eq!(filters.open_prefix_menu(KEY), None);

    filters.apply(opened(RangeBound::Low));
    filters.apply(RangeFilterMsg::EditingFinished { key: KEY.into() });
    assert!(filters.shows_as_chip(KEY));
    assert_eq!(filters.open_prefix_menu(KEY), None);

    filters.apply(RangeFilterMsg::ChipPressed { key: KEY.into() });
    filters.apply(opened(RangeBound::Low));
    filters.apply(RangeFilterMsg::Cleared { key: KEY.into() });
    assert_eq!(filters.open_prefix_menu(KEY), None);
}

/// Esc closes the open menu through `close_prefix_menu`, which says
/// whether there was one.
#[test]
fn closing_the_menu_reports_whether_one_was_open() {
    let mut filters = kilo_ohm_filter();
    assert!(!filters.close_prefix_menu());
    filters.apply(opened(RangeBound::Low));
    assert!(filters.close_prefix_menu());
    assert_eq!(filters.open_prefix_menu(KEY), None);
}

/// #2182: on a comma layout the keypad's decimal key types `.` in a bound
/// of the bar the Library Browser and Place Component draw.
#[test]
fn the_keypad_decimal_key_types_a_point_in_a_bound() {
    let (tokens, i18n) = (theme_tokens(ThemeId::GraphiteLight), I18n::en_us());
    let mut filters = filter_on(Unit::Ohm);
    filters.apply(RangeFilterMsg::NumberEdited {
        key: KEY.into(),
        bound: RangeBound::Low,
        text: "77".into(),
    });
    let cols = columns(Unit::Ohm);
    let bar = || {
        range_filter_bar(&filters, &cols, &BTreeMap::new(), &tokens, &i18n, |m| m).expect("a bar")
    };
    let messages = crate::keypad_probe::keypad_decimal_in(bar, WINDOW, "77");
    let typed = crate::keypad_probe::last_typed(messages, |m| match m {
        RangeFilterMsg::NumberEdited {
            bound: RangeBound::Low,
            text,
            ..
        } => Some(text),
        _ => None,
    });
    assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
}
