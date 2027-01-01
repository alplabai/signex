//! The notice's count: the families a sheet raised, counted on every sheet
//! of its project off the UI thread, then said once each with the totals.

use std::collections::BTreeSet;
use std::path::Path;

use iced::Task;

use super::{BoldScan, MissingFontMsg};
use crate::app::path_op_jobs::run_blocking;
use crate::app::project_sheets::plan_project_sheets_for;
use crate::app::{Message, Signex};
use crate::fonts::document_report::{FontCountRequest, MissingFont, project_totals};
use crate::fonts::unheld_bold::{BoldAsk, bold_asks};

/// Ask every sheet of each project waiting for its bold scan
/// (`MissingFontReporter::queue_bold_scan`, #4435), off the UI thread, what
/// its bold texts ask for; the families are resolved when it lands.
fn start_bold_scans(app: &mut Signex) -> Task<Message> {
    let sheets = app.document_view.missing_fonts.take_pending_bold();
    if sheets.is_empty() {
        return Task::none();
    }
    let mut tasks: Vec<Task<Message>> = Vec::with_capacity(sheets.len());
    for sheet in sheets {
        let plan = plan_project_sheets_for(&app.document_state, &sheet);
        let scan = move || {
            let set = plan.assemble_quiet();
            BoldScan {
                asks: (set.sheets.values())
                    .flat_map(bold_asks)
                    .collect::<BTreeSet<BoldAsk>>(),
                all_read: set.unreadable.is_empty(),
            }
        };
        tasks.push(Task::perform(run_blocking(scan), move |result| {
            Message::from(MissingFontMsg::BoldScanned {
                sheet: sheet.clone(),
                result,
            })
        }));
    }
    Task::batch(tasks)
}

/// A project's bold scan landed: say its families with no bold face. A scan
/// whose worker died says nothing more than the open sheets did. Either
/// way, a sheet left unread leaves the project to the next check (#4475
/// review).
fn bold_scanned(app: &mut Signex, sheet: &Path, result: Result<BoldScan, String>) {
    if !result.as_ref().is_ok_and(|scan| scan.all_read) {
        let scope = app.font_scope(sheet);
        (app.document_view.missing_fonts).rescan_bold(&scope);
    }
    match result {
        Ok(scan) => app.report_project_unheld_bold(sheet, &scan.asks),
        Err(why) => {
            tracing::warn!(target: "signex::fonts", "reading a project's bold texts failed: {why}");
        }
    }
}

impl Signex {
    /// A project's bold scan landed (#4435).
    pub(crate) fn bold_scanned(&mut self, sheet: &Path, result: Result<BoldScan, String>) {
        bold_scanned(self, sheet, result)
    }

    /// Count the project of every notice waiting (`report_missing_fonts`),
    /// off the UI thread. Run by the update loop after every message.
    pub(crate) fn start_missing_font_counts(&mut self) -> Task<Message> {
        let bold_scans = start_bold_scans(self);
        let requests = self.document_view.missing_fonts.take_pending();
        if requests.is_empty() {
            return bold_scans;
        }
        let mut tasks: Vec<Task<Message>> = Vec::with_capacity(requests.len() + 1);
        tasks.push(bold_scans);
        for request in requests {
            let plan = plan_project_sheets_for(&self.document_state, &request.sheet);
            let families: Vec<String> = (request.families.iter())
                .map(|missing| missing.family.clone())
                .collect();
            let count = move || {
                let set = plan.assemble_quiet();
                project_totals(set.sheets.values(), &families)
            };
            tasks.push(Task::perform(run_blocking(count), move |result| {
                Message::from(MissingFontMsg::Counted {
                    request: request.clone(),
                    result,
                })
            }));
        }
        Task::batch(tasks)
    }

    /// A notice's count landed: say each family once with its project
    /// totals. A family the count did not find (its texts changed since), or
    /// a count whose worker died, is said with the raising sheet's own count.
    pub(crate) fn missing_font_counted(
        &mut self,
        request: &FontCountRequest,
        result: Result<Vec<MissingFont>, String>,
    ) {
        let totals = match result {
            Ok(totals) => totals,
            Err(why) => {
                tracing::warn!(target: "signex::fonts", "counting a missing font failed: {why}");
                Vec::new()
            }
        };
        for on_sheet in &request.families {
            let total = (totals.iter())
                .find(|total| total.family.eq_ignore_ascii_case(&on_sheet.family))
                .unwrap_or(on_sheet);
            self.log_missing_font(&request.sheet, total);
        }
    }
}
