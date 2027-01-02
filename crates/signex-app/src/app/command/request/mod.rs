//! One request path (#2495): a catalog command asked for from any surface (a
//! menu row, a key or the palette, the agent socket, a headless run, an
//! extension) runs through [`Signex::run_command_request`] and comes back as
//! one typed [`RequestOutcome`]. Each surface keeps its own gate in front of
//! it and its own runner behind it; what they share is the subject step of
//! admission (ADR-0008 D7), the `if_revision` check and the reading of the
//! outcome. See `docs/EXTENSION_API.md`, "One request path".

mod handed;
mod no_row;
mod outcome;
mod provenance;
mod subject;
#[cfg(test)]
mod tests;
mod undo_group;
#[cfg(test)]
mod undo_group_tests;
mod write_check;
#[cfg(test)]
mod write_check_tests;
#[cfg(test)]
mod write_footprint_confirmed_tests;

use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::StepProvenance;

pub(crate) use handed::{right_to_run, with_right};
pub(crate) use no_row::headless_answer;
pub use outcome::{RefusalCause, RequestOutcome};
use provenance::step_provenance;
use subject::Admits;
pub(crate) use subject::{admission_reason, admission_refusal};
use write_check::{RunWrites, check_writes, watch_writes};

use super::operand_handlers::run_operands;
use super::{CommandArgs, OperandValue};
use crate::app::core::ports::admission::RunRight;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// A command to run by id, with its arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandRequest {
    pub command: AppCommandId,
    pub args: CommandArgs,
    /// The revision (as `read_document` reports it) that the document named
    /// by the `document` operand must still be at. When it moved, the request
    /// is refused and nothing runs.
    pub if_revision: Option<u64>,
}

impl CommandRequest {
    /// A request for `command` with `args` and no revision check.
    pub fn new(command: AppCommandId, args: CommandArgs) -> Self {
        Self {
            command,
            args,
            if_revision: None,
        }
    }

    /// This request, refused unless its document is still at `revision`.
    #[must_use]
    pub fn with_if_revision(mut self, revision: Option<u64>) -> Self {
        self.if_revision = revision;
        self
    }
}

/// Where a request comes from, which picks the runner behind the shared step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestSurface {
    /// A menu row, a key, the palette or a context-menu row, from the window
    /// `window` (`None`: the main one), run as `dispatch_command_reporting`
    /// runs it. The window is the one person transport (ADR-0008 D3), so
    /// only this crate makes one:
    ///
    /// ```compile_fail
    /// let _ = signex_app::headless::RequestSurface::Gui { window: None };
    /// ```
    #[non_exhaustive]
    Gui { window: Option<iced::window::Id> },
    /// A headless run: [`Signex::dispatch_command_headless`].
    Headless,
    /// A request on the agent socket that passed the channel's gate (token,
    /// allowlist, document). Only the agent channel can make one.
    Agent(AgentGatePassed),
}

/// Proof that a request passed the agent channel's gate: it cannot be made
/// outside this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentGatePassed(());

impl AgentGatePassed {
    pub(crate) const fn after_gate() -> Self {
        Self(())
    }
}

impl RequestSurface {
    /// The window surface, for a test outside this crate that drives the
    /// window.
    #[cfg(feature = "__internal_tests")]
    pub const fn window_for_tests(window: Option<iced::window::Id>) -> Self {
        Self::Gui { window }
    }
}

impl Signex {
    /// Run `request` from `surface` for `subject`, which the surface's
    /// adapter stamped, and say what it came to. The subject step of
    /// admission, then the `if_revision` check, come first: a request they
    /// refuse never reaches a runner. The admission lines its decisions
    /// left start with its task (ADR-0008 D7).
    pub fn run_command_request(
        &mut self,
        surface: RequestSurface,
        subject: Subject,
        request: CommandRequest,
    ) -> (RequestOutcome, Task<Message>) {
        run_command_request(self, surface, subject, request)
    }

    fn run_admitted_request(
        &mut self,
        surface: RequestSurface,
        subject: &Subject,
        request: CommandRequest,
    ) -> (RequestOutcome, Task<Message>, RunWrites) {
        run_admitted_request(self, surface, subject, request)
    }

    /// One tick of a canvas sketch drag, as the window's `command`
    /// (`footprint_sketch_move`, #3720): admitted as any window request,
    /// then run through its operand handler as the person's command. The
    /// drag's ticks join one Command Log row.
    pub(crate) fn run_window_drag_tick(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Task<Message> {
        run_window_drag_tick(self, command, args)
    }

    /// Run a row of the Command Log again, as the window's `command`:
    /// admitted once as any window request, then `run`, which is Replay's
    /// own way to run that row, on the right it is given, with its undo steps
    /// stamped. Refused, `run` is never called.
    pub(crate) fn run_window_replay(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        run: impl FnOnce(&mut Self, RunRight) -> Task<Message>,
    ) -> Result<Task<Message>, RequestOutcome> {
        run_window_replay(self, command, args, run)
    }

    /// The agent channel's runner: a window-layout command runs as its menu
    /// row does and answers with the layout, a query answers through its
    /// handler, any other command runs its operands and is journaled.
    fn run_agent_request(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        right: RunRight,
    ) -> (RequestOutcome, Task<Message>) {
        run_agent_request(self, command, args, right)
    }

    /// The GUI step ADR-0006 runs before a boundary command: a drawing value
    /// the person is still typing on the sheet an agent saves is settled as
    /// their Save would, committed or put back on a typo (#3231). A save
    /// plans no reads, so it never reaches the deferred re-runs; Save As is
    /// refused at the channel's gate (it takes a path).
    ///
    /// The person's typed timing source on the sheet an agent saves or edits
    /// diagrams on lands first too, as its own undo step outside the agent's
    /// step, so the agent's edit is what the sheet keeps (#3522). Without a
    /// named document the edit acts on the sheet in view.
    fn settle_person_values_before(&mut self, command: &AppCommandId, args: &CommandArgs) {
        settle_person_values_before(self, command, args)
    }

    /// Why a request with `if_revision` = `expected` may not run, if it may
    /// not: its `document` names nothing, has no revision, or is at another.
    /// Checked again when a waiting agent request's work lands.
    pub(crate) fn revision_refusal(
        &mut self,
        args: &CommandArgs,
        expected: u64,
    ) -> Option<RequestOutcome> {
        revision_refusal(self, args, expected)
    }
}

fn run_command_request(
    app: &mut Signex,
    surface: RequestSurface,
    subject: Subject,
    request: CommandRequest,
) -> (RequestOutcome, Task<Message>) {
    app.extensions.fix();
    // A refusal's name belongs to the request that gave it (#4132).
    app.document_state.clear_refusal_code();
    // What the run wrote is only reported, inside (ADR-0008 D10).
    let (outcome, task, _) = app.run_admitted_request(surface, &subject, request);
    // A request run outside `update` starts the board job it owes, as
    // the end of `update` does (#3971), after the glyphs its strings owe
    // (#4383).
    let glyphs = app.sync_board_glyphs();
    let follow = [glyphs, app.start_admission_lines(), app.sync_board_work()];
    (outcome, Task::batch([task].into_iter().chain(follow)))
}

fn run_admitted_request(
    app: &mut Signex,
    surface: RequestSurface,
    subject: &Subject,
    request: CommandRequest,
) -> (RequestOutcome, Task<Message>, RunWrites) {
    let CommandRequest {
        command,
        args,
        if_revision,
    } = request;
    let (peer, origin) = app.request_source(surface);
    let admits = match app.request_admission((&command, &args), surface, subject, &peer) {
        Ok(admits) => admits,
        Err(refusal) => return (refusal, Task::none(), RunWrites::Nothing),
    };
    if let Some(expected) = if_revision
        && let Some(refusal) = app.revision_refusal(&args, expected)
    {
        return (refusal, Task::none(), RunWrites::Nothing);
    }
    let right = match admits {
        Admits::Runs(right) => right,
        Admits::NoRow => {
            let (outcome, task) = no_row::answer(app, surface, &command, args);
            return (outcome, task, RunWrites::Nothing);
        }
    };
    let rule = right.rule();
    // Every step the request records carries its command (#3067) and
    // the rule admission let it go on by (D7), and its client's name.
    let provenance = step_provenance(&command, &args, (origin, &peer), rule);
    // #4075: what a client's step is called, read before the run moves
    // `args`, and whose it is, from the peer admission read (ADR-0008 D3).
    let client_step = (matches!(surface, RequestSurface::Agent(_))
        && origin != signex_engine::StepOrigin::Window)
        .then(|| {
            let (pid, client) = peer.clone();
            let label = app.client_step_label(&command, &args);
            (label, crate::app::agent::Origin::Agent { pid, client })
        });
    let writes = watch_writes(app, (&command, &args), surface);
    let watch = app.watch_run();
    let (outcome, task) = app.stamped(&provenance, |app| match surface {
        RequestSurface::Gui { window } => {
            let (outcome, task) = with_right(app, right, |app| {
                app.dispatch_command_reporting(&command, args, window)
            });
            (
                RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
                task,
            )
        }
        RequestSurface::Headless => {
            let (outcome, task) = app.run_headless_request(&command, args, Some(right));
            (
                RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
                task,
            )
        }
        RequestSurface::Agent(_) => app.run_agent_request(&command, &args, right),
    });
    let outcome = app.with_landed_group(outcome, watch, surface);
    if let (Some((label, origin)), Some(group)) = (client_step, outcome.undo_group()) {
        app.record_client_step(group, label, &origin);
    }
    let ended = (&outcome, task.units() > 0);
    let wrote = check_writes(app, &writes, (subject, &peer, rule), ended);
    (outcome, task, wrote)
}

fn run_window_drag_tick(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Task<Message> {
    let Ok((right, provenance)) = admit_from_main_window(app, command, args) else {
        return Task::none();
    };
    app.stamped(&provenance, |app| {
        let person = crate::app::agent::Origin::Person;
        let (_, task) = app.logged_drag_tick(command, args, |app| {
            app.with_origin(person, |app| run_operands(app, right, command, args))
        });
        task
    })
}

fn run_window_replay(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    run: impl FnOnce(&mut Signex, RunRight) -> Task<Message>,
) -> Result<Task<Message>, RequestOutcome> {
    app.document_state.clear_refusal_code();
    let (right, provenance) = admit_from_main_window(app, command, args)?;
    Ok(app.stamped(&provenance, |app| run(app, right)))
}

/// The person's right to run `command` from the main window, and what its
/// undo steps are stamped with.
fn admit_from_main_window(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Result<(RunRight, Arc<StepProvenance>), RequestOutcome> {
    let surface = RequestSurface::Gui { window: None };
    let person = app.window_subject();
    let (peer, origin) = app.request_source(surface);
    match app.request_admission((command, args), surface, &person, &peer)? {
        Admits::Runs(right) => {
            let provenance = step_provenance(command, args, (origin, &peer), right.rule());
            Ok((right, provenance))
        }
        Admits::NoRow => Err(no_row::replay_refusal(app, command)),
    }
}

fn run_agent_request(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    right: RunRight,
) -> (RequestOutcome, Task<Message>) {
    if crate::app::agent::is_window_layout(command) {
        let (outcome, task) = app.run_agent_window_layout(command, args, right);
        return (
            RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
            task,
        );
    }
    crate::app::agent::keeping_typed_text(app, |app| serve_agent_request(app, command, args, right))
}

fn serve_agent_request(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    right: RunRight,
) -> (RequestOutcome, Task<Message>) {
    app.settle_person_values_before(command, args);
    // What those settles recorded is the person's, not this request's
    // group (#4218), as for an edit list.
    app.mark_person_drafts_landed();
    app.agent.serving = true;
    let ran = if app.commands.is_query(command.as_str()) {
        app.run_query_headless(command, args)
    } else {
        Some(app.journaled(command, args, |app| run_operands(app, right, command, args)))
    };
    app.agent.serving = false;
    match ran {
        Some((outcome, task)) => (
            RequestOutcome::of(app.commands.catalog(), command.as_str(), outcome),
            task,
        ),
        None => (
            RequestOutcome::refused("not a query", RefusalCause::NotAvailable),
            Task::none(),
        ),
    }
}

fn settle_person_values_before(app: &mut Signex, command: &AppCommandId, args: &CommandArgs) {
    let named = || super::document_operands::named(app, args).ok()?.path;
    let in_view = app.sheet_in_view();
    let first = (app.document_state).typed_values_before(command.as_str(), named, in_view);
    if let Some(path) = first.drawing_value {
        app.commit_live_drawing_edit_where(|sheet| sheet == path);
    }
    if let Some(path) = first.timing_source {
        app.commit_timing_drafts_where(&|sheet: &std::path::Path| sheet == path);
    }
}

fn revision_refusal(app: &mut Signex, args: &CommandArgs, expected: u64) -> Option<RequestOutcome> {
    let refused = |reason: String| Some(RequestOutcome::refused(reason, RefusalCause::Revision));
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return refused("`if_revision` needs the operand `document`".to_string());
    };
    app.reconcile_document_ids();
    let entry = match app.resolve_document_target(target) {
        Ok(entry) => entry,
        Err(why) => return refused(why),
    };
    let docs = &app.document_state;
    match app.document_revision(&entry) {
        Some(now) if now == expected => None,
        // A board whose strings' glyphs alone moved since (#4383).
        Some(_) if docs.key_holds_content_of(entry.key.as_ref(), expected) => None,
        Some(now) => refused(format!(
            "{} changed since revision {expected} (it is at {now}); read it again and retry. Nothing ran",
            entry.name
        )),
        None => refused(format!(
            "{} has no revision for `if_revision` to compare",
            entry.name
        )),
    }
}
