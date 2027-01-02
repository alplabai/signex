//! The app side of the Command Log (#2458): a row per catalog command that
//! ran, recorded once per outer dispatch, and the panel's actions (filters,
//! Replay, copy, Save log as…, Jump to). The model is
//! `panels::command_log::model`; the panel is `panels::command_log`. Rules:
//! `docs/COMMAND_LOG.md`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use serde_json::{Map, Value};
use signex_i18n::{ids, t};
use signex_types::schematic::{SelectedItem, SelectedKind};

use crate::app::command::request::with_right;
use crate::app::command::{CommandArgs, CommandOutcome, ReplayRefusal};
use crate::app::document_ids::DocumentTarget;
use crate::app::{Message, Signex};
use crate::command::catalog::CommandMetadata;
use crate::keymap::{AppCommandId, installed_label};
use crate::panels::PanelMsg;
use crate::panels::command_log::RecordedTargets;
use crate::panels::command_log::{
    COPIED_FOR, CommandLogMsg, CopyTarget, JumpTarget, LogOutcome, LogRow, LogSource,
    result_line_of,
};

#[path = "command_log_replay/mod.rs"]
mod replay;
pub(crate) use replay::{BoardDrop, ReplayBook};
#[cfg(test)]
#[path = "tests/command_log/mod.rs"]
mod tests;

/// The default name Save log as… offers.
const SAVE_FILE_NAME: &str = "command-log.jsonl";

/// A command being run: when it started, `None` when it runs inside another
/// logged command (an undocked window's undo, an agent request) and is not
/// logged again.
pub(crate) struct LogTicket {
    started: Option<Instant>,
}

/// The message a Command Log action sends back to the panel.
fn panel_message(msg: CommandLogMsg) -> Message {
    Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::CommandLog(msg)))
}

/// What a dispatch outcome reads as in the log: the reason of a refusal
/// verbatim.
pub(crate) fn dispatch_outcome(id: &str, outcome: &CommandOutcome) -> LogOutcome {
    match outcome {
        CommandOutcome::Ran | CommandOutcome::Answered(_) => LogOutcome::Ok(None),
        // In English, as the log reads the other outcomes.
        CommandOutcome::Disabled { reason } => {
            LogOutcome::Failed(signex_i18n::RenderTranslatable::render_en_us(reason))
        }
        CommandOutcome::UnknownId => LogOutcome::Failed(format!("unknown command `{id}`")),
        CommandOutcome::NoBridgeArm => {
            LogOutcome::Failed(format!("`{id}` has no dispatch arm yet"))
        }
        CommandOutcome::NotHeadless => {
            LogOutcome::Failed("not runnable outside a headless run".to_string())
        }
        CommandOutcome::Deferred { .. } => LogOutcome::Warn("waiting for its reads".to_string()),
    }
}

/// [`dispatch_outcome`] as a row shows it: an edit that landed and whose
/// answer waits for its DRC check says so (#4114).
fn logged_outcome(app: &Signex, command: &AppCommandId, outcome: &CommandOutcome) -> LogOutcome {
    match outcome {
        CommandOutcome::Deferred { ticket } if app.owes_copper_check(*ticket) => {
            LogOutcome::Warn("waiting for its DRC check".to_string())
        }
        // A check that failed before its worker started (#4141).
        CommandOutcome::Answered(answer) => crate::app::command::answered_row_outcome(answer)
            .unwrap_or_else(|| dispatch_outcome(command.as_str(), outcome)),
        _ => dispatch_outcome(command.as_str(), outcome),
    }
}

/// What an agent reply reads as in the log: its reason as the text.
fn verdict_outcome(status: crate::app::agent::Status, reason: Option<String>) -> LogOutcome {
    use crate::app::agent::Status;
    match status {
        Status::Ran | Status::Answered => LogOutcome::Ok(reason),
        Status::Refused => LogOutcome::Failed(reason.unwrap_or_else(|| "refused".to_string())),
        Status::Failed => LogOutcome::Failed(reason.unwrap_or_else(|| "failed".to_string())),
    }
}

/// The operands of `args` as the log keeps them: name to the text given.
pub(crate) fn operands_of(args: &CommandArgs) -> Map<String, Value> {
    args.operand_texts()
        .iter()
        .map(|(name, text)| (name.clone(), Value::String(text.clone())))
        .collect()
}

impl Signex {
    /// Start a command; [`Self::command_log_leave`] ends it. Only the
    /// outermost one, outside an agent request, is logged.
    pub(crate) fn command_log_enter(&mut self) -> LogTicket {
        command_log_enter(self)
    }

    /// End a command; how long it took when it is to be logged.
    pub(crate) fn command_log_leave(&mut self, ticket: LogTicket) -> Option<Duration> {
        command_log_leave(self, ticket)
    }

    /// Run `command` through `run` and log it once, as the person's (or a
    /// headless run's) command from `window`.
    pub(crate) fn logged_command(
        &mut self,
        command: &AppCommandId,
        operands: Map<String, Value>,
        window: Option<iced::window::Id>,
        run: impl FnOnce(&mut Self) -> (CommandOutcome, Task<Message>),
    ) -> (CommandOutcome, Task<Message>) {
        logged_command(self, command, operands, window, run)
    }

    /// [`Self::logged_command`] for a canvas sketch drag tick (#3720): the
    /// drag's first tick logs its row, and each tick after adds its offset to
    /// that row's `by`, so one drag reads as one row. A tick that fails gets
    /// a row of its own.
    pub(crate) fn logged_drag_tick(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
        run: impl FnOnce(&mut Self) -> (CommandOutcome, Task<Message>),
    ) -> (CommandOutcome, Task<Message>) {
        logged_drag_tick(self, command, args, run)
    }

    /// [`Self::logged_command`] for a command that acts on `targets`, read
    /// before it ran: its row keeps them for Replay.
    pub(crate) fn logged_command_on(
        &mut self,
        command: &AppCommandId,
        operands: Map<String, Value>,
        targets: Option<RecordedTargets>,
        window: Option<iced::window::Id>,
        run: impl FnOnce(&mut Self) -> (CommandOutcome, Task<Message>),
    ) -> (CommandOutcome, Task<Message>) {
        logged_command_on(self, command, operands, targets, window, run)
    }

    /// Log an agent request once it has its verdict. A request whose token
    /// did not match names no command (`id` is `None`) and is not logged; one
    /// whose reply waits for its reads is logged as waiting and takes its
    /// outcome when it answers ([`Self::settle_agent_log_row`]).
    pub(crate) fn log_agent_request(
        &mut self,
        ticket: LogTicket,
        pid: Option<u32>,
        input: &crate::app::agent::Input,
        id: Option<&str>,
        (status, reason, answer): (crate::app::agent::Status, Option<String>, Option<&Value>),
        waits: bool,
    ) {
        log_agent_request(
            self,
            ticket,
            pid,
            input,
            id,
            (status, reason, answer),
            waits,
        )
    }

    /// A waiting agent request of `pid` for `id` was answered: its row takes
    /// the outcome, and the result line of `answer`.
    pub(crate) fn settle_agent_log_row(
        &mut self,
        pid: Option<u32>,
        id: &str,
        status: crate::app::agent::Status,
        reason: Option<&str>,
        answer: Option<&Value>,
    ) {
        settle_agent_log_row(self, pid, id, status, reason, answer)
    }

    /// A part placed from the window landed: the row of the command that
    /// started the placement shows the part's designator and position
    /// (#3290). Nothing when no row waits.
    pub(crate) fn note_placement_committed(&mut self, designator: &str, at: [f64; 2]) {
        note_placement_committed(self, designator, at)
    }

    /// The placement ended without a part: its row keeps no result line.
    pub(crate) fn note_placement_cancelled(&mut self) {
        note_placement_cancelled(self)
    }

    /// Show what `answer` said that matters under the command of row `seq`
    /// (#2692); nothing when it says none of it.
    fn note_result_line(&mut self, seq: u64, answer: Option<&Value>) {
        note_result_line(self, seq, answer)
    }

    /// Row `seq`, the person's run that waited for its DRC check (#4114),
    /// ran: it takes `outcome` (a warning when its check was incomplete or
    /// failed, #4141) and the result line of `answer`.
    pub(crate) fn settle_checked_row(&mut self, seq: u64, outcome: LogOutcome, answer: &Value) {
        settle_checked_row(self, seq, outcome, answer)
    }

    /// Who a dispatch came from: the person in the main window or an
    /// undocked one, or the agent of a headless run.
    fn dispatch_source(&self, window: Option<iced::window::Id>) -> LogSource {
        dispatch_source(self, window)
    }

    /// The source of an agent's row, by its transport (#3685): a headless
    /// run is the CLI, a socket client an agent whatever it calls itself.
    pub(crate) fn agent_log_source(&self, client: Option<String>, pid: Option<u32>) -> LogSource {
        agent_log_source(self, client, pid)
    }

    /// The document a command acted on: the one its `document` operand
    /// names, else the one its window shows.
    fn command_document(
        &self,
        window: Option<iced::window::Id>,
        operands: &Map<String, Value>,
    ) -> Option<PathBuf> {
        command_document(self, window, operands)
    }

    /// The file of the document the `document` operand names, when it
    /// resolves.
    pub(crate) fn named_document(&self, operands: &Map<String, Value>) -> Option<PathBuf> {
        named_document(self, operands)
    }

    /// Add a row for `command` and show it in the panel. Returns its number,
    /// `None` while logging is paused.
    pub(crate) fn record_command(
        &mut self,
        command: &str,
        operands: Map<String, Value>,
        outcome: LogOutcome,
        took: Duration,
        source: LogSource,
        document: Option<PathBuf>,
    ) -> Option<u64> {
        record_command(self, command, operands, outcome, took, source, document)
    }

    /// The project file of `document`, else of the document in view.
    fn project_file_of(&self, document: Option<&Path>) -> Option<PathBuf> {
        project_file_of(self, document)
    }

    /// Give the panel context (and every undocked window's) the log as it
    /// is now, with the agent socket's endpoint.
    pub(crate) fn sync_command_log_panel_ctx(&mut self) {
        sync_command_log_panel_ctx(self)
    }

    /// The footer's endpoint changed (the listener came up or went away):
    /// show the new one.
    pub(crate) fn sync_command_log_endpoint(&mut self) {
        sync_command_log_endpoint(self)
    }

    /// Run one Command Log panel action.
    pub(crate) fn handle_command_log_message(&mut self, msg: CommandLogMsg) -> Task<Message> {
        handle_command_log_message(self, msg)
    }

    /// Put the row's CLI line or full error on the clipboard and show
    /// "Copied" on its button for a moment.
    fn copy_from_row(&mut self, seq: u64, target: CopyTarget) -> Task<Message> {
        copy_from_row(self, seq, target)
    }

    /// Copy as script (#2692): the picked rows as one JSON Lines script on
    /// the clipboard. Nothing when it would hold no command.
    fn copy_script(&mut self) -> Task<Message> {
        copy_script(self)
    }

    /// Put `copied` on the clipboard and show "Copied" on `target`'s button
    /// for a moment.
    fn copy_with_flash(&mut self, copied: String, target: CopyTarget) -> Task<Message> {
        copy_with_flash(self, copied, target)
    }

    /// Replay: run the row's command again as the person's command, on what
    /// it acted on, and log it as a new row. Rules: `docs/COMMAND_LOG.md`.
    fn replay_logged_command(&mut self, seq: u64) -> Task<Message> {
        replay_logged_command(self, seq)
    }

    /// Log a Replay that did not run as a new failed GUI row with `reason`,
    /// on the document and targets of the row it replays.
    fn record_refused_replay(&mut self, row: &LogRow, reason: String) {
        record_refused_replay(self, row, reason)
    }

    /// Jump to: show the object the row's arguments name on its sheet, the
    /// sheet brought forward when it is open. Said in Messages when it is
    /// not on the sheet in view.
    fn jump_to_logged_object(&mut self, seq: u64) {
        jump_to_logged_object(self, seq)
    }

    /// Save log as…: ask for a file, off the update thread, for the log as
    /// it is now, as JSON Lines. Nothing is written unless one is picked.
    fn save_command_log(&mut self) -> Task<Message> {
        save_command_log(self)
    }

    /// The save dialog answered: write `text` to the picked `path`, off the
    /// update thread.
    fn write_command_log(
        &mut self,
        path: crate::io_ports::SavePick,
        text: String,
    ) -> Task<Message> {
        write_command_log(self, path, text)
    }
}

fn command_log_enter(app: &mut Signex) -> LogTicket {
    let state = &mut app.ui_state.command_log;
    let outer = state.nesting == 0 && !app.agent.serving;
    state.nesting += 1;
    LogTicket {
        started: outer.then(Instant::now),
    }
}

fn command_log_leave(app: &mut Signex, ticket: LogTicket) -> Option<Duration> {
    let state = &mut app.ui_state.command_log;
    state.nesting = state.nesting.saturating_sub(1);
    ticket.started.map(|started| started.elapsed())
}

fn logged_command(
    app: &mut Signex,
    command: &AppCommandId,
    operands: Map<String, Value>,
    window: Option<iced::window::Id>,
    run: impl FnOnce(&mut Signex) -> (CommandOutcome, Task<Message>),
) -> (CommandOutcome, Task<Message>) {
    app.logged_command_on(command, operands, None, window, run)
}

fn logged_drag_tick(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
    run: impl FnOnce(&mut Signex) -> (CommandOutcome, Task<Message>),
) -> (CommandOutcome, Task<Message>) {
    let operands = operands_of(args);
    let Some(seq) = app.sketch_drag_row(&operands) else {
        let before = app
            .ui_state
            .command_log
            .log
            .rows()
            .next_back()
            .map(|r| r.seq);
        let ran = app.logged_command(command, operands, None, run);
        let newest = app
            .ui_state
            .command_log
            .log
            .rows()
            .next_back()
            .map(|r| r.seq);
        app.start_sketch_drag_row(newest.filter(|seq| Some(*seq) != before));
        return ran;
    };
    app.begin_replay_capture();
    let (outcome, task) = run(app);
    // The tick's edit is in the row's `by`, as the first tick's was.
    let _edit = app.end_replay_capture();
    if dispatch_outcome(command.as_str(), &outcome).is_failed() {
        return app.logged_command(command, operands, None, |_| (outcome, task));
    }
    app.continue_sketch_drag_row(seq, &operands);
    (outcome, task)
}

fn logged_command_on(
    app: &mut Signex,
    command: &AppCommandId,
    operands: Map<String, Value>,
    targets: Option<RecordedTargets>,
    window: Option<iced::window::Id>,
    run: impl FnOnce(&mut Signex) -> (CommandOutcome, Task<Message>),
) -> (CommandOutcome, Task<Message>) {
    let ticket = app.command_log_enter();
    // The window's document as it ran: a command may close or switch it.
    let document = app.command_document(window, &operands);
    let is_outer = ticket.started.is_some();
    let target_guard = is_outer
        .then(|| app.read_target_guard(command, document.as_deref(), targets.as_ref()))
        .flatten();
    if is_outer {
        app.begin_replay_capture();
    }
    let (outcome, task) = run(app);
    let captured = if is_outer {
        app.end_replay_capture()
    } else {
        None
    };
    if let Some(took) = app.command_log_leave(ticket) {
        let logged = logged_outcome(app, command, &outcome);
        let ran = !logged.is_failed();
        // An extension's own command is a source of its own (#2692).
        let source = LogSource::of_extension_command(command.as_str())
            .unwrap_or_else(|| app.dispatch_source(window));
        let document = if targets.is_some() || captured.is_some() {
            document
        } else {
            app.command_document(window, &operands)
        };
        let seq = app.record_command(command.as_str(), operands, logged, took, source, document);
        if let Some(seq) = seq {
            if let CommandOutcome::Answered(answer) = &outcome {
                app.note_result_line(seq, Some(answer));
            } else if let CommandOutcome::Deferred { ticket } = outcome {
                // Settled when its check lands (#4114).
                app.note_copper_check_row(ticket, seq);
            } else if ran && let Some(acted) = targets.as_ref().filter(|t| !t.is_empty()) {
                // A replay-safe command run on the selection says how
                // many items it acted on, as its operand run's answer
                // does (#3290).
                let answer = serde_json::json!({ "edits": acted.len() });
                app.note_result_line(seq, Some(&answer));
            }
            // No part in hand: the picker opened and the part lands on a
            // later click, which writes this row's result line (#3290).
            if command.as_str() == "place_component" && matches!(outcome, CommandOutcome::Ran) {
                app.ui_state.command_log.log.await_placement(seq);
            }
            app.keep_replay_input(seq, command, targets, captured, ran);
            if let Some(guard) = target_guard {
                app.keep_target_guard(seq, guard);
            }
        }
    }
    (outcome, task)
}

fn log_agent_request(
    app: &mut Signex,
    ticket: LogTicket,
    pid: Option<u32>,
    input: &crate::app::agent::Input,
    id: Option<&str>,
    (status, reason, answer): (crate::app::agent::Status, Option<String>, Option<&Value>),
    waits: bool,
) {
    let took = app.command_log_leave(ticket);
    let (Some(took), Some(id), crate::app::agent::Input::Line(line)) = (took, id, input) else {
        return;
    };
    // Only the arguments and the client's name; never the token.
    let request: Value = serde_json::from_str(line).unwrap_or(Value::Null);
    let operands = request
        .get("args")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let client = request
        .get("client")
        .and_then(Value::as_str)
        .map(str::to_string);
    let outcome = if waits {
        LogOutcome::Warn("waiting for its reads".to_string())
    } else {
        verdict_outcome(status, reason)
    };
    let document = app.named_document(&operands);
    let source = app.agent_log_source(client, pid);
    let seq = app.record_command(id, operands, outcome, took, source, document);
    let Some(seq) = seq else {
        return;
    };
    if waits {
        app.ui_state.command_log.log.await_reply(pid, id, seq);
    } else {
        app.note_result_line(seq, answer);
    }
}

fn settle_agent_log_row(
    app: &mut Signex,
    pid: Option<u32>,
    id: &str,
    status: crate::app::agent::Status,
    reason: Option<&str>,
    answer: Option<&Value>,
) {
    let log = &mut app.ui_state.command_log.log;
    if let Some(seq) = log.take_awaiting(pid, id) {
        log.settle(seq, verdict_outcome(status, reason.map(str::to_string)));
        if let Some(line) = answer.and_then(result_line_of) {
            log.set_result_line(seq, line);
        }
        app.sync_command_log_panel_ctx();
    }
}

fn note_placement_committed(app: &mut Signex, designator: &str, at: [f64; 2]) {
    let Some(seq) = app.ui_state.command_log.log.take_placement() else {
        return;
    };
    let answer = serde_json::json!({ "designator": designator, "at": at });
    app.note_result_line(seq, Some(&answer));
}

fn note_placement_cancelled(app: &mut Signex) {
    app.ui_state.command_log.log.cancel_placement();
}

fn settle_checked_row(app: &mut Signex, seq: u64, outcome: LogOutcome, answer: &Value) {
    app.ui_state.command_log.log.settle(seq, outcome);
    app.note_result_line(seq, Some(answer));
    app.sync_command_log_panel_ctx();
}

fn note_result_line(app: &mut Signex, seq: u64, answer: Option<&Value>) {
    if let Some(line) = answer.and_then(result_line_of) {
        app.ui_state.command_log.log.set_result_line(seq, line);
        app.sync_command_log_panel_ctx();
    }
}

fn dispatch_source(app: &Signex, window: Option<iced::window::Id>) -> LogSource {
    if let crate::app::agent::Origin::Agent { pid, client } = &app.agent.origin {
        return app.agent_log_source(client.clone(), *pid);
    }
    let undocked = window
        .filter(|w| app.ui_state.main_window_id != Some(*w))
        .and_then(|w| app.document_state.sheet_path_for_window(w, &app.ui_state))
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    LogSource::Gui { window: undocked }
}

fn agent_log_source(app: &Signex, client: Option<String>, pid: Option<u32>) -> LogSource {
    if app.agent_transport() == signex_engine::StepOrigin::Cli {
        LogSource::Cli { pid }
    } else {
        LogSource::of_agent(client, pid)
    }
}

fn command_document(
    app: &Signex,
    window: Option<iced::window::Id>,
    operands: &Map<String, Value>,
) -> Option<PathBuf> {
    if let Some(named) = app.named_document(operands) {
        return Some(named);
    }
    match window.filter(|w| app.ui_state.main_window_id != Some(*w)) {
        Some(w) => app
            .document_state
            .sheet_path_for_window(w, &app.ui_state)
            .cloned(),
        None => app.active_tab_path(),
    }
}

fn named_document(app: &Signex, operands: &Map<String, Value>) -> Option<PathBuf> {
    let text = operands.get("document")?.as_str()?;
    let target = DocumentTarget::parse(text).ok()?;
    app.resolve_document_target(&target).ok()?.path
}

/// What a row calls the command `row` is of, in the UI language: an
/// extension's by the extension's name too, as the palette does.
fn label_of(app: &Signex, row: &CommandMetadata) -> String {
    let id = AppCommandId::new(row.id).ok();
    match id.as_ref().and_then(AppCommandId::extension_name) {
        Some(extension) => installed_label(&app.ui_state.i18n, extension, row.label),
        None => t!(app.ui_state.i18n, row.label).into_string(),
    }
}

fn record_command(
    app: &mut Signex,
    command: &str,
    operands: Map<String, Value>,
    outcome: LogOutcome,
    took: Duration,
    source: LogSource,
    document: Option<PathBuf>,
) -> Option<u64> {
    let meta = app.commands.row(command);
    let label = meta.map_or_else(|| command.to_string(), |meta| label_of(app, meta));
    let undoable = meta.is_some_and(|meta| meta.flags.undoable);
    let view_only = meta
        .is_some_and(|meta| matches!(meta.category, "view" | "select") && !meta.flags.mutates_doc);
    let project = app.project_file_of(document.as_deref());
    let row = LogRow {
        seq: 0,
        at: chrono::Local::now(),
        source,
        command: command.to_string(),
        label,
        operands,
        outcome,
        took,
        document,
        project,
        undoable,
        view_only,
        undone_at: None,
        result_line: None,
    };
    let seq = app.ui_state.command_log.log.record(row);
    if seq.is_some() {
        app.sync_command_log_panel_ctx();
    }
    seq
}

fn project_file_of(app: &Signex, document: Option<&Path>) -> Option<PathBuf> {
    let state = &app.document_state;
    document
        .and_then(|path| state.document_project(path))
        .or_else(|| state.active_document_project())
        .map(|project| project.path.clone())
}

fn sync_command_log_panel_ctx(app: &mut Signex) {
    let endpoint = app.agent_listening_endpoint();
    app.ui_state.command_log.endpoint = endpoint;
    let shown = (*app.ui_state.command_log).clone();
    let shared = Arc::new(shown.with_picked_script(app.commands.catalog()));
    app.document_view.panel_ctx.command_log = Arc::clone(&shared);
    for ctx in app.document_view.window_panel_ctx.values_mut() {
        ctx.command_log = Arc::clone(&shared);
    }
}

fn sync_command_log_endpoint(app: &mut Signex) {
    if app.ui_state.command_log.endpoint != app.agent_listening_endpoint() {
        app.sync_command_log_panel_ctx();
    }
}

fn handle_command_log_message(app: &mut Signex, msg: CommandLogMsg) -> Task<Message> {
    let state = &mut app.ui_state.command_log;
    let task = match msg {
        CommandLogMsg::FilterChanged(query) => {
            state.log.filters.query = query;
            Task::none()
        }
        CommandLogMsg::SourceToggled(kind) => {
            state.log.toggle_source(kind);
            Task::none()
        }
        CommandLogMsg::ResultFilterPicked(result) => {
            state.log.filters.result = result;
            Task::none()
        }
        CommandLogMsg::RowSelected(seq) => {
            state.pick_row(seq);
            Task::none()
        }
        CommandLogMsg::RowToggled(seq) => {
            state.toggle_row(seq);
            Task::none()
        }
        CommandLogMsg::DocumentFilterPicked(document) => {
            state.log.filters.document = document;
            Task::none()
        }
        CommandLogMsg::PauseToggled => {
            state.log.paused = !state.log.paused;
            Task::none()
        }
        CommandLogMsg::Cleared => {
            state.log.clear();
            // A document filter outlives no rows of its own (#2692).
            state.log.filters.document = None;
            state.selected = None;
            state.picked.clear();
            state.copied = None;
            Task::none()
        }
        CommandLogMsg::FollowNewestToggled => {
            state.follow_newest = !state.follow_newest;
            Task::none()
        }
        CommandLogMsg::MoreToggled => {
            state.more_open = !state.more_open;
            Task::none()
        }
        CommandLogMsg::ViewCommandsToggled => {
            state.log.show_view_commands = !state.log.show_view_commands;
            Task::none()
        }
        CommandLogMsg::CopiedFlashEnded(flash) => {
            if state.copied.is_some_and(|(_, current)| current == flash) {
                state.copied = None;
            }
            Task::none()
        }
        CommandLogMsg::CopyCliRequested(seq) => app.copy_from_row(seq, CopyTarget::Cli),
        CommandLogMsg::CopyErrorRequested(seq) => app.copy_from_row(seq, CopyTarget::Error),
        CommandLogMsg::CopyScriptRequested => app.copy_script(),
        CommandLogMsg::ReplayRequested(seq) => app.replay_logged_command(seq),
        CommandLogMsg::JumpRequested(seq) => {
            app.jump_to_logged_object(seq);
            Task::none()
        }
        CommandLogMsg::SaveRequested => app.save_command_log(),
        CommandLogMsg::SavePicked { path, text } => app.write_command_log(path, text),
        CommandLogMsg::Saved(result) => {
            command_log_saved(&app.ui_state.i18n, result);
            Task::none()
        }
    };
    app.sync_command_log_panel_ctx();
    task
}

fn copy_from_row(app: &mut Signex, seq: u64, target: CopyTarget) -> Task<Message> {
    let Some(row) = app.ui_state.command_log.log.row(seq) else {
        return Task::none();
    };
    let copied = match target {
        CopyTarget::Cli => {
            let placeholder = t!(app.ui_state.i18n, ids::COMMAND_LOG_CLI_NO_PROJECT).into_string();
            row.cli_line(&placeholder)
        }
        CopyTarget::Error => row.outcome.text().unwrap_or_default().to_string(),
        // A row has no script of its own; the picked rows do.
        CopyTarget::Script => return Task::none(),
    };
    app.copy_with_flash(copied, target)
}

fn copy_script(app: &mut Signex) -> Task<Message> {
    let script = app.ui_state.command_log.script(app.commands.catalog());
    if script.commands == 0 {
        return Task::none();
    }
    app.copy_with_flash(script.text, CopyTarget::Script)
}

fn copy_with_flash(app: &mut Signex, copied: String, target: CopyTarget) -> Task<Message> {
    let flash = app.ui_state.command_log.start_flash(target);
    Task::batch([
        crate::io_ports::copy_text(copied),
        Task::perform(crate::io_ports::sleep(COPIED_FOR), move |()| {
            panel_message(CommandLogMsg::CopiedFlashEnded(flash))
        }),
    ])
}

fn replay_logged_command(app: &mut Signex, seq: u64) -> Task<Message> {
    let Some(row) = app.ui_state.command_log.log.row(seq).cloned() else {
        return Task::none();
    };
    let Ok(command) = AppCommandId::new(row.command.as_str()) else {
        let line = t!(
            app.ui_state.i18n,
            ids::COMMAND_LOG_NOT_A_COMMAND,
            "command" => row.command.as_str(),
        );
        crate::diagnostics::log_warning(line.into_string());
        return Task::none();
    };
    if app.refuse_unproven_replay(&row) {
        return Task::none();
    }
    let ran = if row.has_given_operands() {
        let texts = row.operand_texts();
        app.replay_operands(&command, row.operands.clone(), &texts)
    } else {
        app.run_window_replay(&command, &CommandArgs::none(), |app, right| {
            with_right(app, right, |app| {
                app.replay_without_operands(&row, &command)
            })
        })
        .map_err(ReplayRefusal::Request)
    };
    match ran {
        Ok(task) => return task,
        Err(ReplayRefusal::Operands(error)) => {
            app.record_refused_replay(&row, error.render_en_us());
        }
        Err(ReplayRefusal::Request(refusal)) => {
            replay::log_unadmitted_replay(app, &row, refusal);
        }
    }
    Task::none()
}

fn record_refused_replay(app: &mut Signex, row: &LogRow, reason: String) {
    let document = row
        .document
        .clone()
        .or_else(|| app.command_document(None, &row.operands));
    let targets = app.ui_state.command_log.log.targets_of(row.seq).cloned();
    let seq = app.record_command(
        row.command.as_str(),
        row.operands.clone(),
        LogOutcome::Failed(reason),
        Duration::ZERO,
        LogSource::Gui { window: None },
        document,
    );
    if let (Some(seq), Some(targets)) = (seq, targets) {
        app.ui_state.command_log.log.keep_targets(seq, targets);
        app.sync_command_log_panel_ctx();
    }
}

fn jump_to_logged_object(app: &mut Signex, seq: u64) {
    let Some(row) = app.ui_state.command_log.log.row(seq).cloned() else {
        return;
    };
    let Some(target) = row.jump_target() else {
        return;
    };
    if let Some(document) = row.document.as_deref()
        && app.active_tab_path().as_deref() != Some(document)
    {
        let _focused = app.focus_open_sheet(document);
    }
    let found = match &target {
        JumpTarget::Point((x, y)) => Some((*x, *y, None)),
        JumpTarget::Designator(name) => app.active_schematic().and_then(|sheet| {
            sheet
                .symbols
                .iter()
                .find(|symbol| symbol.reference == *name)
                .map(|symbol| {
                    let item = SelectedItem::new(symbol.uuid, SelectedKind::Symbol);
                    (symbol.position.x, symbol.position.y, Some(item))
                })
        }),
        JumpTarget::Net(name) => app.active_schematic().and_then(|sheet| {
            sheet
                .labels
                .iter()
                .find(|label| label.text == *name)
                .map(|label| {
                    let item = SelectedItem::new(label.uuid, SelectedKind::Label);
                    (label.position.x, label.position.y, Some(item))
                })
        }),
    };
    match found {
        Some((x, y, select)) => app.focus_world_point(x, y, select),
        None => {
            let name = match &target {
                JumpTarget::Designator(name) | JumpTarget::Net(name) => name.as_str(),
                JumpTarget::Point(_) => "",
            };
            let line = t!(app.ui_state.i18n, ids::COMMAND_LOG_NOT_IN_VIEW, "name" => name);
            crate::diagnostics::log_info(line.into_string());
        }
    }
}

fn save_command_log(app: &mut Signex) -> Task<Message> {
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::COMMAND_LOG_SAVE_TITLE)
        .filter_in(i18n, ids::COMMAND_LOG_SAVE_FILTER, &["jsonl"])
        .set_file_name(SAVE_FILE_NAME);
    let text = app.ui_state.command_log.log.to_jsonl();
    Task::perform(dialog.save_file(), move |picked| match picked {
        Some(path) => panel_message(CommandLogMsg::SavePicked { path, text }),
        None => Message::noop(),
    })
}

fn write_command_log(
    app: &mut Signex,
    path: crate::io_ports::SavePick,
    text: String,
) -> Task<Message> {
    let file = app.admit_picked_file(&path);
    let path = path.into_path();
    Task::perform(
        async move {
            match file.write(text.into_bytes()).await {
                Ok(()) => Ok(path),
                Err(why) => Err(format!("{}: {why}", path.display())),
            }
        },
        |result| panel_message(CommandLogMsg::Saved(result)),
    )
}

/// Say in Messages where the log went, or why it did not.
fn command_log_saved(i18n: &signex_i18n::I18n, result: Result<PathBuf, String>) {
    match result {
        Ok(path) => {
            let path = path.display().to_string();
            let line = t!(i18n, ids::COMMAND_LOG_SAVED_TO, "path" => path);
            crate::diagnostics::log_info(line.into_string());
        }
        Err(why) => {
            let line = t!(i18n, ids::COMMAND_LOG_NOT_SAVED, "why" => why);
            crate::diagnostics::log_warning(line.into_string());
        }
    }
}
