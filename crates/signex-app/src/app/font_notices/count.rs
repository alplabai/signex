//! The notice's count: the families a sheet raised, counted on every sheet
//! of its project off the UI thread, then said once each with the totals.

use iced::Task;

use super::MissingFontMsg;
use crate::app::path_op_jobs::run_blocking;
use crate::app::project_sheets::plan_project_sheets_for;
use crate::app::{Message, Signex};
use crate::fonts::document_report::{FontCountRequest, MissingFont, project_totals};

impl Signex {
    /// Count the project of every notice waiting (`report_missing_fonts`),
    /// off the UI thread. Run by the update loop after every message.
    pub(crate) fn start_missing_font_counts(&mut self) -> Task<Message> {
        let requests = self.document_view.missing_fonts.take_pending();
        if requests.is_empty() {
            return Task::none();
        }
        let mut tasks: Vec<Task<Message>> = Vec::with_capacity(requests.len());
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
