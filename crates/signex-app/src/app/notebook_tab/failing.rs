//! A failing Measurement opens an Issue on its own (#3097, mockup row 198,
//! decided as drawn). When a compile of the text as it is now lands, each
//! Measurement of the open notebook file that fails and opens no Issue yet
//! gets one written right after it: one edit of the editor, so Undo takes
//! it back, written on Save. The block the cursor is in is left until the
//! cursor leaves it, and a Measurement gets its Issue once while the tab
//! is held, so one taken back with Undo is not written again. A chapter's
//! Measurements get theirs when it is the open file. The rules are in
//! `docs/NOTEBOOK_ANNOTATIONS.md`, "A failing Measurement opens an Issue".

use iced::Task;
use signex_i18n::{I18n, RenderTranslatable, ids, t};
use signex_notebook::{
    Annotation, BlockId, IsoDate, LimitSide, failing_row, open_failing_measurements_where,
};

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The text `file_text` with the Issue of each failing Measurement written
/// after it, and each Measurement's id with its Issue's; `None` when there
/// is none to write. A Measurement in `opened_before`, or whose block
/// holds 1-based file line `cursor`, is left out.
pub(super) fn issues_to_write(
    file_text: &str,
    cursor: u32,
    opened_before: &[BlockId],
    today: IsoDate,
    title: impl Fn(&Annotation) -> String,
) -> Option<(String, Vec<(BlockId, BlockId)>)> {
    let wanted = |measurement: &Annotation| {
        let opened = measurement
            .id
            .as_ref()
            .is_some_and(|id| opened_before.contains(id));
        !opened && !holds_line(file_text, measurement, cursor)
    };
    open_failing_measurements_where(file_text, today, title, wanted)
}

/// Whether the block of `annotation` spans 1-based line `line` of `text`.
fn holds_line(text: &str, annotation: &Annotation, line: u32) -> bool {
    let lines = text
        .get(annotation.span.clone())
        .map_or(0, |block| block.matches('\n').count());
    let last = annotation
        .line
        .saturating_add(u32::try_from(lines).unwrap_or(u32::MAX));
    (annotation.line..=last).contains(&line)
}

/// The title of the Issue `measurement` opens: its failing row's quantity
/// and the side of the limit, `VBUS below limit`; else its own title. Plain
/// text: it is written into the file, so no bidi isolation marks.
pub(super) fn issue_title(i18n: &I18n, measurement: &Annotation) -> String {
    let Some((quantity, side)) = failing_row(measurement) else {
        return measurement.title.clone();
    };
    let id = match side {
        LimitSide::Above => ids::NOTEBOOK_FAILING_ABOVE,
        LimitSide::Below => ids::NOTEBOOK_FAILING_BELOW,
    };
    i18n.message_plain(id, &[("quantity", signex_i18n::Arg::from(quantity))])
}

impl Signex {
    /// A compile of `id`'s text as it is now landed: write the Issue of
    /// each failing Measurement that opens none (see the module), and say
    /// so in Messages.
    pub(super) fn open_failing_measurements_in_tab(&mut self, id: ProjectId) -> Task<Message> {
        let Some(today) = super::compile::today() else {
            return Task::none();
        };
        let i18n = self.ui_state.i18n.clone();
        let Some((doc, tab)) = self.notebook_parts(id) else {
            return Task::none();
        };
        let Some(text) = &tab.text else {
            return Task::none();
        };
        let landed = tab.compile.last.as_ref().is_some_and(|outcome| {
            outcome.status.compiled && outcome.generation == text.generation
        });
        if doc.is_read_only() || !landed || tab.compile.running.is_some() {
            return Task::none();
        }
        let Some(Ok(file_text)) = doc.written_text() else {
            return Task::none();
        };
        let cursor = doc.file_line(text.cursor().0);
        let title = |measurement: &Annotation| issue_title(&i18n, measurement);
        let Some((written, opened)) =
            issues_to_write(&file_text, cursor, &tab.opened_failures, today, title)
        else {
            return Task::none();
        };
        if let Some(tab) = self.ui_state.notebook_tabs.get_mut(&id) {
            tab.opened_failures
                .extend(opened.iter().map(|(measurement, _)| measurement.clone()));
        }
        match self.replace_notebook_tab_file_text(id, &written) {
            Ok(task) => {
                for (measurement, issue) in &opened {
                    crate::diagnostics::log_info(
                        t!(
                            i18n, ids::NOTEBOOK_FAILING_OPENED,
                            "measurement" => measurement.to_string(),
                            "issue" => issue.to_string()
                        )
                        .into_string(),
                    );
                }
                task
            }
            Err(why) => {
                crate::diagnostics::log_info(why.localized(&i18n).into_string());
                Task::none()
            }
        }
    }
}
