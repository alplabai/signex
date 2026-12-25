//! CSV import and export of a typed table (#1300). The text format is
//! RFC 4180: comma separated, a field with a comma, quote or line break is
//! quoted and its quotes doubled. The first line holds the column titles.
//! The dialogs and the file IO run in a `Task`, never in `update`.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::ids;
use signex_types::schematic::{SchDrawing, SchTable};

use super::TablesMsg;
use crate::app::{Message, Signex};

/// Largest CSV file an import reads (bytes).
const MAX_CSV_BYTES: u64 = 4 * 1024 * 1024;

/// The fields of `text`, row by row: the domain CSV reader, the one the
/// Parameter Manager's import reads with too (#2964).
pub(crate) fn parse_csv(text: &str) -> Vec<Vec<String>> {
    signex_output::parameter_csv::records(text)
}

/// A field, quoted as RFC 4180 asks, a spreadsheet formula lead
/// neutralised (`signex_types::csv_cell`). A cell typed as `'` before a
/// formula lead (`'=x`, `''=x`) gets one more `'` and is quoted, so
/// [`imported_table`] takes exactly one off again.
fn csv_field(text: &str) -> String {
    use signex_types::csv_cell::{encode, is_formula_lead};
    if text.starts_with('\'') && is_formula_lead(text.trim_start_matches('\'')) {
        format!("\"'{}\"", text.replace('"', "\"\""))
    } else {
        encode(text)
    }
}

/// `table` as CSV: the titles of its shown columns, then its rows.
pub(crate) fn write_csv(table: &SchTable) -> String {
    let shown = table.shown_columns();
    let mut out = String::new();
    let line = |cells: Vec<String>| cells.join(",") + "\r\n";
    out.push_str(&line(
        shown
            .iter()
            .map(|&i| csv_field(&table.columns[i].title))
            .collect(),
    ));
    for r in 0..table.rows.len() {
        out.push_str(&line(
            shown.iter().map(|&i| csv_field(table.cell(r, i))).collect(),
        ));
    }
    out
}

/// The titles and rows an import gives, every row padded to the widest,
/// each cell's formula guard from [`write_csv`] taken off again.
pub(crate) fn imported_table(text: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let mut rows: Vec<Vec<String>> = parse_csv(text)
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(signex_types::csv_cell::decode_neutralised)
                .collect()
        })
        .collect();
    if rows.is_empty() {
        return Err("the file holds no rows".to_string());
    }
    let titles = rows.remove(0);
    let width = rows
        .iter()
        .map(Vec::len)
        .chain(std::iter::once(titles.len()))
        .max()
        .unwrap_or(0);
    let pad = |mut r: Vec<String>| {
        r.resize(width, String::new());
        r
    };
    Ok((pad(titles), rows.into_iter().map(pad).collect()))
}

fn read_csv(path: &std::path::Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_CSV_BYTES {
        return Err(format!("the file is larger than {MAX_CSV_BYTES} bytes"));
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    imported_table(&text)
}

fn csv_export_picked(
    app: &mut Signex,
    path: crate::io_ports::SavePick,
    text: String,
) -> Task<Message> {
    let file = app.admit_picked_file(&path);
    let path = path.into_path();
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || file.write(text.as_bytes())),
        move |written| {
            Message::from(TablesMsg::CsvExported {
                path,
                result: written.and_then(std::convert::identity),
            })
        },
    )
}

impl Signex {
    /// The selected typed table on the active sheet, by id.
    fn typed_table(&self, id: uuid::Uuid) -> Option<SchTable> {
        let engine = self.document_state.active_engine()?;
        engine.document().drawings.iter().find_map(|d| match d {
            SchDrawing::Table(t) if t.uuid == id && !t.source.is_bound() => Some(t.clone()),
            _ => None,
        })
    }

    pub(super) fn csv_import_dialog(&mut self, table: uuid::Uuid) -> Task<Message> {
        if self.typed_table(table).is_none() {
            return Task::none();
        }
        let Some(sheet) = self.document_state.active_path.clone() else {
            return Task::none();
        };
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::TABLE_CSV_IMPORT_TITLE)
            .filter_in(i18n, ids::FILE_FILTER_CSV_EXT, &["csv"])
            .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
        Task::perform(
            async move {
                let path = dialog.pick_file().await?;
                let read = path.clone();
                let result = crate::app::path_op_jobs::run_blocking(move || read_csv(&read))
                    .await
                    .and_then(std::convert::identity);
                Some((path, result))
            },
            move |picked| {
                Message::from(TablesMsg::CsvImportRead {
                    sheet,
                    table,
                    picked,
                })
            },
        )
    }

    /// The picked file was read: import it into `table` on `sheet`, the
    /// sheet Import… was pressed on, whichever tab is active now. A table
    /// that left the sheet meanwhile is said in Messages.
    pub(super) fn csv_import_read(
        &mut self,
        sheet: &std::path::Path,
        table: uuid::Uuid,
        picked: Option<CsvRead>,
    ) -> Task<Message> {
        let Some((path, result)) = picked else {
            return Task::none();
        };
        match result {
            Ok((titles, rows)) => {
                let edit = super::AnnotationEdit::TableImported(titles, rows);
                if self.apply_annotation_edit_on(sheet, table, &edit).is_none() {
                    crate::diagnostics::log_warning(
                        signex_i18n::t!(
                            self.ui_state.i18n,
                            ids::TABLE_CSV_TABLE_GONE,
                            "file" => sheet.display().to_string()
                        )
                        .into_string(),
                    );
                }
            }
            // Whole: the reason follows the full path (#3489).
            Err(why) => crate::diagnostics::log_worded_warning(
                signex_i18n::t!(
                    self.ui_state.i18n,
                    ids::TABLE_CSV_IMPORT_FAILED,
                    "file" => path.display().to_string(),
                    "why" => why
                )
                .into_string(),
            ),
        }
        Task::none()
    }

    pub(super) fn csv_export_dialog(&mut self, table: uuid::Uuid) -> Task<Message> {
        let Some(found) = self.typed_table(table) else {
            return Task::none();
        };
        let text = write_csv(&found);
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::TABLE_CSV_EXPORT_TITLE)
            .set_file_name("table.csv")
            .filter_in(i18n, ids::FILE_FILTER_CSV_EXT, &["csv"]);
        Task::perform(dialog.save_file(), move |picked| match picked {
            Some(path) => Message::from(TablesMsg::CsvExportPicked { path, text }),
            None => Message::noop(),
        })
    }

    /// The save dialog answered: write `text` to the picked `path`, off the
    /// update thread.
    pub(super) fn csv_export_picked(
        &mut self,
        path: crate::io_ports::SavePick,
        text: String,
    ) -> Task<Message> {
        csv_export_picked(self, path, text)
    }

    pub(super) fn csv_exported(&mut self, path: &std::path::Path, result: Result<(), String>) {
        let i18n = &self.ui_state.i18n;
        match result {
            Ok(()) => crate::diagnostics::log_info(
                signex_i18n::t!(i18n, ids::TABLE_CSV_EXPORTED, "file" => path.display().to_string())
                    .into_string(),
            ),
            // Whole: the reason follows the full path (#3489).
            Err(why) => crate::diagnostics::log_worded_warning(
                signex_i18n::t!(
                    i18n,
                    ids::TABLE_CSV_EXPORT_FAILED,
                    "file" => path.display().to_string(),
                    "why" => why
                )
                .into_string(),
            ),
        }
    }
}

/// What a CSV import read: the file, and its titles and rows or why not.
pub(crate) type CsvRead = (PathBuf, super::CsvCells);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_keep_commas_quotes_and_line_breaks() {
        let rows = parse_csv("a,\"b,c\",\"say \"\"hi\"\"\"\r\n\"two\nlines\",,x\n");
        assert_eq!(
            rows,
            vec![
                vec!["a".to_string(), "b,c".into(), "say \"hi\"".into()],
                vec!["two\nlines".to_string(), String::new(), "x".into()],
            ]
        );
    }

    #[test]
    fn blank_lines_and_a_byte_order_mark_are_skipped() {
        let rows = parse_csv("\u{feff}Addr,Register\n\n0x00,Config\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0], "Addr");
    }

    #[test]
    fn an_import_pads_short_rows_to_the_widest() {
        let (titles, rows) = imported_table("A,B,C\n1\n2,3\n").expect("rows");
        assert_eq!(titles, vec!["A", "B", "C"]);
        assert_eq!(rows[0], vec!["1", "", ""]);
        assert_eq!(rows[1], vec!["2", "3", ""]);
        assert!(imported_table("").is_err());
    }

    #[test]
    fn export_round_trips_through_import() {
        let mut t = SchTable::new_typed(uuid::Uuid::from_u128(1), Default::default());
        t.columns[0].title = "Addr".into();
        t.columns[1].title = "Note, with comma".into();
        t.columns[2].shown = false;
        t.set_cell(0, 0, "0x05".into());
        t.set_cell(0, 1, "say \"x\"".into());
        let (titles, rows) = imported_table(&write_csv(&t)).expect("rows");
        assert_eq!(titles, vec!["Addr", "Note, with comma"]);
        assert_eq!(rows[0], vec!["0x05", "say \"x\""]);
        assert_eq!(rows.len(), 3, "every row, empty ones included");
    }

    #[test]
    fn export_neutralises_spreadsheet_formulas_but_keeps_signed_values() {
        let mut t = SchTable::new_typed(uuid::Uuid::from_u128(1), Default::default());
        t.columns[0].title = "=HYPERLINK(\"x\")".into();
        t.columns[1].title = "-5V".into();
        t.columns[2].title = "+3.3V".into();
        for column in t.columns.iter_mut().skip(3) {
            column.shown = false;
        }
        t.set_cell(0, 0, "@SUM(A1)".into());
        t.set_cell(0, 1, "+cmd".into());
        t.set_cell(0, 2, "\tx".into());
        let text = write_csv(&t);
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[0], "\"'=HYPERLINK(\"\"x\"\")\",-5V,+3.3V");
        assert_eq!(lines[1], "\"'@SUM(A1)\",\"'+cmd\",\"'\tx\"");
    }

    #[test]
    fn formula_cells_survive_an_export_and_import_exactly() {
        let mut t = SchTable::new_typed(uuid::Uuid::from_u128(1), Default::default());
        t.columns[0].title = "=HYPERLINK(\"x\")".into();
        t.columns[1].title = "@SUM(A1)".into();
        t.columns[2].title = "'abc".into();
        for column in t.columns.iter_mut().skip(3) {
            column.shown = false;
        }
        t.set_cell(0, 0, "+cmd".into());
        t.set_cell(0, 1, "\tx".into());
        t.set_cell(0, 2, "-5V".into());
        let (titles, rows) = imported_table(&write_csv(&t)).expect("rows");
        assert_eq!(titles, vec!["=HYPERLINK(\"x\")", "@SUM(A1)", "'abc"]);
        assert_eq!(rows[0], vec!["+cmd", "\tx", "-5V"]);
    }

    #[test]
    fn quote_led_cells_survive_an_export_and_import_exactly() {
        let mut t = SchTable::new_typed(uuid::Uuid::from_u128(1), Default::default());
        t.columns[0].title = "'=x".into();
        t.columns[1].title = "'@home".into();
        t.columns[2].title = "'-".into();
        for column in t.columns.iter_mut().skip(3) {
            column.shown = false;
        }
        t.set_cell(0, 0, "'+1".into());
        t.set_cell(0, 1, "'abc".into());
        t.set_cell(0, 2, "''=x".into());
        let (titles, rows) = imported_table(&write_csv(&t)).expect("rows");
        assert_eq!(titles, vec!["'=x", "'@home", "'-"]);
        assert_eq!(rows[0], vec!["'+1", "'abc", "''=x"]);
    }
}
