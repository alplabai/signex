//! What one board of a variant costs (#3136, mockup row 59 view d): the
//! parts the variant fits, grouped into purchase lines and priced from the
//! BOM's price book at the board quantity, the way `query_bom` prices a build
//! (`signex_bom::priced_bom`), then divided by the boards. Parts priced in
//! more than one currency are not added up: the cost is mixed (Caner,
//! 2026-11-30). A fitted part with no cached price is counted, not guessed.

use std::collections::HashMap;

use serde::Serialize;
use signex_bom::{BomRow, BomTable, BuildOrder, PriceBook, line_key, priced_bom, round_cents};
use signex_types::project::{RequirementEntry, RequirementKind, VariantSettings};

use super::compare::{CompareProblem, parameters_in};
use super::matrix::{VariantMatrix, VariantRow};

/// What one board of a variant costs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VariantCost {
    /// Every priced part is in `currency`: one board costs `per_board` at the
    /// board quantity, rounded to cents. `unpriced` fitted parts have no
    /// cached price and are left out of it.
    Priced {
        per_board: f64,
        currency: String,
        unpriced: usize,
    },
    /// The priced parts are in more than one currency, which are not added
    /// up.
    Mixed { unpriced: usize },
    /// No fitted part has a cached price (or the variant fits none).
    Unpriced { unpriced: usize },
}

impl VariantCost {
    /// What one board costs more than one board of `base`, rounded to
    /// cents (below zero when it costs less); `None` unless both are priced
    /// in full in one currency: a part left out for want of a price would
    /// make the difference wrong.
    pub fn more_than(&self, base: &VariantCost) -> Option<f64> {
        match (self, base) {
            (
                Self::Priced {
                    per_board,
                    currency,
                    unpriced: 0,
                },
                Self::Priced {
                    per_board: base_per_board,
                    currency: base_currency,
                    unpriced: 0,
                },
            ) if currency.trim().eq_ignore_ascii_case(base_currency.trim()) => {
                Some(round_cents(per_board - base_per_board))
            }
            _ => None,
        }
    }
}

impl VariantMatrix {
    /// What one board of `variant` (`None` or Base's name is Base) costs when
    /// `boards` boards are built (at least one), its parts read from this
    /// matrix with `settings` laid over it and priced from `book`.
    pub fn cost(
        &self,
        settings: &VariantSettings,
        variant: Option<&str>,
        book: &PriceBook,
        boards: u32,
    ) -> Result<VariantCost, CompareProblem> {
        let column = self.read_column(variant)?;
        let name = self.column_name(column);
        let shown = self.with_settings(settings);
        let mut lines = PurchaseLines::default();
        for row in &shown.rows {
            if row.fitted.get(column).copied().unwrap_or(false) {
                lines.add(row, settings, &name);
            }
        }
        let boards = boards.max(1);
        let order = BuildOrder {
            quantity: boards,
            currency: None,
        };
        let priced = priced_bom(&lines.table, book, &[], order);
        let unpriced = priced
            .lines
            .iter()
            .filter(|line| line.price.is_none())
            .map(|line| line.designators.len())
            .sum();
        let mut totals = priced.totals.into_iter();
        Ok(match (totals.next(), totals.next()) {
            (None, _) => VariantCost::Unpriced { unpriced },
            (Some((currency, total)), None) => VariantCost::Priced {
                per_board: round_cents(total / f64::from(boards)),
                currency,
                unpriced,
            },
            (Some(_), Some(_)) => VariantCost::Mixed { unpriced },
        })
    }
}

/// The fitted parts grouped as the BOM buys them: one line per library row
/// or MPN (`signex_bom::line_key`); a part with neither is a line of its own.
#[derive(Default)]
struct PurchaseLines {
    table: BomTable,
    by_key: HashMap<String, usize>,
}

impl PurchaseLines {
    fn add(&mut self, row: &VariantRow, settings: &VariantSettings, variant: &str) {
        let part = BomRow {
            references: vec![row.designator.clone()],
            qty: 1,
            fitted_qty: 1,
            library_row: row.library_row.clone(),
            custom: parameters_in(row, settings, variant),
            ..BomRow::default()
        };
        let Some(key) = line_key(&part) else {
            self.table.rows.push(part);
            return;
        };
        match self.by_key.get(&key) {
            Some(&at) => {
                let line = &mut self.table.rows[at];
                line.references.push(row.designator.clone());
                line.qty += 1;
                line.fitted_qty += 1;
            }
            None => {
                self.by_key.insert(key, self.table.rows.len());
                self.table.rows.push(part);
            }
        }
    }
}

/// The board quantity a project's costs are priced at: the quantity of its
/// first enabled BOM cost requirement, else one board.
pub fn board_quantity(requirements: &[RequirementEntry]) -> u32 {
    requirements
        .iter()
        .filter_map(RequirementEntry::requirement)
        .filter(|requirement| requirement.enabled)
        .find_map(|requirement| match &requirement.kind {
            RequirementKind::BomCost { quantity, .. } => Some((*quantity).max(1)),
            _ => None,
        })
        .unwrap_or(1)
}
