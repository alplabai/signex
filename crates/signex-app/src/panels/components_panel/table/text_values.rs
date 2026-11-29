//! The text columns a value chip can go on (mockup row 52): Manufacturer
//! and the category's text parameters, each with the values its parts hold
//! and how many parts hold each. Built with the base rows, so the Filter
//! popover only reads it.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use signex_i18n::I18n;
use signex_library::components_view::{CellValue, column_value};
use signex_library::templates::ColumnKey;

use super::cache::TableRow;
use super::state::ComponentsTable;
use super::templates::RowTemplates;
use crate::library::state::OpenLibrary;

/// One value of a text column: the chip key (`CellValue::text_chip_key`,
/// `""` for no value), its first spelling, and how many parts hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextValue {
    pub key: String,
    pub label: String,
    pub count: usize,
}

/// A text column with its values, "Not set" last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextColumn {
    pub column: ColumnKey,
    pub values: Vec<TextValue>,
}

/// Drop the picked chips of the category shown that its rebuilt rows no
/// longer hold (a value edited away, a column no row has text in): a pick
/// nobody can see would keep filtering. A column left with no chip has no
/// entry.
pub(super) fn drop_stale_picks(table: &mut ComponentsTable) {
    if table.filters().is_none_or(|f| f.text.is_empty()) {
        return;
    }
    let held: BTreeMap<&str, BTreeSet<&str>> = table
        .cache
        .text_columns
        .iter()
        .map(|c| {
            let keys = c.values.iter().map(|v| v.key.as_str()).collect();
            (c.column.as_str(), keys)
        })
        .collect();
    let kept: BTreeMap<String, BTreeSet<String>> = table
        .filters()
        .map(|f| &f.text)
        .into_iter()
        .flatten()
        .filter_map(|(column, chips)| {
            let have = held.get(column.as_str())?;
            let chips: BTreeSet<String> = chips
                .iter()
                .filter(|k| have.contains(k.as_str()))
                .cloned()
                .collect();
            (!chips.is_empty()).then(|| (column.clone(), chips))
        })
        .collect();
    table.filters_mut().text = kept;
}

/// Whether a chip can go on `column`: part number, description, symbol and
/// footprint names (unique or near-unique per part, left out of the
/// mockup's chips), stock and price are not offered; a min-to-max
/// parameter is a range and a measurement is measured, neither is text.
fn is_chip_candidate(column: &ColumnKey, templates: &RowTemplates) -> bool {
    match column {
        ColumnKey::Manufacturer => true,
        ColumnKey::Param(name) => !templates.is_range(name) && !templates.is_measured(name),
        _ => false,
    }
}

/// The text columns among `offered`, in that order, with the values of
/// `base`. A column none of whose cells holds text is left out.
pub(super) fn text_columns(
    offered: &[ColumnKey],
    base: &[TableRow],
    libraries: &[OpenLibrary],
    templates: &RowTemplates,
    i18n: &I18n,
) -> Vec<TextColumn> {
    offered
        .iter()
        .filter(|column| is_chip_candidate(column, templates))
        .filter_map(|column| {
            // key -> (first spelling, parts)
            let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
            let mut any_text = false;
            for r in base {
                let Some(row) = r.row(libraries) else {
                    continue;
                };
                let cell = column_value(row, &r.facts, templates.get(r.template), column);
                let Some(key) = cell.text_chip_key() else {
                    continue;
                };
                let label = match &cell {
                    CellValue::Text(s) => {
                        any_text = true;
                        s.trim().to_owned()
                    }
                    _ => String::new(),
                };
                seen.entry(key).or_insert((label, 0)).1 += 1;
            }
            if !any_text {
                return None;
            }
            let mut values: Vec<TextValue> = seen
                .into_iter()
                .map(|(key, (label, count))| TextValue { key, label, count })
                .collect();
            values.sort_by(|a, b| match (a.key.is_empty(), b.key.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => i18n.compare_for_display(&a.label, &b.label),
            });
            Some(TextColumn {
                column: column.clone(),
                values,
            })
        })
        .collect()
}
