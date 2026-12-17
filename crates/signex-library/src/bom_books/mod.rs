//! The BOM's library columns from library rows: the cached prices (#1023)
//! and the lifecycle words (#1297).
//!
//! The GUI hands in the rows of its open libraries and `signex-batch` those
//! of the libraries a project declares, both as [`BomLibrary`] views, so the
//! two build the same [`PriceBook`] and [`LifecycleBook`] from the same rows
//! (#3639). Nothing here reads a file: a row's cached prices are already in
//! the view.
//!
//! A placed symbol links to its row by `(library_id, row_id)`; a part placed
//! without that link is matched by MPN instead.

mod rows;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use signex_bom::{LifecycleBook, PriceBook, PriceQuote, library_row_key, mpn_key};
use uuid::Uuid;

use crate::component::ComponentRow;
use crate::pricing::{RowPricing, age_label, current_pricing};

pub use rows::LibraryRows;

/// One library as the BOM sees it: its rows by table and the cached prices
/// by row.
#[derive(Debug, Clone, Copy)]
pub struct BomLibrary<'a> {
    pub library_id: Uuid,
    pub tables: &'a HashMap<String, Vec<ComponentRow>>,
    pub pricing: &'a HashMap<Uuid, RowPricing>,
}

impl<'a> BomLibrary<'a> {
    /// The rows in the one fixed order every book uses: tables by name, rows
    /// in table order.
    fn rows(&self) -> Vec<&'a ComponentRow> {
        let mut tables: Vec<_> = self.tables.iter().collect();
        tables.sort_by(|a, b| a.0.cmp(b.0));
        tables.into_iter().flat_map(|(_, rows)| rows).collect()
    }

    fn is_allowed(&self, allowed: Option<&HashSet<Uuid>>) -> bool {
        allowed.is_none_or(|ids| ids.contains(&self.library_id))
    }
}

/// The cached quotes of every row of every library in `libraries`, each
/// row's quotes in its listing order (the first is the one the BOM uses, as
/// the library browser shows it). A price whose SKU no longer matches the
/// row's listing is left out, as everywhere else. For an MPN listed by more
/// than one row, the first row in a fixed order wins: libraries in the order
/// given (so only as stable as that order), tables by name, rows in table
/// order. `allowed` limits the libraries to those whose id it holds; `None`
/// is every library (#3571: an agent's scope). Prices age against `now`.
pub fn price_book(
    libraries: &[BomLibrary<'_>],
    allowed: Option<&HashSet<Uuid>>,
    now: DateTime<Utc>,
) -> PriceBook {
    let mut book = PriceBook::default();
    for library in libraries.iter().filter(|l| l.is_allowed(allowed)) {
        for row in library.rows() {
            let quotes = row_quotes(row, library.pricing, now);
            if quotes.is_empty() {
                continue;
            }
            let mpn = mpn_key(&row.primary_mpn.mpn);
            if !mpn.is_empty() {
                book.by_mpn.entry(mpn).or_insert_with(|| quotes.clone());
            }
            book.by_row.insert(
                library_row_key(&library.library_id.to_string(), &row.row_id.to_string()),
                quotes,
            );
        }
    }
    book
}

/// The lifecycle word of every row of every library in `libraries` (#1297),
/// found the way the prices are: by `(library_id, row_id)`, and by MPN for a
/// part placed without the link (the first row wins, in the order of
/// [`price_book`]). `allowed` limits the libraries as there.
pub fn lifecycle_book(
    libraries: &[BomLibrary<'_>],
    allowed: Option<&HashSet<Uuid>>,
) -> LifecycleBook {
    let mut book = LifecycleBook::default();
    for library in libraries.iter().filter(|l| l.is_allowed(allowed)) {
        for row in library.rows() {
            let word = row.state.bom_word().to_string();
            let mpn = mpn_key(&row.primary_mpn.mpn);
            if !mpn.is_empty() {
                book.by_mpn.entry(mpn).or_insert_with(|| word.clone());
            }
            book.by_row.insert(
                library_row_key(&library.library_id.to_string(), &row.row_id.to_string()),
                word,
            );
        }
    }
    book
}

/// The cached quotes of `row`, in its listing order, from its library's
/// `pricing`; empty when none is cached. What the BOM prices a row from, and
/// what `search_parts` answers (#1297).
pub fn row_quotes(
    row: &ComponentRow,
    pricing: &HashMap<Uuid, RowPricing>,
    now: DateTime<Utc>,
) -> Vec<PriceQuote> {
    let Some(cached) = pricing.get(&row.row_id) else {
        return Vec::new();
    };
    current_pricing(row, cached)
        .into_iter()
        .map(|(distributor, price)| PriceQuote {
            distributor: distributor.to_string(),
            currency: price.currency.clone(),
            stock: price.stock,
            breaks: price.breaks.iter().map(|b| (b.qty, b.unit_price)).collect(),
            age: age_label(price.age(now)),
        })
        .collect()
}
