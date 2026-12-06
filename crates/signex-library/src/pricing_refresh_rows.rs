//! Refresh the cached prices of some rows of a library: the part of "Refresh
//! All Pricing" that a BOM Studio tab asks for (#2793).
//!
//! The rows are fetched by [`refresh_pricing_for_rows`], the one fetcher, and
//! written back through [`LibraryAdapter::store_supply`], which saves all
//! prices as one atomic write and one commit. A failed fetch writes nothing
//! for its row: the old cached price and its time stay.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::adapter::{LibraryAdapter, LibraryError};
use crate::component::ComponentRow;
use crate::pricing_refresh::{ClientResult, PricingRefreshReport, refresh_pricing_for_rows};

/// [`crate::refresh_library_pricing`] for the rows `wanted` accepts (given a
/// row's table name and the row). Stores nothing, and commits nothing, when no
/// price was fetched.
pub fn refresh_selected_pricing(
    adapter: &dyn LibraryAdapter,
    wanted: &dyn Fn(&str, &ComponentRow) -> bool,
    resolve: &mut dyn FnMut(&str) -> ClientResult,
    cancel: &AtomicBool,
) -> Result<PricingRefreshReport, LibraryError> {
    let rows: Vec<_> = adapter
        .iter_rows()?
        .into_iter()
        .filter(|(table, row)| wanted(table, row))
        .collect();
    let mut report = refresh_pricing_for_rows(&rows, resolve, cancel);
    // A library closed (or the app quitting) while the walk ran must not be
    // written to afterwards.
    if cancel.load(Ordering::Relaxed) {
        report.cancelled = true;
        report.updates.clear();
        report.alternate_updates.clear();
    }
    // Prices and alternate records go back as one save and one commit.
    let (n, m) = (report.updates.len(), report.alternate_updates.len());
    if n + m > 0 {
        let msg = if m == 0 {
            format!("pricing: refresh {n} cached price(s)")
        } else {
            format!("pricing: refresh {n} cached price(s) and {m} alternate stock record(s)")
        };
        report.store = adapter.store_supply(
            report.updates.clone(),
            report.alternate_updates.clone(),
            cancel,
            &msg,
        )?;
    }
    // The flag may also have been raised inside the store, under the lock.
    let fetched = n + m;
    if report.store.stored == 0 && fetched > 0 && cancel.load(Ordering::SeqCst) {
        report.cancelled = true;
    }
    Ok(report)
}
