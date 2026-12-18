//! What the Parameter Manager lists for its sheets and filter: the part
//! count, the parameter columns and the rows that pass the filter. Derived
//! once per [`ListingKey`] and kept in `DocumentMemos`, so the title bar's
//! subtitle and every layout pass of the table read one listing instead of
//! walking every part and folding every row again (#3740).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use signex_i18n::I18n;
use signex_types::designator::DesignatorStandard;
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};

use super::fields_match_filter;
use crate::app::handlers::parameter_manager::ParameterSheet;
use crate::app::state::Signex;

/// One row that passes the filter: a part of a listed sheet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ListedRow {
    /// Index of the row's sheet in the listed sheets.
    pub sheet: usize,
    /// Index of the part in its sheet's `symbols`.
    pub symbol: usize,
    /// The designator the sheet's canvas draws for the part (#1151).
    pub reference: String,
}

/// The table's listing of a set of sheets under a filter.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParameterListing {
    /// Every listed part, filter or not.
    pub part_count: usize,
    /// The parameter columns: every parameter a listed part carries, sorted.
    pub keys: Vec<String>,
    /// The parts that pass the filter, sheet by sheet in sheet order.
    pub rows: Vec<ListedRow>,
    /// A filter is typed and no part passes it.
    pub is_no_match: bool,
    /// Each listed sheet's path, one shared copy per sheet for the cells'
    /// messages.
    pub sheet_paths: Vec<Arc<Path>>,
}

impl ParameterListing {
    /// The part of `row` among `sheets`, the sheets the listing was made of.
    pub(crate) fn symbol_of<'a>(
        &self,
        sheets: &[ParameterSheet<'a>],
        row: &ListedRow,
    ) -> Option<&'a Symbol> {
        sheets.get(row.sheet)?.doc.symbols.get(row.symbol)
    }
}

/// The listing of `sheets` under `filter`: the parts
/// [`ParameterSheet::listed`] lists, each matched by
/// [`fields_match_filter`] on its drawn reference, value and footprint.
pub(crate) fn derive_listing(
    i18n: &I18n,
    filter: &str,
    sheets: &[ParameterSheet<'_>],
) -> ParameterListing {
    let mut part_count = 0;
    let mut rows = Vec::new();
    for (index, sheet) in sheets.iter().enumerate() {
        // The listed parts run in sheet order, so one cursor over the
        // sheet's symbols finds each part's index.
        let mut at = 0;
        for part in sheet.listed().parts {
            part_count += 1;
            let rest = sheet.doc.symbols.get(at..).unwrap_or_default();
            let Some(offset) = rest.iter().position(|s| std::ptr::eq(s, part.symbol)) else {
                continue;
            };
            let symbol = at + offset;
            at = symbol + 1;
            let sym = part.symbol;
            let fields = [&*part.reference, sym.value.as_str(), sym.footprint.as_str()];
            if fields_match_filter(i18n, filter, fields) {
                rows.push(ListedRow {
                    sheet: index,
                    symbol,
                    reference: part.reference.into_owned(),
                });
            }
        }
    }
    ParameterListing {
        part_count,
        keys: super::parameter_keys(sheets),
        is_no_match: rows.is_empty() && !filter.trim().is_empty(),
        rows,
        sheet_paths: sheets.iter().map(|sheet| Arc::from(sheet.path)).collect(),
    }
}

/// What a listing depends on: the filter, the locale that folds it, and
/// each listed sheet with its content and how its canvas names parts.
#[derive(Debug, Clone)]
pub(crate) struct ListingKey {
    locale: &'static str,
    filter: String,
    /// The closed sheets read for All sheets. Every read replaces the copies
    /// with a new `Arc` and nothing changes them in place, so the same `Arc`
    /// means the same content. A `Weak` keeps the address from being reused
    /// while the key lives, without keeping the copies themselves.
    closed: Weak<ClosedSheets>,
    sheets: Vec<ListedSheetKey>,
}

/// What a [`crate::app::state::ClosedSheetCopies`] points at.
type ClosedSheets = Vec<(PathBuf, SchematicSheet)>;

#[derive(Debug, Clone, PartialEq)]
struct ListedSheetKey {
    path: PathBuf,
    name: String,
    /// The open sheet's revision; `None` for a closed copy (see `closed`).
    revision: Option<u64>,
    placement: Option<InstancePath>,
    standard: Option<DesignatorStandard>,
}

impl PartialEq for ListingKey {
    fn eq(&self, other: &Self) -> bool {
        self.locale == other.locale
            && self.filter == other.filter
            && Weak::ptr_eq(&self.closed, &other.closed)
            && self.sheets == other.sheets
    }
}

impl Signex {
    /// The key of the listing of `sheets` under the table's filter. An open
    /// sheet's revision names one content of it: an edit, an undo or a
    /// reload moves it.
    fn parameter_listing_key(&self, sheets: &[ParameterSheet<'_>]) -> ListingKey {
        parameter_listing_key(self, sheets)
    }

    /// The listing of `sheets` (this app's [`Self::parameter_documents`])
    /// under the table's filter, derived once per key.
    pub(crate) fn parameter_listing(&self, sheets: &[ParameterSheet<'_>]) -> Arc<ParameterListing> {
        parameter_listing(self, sheets)
    }
}

fn parameter_listing_key(app: &Signex, sheets: &[ParameterSheet<'_>]) -> ListingKey {
    let table = &app.ui_state.parameter_table;
    let engines = &app.document_state.engines;
    ListingKey {
        locale: app.ui_state.i18n.locale(),
        filter: table.filter.clone(),
        closed: Arc::downgrade(&table.closed.sheets),
        sheets: (sheets.iter())
            .map(|sheet| ListedSheetKey {
                path: sheet.path.to_path_buf(),
                name: sheet.name.clone(),
                revision: if sheet.is_closed {
                    None
                } else {
                    engines.get(sheet.path).map(|engine| engine.revision())
                },
                placement: sheet.placement.clone(),
                standard: sheet.standard,
            })
            .collect(),
    }
}

fn parameter_listing(app: &Signex, sheets: &[ParameterSheet<'_>]) -> Arc<ParameterListing> {
    let key = app.parameter_listing_key(sheets);
    let filter = &app.ui_state.parameter_table.filter;
    (app.ui_state.document_memos)
        .parameter_listing(key, || derive_listing(&app.ui_state.i18n, filter, sheets))
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
