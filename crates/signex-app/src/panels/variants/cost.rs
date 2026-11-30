//! What a variant's fitted parts cost per board (#3153), priced from the
//! BOM's price book at the board quantity: each part number is bought for
//! the whole build (at least the minimum order) at that quantity's break,
//! and the sum is divided over the boards. Parts priced in more than one
//! currency are not added up: the line says "mixed" (Caner, 2026-11-30).

// TODO(p23 integration): use U1's shared cost (signex-output
// `variant_fit/compare.rs`, #3136) and drop this copy.

use std::collections::BTreeMap;

use signex_output::VariantMatrix;
use signex_output::bom::{PriceBook, mpn_key, price_of};
use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::MPN_FIELDS;

/// A variant's cost per board.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantCost {
    /// Every priced part is in `currency`. `unpriced` fitted parts have no
    /// part number or no cached price and are not counted.
    Known {
        currency: String,
        per_board: f64,
        unpriced: usize,
    },
    /// The priced parts are in more than one currency.
    Mixed,
    /// No fitted part has a cached price.
    NoPrice,
}

/// What `variant` (`None` is Base) costs per board when `boards` boards are
/// built, from `book`; `matrix` has the variant settings laid over it
/// (`VariantMatrix::with_settings`). `None` when `matrix` has no column
/// for the variant.
pub fn variant_cost(
    matrix: &VariantMatrix,
    settings: &VariantSettings,
    variant: Option<&str>,
    book: &PriceBook,
    boards: u32,
) -> Option<VariantCost> {
    let column = matrix.column(variant)?;
    let boards = boards.max(1);
    let mut per_part_number: BTreeMap<String, u32> = BTreeMap::new();
    let mut unpriced = 0usize;
    for row in &matrix.rows {
        if !row.fitted.get(column).copied().unwrap_or(false) {
            continue;
        }
        let placed = PlacedPart::new(&row.designator, row.link.as_ref());
        let own = settings
            .part(variant, placed)
            .and_then(|part| part_number(part.parameters.iter()));
        match own.or_else(|| part_number(row.parameters.iter().map(|(k, v)| (k, v)))) {
            Some(mpn) => *per_part_number.entry(mpn_key(mpn)).or_insert(0) += 1,
            None => unpriced += 1,
        }
    }
    let mut totals: BTreeMap<String, f64> = BTreeMap::new();
    for (key, count) in per_part_number {
        let bought = count.saturating_mul(boards);
        let price = book
            .by_mpn
            .get(&key)
            .and_then(|quotes| quotes.first())
            .and_then(|quote| price_of(quote, bought));
        match price {
            Some(price) => {
                let currency = price.currency.trim().to_uppercase();
                *totals.entry(currency).or_insert(0.0) += price.extended_price;
            }
            None => unpriced += count as usize,
        }
    }
    let mut totals = totals.into_iter();
    Some(match (totals.next(), totals.next()) {
        (None, _) => VariantCost::NoPrice,
        (Some((currency, total)), None) => VariantCost::Known {
            currency,
            per_board: total / f64::from(boards),
            unpriced,
        },
        (Some(_), Some(_)) => VariantCost::Mixed,
    })
}

/// The part number among `fields`, by the BOM's MPN field names in their
/// order; `None` when none is set.
pub(super) fn part_number<'f>(
    fields: impl Iterator<Item = (&'f String, &'f String)> + Clone,
) -> Option<&'f str> {
    MPN_FIELDS.iter().find_map(|wanted| {
        fields
            .clone()
            .find(|(name, value)| name.eq_ignore_ascii_case(wanted) && !value.trim().is_empty())
            .map(|(_, value)| value.trim())
    })
}
