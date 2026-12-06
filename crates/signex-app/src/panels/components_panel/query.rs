//! What the Components panel shows of its value-aware search (mockup row
//! 52): the info line of what each bare number matched. The search words
//! are `library::search_words`.

use std::collections::BTreeMap;

use signex_types::quantity::{Quantity, ValueStyle, format_quantity};

use crate::library::search_words::{SearchKeys, SearchQuery};

/// What one bare-number word caught: each displayed value with its part
/// count, ascending, then the parts it matched by name only.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MatchLine {
    pub word: String,
    pub values: Vec<(String, usize)>,
    pub by_name: usize,
}

/// The summary lines of `query` over the parts it matched.
pub(crate) fn match_summary<'k>(
    query: &SearchQuery,
    matched: impl Iterator<Item = &'k SearchKeys> + Clone,
) -> Vec<MatchLine> {
    query
        .bare_numbers()
        .map(|(word, number)| {
            // (unit token, base bits) keeps one entry per value; the
            // BTreeMap below orders them by unit then base value.
            let mut values: BTreeMap<(String, OrderedBase), (String, usize)> = BTreeMap::new();
            let mut by_name = 0;
            for keys in matched.clone() {
                // A part counts once per value, however many parameters
                // carry it.
                let mut seen: Vec<&Quantity> = Vec::new();
                for q in keys.displayed_hits(number) {
                    if seen.contains(&q) {
                        continue;
                    }
                    seen.push(q);
                    let entry = values
                        .entry((q.unit().token().to_owned(), OrderedBase(q.base())))
                        .or_insert_with(|| (format_quantity(q, ValueStyle::Engineering, false), 0));
                    entry.1 += 1;
                }
                if seen.is_empty() {
                    by_name += 1;
                }
            }
            MatchLine {
                word: word.to_owned(),
                values: values.into_values().collect(),
                by_name,
            }
        })
        .collect()
}

/// A base value ordered by `f64::total_cmp`, as a map key.
#[derive(Debug, Clone, Copy)]
struct OrderedBase(f64);

impl PartialEq for OrderedBase {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for OrderedBase {}

impl PartialOrd for OrderedBase {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedBase {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

#[cfg(test)]
#[path = "query_tests.rs"]
mod tests;
