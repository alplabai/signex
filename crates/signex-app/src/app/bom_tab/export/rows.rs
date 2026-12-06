//! The rows of a CSV or XLSX of BOM Studio: the tab's shown columns, in the
//! table's order, for the lines its filter and sort show, written by the
//! BOM writers of signex-output (their quoting and formula guard).
//!
//! Every cell is text, written as the table writes it (a price to three
//! places, a total to two, the currency in the heading); a number the table
//! shows as a dash is an empty cell. The Status cell lists every issue of
//! the line. A column of the file is a [`BomColumn::Custom`] named by its
//! heading, which the writers read from the row's `custom` map.

use std::collections::BTreeMap;

use signex_i18n::{I18n, ids};
use signex_output::bom::studio::{StudioColumn, StudioIssue, StudioLine};
use signex_output::bom::{BomColumn, BomError, BomRow, BomTable};

use super::approved::{ApprovedBook, approved_in};
use super::state::Alternates;
use crate::app::bom_tab::state::BomStudioTab;
use crate::app::bom_tab::view::text as words;

/// One approved MPN of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    pub mpn: String,
    pub manufacturer: Option<String>,
}

/// The preferred MPN of `line`, the start of its approved list. The
/// alternates come from the project (`approved.rs`).
pub(super) fn approved_of(line: &StudioLine) -> Vec<Approved> {
    line.mpn
        .iter()
        .map(|mpn| Approved {
            mpn: mpn.clone(),
            manufacturer: line.manufacturer.clone(),
        })
        .collect()
}

/// A table and its columns, ready for a writer.
#[derive(Debug, Clone)]
pub struct Sheet {
    pub columns: Vec<BomColumn>,
    pub table: BomTable,
}

impl Sheet {
    pub fn csv(&self) -> Result<Vec<u8>, BomError> {
        signex_output::bom::csv_emit(&self.table, &self.columns)
    }

    pub fn xlsx(&self) -> Result<Vec<u8>, BomError> {
        signex_output::bom::xlsx_emit(&self.table, &self.columns)
    }
}

/// The sheet of `tab`'s visible lines and shown columns; `None` while the
/// tab has no model.
pub(super) fn sheet_of(
    i18n: &I18n,
    tab: &BomStudioTab,
    alternates: Alternates,
    book: &ApprovedBook,
) -> Option<Sheet> {
    tab.model()?;
    let lines = tab.visible_lines();
    Some(sheet_from(
        i18n,
        &lines,
        &tab.shown_columns(),
        tab.model().and_then(|model| model.currency.as_deref()),
        alternates,
        &|line: &StudioLine| approved_in(book, line),
    ))
}

/// The sheet of `lines` (already filtered and sorted) in `columns`.
/// `approved` names a line's approved MPNs, preferred first.
pub(super) fn sheet_from(
    i18n: &I18n,
    lines: &[&StudioLine],
    columns: &[StudioColumn],
    currency: Option<&str>,
    alternates: Alternates,
    approved: &dyn Fn(&StudioLine) -> Vec<Approved>,
) -> Sheet {
    let headings: Vec<String> = columns
        .iter()
        .map(|column| heading(i18n, column, currency))
        .collect();
    let listed: Vec<Vec<Approved>> = lines.iter().map(|line| approved(*line)).collect();
    let most = listed.iter().map(Vec::len).max().unwrap_or(0);
    let extra = if alternates == Alternates::ExtraColumns {
        most.saturating_sub(1)
    } else {
        0
    };
    let mut names = headings.clone();
    for place in 2..=extra + 1 {
        names.push(numbered(i18n, ids::BOM_STUDIO_EXPORT_MPN_N, place));
        names.push(numbered(i18n, ids::BOM_STUDIO_EXPORT_MANUFACTURER_N, place));
    }
    let mut rows = Vec::new();
    for (line, parts) in lines.iter().zip(&listed) {
        let mut cells: BTreeMap<String, String> = columns
            .iter()
            .zip(&headings)
            .map(|(column, name)| (name.clone(), cell(i18n, line, column)))
            .collect();
        if alternates == Alternates::ExtraColumns {
            for (at, part) in parts.iter().enumerate().skip(1) {
                let place = at + 1;
                cells.insert(
                    numbered(i18n, ids::BOM_STUDIO_EXPORT_MPN_N, place),
                    part.mpn.clone(),
                );
                cells.insert(
                    numbered(i18n, ids::BOM_STUDIO_EXPORT_MANUFACTURER_N, place),
                    part.manufacturer.clone().unwrap_or_default(),
                );
            }
        }
        rows.push(row_of(line, cells));
        if alternates == Alternates::ExtraRows {
            for part in parts.iter().skip(1) {
                let under = under_cells(i18n, line, part, columns, &headings);
                rows.push(row_of(line, under));
            }
        }
    }
    Sheet {
        columns: names.into_iter().map(BomColumn::Custom).collect(),
        table: BomTable {
            rows,
            ..Default::default()
        },
    }
}

fn row_of(line: &StudioLine, custom: BTreeMap<String, String>) -> BomRow {
    BomRow {
        references: line.designators.clone(),
        qty: line.per_board,
        fitted_qty: line.per_board,
        custom,
        ..Default::default()
    }
}

/// The row of one further MPN under its line: the line's number and value
/// to tie it to the line, and the MPN and its manufacturer in their columns.
fn under_cells(
    i18n: &I18n,
    line: &StudioLine,
    part: &Approved,
    columns: &[StudioColumn],
    headings: &[String],
) -> BTreeMap<String, String> {
    let mut cells = BTreeMap::new();
    for (column, name) in columns.iter().zip(headings) {
        let text = match column {
            StudioColumn::Index | StudioColumn::Value => cell(i18n, line, column),
            StudioColumn::Mpn => part.mpn.clone(),
            StudioColumn::Manufacturer => part.manufacturer.clone().unwrap_or_default(),
            _ => String::new(),
        };
        cells.insert(name.clone(), text);
    }
    cells
}

fn numbered(i18n: &I18n, id: signex_i18n::MessageId, place: usize) -> String {
    i18n.message_plain(id, &[("n", place.to_string().into())])
}

/// A column's heading, as the table writes it: the price columns carry the
/// currency's sign.
fn heading(i18n: &I18n, column: &StudioColumn, currency: Option<&str>) -> String {
    match words::column_label(column) {
        Some(id) if words::is_priced(column) => {
            let sign = currency.map(words::currency_symbol).unwrap_or_default();
            i18n.message_plain(id, &[("currency", sign.into())])
                .trim()
                .to_string()
        }
        Some(id) => i18n.message_plain(id, &[]),
        None => column.label().to_string(),
    }
}

/// One cell of `line` in `column`, as text.
fn cell(i18n: &I18n, line: &StudioLine, column: &StudioColumn) -> String {
    let some = |text: Option<String>| text.unwrap_or_default();
    match column {
        StudioColumn::Index => line.index.to_string(),
        StudioColumn::Value => line.value.clone(),
        StudioColumn::Designators => line.designators.join(", "),
        StudioColumn::Qty => line.per_board.to_string(),
        StudioColumn::Footprint => line.footprint.clone(),
        StudioColumn::Mpn => some(line.mpn.clone()),
        StudioColumn::Manufacturer => some(line.manufacturer.clone()),
        StudioColumn::Description => line.description.clone(),
        StudioColumn::Supplier => some(line.supplier.clone()),
        StudioColumn::SupplierPn => some(line.supplier_pn.clone()),
        StudioColumn::UnitPrice => some(line.unit_price.map(|v| words::money(v, 3, None))),
        StudioColumn::LineTotal => some(line.line_total.map(|v| words::money(v, 2, None))),
        StudioColumn::Stock => some(line.stock.map(|n| n.to_string())),
        StudioColumn::BuyQty => some(line.buy_qty.map(|n| n.to_string())),
        StudioColumn::PriceAge => some(line.price_age.clone()),
        StudioColumn::PerSupplier(_) => String::new(),
        StudioColumn::Status => status(i18n, line),
    }
}

/// "OK", or every issue of the line, separated by "; ".
fn status(i18n: &I18n, line: &StudioLine) -> String {
    if line.issues.is_empty() {
        return i18n.message_plain(ids::BOM_STUDIO_PILL_OK, &[]);
    }
    line.issues
        .iter()
        .map(|issue| match issue {
            StudioIssue::NoMpn
            | StudioIssue::NoFootprint
            | StudioIssue::NoPrice
            | StudioIssue::ShortStock => i18n.message_plain(words::issue_label(*issue), &[]),
            other => other.label().to_string(),
        })
        .collect::<Vec<_>>()
        .join("; ")
}
