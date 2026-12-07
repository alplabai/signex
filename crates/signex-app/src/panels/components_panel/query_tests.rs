//! The Components panel's search display (mockup row 52): its list, summary
//! and header. The word parser's tests are `library/search_words_tests.rs`.

use std::path::Path;

use iced::Widget;
use signex_i18n::I18n;
use signex_library::{ComponentRow, ParamValue};
use signex_types::quantity::{Quantity, Unit, ValueStyle, format_quantity};

use super::*;
use crate::library::messages::LibraryMessage;
use crate::library::state::LibraryState;
use crate::panels::components_panel::look;
use crate::panels::components_panel::tests::{fixture_row, library_with};

fn i18n() -> std::sync::Arc<I18n> {
    I18n::en_us()
}

/// A part with `params` as measurements `(name, base value, unit token)`.
fn part(pn: &str, params: &[(&str, f64, &str)]) -> ComponentRow {
    let mut row = fixture_row(pn, "", "");
    for (name, base, unit) in params {
        row.parameters.insert(
            (*name).to_owned(),
            ParamValue::Measurement {
                value: *base,
                unit: (*unit).to_owned(),
            },
        );
    }
    row
}

fn shown(state: &LibraryState) -> usize {
    state
        .components_panel
        .rows
        .visible_rows(Path::new("/tmp/one.snxlib"), usize::MAX)
        .count()
}

fn set_filter(state: &mut LibraryState, filter: &str) {
    state.components_panel.filter = filter.into();
    state.sync_view_caches();
}

fn three_caps() -> LibraryState {
    library_with(vec![
        part("C-A", &[("capacitance", 100e-12, "F")]),
        part("C-B", &[("capacitance", 100e-9, "F")]),
        part("C-C", &[("capacitance", 10e-6, "F")]),
        part("CAP-0100", &[]),
    ])
}

#[test]
fn the_panel_list_follows_the_value_aware_search() {
    let mut state = three_caps();
    set_filter(&mut state, "100n");
    assert_eq!(shown(&state), 1);
    set_filter(&mut state, "100");
    assert_eq!(shown(&state), 3);
    set_filter(&mut state, "10u");
    assert_eq!(shown(&state), 1);
    set_filter(&mut state, "one");
    assert_eq!(shown(&state), 4, "the library name lists every part");
}

/// The cache keys on the query as typed: `1m` and `1M` fold alike but are
/// different values.
#[test]
fn a_prefix_case_change_refilters() {
    let mut state = library_with(vec![part("R1", &[("resistance", 1e6, "ohm")])]);
    set_filter(&mut state, "1m");
    assert_eq!(shown(&state), 0);
    set_filter(&mut state, "1M");
    assert_eq!(shown(&state), 1);
}

fn label(base: f64) -> String {
    let q = Quantity::new(base, Unit::Farad).expect("finite");
    format_quantity(&q, ValueStyle::Engineering, false)
}

#[test]
fn the_summary_counts_what_a_bare_number_matched() {
    let mut state = three_caps();
    set_filter(&mut state, "100");
    let summary = state.components_panel.rows.match_summary();
    assert_eq!(
        summary,
        &[MatchLine {
            word: "100".into(),
            values: vec![(label(100e-12), 1), (label(100e-9), 1)],
            by_name: 1,
        }]
    );
    set_filter(&mut state, "100n");
    assert!(
        state.components_panel.rows.match_summary().is_empty(),
        "a value word needs no summary"
    );
}

#[test]
fn the_summary_line_lists_values_and_name_matches() {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
    let i18n = i18n();
    let lines = [MatchLine {
        word: "100".into(),
        values: vec![("100 pF".into(), 8), ("100 nF".into(), 3)],
        by_name: 2,
    }];
    let element = look::match_summary(&lines, &tokens, &i18n).expect("a summary");
    let texts = crate::layout_probe::lay_out_texts(element, iced::Size::new(400.0, 400.0));
    for shown in [
        "100",
        "\u{2068}100 pF\u{2069} \u{2068}8\u{2069}",
        "\u{2068}100 nF\u{2069} \u{2068}3\u{2069}",
        "name or text \u{2068}2\u{2069}",
    ] {
        crate::layout_probe::find(&texts, shown);
    }
    let empty = [MatchLine {
        word: "7".into(),
        values: Vec::new(),
        by_name: 0,
    }];
    assert!(look::match_summary(&empty, &tokens, &i18n).is_none());
}

/// #2828: the search field spans the dock under the tool line, so its
/// placeholder reads in full even in a narrow dock.
#[test]
fn the_search_field_spans_the_dock_and_shows_its_placeholder() {
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let i18n = i18n();
    let dock = 300.0;
    let header = look::filter_field("", &tokens, &i18n);
    let inputs =
        crate::layout_probe::lay_out_inputs::<LibraryMessage>(header, iced::Size::new(dock, 400.0));
    let [field] = inputs.as_slice() else {
        panic!("one search field: {inputs:#?}");
    };
    let placeholder = field.text.clone();
    assert_eq!(placeholder, "Search, try 100n or 0.1u");
    let natural = crate::layout_probe::natural::<LibraryMessage>(
        signex_widgets::text(signex_i18n::UserText::new(placeholder.clone()))
            .size(crate::styles::TypeScale::DEFAULT.body)
            .boxed(),
        &placeholder,
    );
    assert!(
        field.bounds.width >= natural.width,
        "the placeholder fits: {} < {}",
        field.bounds.width,
        natural.width
    );
    assert!(
        field.bounds.width >= dock * 0.75,
        "the field takes the dock width: {}",
        field.bounds.width
    );
}
