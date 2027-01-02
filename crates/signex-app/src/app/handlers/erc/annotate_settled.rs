//! Which state of its project a numbering run goes by (#4445). A run of the
//! menu waits until its project is of one state and starts again when that
//! changes before it numbers. A run the person started from a list shown (the
//! Annotate dialog, a Re-prefix confirm) is refused instead. A run from
//! operands waits in `command/queries/whole_read.rs`, which answers its
//! caller.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::AnnotateMode;
use signex_i18n::{RenderTranslatable as _, Translatable};

use super::annotate_job::PassKind;
use super::annotated_project::numbered_project;
use super::reprefix_confirm::ReprefixConfirm;
use crate::app::agent::WaitingCommand;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::DocumentState;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, Signex};

/// What a run goes by.
#[derive(Debug)]
pub(super) enum RunBasis {
    /// The operand form (#2470): its caller is answered when the run ends.
    Caller(WaitingCommand),
    /// What the run itself reads.
    Read(ReadHold),
    /// The list the person chose from.
    Shown(ReadHold),
}

/// A run of the menu on the project of `sheet`, the one in view when it was
/// asked for.
struct PassRun {
    kind: PassKind,
    sheet: PathBuf,
}

/// What a run on `sheet` reads: the sheets of the project it numbers, or may
/// number. Two open projects can list the sheet, and only a change of that
/// one counts.
pub(super) fn sheets_read(docs: &DocumentState, sheet: &Path) -> WholeRead {
    match numbered_project(docs, sheet) {
        Some(project) => WholeRead::of_project(project, ProjectReads::Sheets),
        None => docs.whole_read_of(sheet, ProjectReads::Sheets),
    }
}

/// Number the project of the sheet in view, now or once it is of one state.
pub(super) fn start_project_run(app: &mut Signex, kind: PassKind) -> Task<Message> {
    let Some(sheet) = app.sheet_in_view().map(Path::to_path_buf) else {
        let label = kind.label();
        crate::diagnostics::log_info(format!("{label}: no sheet is open, nothing to do"));
        return Task::none();
    };
    let read = sheets_read(&app.document_state, &sheet);
    app.start_settled(read, Box::new(PassRun { kind, sheet }))
}

/// Annotate from the menu, or by the list of the dialog or the reset confirm
/// when one is open.
pub(super) fn start_annotate(app: &mut Signex, mode: AnnotateMode) -> Task<Message> {
    let kind = PassKind::Annotate(mode);
    let ui = &app.ui_state;
    let is_shown = ui.annotate_dialog_open || ui.annotate_reset_confirm;
    let hold = ui.annotate_preview.hold.as_deref().filter(|_| is_shown);
    match hold.cloned() {
        Some(hold) => start_shown_run(app, kind, None, hold),
        None => start_project_run(app, kind),
    }
}

/// Number by the list read under `hold`, or refuse when that list no longer
/// counts.
pub(super) fn start_shown_run(
    app: &mut Signex,
    kind: PassKind,
    reprefix: Option<ReprefixConfirm>,
    hold: ReadHold,
) -> Task<Message> {
    if let Some(why) = hold.change_refusal(&app.document_state) {
        return refuse_shown(app, kind, &why);
    }
    app.begin_run_at(kind, reprefix, None, RunBasis::Shown(hold))
        .unwrap_or_else(|_| Task::none())
}

/// The run changes nothing, and the dialog reads its list again.
pub(super) fn refuse_shown(app: &mut Signex, kind: PassKind, why: &Translatable) -> Task<Message> {
    app.refuse_run(kind.label(), &why.render_en_us());
    app.invalidate_annotate_preview();
    app.refresh_annotate_preview()
}

/// Start a run of the menu again: what it read under `hold` does not count.
pub(super) fn start_again(
    app: &mut Signex,
    hold: ReadHold,
    kind: PassKind,
    sheet: PathBuf,
) -> Task<Message> {
    app.start_again_settled(hold, Box::new(PassRun { kind, sheet }))
}

/// The sheet a run asked for on `sheet` has to name now that its wait ended:
/// another one can have come into view meanwhile.
pub(super) fn anchor_after_wait(app: &Signex, sheet: PathBuf) -> Option<PathBuf> {
    (app.sheet_in_view() != Some(sheet.as_path())).then_some(sheet)
}

impl SettledWork for PassRun {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let Self { kind, sheet } = *self;
        let anchor = anchor_after_wait(app, sheet);
        app.begin_run_at(kind, None, anchor, RunBasis::Read(hold))
            .unwrap_or_else(|_| Task::none())
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.refuse_run(self.kind.label(), &why.render_en_us());
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}
