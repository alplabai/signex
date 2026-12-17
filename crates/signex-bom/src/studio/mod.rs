//! The view model of the BOM Studio tab (mockup #113, #2793): one purchase
//! line per Value + Footprint group with its need, price and issues, the
//! header stats, the filter chips and the sort. Pure data; the tab only
//! draws it.
//!
//! Money stays in the price types of `pricing.rs`: each line total is the
//! cent-rounded `BomPrice::extended_price` and the stats sum those, so a
//! total equals the lines above it. Prices are in one currency, taken from
//! the price book; a quote in another currency is no price here (no
//! conversion).
//!
//! Not here yet (later units): Compare suppliers, pick rules, the sourcing
//! matrix and in-place edits. Their seams: [`StudioColumn::PerSupplier`]
//! (data and sort), [`StudioLine::supplier_pn`] (the cache holds none) and
//! the one quote a line is priced from in [`StudioModel::build`].

mod columns;
mod compare;
mod need;
mod pick;
mod query;
mod sourcing;
#[cfg(test)]
mod sourcing_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::{BomPrice, BomRow, BomTable, PriceBook, line_key, price_of, round_cents};

pub use columns::{Pin, StudioColumn, StudioColumnGroup};
pub use compare::{CompareCell, compare_cells};
pub use need::{Overage, need_label};
pub use pick::{
    ApprovedPart, BulkPick, CellKey, CellQuote, Claims, LinePick, LineSourcing, NextBreak, Offer,
    PickRule, Resolution, approved_parts, book_distributors, pick_cheapest, resolve_picks,
};
pub use query::{FilterCounts, StudioFilter, StudioQuery, StudioSort};
pub use sourcing::{
    CellState, PartFacts, RowFacts, RowFactsBook, SourcedLine, Sourcing, TIERS, rule_from_stored,
    tier_prices,
};

/// The part's manufacturer, in the `custom` fields a row may carry it in.
const MANUFACTURER_FIELDS: [&str; 3] = ["Manufacturer", "Mfr", "MFG"];

/// What the top bar asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioSettings {
    /// Boards in the build; at least one.
    pub build_quantity: u32,
    /// The project's overage, added to every line's need.
    pub overage: Overage,
    /// A line's own overage, by [`line_id`]; it replaces the project's.
    pub line_overage: BTreeMap<String, Overage>,
    /// The currency to price in; `None` takes the first priced line's.
    pub currency: Option<String>,
}

impl Default for StudioSettings {
    fn default() -> Self {
        Self {
            build_quantity: 1,
            overage: Overage::percent(2),
            line_overage: BTreeMap::new(),
            currency: None,
        }
    }
}

/// What is wrong with a line, as the Status column says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioIssue {
    NoMpn,
    NoFootprint,
    /// A line that has an MPN or a library row, and no cached price in the
    /// currency. A line with no MPN says `NoMpn` instead.
    NoPrice,
    /// The quote holds fewer than the line needs (all lines picking the
    /// same part and distributor counted together).
    ShortStock,
    /// The pick is not the preferred MPN (item 10); a status, not a fault.
    Alternate,
    /// The preferred MPN is NRND or EOL (item 9); allowed, never refused.
    PreferredLifecycle,
    /// The line is Fixed on an MPN or distributor that is no longer offered
    /// (#2793). The fixed cell stays saved; nothing is bought until a
    /// person picks again.
    FixedGone,
}

impl StudioIssue {
    pub fn label(self) -> &'static str {
        match self {
            Self::FixedGone => "Fixed pick not offered",
            Self::NoMpn => "No MPN",
            Self::NoFootprint => "No footprint",
            Self::NoPrice => "No price",
            Self::ShortStock => "Short stock",
            Self::Alternate => "Alternate",
            Self::PreferredLifecycle => "Preferred part is NRND/EOL",
        }
    }

    /// Whether the Issues filter counts it: everything but `Alternate`.
    pub fn is_problem(self) -> bool {
        self != Self::Alternate
    }
}

/// One purchase line.
#[derive(Debug, Clone, PartialEq)]
pub struct StudioLine {
    /// The "#" column: 1-based, in table order, kept through a sort.
    pub index: usize,
    /// [`line_id`]: what a per-line overage is stored under.
    pub id: String,
    pub value: String,
    pub designators: Vec<String>,
    /// Fitted parts per board.
    pub per_board: u32,
    pub footprint: String,
    /// The preferred MPN.
    pub mpn: Option<String>,
    /// How many approved alternates the line lists ("+2").
    pub alternates: usize,
    pub manufacturer: Option<String>,
    pub description: String,
    /// The distributor the line is priced from.
    pub supplier: Option<String>,
    /// Not in the price cache yet; always `None` for now.
    pub supplier_pn: Option<String>,
    /// At the break that fits `buy_qty`.
    pub unit_price: Option<f64>,
    /// `unit_price` x `buy_qty`, rounded to cents.
    pub line_total: Option<f64>,
    /// The quantity ordered: `need`, raised to the minimum order.
    pub buy_qty: Option<u32>,
    pub stock: Option<u32>,
    pub price_age: Option<String>,
    pub dnp: bool,
    /// `per_board` x build quantity, before overage.
    pub base_need: u32,
    pub overage: Overage,
    /// Whether `overage` is the line's own, not the project's.
    pub overage_is_override: bool,
    /// `base_need` plus overage, rounded up.
    pub need: u32,
    pub issues: Vec<StudioIssue>,
}

impl StudioLine {
    /// "need 306 (300 + 2 %)".
    pub fn need_label(&self) -> String {
        need_label(self.need, self.base_need, self.overage)
    }

    /// Whether any of the line's issues is a problem (not just `Alternate`).
    pub fn has_problem(&self) -> bool {
        self.issues.iter().any(|issue| issue.is_problem())
    }
}

/// The four header numbers; every field is `None` with no project open.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StudioStats {
    pub lines: Option<usize>,
    /// Fitted parts per board.
    pub parts: Option<u32>,
    /// What one board costs: the total over the build quantity.
    pub per_board: Option<f64>,
    /// What the build costs, in the model's currency.
    pub total: Option<f64>,
}

/// The lines of one project's BOM, priced for one build.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StudioModel {
    pub lines: Vec<StudioLine>,
    /// The currency of every price and total; `None` when nothing is priced
    /// and none was asked.
    pub currency: Option<String>,
    pub build_quantity: u32,
    pub stats: StudioStats,
}

/// What a per-line overage is stored under: the project's line key (the
/// one its alternates use), else the designators.
pub fn line_id(row: &BomRow) -> String {
    line_key(row).unwrap_or_else(|| format!("refs:{}", row.references.join(",")))
}

fn manufacturer_of(row: &BomRow) -> Option<String> {
    MANUFACTURER_FIELDS.iter().find_map(|wanted| {
        row.custom
            .iter()
            .find(|(key, value)| key.eq_ignore_ascii_case(wanted) && !value.trim().is_empty())
            .map(|(_, value)| value.trim().to_string())
    })
}

/// The supplier a part's `Supplier` parameter names: what an edit of the
/// Supplier cell writes, taken before the priced distributor.
fn supplier_of(row: &BomRow) -> Option<String> {
    row.custom
        .iter()
        .find(|(key, value)| key.eq_ignore_ascii_case("Supplier") && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_string())
}

fn same_currency(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl StudioModel {
    /// The tab with no project open: no lines, every stat `None`.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build the lines of `table` (grouped, with `apply_alternates` run) for
    /// `settings`, priced from `book`. `None` is no project open.
    pub fn build(table: Option<&BomTable>, book: &PriceBook, settings: &StudioSettings) -> Self {
        let Some(table) = table else {
            return Self::empty();
        };
        let boards = settings.build_quantity.max(1);
        let needs: Vec<(Overage, bool, u32, u32)> = table
            .rows
            .iter()
            .map(|row| {
                let own = settings.line_overage.get(&line_id(row)).copied();
                let overage = own.unwrap_or(settings.overage);
                let base = row.fitted_qty.saturating_mul(boards);
                (
                    overage,
                    own.is_some(),
                    base,
                    overage.need(row.fitted_qty, boards),
                )
            })
            .collect();
        let mut prices: Vec<Option<BomPrice>> = table
            .rows
            .iter()
            .zip(&needs)
            .map(|(row, (_, _, _, need))| {
                book.quote_for(row).and_then(|quote| price_of(quote, *need))
            })
            .collect();
        let asked = settings.currency.as_deref().map(str::trim);
        let currency = asked
            .filter(|c| !c.is_empty())
            .or_else(|| prices.iter().flatten().next().map(|p| p.currency.as_str()))
            .map(str::to_string);
        if let Some(wanted) = &currency {
            for price in &mut prices {
                if price
                    .as_ref()
                    .is_some_and(|p| !same_currency(&p.currency, wanted))
                {
                    *price = None;
                }
            }
        }
        let lines: Vec<StudioLine> = table
            .rows
            .iter()
            .zip(needs)
            .zip(prices)
            .enumerate()
            .map(
                |(at, ((row, (overage, is_override, base_need, need)), price))| {
                    studio_line(row, at + 1, (overage, is_override, base_need, need), price)
                },
            )
            .collect();
        let total = round_cents(lines.iter().filter_map(|l| l.line_total).sum());
        let stats = StudioStats {
            lines: Some(lines.len()),
            parts: Some(lines.iter().map(|l| l.per_board).sum()),
            per_board: Some(round_cents(total / f64::from(boards))),
            total: Some(total),
        };
        Self {
            lines,
            currency,
            build_quantity: boards,
            stats,
        }
    }

    /// The numbers on the filter chips.
    pub fn counts(&self) -> FilterCounts {
        query::count(&self.lines)
    }

    /// The lines `query` shows, in order.
    pub fn visible(&self, query: &StudioQuery) -> Vec<&StudioLine> {
        query::select(&self.lines, query)
    }
}

fn studio_line(
    row: &BomRow,
    index: usize,
    (overage, overage_is_override, base_need, need): (Overage, bool, u32, u32),
    price: Option<BomPrice>,
) -> StudioLine {
    let mpn = crate::pricing::row_mpn(row).map(str::to_string);
    let dnp = row.fitted_qty == 0 && row.not_fitted_qty > 0;
    let mut issues = Vec::new();
    if !dnp {
        if mpn.is_none() {
            issues.push(StudioIssue::NoMpn);
        }
        if row.footprint.trim().is_empty() {
            issues.push(StudioIssue::NoFootprint);
        }
        let priceable = mpn.is_some() || row.library_row.is_some();
        match &price {
            None if priceable => issues.push(StudioIssue::NoPrice),
            Some(p) if p.stock.is_some_and(|stock| stock < need) => {
                issues.push(StudioIssue::ShortStock);
            }
            _ => {}
        }
    }
    StudioLine {
        index,
        id: line_id(row),
        value: row.value.clone(),
        designators: row.references.clone(),
        per_board: row.fitted_qty,
        footprint: row.footprint.clone(),
        mpn,
        alternates: row.alternates.len(),
        manufacturer: manufacturer_of(row),
        description: row.description.clone(),
        supplier: supplier_of(row).or_else(|| price.as_ref().map(|p| p.distributor.clone())),
        supplier_pn: None,
        unit_price: price.as_ref().map(|p| p.unit_price),
        line_total: price.as_ref().map(|p| p.extended_price),
        buy_qty: price.as_ref().map(|p| p.buy_qty),
        stock: price.as_ref().and_then(|p| p.stock),
        price_age: price.as_ref().map(|p| p.age.clone()),
        dnp,
        base_need,
        overage,
        overage_is_override,
        need,
        issues,
    }
}
