//! A table cell, group line or Details value as text. A value that is not
//! set is `None`: the caller draws its "Not set" look. A min-to-max pair
//! with one end set shows that end as "≥ low" or "≤ high" (Caner,
//! 2026-11-27); it still sorts, groups and filters as not set.

use signex_i18n::{I18n, ids};
use signex_library::components_view::{CellText, CellValue, RowFacts, column_value};
use signex_library::templates::{ColumnKey, ParameterTemplate};
use signex_library::{ComponentRow, LifecycleState};
use signex_types::quantity::{ValueStyle, format_quantity};

use crate::panels::components_panel::lifecycle_words::lifecycle_words;

/// `value` as text; `None` when it is not set.
pub fn shown(value: &CellValue, i18n: &I18n) -> Option<String> {
    match value.display(ValueStyle::Engineering) {
        CellText::Missing => None,
        CellText::Plain(text) => Some(text),
        CellText::Range { low, high } => Some(i18n.message_plain(
            ids::PANELS_COMPONENTS_RANGE,
            &[("low", low.as_str().into()), ("high", high.as_str().into())],
        )),
    }
}

/// A lifecycle state's word (#1297): Active, NRND, EOL, Draft, In review.
fn lifecycle_text(state: LifecycleState, i18n: &I18n) -> String {
    i18n.message_plain(lifecycle_words(Some(state)).0, &[])
}

/// A group line's value as text: [`shown`], except that a Lifecycle group
/// holds the state's key, which reads as its word.
pub fn group_shown(column: &ColumnKey, value: &CellValue, i18n: &I18n) -> Option<String> {
    if *column == ColumnKey::Lifecycle
        && let CellValue::Text(key) = value
        && let Some(state) = LifecycleState::ALL
            .into_iter()
            .find(|s| s.as_str() == key.as_str())
    {
        return Some(lifecycle_text(state, i18n));
    }
    shown(value, i18n)
}

/// The text `row` shows in `column`; `None` when not set.
pub fn cell_text(
    row: &ComponentRow,
    facts: &RowFacts,
    template: Option<&ParameterTemplate>,
    column: &ColumnKey,
    i18n: &I18n,
) -> Option<String> {
    if *column == ColumnKey::Lifecycle {
        return Some(lifecycle_text(row.state, i18n));
    }
    let value = column_value(row, facts, template, column);
    if value.is_missing() {
        return column
            .param_name()
            .and_then(|name| half_set(row, template, name, i18n));
    }
    shown(&value, i18n)
}

/// A min-to-max pair named `name` with exactly one end set, as "≥ low" or
/// "≤ high"; `None` for anything else.
pub fn half_set(
    row: &ComponentRow,
    template: Option<&ParameterTemplate>,
    name: &str,
    i18n: &I18n,
) -> Option<String> {
    let slot = template?.range(name)?;
    let end = |param: &str| row.parameters.get(param).and_then(|v| v.as_quantity());
    let (id, q) = match (end(&slot.min), end(&slot.max)) {
        (Some(low), None) => (ids::PANELS_COMPONENTS_AT_LEAST, low),
        (None, Some(high)) => (ids::PANELS_COMPONENTS_AT_MOST, high),
        _ => return None,
    };
    let value = format_quantity(&q, ValueStyle::Engineering, false);
    Some(i18n.message_plain(id, &[("value", value.as_str().into())]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::components_panel::tests::fixture_row;

    /// #1297: the Lifecycle cell words the row's state, never leaves it
    /// unset, and a Lifecycle group line words the state's key.
    #[test]
    fn the_lifecycle_cell_words_the_state() {
        let en = I18n::en_us();
        let mut row = fixture_row("R1", "", "Mfr");
        let facts = RowFacts::default();
        for (state, word) in [
            (LifecycleState::Released, "Active"),
            (LifecycleState::Deprecated, "NRND"),
            (LifecycleState::Obsolete, "EOL"),
            (LifecycleState::Draft, "Draft"),
            (LifecycleState::InReview, "In review"),
        ] {
            row.state = state;
            let cell = cell_text(&row, &facts, None, &ColumnKey::Lifecycle, &en);
            assert_eq!(cell.as_deref(), Some(word), "{state:?}");
            let group = column_value(&row, &facts, None, &ColumnKey::Lifecycle);
            assert_eq!(
                group_shown(&ColumnKey::Lifecycle, &group, &en).as_deref(),
                Some(word),
                "{state:?}"
            );
        }
    }
}
