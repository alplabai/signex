//! ADR-0008 D9 (SS-0b part 4, #3720): owed work is re-admitted under its
//! issuing subject and that subject's current ceiling, for every origin, and
//! owed work denied there leaves the document at its last finished state and
//! tells the holder in Messages with the rule id.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable as _;

use super::{AgentCall, AgentMsg, AgentReply, Input, app_in, line};
use crate::app::agent::Origin;
use crate::app::command::{
    CommandArgs, CommandOutcome, CommandRequest, RequestOutcome, RequestSurface,
};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::keymap::permission::AgentPermissionMode as Mode;
use crate::task_driver::TaskDriver;
use crate::test_scope::TestScope;

const CHILD_FILE: &str = "child.snxsch";

fn b(dir: &Path) -> std::path::PathBuf {
    dir.join("b.snxsch")
}

/// What the last finished state of `b.snxsch` is made of: its revision (an
/// edit, undo or redo moves it), whether it is dirty, and whether it holds
/// the child sheet.
fn finished_state(app: &Signex, dir: &Path) -> (u64, bool, bool) {
    let engine = &app.document_state.engines[&b(dir)];
    let child = (engine.document().child_sheets.iter()).any(|c| c.filename == CHILD_FILE);
    let dirty = app.document_state.is_document_dirty(&b(dir));
    (engine.revision(), dirty, child)
}

/// An `apply_edits` request on `b.snxsch` that places a sheet symbol, whose
/// link check reads the disk, sent as `pid` with the project in `mode`.
fn send_reading_edit(
    app: &mut Signex,
    dir: &Path,
    pid: u32,
    mode: Mode,
) -> (
    iced::futures::channel::oneshot::Receiver<String>,
    iced::Task<Message>,
) {
    let project = dir.join("P.snxprj");
    app.agent.permission.project_modes.insert(project, mode);
    let revision = app.document_state.engines[&b(dir)].revision();
    let edits = json!([{"id": "place_sheet_symbol", "args": {
        "start": "100,100", "end": "120,120", "name": "Child", "file": CHILD_FILE
    }}]);
    let args = json!({"document": b(dir).display().to_string(), "expect_revision": revision, "edits": edits});
    let text = line(app, "apply_edits", args);
    let (reply, answer) = AgentReply::channel();
    let call = AgentCall {
        pid: Some(pid),
        input: Input::Line(text),
        reply,
    };
    let task = app.update(Message::Agent(AgentMsg::Request(call)));
    (answer, task)
}

fn settled_reply(
    app: &mut Signex,
    task: iced::Task<Message>,
    answer: &mut iced::futures::channel::oneshot::Receiver<String>,
) -> Value {
    TaskDriver::new().settle(app, task).expect("the reads land");
    let reply = answer.try_recv().unwrap().expect("answered");
    serde_json::from_str(&reply).expect("JSON")
}

/// Whether Messages got a line since `mark` holding every one of `parts`
/// (the line is in the person's locale, with isolated arguments).
fn messages_hold(mark: Option<u64>, parts: &[&str]) -> bool {
    let said = crate::diagnostics::entries_since(mark).entries;
    said.iter()
        .any(|entry| parts.iter().all(|part| entry.message.contains(part)))
}

/// The person saves the sheet in view from the window, and the write lands.
fn save_from_the_window(app: &mut Signex) {
    let save = AppCommandId::new("save_document").expect("an id");
    let request = CommandRequest::new(save, CommandArgs::default());
    let person = app.window_subject();
    let surface = RequestSurface::Gui { window: None };
    let (outcome, task) = app.run_command_request(surface, person, request);
    assert!(
        !matches!(outcome, RequestOutcome::Refused { .. }),
        "{outcome:?}"
    );
    TaskDriver::new().settle(app, task).expect("the save lands");
}

/// SS-0b exit (1): owed agent work let in under Auto-edit is denied after a
/// drop to Plan. The document stays at its last finished state, the holder
/// gets a Messages line with the rule id, and a save after the denial
/// writes that state, nothing of the denied work.
#[test]
fn owed_agent_work_denied_after_a_drop_to_plan_is_told_in_messages_and_never_saved() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    crate::test_adapter::saves_to_disk(&mut app);
    let finished = finished_state(&app, dir.path());
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), 4261, Mode::AutoEdit);
    let project = dir.path().join("P.snxprj");
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::Plan);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(finished_state(&app, dir.path()), finished);
    assert!(
        messages_hold(mark, &["apply_edits", "mode-refuses"]),
        "{:?}",
        crate::diagnostics::entries_since(mark).entries
    );
    save_from_the_window(&mut app);
    let saved = std::fs::read_to_string(b(dir.path())).expect("the saved sheet");
    assert!(!saved.contains(CHILD_FILE), "{saved}");
}

/// Control: with the mode unchanged the owed work runs, and Messages gets
/// no denial line.
#[test]
fn owed_agent_work_runs_and_is_not_reported_denied_when_the_mode_is_unchanged() {
    // Only this thread's lines: another test's denial is not this one's.
    let scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), 4262, Mode::AutoEdit);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "answered", "{reply}");
    assert!(
        finished_state(&app, dir.path()).2,
        "the child sheet is placed"
    );
    assert!(!scope.said_since(mark, &["apply_edits", "mode-refuses"]));
}

/// Proof for the control above: the denial line it checks for is logged on
/// the test's own thread (the owed check in `update`), so the scope's
/// capture does see it after a drop to Plan.
#[test]
fn owed_agent_work_denied_after_a_drop_to_plan_is_seen_by_the_scope_plant() {
    let scope = TestScope::begin();
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let (mut answer, task) = send_reading_edit(&mut app, dir.path(), 4266, Mode::AutoEdit);
    let project = dir.path().join("P.snxprj");
    app.agent
        .permission
        .project_modes
        .insert(project, Mode::Plan);
    let mark = crate::diagnostics::newest_entry_id();

    let reply = settled_reply(&mut app, task, &mut answer);

    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        scope.said_since(mark, &["apply_edits", "mode-refuses"]),
        "{:?}",
        scope.lines()
    );
}

/// A headless run's `place_sheet_symbol` on `b.snxsch`, run as process
/// `pid`: it waits for its link check's read.
fn start_headless_edit(app: &mut Signex, dir: &Path, pid: u32) -> (u64, iced::Task<Message>) {
    let id = AppCommandId::new("place_sheet_symbol").expect("an id");
    let document = format!("document={}", b(dir).display());
    let operands = [
        document.as_str(),
        "start=100,100",
        "end=120,120",
        "name=Child",
        "file=child.snxsch",
    ];
    let args = CommandArgs::parse_operands(&id, &operands).expect("operands");
    let origin = Origin::agent(Some(pid));
    match app.with_origin(origin, |app| app.run_operands(&id, &args)) {
        (CommandOutcome::Deferred { ticket }, task) => (ticket, task),
        (outcome, _) => panic!("the edit waits for its read: {outcome:?}"),
    }
}

/// D9, every origin: a headless run has no socket, and its owed work still
/// meets admission again under the subject its run stamps. With no ceiling
/// by the time its read lands it is refused with `no-ceiling`, nothing
/// applies, and Messages says so.
#[test]
fn a_headless_edit_is_refused_with_no_ceiling_when_the_ceiling_went_before_its_read_landed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let finished = finished_state(&app, dir.path());
    let (ticket, task) = start_headless_edit(&mut app, dir.path(), 4263);
    app.document_state.admission.forget_membership();
    let mark = crate::diagnostics::newest_entry_id();

    let (outcome, _) = app.settle_deferred(ticket, task);

    let CommandOutcome::Disabled { reason } = &outcome else {
        panic!("refused: {outcome:?}");
    };
    assert!(reason.render_en_us().contains("no-ceiling"), "{outcome:?}");
    assert_eq!(finished_state(&app, dir.path()), finished);
    assert!(messages_hold(mark, &["place_sheet_symbol", "no-ceiling"]));
}

/// Control: a headless edit whose ceiling holds runs when its read lands.
#[test]
fn a_headless_edit_runs_when_its_ceiling_holds() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut app = app_in(dir.path());
    let (ticket, task) = start_headless_edit(&mut app, dir.path(), 4264);

    let (outcome, _) = app.settle_deferred(ticket, task);

    assert!(
        !matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert!(
        finished_state(&app, dir.path()).2,
        "the child sheet is placed"
    );
}
