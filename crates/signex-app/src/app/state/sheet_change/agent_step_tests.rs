//! The core half of `run_as_one_step` (#2704, inventory row 8): who gets a
//! step, and what each end of it leaves. The projected behaviour is pinned by
//! `command/agent_edits/single_tests.rs`.

use signex_engine::{Command, StepOrigin};
use signex_i18n_ids::ids;

use super::agent_step::{OpenStep, StepEnd, StepStart};
use crate::app::Signex;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::core::call_context::CallContext;
use crate::app::core::mutation_outcome::MutationOutcome;

/// `a` active, `b` and `c` open behind it.
fn three_sheets() -> Signex {
    app_with(&[("c.snxsch", 102), ("b.snxsch", 101), ("a.snxsch", 100)])
}

fn open(app: &mut Signex) -> OpenStep {
    match (app.document_state).open_agent_step(&path("b.snxsch"), StepOrigin::Socket) {
        StepStart::Open(step) => step,
        other => panic!("no step opened: {other:?}"),
    }
}

fn close(app: &mut Signex, step: OpenStep, ran: bool) -> StepEnd {
    (app.document_state).close_agent_step(step, ran)
}

fn set_paper(app: &mut Signex, file: &str) {
    let paper_size = "A3".to_string();
    let engine = (app.document_state.engines.get_mut(&path(file))).expect("open");
    let done = engine.execute(Command::SetPaperSize { paper_size });
    assert!(done.expect("it runs").changed);
}

fn assert_untouched(app: &Signex) {
    for file in ["a.snxsch", "b.snxsch", "c.snxsch"] {
        let engine = &app.document_state.engines[&path(file)];
        assert_eq!(engine.document().paper_size, "A4", "{file}");
        assert!(!engine.can_undo() && !engine.in_transaction(), "{file}");
        assert!(!app.document_state.is_document_dirty(&path(file)), "{file}");
    }
    let edits = &app.document_state.agent_edits;
    assert!(edits.target.is_none() && edits.joined.is_empty());
    assert!(edits.labels.is_empty());
}

/// Only the socket's request is a step (`StepOrigin::Socket`): a headless
/// run's edit stays ungrouped. Neither is a sheet that is not loaded.
#[test]
fn only_a_request_on_the_socket_opens_a_step() {
    let mut app = three_sheets();
    for (file, transport) in [
        ("b.snxsch", StepOrigin::Cli),
        ("b.snxsch", StepOrigin::Window),
        ("gone.snxsch", StepOrigin::Socket),
    ] {
        let start = (app.document_state).open_agent_step(&path(file), transport);
        assert!(matches!(start, StepStart::Plain), "{file}: {start:?}");
        assert_untouched(&app);
    }

    let step = open(&mut app);
    let target = app.document_state.agent_edits.target.clone();
    assert_eq!(target, Some(path("b.snxsch")));
    assert!(matches!(close(&mut app, step, false), StepEnd::RolledBack));
}

/// A plan of the core runs as a step of its own only for the transport that
/// makes one; its commands run either way, on the call's sheet, and the edit
/// target is the caller's again after it.
#[test]
fn a_calls_commands_are_a_step_only_on_the_socket() {
    for transport in [StepOrigin::Socket, StepOrigin::Cli, StepOrigin::Window] {
        let mut app = three_sheets();
        let target = path("b.snxsch");
        let turn = app.document_state.begin_edit_target(&target);
        let call = CallContext {
            target: target.clone(),
        };
        let paper_size = "A3".to_string();
        let commands = vec![Command::SetPaperSize { paper_size }];

        let failure = ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED;
        let (run, end) =
            (app.document_state).run_call_commands(&call, transport, commands, failure);

        assert_eq!(run.outcome, MutationOutcome::Changed);
        let docs = &app.document_state;
        assert_eq!(docs.agent_edits.target.as_ref(), Some(&target));
        let engine = &docs.engines[&target];
        assert!(engine.can_undo() && !engine.in_transaction());
        let group = end.map(|end| match end {
            StepEnd::Landed(step) => step.group,
            other => panic!("it did not land: {other:?}"),
        });
        assert_eq!(group.is_some(), transport == StepOrigin::Socket);
        assert_eq!(engine.next_undo_group(), group);
        // The step shows its change itself; without one the turn owes it.
        let owed = app.document_state.finish_edit_target(turn);
        assert_eq!(owed.is_empty(), group.is_some(), "{transport:?}: {owed:?}");
    }
}

/// A handler that did not run through, and one sheet of the step that cannot
/// commit: the sheet, the one that joined and the one beside them are as
/// before, and nothing is there to repaint.
#[test]
fn a_step_that_does_not_land_leaves_every_sheet_as_it_was() {
    for ran in [false, true] {
        let mut app = three_sheets();
        let step = open(&mut app);
        set_paper(&mut app, "b.snxsch");
        let joined = path("c.snxsch");
        (app.document_state.join_sheet_to_step(&joined, false)).expect("c joins");
        set_paper(&mut app, "c.snxsch");
        if ran {
            (app.document_state.engines.get_mut(&joined))
                .expect("open")
                .fail_transaction();
        }

        match close(&mut app, step, ran) {
            StepEnd::RolledBack => assert!(!ran),
            StepEnd::Refused(refused) => {
                assert!(ran);
                let why = "a sheet's transaction cannot commit. Nothing was applied";
                assert_eq!(refused.reason, why);
                assert!(refused.events.is_empty(), "{:?}", refused.events);
            }
            StepEnd::Landed(landed) => panic!("it landed: {landed:?}"),
        }
        assert_untouched(&app);
    }
}

/// The step's own sheet and the one that joined land as one group.
#[test]
fn a_landed_step_is_one_group_over_its_sheet_and_the_joined_one() {
    let mut app = three_sheets();
    let step = open(&mut app);
    set_paper(&mut app, "b.snxsch");
    let (own, joined) = (path("b.snxsch"), path("c.snxsch"));
    (app.document_state.join_sheet_to_step(&joined, false)).expect("c joins");
    set_paper(&mut app, "c.snxsch");

    let StepEnd::Landed(landed) = close(&mut app, step, true) else {
        panic!("it did not land");
    };

    assert_eq!(landed.changed, [own.clone(), joined.clone()]);
    assert_eq!(landed.events.len(), 2, "one change per sheet");
    let docs = &app.document_state;
    for sheet in [&own, &joined] {
        assert_eq!(docs.engines[sheet].next_undo_group(), Some(landed.group));
        assert!(docs.is_document_dirty(sheet));
    }
    assert_eq!(docs.undo_groups[&landed.group].live, landed.changed);
    assert!(docs.agent_edits.target.is_none());
}
