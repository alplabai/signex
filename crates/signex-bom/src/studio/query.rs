//! Filter and sort of the BOM Studio lines: the chips, the text box and the
//! column headers.

use std::cmp::Ordering;

use signex_types::designator::compare_references;

use super::{StudioColumn, StudioLine};

/// The state chips above the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioFilter {
    #[default]
    All,
    Issues,
    NoPrice,
    Dnp,
}

impl StudioFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Issues, Self::NoPrice, Self::Dnp];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Issues => "Issues",
            Self::NoPrice => "No price",
            Self::Dnp => "DNP",
        }
    }

    pub fn matches(self, line: &StudioLine) -> bool {
        match self {
            Self::All => true,
            Self::Issues => !line.issues.is_empty(),
            Self::NoPrice => !line.dnp && line.unit_price.is_none(),
            Self::Dnp => line.dnp,
        }
    }
}

/// The numbers on the chips, over every line (the text box does not change
/// them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FilterCounts {
    pub all: usize,
    pub issues: usize,
    pub no_price: usize,
    pub dnp: usize,
}

impl FilterCounts {
    pub fn of(self, filter: StudioFilter) -> usize {
        match filter {
            StudioFilter::All => self.all,
            StudioFilter::Issues => self.issues,
            StudioFilter::NoPrice => self.no_price,
            StudioFilter::Dnp => self.dnp,
        }
    }
}

pub(super) fn count(lines: &[StudioLine]) -> FilterCounts {
    let n = |filter: StudioFilter| lines.iter().filter(|l| filter.matches(l)).count();
    FilterCounts {
        all: n(StudioFilter::All),
        issues: n(StudioFilter::Issues),
        no_price: n(StudioFilter::NoPrice),
        dnp: n(StudioFilter::Dnp),
    }
}

/// A header sort: one column, up or down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioSort {
    pub column: StudioColumn,
    pub descending: bool,
}

/// What the table shows: a chip, the text box and the sort. The default is
/// every line sorted by Designators, ascending, as the mockup opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioQuery {
    pub filter: StudioFilter,
    pub text: String,
    pub sort: StudioSort,
}

impl Default for StudioQuery {
    fn default() -> Self {
        Self {
            filter: StudioFilter::All,
            text: String::new(),
            sort: StudioSort {
                column: StudioColumn::Designators,
                descending: false,
            },
        }
    }
}

/// Whether `line` holds `needle` (already lower-cased) in its value,
/// designators, MPN, manufacturer or description.
fn text_matches(line: &StudioLine, needle: &str) -> bool {
    let holds = |text: &str| text.to_lowercase().contains(needle);
    holds(&line.value)
        || line.designators.iter().any(|d| holds(d))
        || holds(&line.designators.join(", "))
        || line.mpn.as_deref().is_some_and(holds)
        || line.manufacturer.as_deref().is_some_and(holds)
        || holds(&line.description)
}

/// The lines `query` shows, in order. The sort is stable in both
/// directions: lines that tie keep their table order.
pub(super) fn select<'a>(lines: &'a [StudioLine], query: &StudioQuery) -> Vec<&'a StudioLine> {
    let needle = query.text.trim().to_lowercase();
    let mut shown: Vec<&StudioLine> = lines
        .iter()
        .filter(|line| query.filter.matches(line))
        .filter(|line| needle.is_empty() || text_matches(line, &needle))
        .collect();
    shown.sort_by(|a, b| {
        let order = compare(&query.sort.column, a, b);
        if query.sort.descending {
            order.reverse()
        } else {
            order
        }
    });
    shown
}

fn natural(a: &str, b: &str) -> Ordering {
    compare_references(a, b)
}

fn natural_opt(a: &Option<String>, b: &Option<String>) -> Ordering {
    natural(a.as_deref().unwrap_or(""), b.as_deref().unwrap_or(""))
}

/// A missing price sorts before every price.
fn price(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        (a, b) => a.is_some().cmp(&b.is_some()),
    }
}

fn compare(column: &StudioColumn, a: &StudioLine, b: &StudioLine) -> Ordering {
    match column {
        StudioColumn::Index => a.index.cmp(&b.index),
        StudioColumn::Value => natural(&a.value, &b.value),
        StudioColumn::Designators => natural(&a.designators.join(", "), &b.designators.join(", ")),
        StudioColumn::Qty => a.per_board.cmp(&b.per_board),
        StudioColumn::Footprint => natural(&a.footprint, &b.footprint),
        StudioColumn::Mpn => natural_opt(&a.mpn, &b.mpn),
        StudioColumn::Manufacturer => natural_opt(&a.manufacturer, &b.manufacturer),
        StudioColumn::Description => natural(&a.description, &b.description),
        StudioColumn::Supplier => natural_opt(&a.supplier, &b.supplier),
        StudioColumn::SupplierPn => natural_opt(&a.supplier_pn, &b.supplier_pn),
        StudioColumn::UnitPrice => price(a.unit_price, b.unit_price),
        StudioColumn::LineTotal => price(a.line_total, b.line_total),
        StudioColumn::Stock => a.stock.cmp(&b.stock),
        StudioColumn::BuyQty => a.buy_qty.cmp(&b.buy_qty),
        StudioColumn::PriceAge => natural_opt(&a.price_age, &b.price_age),
        // Extension point (compare mode): sort by that supplier's price at
        // the build quantity once lines carry every supplier's offer.
        StudioColumn::PerSupplier(_) => Ordering::Equal,
        // Lines with issues first when ascending.
        StudioColumn::Status => a.issues.is_empty().cmp(&b.issues.is_empty()),
    }
}
