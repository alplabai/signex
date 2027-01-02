//! The state of the project the numbers of a copy come from (#4445). The read
//! waits until the project is of one state, and starts again when that
//! changed before the numbers were used. Copies that are placed later, from
//! the cursor or a dialog, are refused when the numbers no longer count, and
//! the numbers are read again. A copy that keeps or resets its designators
//! asks only for the sheet it lands on: it waits while that is read again, and
//! is refused while that is of the branch before.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::PlacementPayload;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};

use super::PasteSeed;
use super::seed::seed_from;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::core::paste_numbering::takes_numbers;
use crate::app::project_sheets::plan_project_sheets_for;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, PasteIntent, PasteRequest, Signex};
use crate::paste_prefs::PasteDesignators;

/// The read of the numbers `request` hands out, on the sheet `target`.
struct SeedRead {
    request: PasteRequest,
    target: PathBuf,
}

/// Read the numbers for `request`, now or once its project is of one state.
pub(super) fn read_numbers(app: &mut Signex, request: PasteRequest) -> Task<Message> {
    let Some(target) = request.path.clone() else {
        return Task::none();
    };
    mark(app, &request, true);
    let read = (app.document_state).whole_read_of(&target, ProjectReads::Sheets);
    app.start_settled(read, Box::new(SeedRead { request, target }))
}

/// The start of a copy that takes no number from the project.
struct CopyStart {
    request: PasteRequest,
}

/// Go on with `request`, which takes no number from the project, now or once
/// its sheet was read again.
pub(super) fn start_copy(app: &mut Signex, request: PasteRequest) -> Task<Message> {
    let read = request.path.as_deref().map(WholeRead::of_document);
    let Some(read) = read else {
        return app.continue_paste(request);
    };
    mark(app, &request, true);
    app.start_settled(read, Box::new(CopyStart { request }))
}

/// Read the numbers for `request` again when the project changed since `seed`
/// was read. `None`: they count.
pub(super) fn read_again(
    app: &mut Signex,
    request: &PasteRequest,
    seed: &PasteSeed,
) -> Option<Task<Message>> {
    let hold = seed.hold.clone()?;
    if hold.holds(&app.document_state) {
        return None;
    }
    let request = request.clone();
    let target = request.path.clone()?;
    mark(app, &request, true);
    Some(app.start_again_settled(hold, Box::new(SeedRead { request, target })))
}

/// Note that the numbers for `request` are being read, or no longer are.
pub(super) fn mark(app: &mut Signex, request: &PasteRequest, is_read: bool) {
    match request.intent {
        PasteIntent::ArraySeed => {
            let dialog = app.ui_state.paste_array.as_mut();
            if let Some(dialog) = dialog.filter(|dialog| dialog.id == request.dialog) {
                dialog.seed_pending = is_read;
            }
        }
        PasteIntent::Numbers => {
            if let Some(session) = app.interaction_state.placement.as_mut() {
                session.reads_numbers = is_read;
            }
        }
        _ if is_read => {
            if let Some(path) = request.path.clone() {
                app.ui_state.command_replay.note_paste_waiting(path);
            }
        }
        _ => {
            let path = request.path.as_deref();
            app.ui_state.command_replay.note_paste_answered(path);
        }
    }
}

impl SettledWork for SeedRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        let plan = plan_project_sheets_for(&app.document_state, &self.target);
        seed_from(plan, hold, self.request, self.target)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        report_refused(app, &self.request, &why)
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

impl SettledWork for CopyStart {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        let Self { request } = *self;
        mark(app, &request, false);
        // One that waited starts in no window; its sheet may be in one.
        match app.undocked_window_of_paste(&request) {
            Some(window) => app.run_in_window_document(window, |app| go_on(app, request)),
            None => go_on(app, request),
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        report_refused(app, &self.request, &why)
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

fn go_on(app: &mut Signex, request: PasteRequest) -> Task<Message> {
    if app.paste_request_is_stale(&request) {
        return app.finish_update();
    }
    app.continue_paste(request)
}

fn report_refused(app: &mut Signex, request: &PasteRequest, why: &Translatable) -> Task<Message> {
    mark(app, request, false);
    crate::diagnostics::log_worded_warning(why.render_en_us());
    app.finish_update()
}

/// The rule a paste numbers by when the command or the session names none.
pub(crate) fn rule_in_force(app: &Signex) -> PasteDesignators {
    let choice = app.interaction_state.paste_designators_override;
    (app.document_state.settings).effective_paste_designators(choice)
}

/// Why nothing may be copied onto the sheet at `target` now, whatever the
/// rule: it is being read again, or is of the branch before a switch.
pub(crate) fn sheet_refusal(app: &Signex, target: &Path) -> Option<Translatable> {
    let docs = &app.document_state;
    ReadHold::now(docs, WholeRead::of_document(target)).change_refusal(docs)
}

/// Why `payload` may not be placed on `target` under `rule` now: it would
/// take numbers that were not read, or read before the project changed, or
/// for the reason of [`sheet_refusal`].
fn copy_refusal(
    app: &Signex,
    payload: &PlacementPayload,
    target: &Path,
    rule: PasteDesignators,
) -> Option<Translatable> {
    if takes_numbers(payload, rule) && !numbers_are_known(app, target) {
        let why = Translatable::new(ids::COMMAND_NEEDS_PASTE_NUMBERS);
        return Some(why.arg("file", target.display().to_string()));
    }
    sheet_refusal(app, target)
}

/// Whether the numbers in use for a copy onto `target` were read and count.
fn numbers_are_known(app: &Signex, target: &Path) -> bool {
    let docs = &app.document_state;
    let counters = app.interaction_state.paste_counters.as_ref();
    match counters.filter(|counters| counters.target == target) {
        Some(read) => (read.hold.as_ref()).is_none_or(|hold| hold.holds(docs)),
        // The numbers of a sheet of no project are its own.
        None => docs.document_project(target).is_none(),
    }
}

/// Refuse a click that may not place the copy on the cursor now. Numbers that
/// do not count are read again for the next one. `None`: it may be placed.
pub(crate) fn refuse_click(app: &mut Signex) -> Option<Task<Message>> {
    let session = app.interaction_state.placement.as_ref()?;
    let target = session.target_sheet.clone();
    if !session.kind.is_paste() || app.sheet_in_view() != Some(target.as_path()) {
        return None;
    }
    let rule = session.designators.unwrap_or_else(|| rule_in_force(app));
    let needs_read = takes_numbers(&session.payload, rule) && !session.reads_numbers;
    let why = copy_refusal(app, &session.payload, &target, rule)?;
    crate::diagnostics::log_worded_warning(why.render_en_us());
    if !needs_read {
        return Some(Task::none());
    }
    let request = PasteRequest {
        intent: PasteIntent::Numbers,
        epoch: app.interaction_state.placement_epoch,
        path: Some(target),
        dialog: 0,
        from_agent: false,
    };
    Some(read_numbers(app, request))
}

/// Refuse Paste Array's OK for the same reasons. `None`: it may place, or the
/// dialog says itself that its numbers are still being read.
pub(super) fn refuse_array(app: &Signex) -> Option<Translatable> {
    let dialog = app.ui_state.paste_array.as_ref()?;
    if dialog.seed_pending && dialog.designators.reads_project() {
        return None;
    }
    let copied = app.interaction_state.clipboard.as_ref()?;
    let target = app.sheet_in_view()?;
    copy_refusal(app, &copied.payload, target, dialog.designators)
}

/// Whether Duplicate or a paste placed at once may go on; the refusal is in
/// Messages.
pub(crate) fn may_place(app: &Signex, payload: &PlacementPayload, target: &Path) -> bool {
    match copy_refusal(app, payload, target, rule_in_force(app)) {
        Some(why) => {
            crate::diagnostics::log_worded_warning(why.render_en_us());
            false
        }
        None => true,
    }
}
