//! ADR-0008 D7 (#2326): a key, a menu row, a palette row, a context-menu row,
//! the socket's single command and its edit list, a headless run and a query
//! ask admission: as whom, and what a refusal does there: nothing changes, no
//! undo step appears, and the reason reaches whoever asked. These routes are
//! all this file speaks for. The tests read results only (the sheet,
//! the reply, Messages, the admission journal), so they hold wherever the
//! decision is asked from. Work met again later is in `readmission.rs`, a
//! core with no ceiling in `admission.rs` and `command/request/tests.rs`,
//! the canvas drag in `handlers/tests/command_log/sketch_drag.rs`.

use iced::Task;
use serde_json::{Value, json};
use signex_commands::admission::{Ceiling, Membership, RuleId};
use signex_commands::capability::Capability;
use signex_commands::permission::{AgentPermissionMode, PermissionVerdict};

use super::admission_journal::{Fixture, fixture};
use super::{WIRE_A, end_the_wire, uid};
use crate::app::command::{
    CommandArgs, CommandRequest, RefusalCause, RequestOutcome, RequestSurface,
};
use crate::app::command_palette::CommandAction;
use crate::app::core::ports::admission::{Action, Admission};
use crate::app::state::commands::core_commands;
use crate::app::state::queries::{CORE_QUERIES, CORE_REPORTS, COUNTING_QUERIES};
use crate::app::state::reads::READING_QUERIES;
use crate::app::{CommandPaletteMsg, ContextAction, ContextMenuMsg, Message, Signex, Tool, UiMsg};
use crate::command::catalog::{CatalogTextExt as _, metadata_for_str};
use crate::keymap::{AppCommandId, KeyStroke};
use crate::menu_bar::MenuMessage;
use crate::test_scope::TestScope;

pub(super) const SHEET: &str = "b.snxsch";
pub(super) const DELETE: &str = "delete_selection";

/// A way the person runs Delete Selection in the window.
type Route = fn(&mut Signex) -> Task<Message>;

const WINDOW_ROUTES: [(&str, Route); 4] = [
    ("key", by_key),
    ("menu row", by_menu_row),
    ("palette row", by_palette_row),
    ("context-menu row", by_context_menu_row),
];

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

fn by_key(app: &mut Signex) -> Task<Message> {
    let stroke = "Delete".parse::<KeyStroke>().expect("a key stroke");
    app.update(Message::Ui(UiMsg::KeymapStroke {
        window: None,
        stroke,
    }))
}

fn by_menu_row(app: &mut Signex) -> Task<Message> {
    app.update(Message::Menu(MenuMessage::Command(id(DELETE))))
}

fn by_palette_row(app: &mut Signex) -> Task<Message> {
    let label = metadata_for_str(DELETE)
        .expect("a catalog row")
        .label_in(&app.ui_state.i18n);
    let typed = CommandPaletteMsg::QueryChanged(label);
    let _task = app.update(Message::CommandPalette(typed));
    let row = (app.ui_state.command_palette.results.iter())
        .position(
            |entry| matches!(&entry.action, CommandAction::Command(id) if id.as_str() == DELETE),
        )
        .expect("the palette lists the command");
    app.update(Message::CommandPalette(CommandPaletteMsg::Select(row)))
}

fn by_context_menu_row(app: &mut Signex) -> Task<Message> {
    let row = ContextAction::Command {
        id: id(DELETE),
        project: None,
    };
    app.update(Message::ContextMenu(ContextMenuMsg::Action(row)))
}

/// One member, made the configured person, whose ceiling holds
/// `capabilities` and the session-wide flag as `session_wide` says.
pub(super) fn member_may(app: &mut Signex, capabilities: &[Capability], session_wide: bool) {
    let ceiling = Ceiling {
        project_read: true,
        capabilities: capabilities.iter().copied().collect(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide,
    };
    let person = signex_io::ActorId::opaque("member-a").expect("an opaque id");
    app.configured_person = person.clone();
    let membership = Membership::new([(person, ceiling)]).expect("one member");
    let (admission, _service) = Admission::desktop(membership);
    let old = std::mem::replace(&mut app.document_state.admission, admission);
    // The journal's lines go to the project's recorded bind.
    app.document_state.admission.keep_binds_of(old);
}

/// The fixture with the person on `b.snxsch`, a wire selected and no tool
/// or palette in the way of a command.
pub(super) fn person_at_the_sheet() -> Fixture {
    let mut f = fixture();
    f.app.interaction_state.current_tool = Tool::Select;
    end_the_wire(&mut f.app);
    let close = Message::CommandPalette(CommandPaletteMsg::Close);
    let _task = f.app.update(close);
    f
}

/// What a command could have changed on `b.snxsch`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SheetState {
    revision: u64,
    can_undo: bool,
    dirty: bool,
    pub(super) holds_the_wire: bool,
}

pub(super) fn sheet_state(f: &Fixture) -> SheetState {
    let path = f.dir.path().join(SHEET);
    let engine = &f.app.document_state.engines[&path];
    SheetState {
        revision: engine.revision(),
        can_undo: engine.can_undo(),
        dirty: f.app.document_state.is_document_dirty(&path),
        holds_the_wire: (engine.document().wires.iter()).any(|wire| wire.uuid == uid(WIRE_A)),
    }
}

/// The admission journal's lines on `command`: subject, verdict and rule.
fn lines_on(f: &Fixture, command: &str) -> Vec<(String, String, String)> {
    (f.admission().entries.into_iter())
        .filter(|entry| entry.command == command)
        .map(|entry| (entry.subject, entry.verdict, entry.rule))
        .collect()
}

pub(super) fn line_of(subject: &str, verdict: &str, rule: &str) -> (String, String, String) {
    (subject.into(), verdict.into(), rule.into())
}

/// The person's command by `route` on a ceiling that holds no edit: refused
/// as the person, said in Messages, and the sheet is as it was.
fn assert_the_person_is_refused(route: Route) {
    let scope = TestScope::begin();
    let mut f = person_at_the_sheet();
    member_may(&mut f.app, &[Capability::Read], true);
    let before = sheet_state(&f);
    let mark = crate::diagnostics::newest_entry_id();

    let task = route(&mut f.app);
    f.driver.settle(&mut f.app, task).unwrap();

    assert_eq!(sheet_state(&f), before);
    assert!(
        scope.said_since(mark, &[DELETE, "outside-ceiling"]),
        "{:?}",
        scope.lines_since(mark)
    );
    assert_eq!(
        lines_on(&f, DELETE),
        [line_of("person", "deny", "outside-ceiling")]
    );
}

#[test]
fn a_key_asks_admission_as_the_person_and_a_refusal_changes_nothing() {
    assert_the_person_is_refused(by_key);
}

#[test]
fn a_menu_row_asks_admission_as_the_person_and_a_refusal_changes_nothing() {
    assert_the_person_is_refused(by_menu_row);
}

#[test]
fn a_palette_row_asks_admission_as_the_person_and_a_refusal_changes_nothing() {
    assert_the_person_is_refused(by_palette_row);
}

#[test]
fn a_context_menu_row_asks_admission_as_the_person_and_a_refusal_changes_nothing() {
    assert_the_person_is_refused(by_context_menu_row);
}

/// Control for the four above: with the desktop's own ceiling each route
/// deletes the wire as one undoable step.
#[test]
fn each_window_route_runs_for_the_desktop_person() {
    for (name, route) in WINDOW_ROUTES {
        let mut f = person_at_the_sheet();
        let before = sheet_state(&f);
        assert!(before.holds_the_wire && !before.can_undo, "{before:?}");

        let task = route(&mut f.app);
        f.driver.settle(&mut f.app, task).unwrap();

        let after = sheet_state(&f);
        assert!(!after.holds_the_wire && after.can_undo, "{name}: {after:?}");
    }
}

fn color_args(f: &Fixture) -> Value {
    json!({"document": f.doc(SHEET), "at": [5, 0], "color": "#336699"})
}

/// The socket's single command is decided on its own row: a ceiling that
/// holds reads alone answers a query and refuses an edit to the same client.
#[test]
fn a_socket_edit_is_refused_as_the_agent_where_a_read_is_answered() {
    let mut f = fixture();
    member_may(&mut f.app, &[Capability::Read], true);
    let before = sheet_state(&f);

    let doc = f.doc(SHEET);
    let read = f.ask("read_document", json!({"document": doc}));
    let args = color_args(&f);
    let refused = f.ask("color_net", args);

    assert_eq!(read["status"], "answered", "{read}");
    assert_eq!(refused["status"], "refused", "{refused}");
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("outside-ceiling"), "{refused}");
    assert_eq!(refused["changed"], json!([]), "{refused}");
    assert_eq!(sheet_state(&f), before);
    let lines = lines_on(&f, "color_net");
    assert!(!lines.is_empty());
    let denied = line_of("agent", "deny", "outside-ceiling");
    assert!(lines.iter().all(|line| *line == denied), "{lines:?}");
}

/// An edit list is all or nothing at admission too: the edit before the
/// refused one, admitted on its own, is not applied either.
#[test]
fn a_refused_edit_of_a_list_keeps_the_admitted_edit_before_it_from_applying() {
    let mut f = fixture();
    member_may(&mut f.app, &Capability::ALL, false);
    let before = sheet_state(&f);
    let args = json!({
        "document": f.doc(SHEET),
        "expect_revision": before.revision,
        "edits": [
            {"id": "place_junction", "args": {"at": [20, 20]}},
            {"id": "place_no_erc", "args": {"at": "50,50"}},
        ],
    });

    let reply = f.ask("apply_edits", args);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    for part in ["edit 2", "place_no_erc", "session-wide"] {
        assert!(reason.contains(part), "{part}: {reason}");
    }
    assert_eq!(sheet_state(&f), before);
    assert_eq!(
        lines_on(&f, "place_junction"),
        [line_of("agent", "allow", "ceiling-holds")]
    );
    assert_eq!(
        lines_on(&f, "place_no_erc"),
        [line_of("agent", "deny", "session-wide")]
    );
}

/// `name` with `operands` as a headless run asks it, and what it left driven.
fn headless(f: &mut Fixture, name: &str, operands: &[&str]) -> RequestOutcome {
    let command = id(name);
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    let request = CommandRequest::new(command, args);
    let agent = f.app.agent_subject();
    let (outcome, task) = (f.app).run_command_request(RequestSurface::Headless, agent, request);
    f.driver.settle(&mut f.app, task).unwrap();
    outcome
}

fn assert_outside_the_ceiling(outcome: &RequestOutcome) {
    let RequestOutcome::Refused { reason, cause } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert_eq!(*cause, RefusalCause::Denied(RuleId::OutsideCeiling));
    assert!(reason.contains("outside-ceiling"), "{reason}");
}

/// That an allowed one runs is pinned in `tests/headless_undo_group.rs`, on
/// an app booted headless.
#[test]
fn a_headless_edit_is_refused_as_the_agent_and_changes_nothing() {
    let mut f = fixture();
    member_may(&mut f.app, &[Capability::Read], true);
    let before = sheet_state(&f);
    let document = format!("document={}", f.doc(SHEET));

    let operands = [document.as_str(), "at=5,0", "color=#336699"];
    let outcome = headless(&mut f, "color_net", &operands);

    assert_outside_the_ceiling(&outcome);
    assert_eq!(sheet_state(&f), before);
    assert_eq!(
        lines_on(&f, "color_net"),
        [line_of("agent", "deny", "outside-ceiling")]
    );
}

/// A query is decided on its own row as well: a ceiling that holds edits but
/// no reads answers neither the socket nor a headless run.
#[test]
fn a_query_outside_the_ceiling_is_refused_as_the_agent_and_answers_nothing() {
    let mut f = fixture();
    member_may(&mut f.app, &[Capability::Edit], true);
    let doc = f.doc(SHEET);

    let reply = f.ask("read_document", json!({"document": doc}));
    let document = format!("document={doc}");
    let outcome = headless(&mut f, "read_document", &[document.as_str()]);

    assert_eq!(reply["status"], "refused", "{reply}");
    let reason = reply["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("outside-ceiling"), "{reply}");
    assert!(reply["data"].is_null(), "{reply}");
    assert_outside_the_ceiling(&outcome);
    let lines = lines_on(&f, "read_document");
    assert!(!lines.is_empty());
    let denied = line_of("agent", "deny", "outside-ceiling");
    assert!(lines.iter().all(|line| *line == denied), "{lines:?}");
}

/// Every command and query of the core has a catalog row, and the desktop's
/// ceiling allows it to the person and to an agent acting for them (the
/// agent's mode and the channel's own list are asked elsewhere). A row that
/// is missing or unclassified would refuse the command to everyone.
#[test]
fn every_core_command_and_query_is_allowed_to_the_desktop_person_and_agent() {
    let (app, _task) = Signex::new();
    let commands = core_commands().map(|(id, _)| id);
    let queries = (CORE_QUERIES.iter().chain(CORE_REPORTS)).map(|(id, _)| *id);
    let reading = READING_QUERIES.iter().map(|(id, _)| *id);
    let counting = COUNTING_QUERIES.iter().map(|(id, _)| *id);
    let subjects = [app.window_subject(), app.agent_subject()];
    for name in commands.chain(queries).chain(reading).chain(counting) {
        let row = metadata_for_str(name);
        assert!(row.is_some(), "{name} has no catalog row");
        for subject in &subjects {
            let action = Action::of(row);
            let decision = (app.document_state.admission).decide(subject, &action, None);
            assert_eq!(
                decision.verdict,
                PermissionVerdict::Allow,
                "{name} for {subject:?}: {decision:?}"
            );
        }
    }
}
