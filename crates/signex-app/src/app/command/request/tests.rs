//! #2495: one request path. Each surface's request comes back as one typed
//! outcome, and `if_revision` refuses a request whose document moved.

use serde_json::json;
use signex_commands::admission::{RuleId, Subject};

use super::{AgentGatePassed, CommandRequest, RefusalCause, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::app::agent::{Status, outcome_verdict};
use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::command::catalog::built_in_rows;
use crate::keymap::AppCommandId;

const GUI: RequestSurface = RequestSurface::Gui { window: None };

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

fn request(name: &str, operands: &[&str]) -> CommandRequest {
    let command = id(name);
    let args = if operands.is_empty() {
        CommandArgs::none()
    } else {
        CommandArgs::parse_operands(&command, operands).expect("operands parse")
    };
    CommandRequest::new(command, args)
}

fn agent() -> RequestSurface {
    RequestSurface::Agent(AgentGatePassed::after_gate())
}

fn document_a() -> String {
    format!("document={}", path("a.snxsch").display())
}

fn revision_a(app: &Signex) -> u64 {
    app.document_state.engines[&path("a.snxsch")].revision()
}

fn cause(outcome: &RequestOutcome) -> Option<RefusalCause> {
    match outcome {
        RequestOutcome::Refused { cause, .. } => Some(*cause),
        _ => None,
    }
}

#[test]
fn every_dispatch_outcome_has_one_typed_reading() {
    assert_eq!(
        RequestOutcome::of(built_in_rows(), "x", CommandOutcome::Ran),
        RequestOutcome::ran()
    );
    let value = json!({"count": 1});
    assert_eq!(
        RequestOutcome::of(
            built_in_rows(),
            "x",
            CommandOutcome::Answered(value.clone())
        ),
        RequestOutcome::answered(value)
    );
    let unknown = RequestOutcome::of(built_in_rows(), "x", CommandOutcome::UnknownId);
    assert_eq!(cause(&unknown), Some(RefusalCause::NoSuchCommand));
    let arm = RequestOutcome::of(built_in_rows(), "x", CommandOutcome::NoBridgeArm);
    assert_eq!(cause(&arm), Some(RefusalCause::NoSuchCommand));
    assert_eq!(
        RequestOutcome::of(built_in_rows(), "x", CommandOutcome::disabled("why")),
        RequestOutcome::Refused {
            reason: "why".into(),
            cause: RefusalCause::NotAvailable
        }
    );
    assert_eq!(
        RequestOutcome::of(built_in_rows(), "x", CommandOutcome::Deferred { ticket: 7 }),
        RequestOutcome::Waiting { ticket: 7 }
    );
    assert!(matches!(
        RequestOutcome::of(built_in_rows(), "x", CommandOutcome::NotHeadless),
        RequestOutcome::Failed(_)
    ));
}

#[test]
fn an_error_notice_fails_a_ran_or_an_explained_refusal_and_nothing_else() {
    let notice = || Some("Open failed: no file".to_string());
    let failed = RequestOutcome::Failed("Open failed: no file".into());
    assert_eq!(RequestOutcome::ran().after_notice(notice()), failed);
    let disabled = RequestOutcome::of(
        built_in_rows(),
        "x",
        CommandOutcome::disabled("made no document"),
    );
    assert_eq!(disabled.after_notice(notice()), failed);
    let unknown = RequestOutcome::of(built_in_rows(), "x", CommandOutcome::UnknownId);
    assert_eq!(unknown.clone().after_notice(notice()), unknown);
    let moved = RequestOutcome::refused("moved", RefusalCause::Revision);
    assert_eq!(moved.clone().after_notice(notice()), moved);
    let answered = RequestOutcome::answered(json!(1));
    assert_eq!(answered.clone().after_notice(notice()), answered);
    assert_eq!(
        RequestOutcome::ran().after_notice(None),
        RequestOutcome::ran()
    );
}

/// The reply's reading is this one: the envelope and the typed outcome
/// never disagree.
#[test]
fn the_verdict_is_the_typed_outcome_as_a_reply() {
    let cases = [
        CommandOutcome::Ran,
        CommandOutcome::UnknownId,
        CommandOutcome::NoBridgeArm,
        CommandOutcome::disabled("why"),
        CommandOutcome::NotHeadless,
        CommandOutcome::Answered(json!({"a": 1})),
        CommandOutcome::Deferred { ticket: 3 },
    ];
    for outcome in cases {
        for notice in [None, Some("a notice".to_string())] {
            let typed = RequestOutcome::of(built_in_rows(), "plce_wire", outcome.clone())
                .after_notice(notice.clone())
                .into_verdict();
            assert_eq!(
                typed,
                outcome_verdict(built_in_rows(), "plce_wire", outcome.clone(), notice),
                "{outcome:?}"
            );
        }
    }
    let waiting = RequestOutcome::Waiting { ticket: 3 }.into_verdict();
    assert_eq!(waiting.0, Status::Failed);
}

#[test]
fn a_gui_request_runs_is_refused_or_names_no_command() {
    let (mut app, _task) = Signex::new();
    let (ran, _task) = app.run_command_request(
        GUI,
        app.window_subject(),
        request("cycle_selection_mode", &[]),
    );
    assert_eq!(ran, RequestOutcome::ran());

    let (refused, task) =
        app.run_command_request(GUI, app.window_subject(), request("place_wire", &[]));
    assert_eq!(
        refused,
        RequestOutcome::Refused {
            reason: "No schematic is open".into(),
            cause: RefusalCause::NotAvailable
        }
    );
    assert_eq!(task.units(), 0);

    let (unknown, _task) = app.run_command_request(
        GUI,
        app.window_subject(),
        request("not_a_catalog_command", &[]),
    );
    assert_eq!(cause(&unknown), Some(RefusalCause::NoSuchCommand));
}

#[test]
fn a_headless_request_on_an_app_not_booted_headless_failed() {
    let (mut app, _task) = Signex::new();
    let (outcome, _task) = app.run_command_request(
        RequestSurface::Headless,
        app.agent_subject(),
        request("list_documents", &[]),
    );
    assert_eq!(
        outcome,
        RequestOutcome::Failed("unexpected outcome NotHeadless".into())
    );
}

#[test]
fn an_agent_query_is_answered() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    let (outcome, _task) =
        app.run_command_request(agent(), app.agent_subject(), request("list_documents", &[]));
    assert!(
        matches!(outcome, RequestOutcome::Answered { .. }),
        "{outcome:?}"
    );
}

#[test]
fn a_request_at_its_documents_revision_runs() {
    // The agent surface sees only project documents (#1924): a.snxsch is a
    // sheet of the agent tests' project.
    let mut app = crate::app::agent::tests::app_at_work();
    let at = revision_a(&app);
    let document = document_a();
    let request = request("document_info", &[document.as_str()]).with_if_revision(Some(at));
    let (outcome, _task) = app.run_command_request(agent(), app.agent_subject(), request);
    assert!(
        matches!(outcome, RequestOutcome::Answered { .. }),
        "{outcome:?}"
    );
}

#[test]
fn a_request_whose_document_moved_is_refused_on_every_surface() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    let at = revision_a(&app);
    let stale = at + 1;
    let document = document_a();
    for surface in [GUI, RequestSurface::Headless, agent()] {
        let request = request("document_info", &[document.as_str()]).with_if_revision(Some(stale));
        let (outcome, task) = app.run_command_request(surface, stamped(&app, surface), request);
        let RequestOutcome::Refused { reason, cause } = outcome else {
            panic!("{surface:?} ran a request whose document moved: {outcome:?}");
        };
        assert_eq!(cause, RefusalCause::Revision);
        assert!(
            reason.contains(&format!("changed since revision {stale} (it is at {at})")),
            "{reason}"
        );
        assert_eq!(task.units(), 0, "nothing ran on {surface:?}");
        assert_eq!(revision_a(&app), at);
    }
}

#[test]
fn if_revision_without_a_document_is_refused() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    let request = request("list_documents", &[]).with_if_revision(Some(0));
    let (outcome, _task) = app.run_command_request(agent(), app.agent_subject(), request);
    assert_eq!(
        outcome,
        RequestOutcome::refused(
            "`if_revision` needs the operand `document`",
            RefusalCause::Revision
        )
    );
}

/// The subject the adapter behind `surface` stamps.
fn stamped(app: &Signex, surface: RequestSurface) -> Subject {
    match surface {
        RequestSurface::Gui { .. } => app.window_subject(),
        RequestSurface::Headless | RequestSurface::Agent(_) => app.agent_subject(),
    }
}

/// ADR-0008 D3, D17 (#3720): the window stamps the configurator's person;
/// the agent socket and a headless run stamp an agent acting for that
/// person. Neither reads the request.
#[test]
fn the_window_stamps_the_person_and_an_agent_acts_for_that_person() {
    let (app, _task) = Signex::new();
    let person = app.configured_person.clone();
    assert!(person.is_default(), "every boot holds `unrestricted()`");
    assert_eq!(app.window_subject(), Subject::person(person.clone()));
    assert_eq!(app.agent_subject(), Subject::agent(person));
}

/// ADR-0008 D3 (#3720): `Person` only through the window; the window
/// stamps nothing else. A mis-stamped request is refused before it runs.
#[test]
fn a_subject_that_does_not_match_its_surface_is_refused() {
    let (mut app, _task) = Signex::new();
    let person = Subject::person(app.configured_person.clone());
    for (surface, subject) in [
        (RequestSurface::Headless, person.clone()),
        (agent(), person),
        (GUI, app.agent_subject()),
    ] {
        let request = request("cycle_selection_mode", &[]);
        let (outcome, task) = app.run_command_request(surface, subject, request);
        assert_eq!(
            cause(&outcome),
            Some(RefusalCause::Denied(RuleId::DefaultDeny))
        );
        assert_eq!(task.units(), 0, "nothing ran on {surface:?}");
    }
}

/// ADR-0008 D6 (#3720): with no ceiling every request is denied on every
/// surface, a read included, before anything runs.
#[test]
fn a_core_with_no_ceiling_refuses_every_surface_with_no_ceiling() {
    let mut app = app_with(&[("a.snxsch", 100)]);
    app.document_state.admission.forget_membership();
    let at = revision_a(&app);
    let document = document_a();
    for surface in [GUI, RequestSurface::Headless, agent()] {
        for request in [
            request("document_info", &[document.as_str()]),
            request("cycle_selection_mode", &[]),
        ] {
            let subject = stamped(&app, surface);
            let (outcome, task) = app.run_command_request(surface, subject, request);
            let RequestOutcome::Refused { reason, cause } = outcome else {
                panic!("{surface:?} ran with no ceiling: {outcome:?}");
            };
            assert_eq!(cause, RefusalCause::Denied(RuleId::NoCeiling));
            assert!(reason.contains("no-ceiling"), "{reason}");
            assert_eq!(task.units(), 0, "nothing ran on {surface:?}");
        }
    }
    assert_eq!(revision_a(&app), at);
}
