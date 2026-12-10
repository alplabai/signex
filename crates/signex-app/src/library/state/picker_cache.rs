//! The Place Component picker's list, built once per change instead of once
//! per frame (#1374).
//!
//! `view` must stay cheap and pure, so it only reads this cache. `update`
//! keeps it current through [`LibraryState::sync_view_caches_in`]: the entries
//! (with their case-folded search keys) are rebuilt only when the set of
//! components or the message language changes, and the filtered list only
//! when the query changes.

use super::*;
use crate::library::range_filter::{FilterColumn, RangeFilters, parameter_label, retain_in_range};

/// One component of an open library, with what the picker draws and
/// matches on computed once.
#[derive(Debug, Clone)]
pub struct PickerEntry {
    /// The `.snxlib` the component belongs to; shared by its siblings.
    pub path: Arc<Path>,
    /// The row as listed; its `state` draws as the State column's pill.
    pub summary: ComponentSummary,
    /// The row's parameters, for the range filter. Empty when the library's
    /// tables do not hold the row.
    parameters: signex_library::ParamMap,
    internal_pn_key: String,
    mpn_key: String,
    description_key: String,
}

impl PickerEntry {
    fn new(
        i18n: &signex_i18n::I18n,
        path: &Arc<Path>,
        summary: &ComponentSummary,
        parameters: signex_library::ParamMap,
    ) -> Self {
        Self {
            parameters,
            path: Arc::clone(path),
            summary: summary.clone(),
            internal_pn_key: i18n.fold_for_search(summary.internal_pn.as_str()),
            mpn_key: i18n.fold_for_search(&summary.mpn),
            description_key: i18n.fold_for_search(&summary.description),
        }
    }

    fn matches(&self, needle: &str) -> bool {
        needle.is_empty()
            || self.internal_pn_key.contains(needle)
            || self.mpn_key.contains(needle)
            || self.description_key.contains(needle)
    }
}

/// The picker's rows, with the inputs they were built from.
#[derive(Debug, Clone, Default)]
pub struct PickerRows {
    /// `LibraryState::data_version` the entries were built at.
    entries_at: Option<u64>,
    /// The message locale the entries' keys were folded in.
    built_in: Option<&'static str>,
    entries: Vec<PickerEntry>,
    /// How many distinct libraries the entries come from; built with
    /// `entries`.
    library_count: usize,
    /// The normalised query `visible` was filtered for.
    needle: Option<String>,
    /// The range filters `visible` was filtered with.
    range: Vec<(String, signex_library::RangeFilter)>,
    visible: Vec<usize>,
    /// The parameter columns a range filter can go on; built with
    /// `entries`.
    filter_columns: Vec<FilterColumn>,
    /// Entries each range filter excluded for having no comparable value.
    excluded: std::collections::BTreeMap<String, usize>,
}

impl PickerRows {
    /// The rows matching the current query, in library order.
    pub fn visible(&self) -> impl ExactSizeIterator<Item = &PickerEntry> {
        self.visible.iter().map(|&i| &self.entries[i])
    }

    /// Whether the row `row_id` of the library at `path` is listed under
    /// the current query and range filters.
    pub fn shows(&self, path: &Path, row_id: Uuid) -> bool {
        self.visible()
            .any(|entry| &*entry.path == path && entry.summary.row_id == row_id)
    }

    /// The listed row `step` rows from `from` (↑ is -1, ↓ is +1, mockup row
    /// 129) and its place in the list, stopping at the first and last row.
    /// With no listed row at `from`, ↓ gives the first row and ↑ the last.
    pub fn stepped(
        &self,
        from: Option<(&Path, Uuid)>,
        step: isize,
    ) -> Option<(usize, &PickerEntry)> {
        let last = self.visible.len().checked_sub(1)?;
        let at = from.and_then(|(path, row_id)| {
            self.visible()
                .position(|e| &*e.path == path && e.summary.row_id == row_id)
        });
        let index = match at {
            Some(at) => at.saturating_add_signed(step).min(last),
            None if step < 0 => last,
            None => 0,
        };
        self.visible().nth(index).map(|entry| (index, entry))
    }

    /// The parameter columns a range filter can go on.
    pub(crate) fn filter_columns(&self) -> &[FilterColumn] {
        &self.filter_columns
    }

    /// How many entries each range filter excluded because their cell is
    /// not a measurement in the column's unit.
    pub fn range_excluded(&self) -> &std::collections::BTreeMap<String, usize> {
        &self.excluded
    }

    /// No row matches.
    pub fn is_empty(&self) -> bool {
        self.visible.is_empty()
    }

    /// How many distinct libraries the listed parts come from, whatever
    /// the query; the header's scope note.
    pub fn library_count(&self) -> usize {
        self.library_count
    }

    /// How many parts the open libraries list, whatever the query; the
    /// header's scope note.
    pub fn part_count(&self) -> usize {
        self.entries.len()
    }

    /// Bring the rows up to date with `libraries` at `data_version` and the
    /// picker's `filter`, doing only the work that input change needs.
    pub(super) fn sync(
        &mut self,
        i18n: &signex_i18n::I18n,
        libraries: &[OpenLibrary],
        data_version: u64,
        filter: &str,
        range_filters: &RangeFilters,
    ) {
        let needle = i18n.fold_for_search(filter.trim());
        let range = range_filters.active();
        let entries_stale =
            self.entries_at != Some(data_version) || self.built_in != Some(i18n.locale());
        if entries_stale {
            self.entries = build_entries(i18n, libraries);
            self.library_count = distinct_libraries(&self.entries);
            self.filter_columns = picker_filter_columns(&self.entries);
            self.entries_at = Some(data_version);
            self.built_in = Some(i18n.locale());
            #[cfg(test)]
            counters::ENTRY_BUILDS.with(|c| c.set(c.get() + 1));
        }
        if entries_stale || self.needle.as_deref() != Some(needle.as_str()) || self.range != range {
            let mut visible: Vec<usize> = (0..self.entries.len())
                .filter(|&i| self.entries[i].matches(&needle))
                .collect();
            self.excluded = retain_in_range(&mut visible, &range, |&i, key| {
                self.entries[i].parameters.get(key)
            });
            self.visible = visible;
            self.needle = Some(needle);
            self.range = range;
            #[cfg(test)]
            counters::FILTER_PASSES.with(|c| c.set(c.get() + 1));
        }
    }
}

fn build_entries(i18n: &signex_i18n::I18n, libraries: &[OpenLibrary]) -> Vec<PickerEntry> {
    let mut entries = Vec::new();
    for lib in libraries {
        let path: Arc<Path> = Arc::from(lib.root.as_path());
        let by_id: HashMap<Uuid, &signex_library::ComponentRow> = lib
            .tables
            .values()
            .flatten()
            .map(|r| (r.row_id, r))
            .collect();
        entries.extend(lib.cached_components.iter().map(|summary| {
            let parameters = by_id
                .get(&summary.row_id)
                .map(|r| r.parameters.clone())
                .unwrap_or_default();
            PickerEntry::new(i18n, &path, summary, parameters)
        }));
    }
    entries
}

/// How many distinct `.snxlib` files `entries` come from.
fn distinct_libraries(entries: &[PickerEntry]) -> usize {
    let paths: std::collections::HashSet<&Path> =
        entries.iter().map(|entry| &*entry.path).collect();
    paths.len()
}

/// The parameter keys that hold measurements across the picker's
/// entries, each with the unit most of its cells are in.
fn picker_filter_columns(entries: &[PickerEntry]) -> Vec<FilterColumn> {
    let keys: std::collections::BTreeSet<&String> =
        entries.iter().flat_map(|e| e.parameters.keys()).collect();
    keys.into_iter()
        .filter_map(|key| {
            let unit =
                signex_library::column_unit(entries.iter().filter_map(|e| e.parameters.get(key)))?;
            Some(FilterColumn {
                key: key.clone(),
                label: parameter_label(key),
                unit,
            })
        })
        .collect()
}

impl LibraryState {
    /// Record that an open library's rows, prices or set of libraries
    /// changed, so caches derived from them rebuild at the next
    /// [`Self::sync_view_caches_in`].
    pub fn touch_data(&mut self) {
        self.data_version += 1;
    }

    /// Bring the caches `view` reads up to date. Called from `update`
    /// (`finish_update`, and the picker handlers); cheap when nothing
    /// they depend on changed. The search fold and the sort order follow
    /// `i18n`, so a language change rebuilds what they produced.
    pub fn sync_view_caches_in(&mut self, i18n: &signex_i18n::I18n) {
        let version = self.data_version;
        if let Some(picker) = self.picker.as_mut() {
            picker.rows.sync(
                i18n,
                &self.open_libraries,
                version,
                &picker.filter,
                &picker.range_filters,
            );
        }
        self.sync_panel_rows(i18n);
        self.sync_browser_caches(i18n);
        self.sync_uncommitted();
        if let Some(dialog) = self.import_dialog.as_deref_mut() {
            dialog.sync_search_keys(i18n);
        }
    }

    /// [`Self::sync_view_caches_in`] under en-US.
    #[cfg(test)]
    pub fn sync_view_caches(&mut self) {
        self.sync_view_caches_in(signex_i18n::I18n::en_us_ref());
    }
}

/// Rebuild counts, so a test can tell "recomputed" from "reused".
#[cfg(test)]
pub(crate) mod counters {
    use std::cell::Cell;

    thread_local! {
        pub static ENTRY_BUILDS: Cell<usize> = const { Cell::new(0) };
        pub static FILTER_PASSES: Cell<usize> = const { Cell::new(0) };
    }
}
