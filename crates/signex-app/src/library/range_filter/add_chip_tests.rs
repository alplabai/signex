//! "Add range filter…" is a chip led by a plus (mockup row 129, S94): a
//! press opens the free columns' list under it, a pick starts that
//! column's filter and closes the list, a press outside closes it.

use std::collections::BTreeMap;

use iced::{Element, Size};
use signex_i18n::I18n;
use signex_types::quantity::Unit;
use signex_types::theme::{ThemeId, theme_tokens};

use super::RangeFilters;
use super::view::{FilterColumn, range_filter_add_unavailable, range_filter_bar};
use crate::layout_probe::{
    find, lay_out_overlay_texts, lay_out_texts, messages_on_click, messages_on_overlay_click,
};
use crate::library::messages::RangeFilterMsg;

const WINDOW: Size = Size::new(1400.0, 900.0);
const ADD: &str = "Add range filter…";
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

fn columns() -> Vec<FilterColumn> {
    vec![
        FilterColumn {
            key: "value".into(),
            label: "value".into(),
            unit: Unit::Ohm,
        },
        FilterColumn {
            key: "power".into(),
            label: "power".into(),
            unit: Unit::Watt,
        },
    ]
}

fn bar<'a>(
    filters: &'a RangeFilters,
    columns: &[FilterColumn],
    tokens: &'a signex_types::theme::ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, RangeFilterMsg> {
    range_filter_bar(filters, columns, &BTreeMap::new(), tokens, i18n, |m| m).expect("a bar")
}

#[test]
fn the_add_chip_toggles_its_list_and_a_pick_or_an_outside_press_closes_it() {
    let mut filters = RangeFilters::default();
    assert!(!filters.is_add_menu_open());
    filters.apply(RangeFilterMsg::AddMenuToggled);
    assert!(filters.is_add_menu_open());
    filters.apply(RangeFilterMsg::AddMenuToggled);
    assert!(!filters.is_add_menu_open(), "a second press closes it");

    filters.apply(RangeFilterMsg::AddMenuToggled);
    filters.apply(RangeFilterMsg::AddMenuDismissed);
    assert!(!filters.is_add_menu_open(), "a press outside closes it");

    filters.apply(RangeFilterMsg::AddMenuToggled);
    filters.apply(RangeFilterMsg::ColumnPicked {
        key: "value".into(),
        unit: Unit::Ohm,
    });
    assert!(!filters.is_add_menu_open(), "a pick closes it");
    assert!(filters.get("value").is_some(), "and starts the filter");
}

#[test]
fn a_press_on_the_chip_opens_the_list_of_free_columns() {
    let i18n = I18n::en_us_ref();
    let columns = columns();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let closed = RangeFilters::default();
        let texts = lay_out_texts(bar(&closed, &columns, &tokens, i18n), WINDOW);
        find(&texts, ADD);
        let shut = lay_out_overlay_texts(bar(&closed, &columns, &tokens, i18n), WINDOW);
        assert!(shut.is_empty(), "{id:?}: no list until pressed: {shut:?}");
        let sent = messages_on_click(bar(&closed, &columns, &tokens, i18n), WINDOW, ADD);
        assert_eq!(sent, [RangeFilterMsg::AddMenuToggled], "{id:?}");

        let mut open = RangeFilters::default();
        open.apply(RangeFilterMsg::AddMenuToggled);
        let list = lay_out_overlay_texts(bar(&open, &columns, &tokens, i18n), WINDOW);
        let names: Vec<&str> = list.iter().map(|t| t.text.as_str()).collect();
        assert!(names.contains(&"Value (Ω)"), "{id:?}: {names:?}");
        assert!(names.contains(&"Power (W)"), "{id:?}: {names:?}");
        let picked = messages_on_overlay_click(
            bar(&open, &columns, &tokens, i18n),
            WINDOW,
            "Power (W)",
            &list,
        );
        assert_eq!(
            picked,
            [RangeFilterMsg::ColumnPicked {
                key: "power".into(),
                unit: Unit::Watt,
            }],
            "{id:?}"
        );
    }
}

#[test]
fn the_unavailable_chip_reads_add_range_filter_and_sends_nothing() {
    let i18n = I18n::en_us_ref();
    for id in THEMES {
        let tokens = theme_tokens(id);
        let chip = || range_filter_add_unavailable::<RangeFilterMsg>(&tokens, i18n);
        let texts = lay_out_texts(chip(), WINDOW);
        find(&texts, ADD);
        let sent = messages_on_click(chip(), WINDOW, ADD);
        assert!(sent.is_empty(), "{id:?}: {sent:?}");
    }
}
