//! The wires of a sheet by the row or column they run along, so "which wire
//! passes through this point" reads one line, not the sheet; and "does any"
//! is answered from the line's sorted spans without listing a wire (#3946).

use std::collections::BTreeMap;

use signex_net::{point_on_segment, pt_key, uf::Key};
use signex_types::schematic::Wire;

/// Whether `k` lies on `wire` and is not one of its ends.
pub(super) fn strictly_inside(k: Key, wire: &Wire) -> bool {
    let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
    k != a && k != b && point_on_segment(k, a, b)
}

/// The spans `(low, high)` of the wires along one line, sorted by `low`,
/// with the highest `high` up to each one.
#[derive(Debug, Default)]
struct Spans {
    lows: Vec<i64>,
    reach: Vec<i64>,
}

impl Spans {
    fn of(mut spans: Vec<(i64, i64)>) -> Self {
        spans.sort_unstable();
        let lows = spans.iter().map(|(low, _)| *low).collect();
        let reach = (spans.iter())
            .scan(i64::MIN, |far, (_, high)| {
                *far = (*far).max(*high);
                Some(*far)
            })
            .collect();
        Self { lows, reach }
    }

    /// Whether a span holds `x` strictly between its ends: of the spans that
    /// start before `x`, the one reaching furthest goes past it.
    fn holds_strictly(&self, x: i64) -> bool {
        let before = self.lows.partition_point(|low| *low < x);
        before > 0 && self.reach[before - 1] > x
    }
}

/// The span of a wire along its line: its two ends' coordinate on it.
fn span(a: i64, b: i64) -> (i64, i64) {
    (a.min(b), a.max(b))
}

pub(super) struct WireLines<'a> {
    rows: BTreeMap<i64, Vec<&'a Wire>>,
    columns: BTreeMap<i64, Vec<&'a Wire>>,
    slanted: Vec<&'a Wire>,
    row_spans: BTreeMap<i64, Spans>,
    column_spans: BTreeMap<i64, Spans>,
}

impl<'a> WireLines<'a> {
    pub(super) fn of(wires: &'a [Wire]) -> Self {
        let mut rows: BTreeMap<i64, Vec<&'a Wire>> = BTreeMap::new();
        let mut columns: BTreeMap<i64, Vec<&'a Wire>> = BTreeMap::new();
        let mut slanted = Vec::new();
        let mut row_spans: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
        let mut column_spans: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
        for wire in wires {
            let (a, b) = (pt_key(&wire.start), pt_key(&wire.end));
            if a.1 == b.1 {
                rows.entry(a.1).or_default().push(wire);
                row_spans.entry(a.1).or_default().push(span(a.0, b.0));
            } else if a.0 == b.0 {
                columns.entry(a.0).or_default().push(wire);
                column_spans.entry(a.0).or_default().push(span(a.1, b.1));
            } else {
                slanted.push(wire);
            }
        }
        let sorted = |spans: BTreeMap<i64, Vec<(i64, i64)>>| {
            (spans.into_iter())
                .map(|(line, spans)| (line, Spans::of(spans)))
                .collect()
        };
        Self {
            rows,
            columns,
            slanted,
            row_spans: sorted(row_spans),
            column_spans: sorted(column_spans),
        }
    }

    /// The wires that pass through `k` with neither end there: the row's,
    /// then the column's, then the slanted ones, each in sheet order.
    pub(super) fn through(&self, k: Key) -> Vec<&'a Wire> {
        let row = self.rows.get(&k.1).into_iter().flatten();
        let column = self.columns.get(&k.0).into_iter().flatten();
        row.chain(column)
            .chain(self.slanted.iter())
            .filter(|wire| strictly_inside(k, wire))
            .copied()
            .collect()
    }

    /// Whether any wire passes through `k` with neither end there: exactly
    /// `!self.through(k).is_empty()`, without listing the wires. A row wire
    /// holds `k` strictly when `k` lies strictly between its ends' x, a
    /// column wire likewise in y; slanted wires are tested one by one.
    pub(super) fn passes_strictly_through(&self, k: Key) -> bool {
        (self.row_spans.get(&k.1)).is_some_and(|spans| spans.holds_strictly(k.0))
            || (self.column_spans.get(&k.0)).is_some_and(|spans| spans.holds_strictly(k.1))
            || self.slanted.iter().any(|wire| strictly_inside(k, wire))
    }
}

#[cfg(test)]
#[path = "wire_lines_tests.rs"]
mod tests;
