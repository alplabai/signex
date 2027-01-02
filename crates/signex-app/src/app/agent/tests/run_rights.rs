//! A command's run takes the right its caller was given, wherever the run
//! begins: a headless run on the session's own selection, a gesture in the
//! window and work run again once what it waited for landed. One run is one
//! decision, for whoever it runs for. What the decision says on each route is
//! `admission_paths.rs`.

use signex_commands::admission::Subject;
use signex_i18n::RenderTranslatable as _;

use super::admission_journal::{Fixture, fixture};
use super::admission_paths::{
    DELETE, SHEET, line_of, member_may, person_at_the_sheet, sheet_state,
};
use super::{WIRE_A, uid};
use crate::app::agent::Origin;
use crate::app::command::request::{right_to_run, with_right};
use crate::app::command::translator::{self, TRANSLATED};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, Ran, asked_right};
use crate::keymap::AppCommandId;

const PID: u32 = 4711;

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// A line of the admission journal: subject, verdict and rule.
type Line = (String, String, String);

/// Every line of the admission journal with the command it is on, once what
/// waits is written.
fn all_lines(f: &mut Fixture) -> Vec<(String, Line)> {
    let written = f.app.start_admission_lines();
    f.driver.settle(&mut f.app, written).expect("settled");
    if !f.dir.path().join(".signex").exists() {
        return Vec::new();
    }
    (f.admission().entries.into_iter())
        .map(|entry| (entry.command, (entry.subject, entry.verdict, entry.rule)))
        .collect()
}

/// The lines on `command` alone.
fn lines(f: &mut Fixture, command: &str) -> Vec<Line> {
    (all_lines(f).into_iter())
        .filter_map(|(on, line)| (on == command).then_some(line))
        .collect()
}

/// Delete the fixture's wire as the window's own handler asks for it.
fn delete_by_gesture(f: &mut Fixture, origin: Origin) -> CommandOutcome {
    let sheet = f.dir.path().join(SHEET);
    let (outcome, task) = (f.app).with_origin(origin, |app| {
        let wire = OperandValue::Targets(vec![uid(WIRE_A)]);
        translator::run(app, DELETE, &sheet, vec![("ids", wire)])
    });
    f.driver.settle(&mut f.app, task).expect("settled");
    outcome
}

fn assert_outside_the_ceiling(outcome: &CommandOutcome) {
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("outside-ceiling"), "{reason}");
}

/// The command reaches its handler by way of a window message. It still runs
/// on the right its caller was given, an agent's, and on no second one.
#[test]
fn a_headless_delete_without_operands_runs_on_one_right_an_agents() {
    let mut f = person_at_the_sheet();

    let (outcome, task) = (f.app).run_headless_command_in_test(&id(DELETE), CommandArgs::none());
    f.driver.settle(&mut f.app, task).expect("settled");

    assert!(
        !matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
    assert!(!sheet_state(&f).holds_the_wire, "the wire is gone");
    assert_eq!(
        lines(&mut f, DELETE),
        [line_of("agent", "allow", "ceiling-holds")]
    );
}

/// Every command a headless run carries out on the session's selection, one
/// that finds nothing to do included. The journal has no other line, so a
/// command that runs under a second id is seen too.
#[test]
fn each_headless_run_on_the_selection_is_one_decision() {
    let ids: Vec<&str> = (TRANSLATED.iter().copied())
        .filter(|id| translator::runs_on_the_session_selection(id))
        .collect();
    assert!(ids.contains(&DELETE), "{ids:?}");
    for name in ids {
        let mut f = person_at_the_sheet();

        let (_, task) = (f.app).run_headless_command_in_test(&id(name), CommandArgs::none());
        f.driver.settle(&mut f.app, task).expect("settled");

        let one = (name.to_string(), line_of("agent", "allow", "ceiling-holds"));
        assert_eq!(all_lines(&mut f), [one], "{name}");
        assert!(f.app.agent.handed_right.is_none(), "{name}");
    }
}

/// No request comes before a gesture: the right is asked for where it runs,
/// for the subject of the command that runs now. An agent's Allow is a line;
/// the person's is none.
#[test]
fn a_gesture_asks_for_the_right_of_whoever_it_runs_for() {
    for origin in [Origin::agent(Some(PID)), Origin::Person] {
        let from_agent = origin.is_agent();
        let mut f = person_at_the_sheet();

        let outcome = delete_by_gesture(&mut f, origin);

        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{outcome:?}"
        );
        assert!(!sheet_state(&f).holds_the_wire, "the wire is gone");
        let lines = lines(&mut f, DELETE);
        if from_agent {
            assert_eq!(lines, [line_of("agent", "allow", "ceiling-holds")]);
        } else {
            assert!(lines.is_empty(), "{lines:?}");
        }
    }
}

#[test]
fn a_gesture_admission_refuses_changes_nothing_and_says_why() {
    let mut f = person_at_the_sheet();
    member_may(&mut f.app, &[], true);
    let before = sheet_state(&f);

    let outcome = delete_by_gesture(&mut f, Origin::Person);

    assert_outside_the_ceiling(&outcome);
    assert_eq!(sheet_state(&f), before);
    assert_eq!(
        lines(&mut f, DELETE),
        [line_of("person", "deny", "outside-ceiling")]
    );
}

/// Save as Snippet runs again once its listing landed, and is asked for
/// again then.
#[test]
fn a_command_run_again_is_asked_for_again() {
    let mut f = person_at_the_sheet();
    member_may(&mut f.app, &[], true);
    let command = id("save_snippet");
    let args = CommandArgs::parse_operands(&command, &["name=pair"]).expect("operands");

    let (outcome, task): Ran = translator::rerun(&mut f.app, &command, &args);
    f.driver.settle(&mut f.app, task).expect("settled");

    assert_outside_the_ceiling(&outcome);
    assert_eq!(
        lines(&mut f, "save_snippet"),
        [line_of("person", "deny", "outside-ceiling")]
    );
}

/// A handler that ran nothing leaves no right behind for what comes next.
#[test]
fn a_right_nobody_took_is_gone_after_its_dispatch() {
    let mut f = fixture();
    let right = asked_right(&f.app, &id(DELETE)).expect("the person may run it");

    with_right(&mut f.app, right, |app| {
        assert!(app.agent.handed_right.is_some());
    });

    assert!(f.app.agent.handed_right.is_none());
}

/// A right is for one run: a second run of the same dispatch is decided on
/// its own.
#[test]
fn a_second_run_of_one_dispatch_asks_for_its_own_right() {
    let mut f = fixture();
    (f.app).with_origin(Origin::agent(Some(PID)), |app| {
        let handed = asked_right(app, &id(DELETE)).expect("the agent may run it");
        with_right(app, handed, |app| {
            for _ in 0..2 {
                let right = right_to_run(app, &id(DELETE), &CommandArgs::none());
                drop(right.expect("a right"));
            }
        });
    });

    assert_eq!(
        lines(&mut f, DELETE),
        [line_of("agent", "allow", "ceiling-holds")],
        "the handed right is no line, the second run's is"
    );
}

/// The person's right, of the very command, serves no agent.
#[test]
fn a_right_handed_for_one_subject_serves_no_other() {
    let mut f = fixture();
    let persons = asked_right(&f.app, &id(DELETE)).expect("the person may run it");

    let agent = f.app.agent_subject();
    let served: Subject = (f.app).with_origin(Origin::agent(Some(PID)), |app| {
        with_right(app, persons, |app| {
            let right = right_to_run(app, &id(DELETE), &CommandArgs::none());
            right.expect("a right").subject().clone()
        })
    });

    assert_eq!(served, agent);
    let asked = (
        DELETE.to_string(),
        line_of("agent", "allow", "ceiling-holds"),
    );
    assert_eq!(all_lines(&mut f), [asked]);
}

/// The agent's own right for one command serves no other command, and is
/// still there for its own: only the other one is a new decision.
#[test]
fn a_right_handed_for_one_command_serves_no_other() {
    const OTHER: &str = "rotate_selection";
    let mut f = fixture();

    (f.app).with_origin(Origin::agent(Some(PID)), |app| {
        let own = asked_right(app, &id(DELETE)).expect("the agent may run it");
        with_right(app, own, |app| {
            for name in [OTHER, DELETE] {
                let right = right_to_run(app, &id(name), &CommandArgs::none());
                drop(right.expect("a right"));
            }
        });
    });

    let asked = (
        OTHER.to_string(),
        line_of("agent", "allow", "ceiling-holds"),
    );
    assert_eq!(all_lines(&mut f), [asked]);
}
