//! Board Reports: open on a table, switch tables, filter and sort the rows
//! on screen, write the table in view as CSV (every row, in the report's
//! order).

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_output::{BoardReport, BoardReportKind, ReportCell, ReportColumn, board_report};
use signex_types::designator::compare_references;

use super::{BoardOutputDialog, BoardOutputMsg, BoardReportsState};
use crate::app::{Message, Signex};

/// How Board Reports orders its rows on screen: by one column, either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportSort {
    pub column: ReportColumn,
    pub descending: bool,
}

impl ReportSort {
    /// The order a report of `kind` opens in: Net Lengths longest first,
    /// the others in the order the report makes.
    pub fn opening(kind: BoardReportKind) -> Option<Self> {
        (kind == BoardReportKind::NetLength).then_some(Self {
            column: ReportColumn::Length,
            descending: true,
        })
    }

    /// The order after a click on `column`'s heading while `current` is
    /// shown: the same column turns round, another sorts ascending.
    pub fn picked(current: Option<Self>, column: ReportColumn) -> Self {
        match current {
            Some(sort) if sort.column == column => Self {
                column,
                descending: !sort.descending,
            },
            _ => Self {
                column,
                descending: false,
            },
        }
    }
}

/// The rows of `report` the dialog shows, as indices into `report.rows`:
/// those with a cell whose CSV text holds `filter` (ignoring case; an empty
/// filter keeps every row), in `sort`'s order. The sort is stable, so rows
/// that tie keep the report's order.
pub fn shown_rows(report: &BoardReport, filter: &str, sort: Option<ReportSort>) -> Vec<usize> {
    let needle = filter.trim().to_lowercase();
    let rows: Vec<usize> = (0..report.rows.len())
        .filter(|&i| {
            needle.is_empty()
                || report.rows[i]
                    .iter()
                    .any(|cell| cell_text(cell).to_lowercase().contains(&needle))
        })
        .collect();
    let Some(sort) = sort else {
        return rows;
    };
    let Some(at) = report.columns.iter().position(|c| *c == sort.column) else {
        return rows;
    };
    // Each row's sort cell is read once, not once per comparison (#3749).
    let mut keyed: Vec<(usize, SortKey)> = rows
        .into_iter()
        .map(|i| (i, sort_key(report.rows[i].get(at))))
        .collect();
    keyed.sort_by(|(_, x), (_, y)| match (x, y) {
        // A missing value goes last either way round.
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) if sort.descending => compare_present(x, y).reverse(),
        (Some(x), Some(y)) => compare_present(x, y),
    });
    keyed.into_iter().map(|(i, _)| i).collect()
}

/// A row's sort cell: `None` when missing, else its number (when it is
/// one) and its text.
type SortKey = Option<(Option<f64>, String)>;

fn sort_key(cell: Option<&ReportCell>) -> SortKey {
    use ReportCell as C;
    let cell = cell.filter(|cell| !matches!(cell, C::Missing))?;
    let number = match cell {
        C::Count(n) => Some(*n as f64),
        C::Millimetres(v) | C::Degrees(v) => Some(*v),
        _ => None,
    };
    Some((number, cell_text(cell)))
}

/// Two present cells of one column: numbers by value, text in designator
/// order (`R2` before `R10`).
fn compare_present(a: &(Option<f64>, String), b: &(Option<f64>, String)) -> Ordering {
    match (a.0, b.0) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => compare_references(&a.1, &b.1),
    }
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many cell texts this thread made for the table.
    pub(crate) static CELL_TEXTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The text of `cell` the filter and the sort read: one new `String`.
fn cell_text(cell: &ReportCell) -> String {
    #[cfg(test)]
    CELL_TEXTS.with(|texts| texts.set(texts.get() + 1));
    cell.csv_text()
}

impl Signex {
    /// Open Board Reports on `kind` for the board in view.
    pub(super) fn open_board_report(&mut self, kind: BoardReportKind) {
        let Some((board, board_name)) = self.board_in_view() else {
            self.explain_no_board();
            return;
        };
        let Some(report) = self.board_report_of(&board, kind) else {
            self.refuse_board_gone(&board);
            return;
        };
        self.ui_state.board_output.dialog = Some(Box::new(BoardOutputDialog::Reports(
            BoardReportsState::new(board, board_name, report),
        )));
    }

    /// Change the open Board Reports' view (filter, sort); the table and
    /// the board are untouched.
    pub(super) fn edit_board_report(&mut self, change: impl FnOnce(&mut BoardReportsState)) {
        if let Some(BoardOutputDialog::Reports(state)) =
            self.ui_state.board_output.dialog.as_deref_mut()
        {
            change(state);
            state.refresh_shown();
        }
    }

    /// Show table `kind`, made from the board as it is now. Another kind
    /// opens unfiltered in its own order; the same kind keeps the filter
    /// and the sort.
    pub(super) fn pick_board_report(&mut self, kind: BoardReportKind) {
        let Some(BoardOutputDialog::Reports(state)) = self.ui_state.board_output.dialog.as_deref()
        else {
            return;
        };
        let board = state.board.clone();
        let Some(report) = self.board_report_of(&board, kind) else {
            self.refuse_board_gone(&board);
            return;
        };
        if let Some(BoardOutputDialog::Reports(state)) =
            self.ui_state.board_output.dialog.as_deref_mut()
        {
            if state.report.kind != kind {
                state.filter.clear();
                state.sort = ReportSort::opening(kind);
            }
            state.report = report;
            state.refresh_shown();
        }
    }

    /// Report `kind` of the open board at `board`; `None` when it is not
    /// open.
    pub(super) fn board_report_of(
        &self,
        board: &Path,
        kind: BoardReportKind,
    ) -> Option<BoardReport> {
        self.document_state
            .pcb_board_shown(board)
            .map(|b| board_report(&b, kind))
    }

    /// What a CSV export writes: the table in view; with Board Print open,
    /// the BOM of that dialog's board; else the BOM of the board in view.
    pub(crate) fn board_csv_source(&self) -> Option<(PathBuf, BoardReportKind)> {
        match self.ui_state.board_output.dialog.as_deref() {
            Some(BoardOutputDialog::Reports(state)) => {
                Some((state.board.clone(), state.report.kind))
            }
            Some(BoardOutputDialog::Print(state)) => {
                Some((state.board.clone(), BoardReportKind::Bom))
            }
            None => self
                .board_in_view()
                .map(|(board, _)| (board, BoardReportKind::Bom)),
        }
    }

    /// [`Self::board_csv_source`], with table `kind` of that board when one
    /// is named (`export_net_lengths_csv`, #2923).
    pub(crate) fn board_csv_target(
        &self,
        kind: Option<BoardReportKind>,
    ) -> Option<(PathBuf, BoardReportKind)> {
        self.board_csv_source()
            .map(|(board, shown)| (board, kind.unwrap_or(shown)))
    }

    /// The save dialog for [`Self::board_csv_target`].
    pub(super) fn request_board_report_csv(
        &mut self,
        kind: Option<BoardReportKind>,
    ) -> Task<Message> {
        let Some((board, kind)) = self.board_csv_target(kind) else {
            self.explain_no_board();
            return Task::none();
        };
        let target = self.save_target(Some(&board));
        let picker = self.ui_state.io.picker.clone();
        let i18n = self.ui_state.i18n.clone();
        let file_name = target.file_name("board", &format!("-{}", kind.id()), "csv");
        Task::perform(
            async move {
                target
                    .dialog(
                        picker
                            .dialog()
                            .title_in(&i18n, ids::BOARD_REPORTS_EXPORT_TITLE),
                    )
                    .await
                    .filter_in(&i18n, ids::FILE_FILTER_CSV_EXT, &["csv"])
                    .set_file_name(file_name)
                    .save_file()
                    .await
            },
            move |path| match path {
                Some(path) => Message::from(BoardOutputMsg::CsvPathChosen { board, kind, path }),
                None => Message::noop(),
            },
        )
    }

    /// Write report `kind` of `board`, as the board is now, to `path`.
    pub(super) fn write_board_report_csv(
        &mut self,
        board: &Path,
        kind: BoardReportKind,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        let Some(report) = self.board_report_of(board, kind) else {
            self.refuse_board_gone(board);
            return Task::none();
        };
        self.write_report_file(&report, path)
    }

    /// Write `report` as CSV to `path` off the UI thread.
    pub(super) fn write_report_file(
        &mut self,
        report: &BoardReport,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        let log = report_written_log(report, &path);
        self.write_export(path, report.to_csv(), "CSV", log, None, Vec::new())
    }

    /// The board an output was asked for has closed since: say so.
    pub(super) fn refuse_board_gone(&mut self, board: &Path) {
        let reason =
            Translatable::new(ids::BOARD_OUTPUT_BOARD_GONE).arg("board", super::file_title(board));
        self.refuse_export(reason);
    }
}

/// The Messages line of `report` written as CSV to `path`.
pub(super) fn report_written_log(report: &BoardReport, path: &Path) -> String {
    format!(
        "Wrote {} ({} report, {} rows)",
        path.display(),
        report.kind.id(),
        report.rows.len()
    )
}
