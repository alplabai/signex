//! What the status bar says of a Library Browser tab (#2262): the active
//! table, how many of its rows the search and filters leave, and whether a
//! filter is on. The counts are the grid's own, from the same view cache.

use signex_i18n::I18n;

use super::super::state::{LibraryBrowserState, LibraryState, LifecycleFilter, OpenLibrary};
use super::view_cache::{BrowserViewCache, active_table};

/// A Library Browser's state, for its status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrowserStatus {
    /// The table the grid shows.
    pub table: String,
    /// Its rows the search and filters leave.
    pub shown: usize,
    /// All its rows.
    pub total: usize,
    /// A search, a lifecycle filter other than the default, a class or a
    /// range filter is on.
    pub filtered: bool,
}

/// The state of `browser` on `lib`. A stale view cache (a path that skipped
/// the sync) is recomputed for this call only, as the grid does.
pub(crate) fn browser_status(
    library_state: &LibraryState,
    lib: &OpenLibrary,
    browser: &LibraryBrowserState,
    i18n: &I18n,
) -> BrowserStatus {
    let table = active_table(lib, browser);
    let total = lib.tables.get(table).map_or(0, Vec::len);
    let fresh = browser.view_cache.as_ref().filter(|cache| {
        cache.matches_in(
            i18n,
            library_state.data_version,
            library_state.clock,
            table,
            browser,
        )
    });
    let shown = match fresh {
        Some(cache) => cache.visible.len(),
        None => BrowserViewCache::build_in(
            i18n,
            lib,
            &library_state.template_registry,
            library_state.clock,
            library_state.data_version,
            browser,
        )
        .visible
        .len(),
    };
    BrowserStatus {
        table: table.to_owned(),
        shown,
        total,
        filtered: is_filtered(browser),
    }
}

fn is_filtered(browser: &LibraryBrowserState) -> bool {
    !browser.search.trim().is_empty()
        || browser.lifecycle_filter != LifecycleFilter::default()
        || browser.class_filter.is_some()
        || !browser.range_filters.is_empty()
}
