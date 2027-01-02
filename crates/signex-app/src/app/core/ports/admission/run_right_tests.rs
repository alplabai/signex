//! The right to run a command: made only of an Allow on a catalog row, and
//! accepted only by the admission that gave it, for its own command.

use signex_commands::AppCommandId;
use signex_commands::admission::{Ceiling, Decision, Membership, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_commands::catalog::{CommandMetadata, metadata_for_str};
use signex_commands::permission::{AgentPermissionMode, PermissionVerdict};
use signex_io::ActorId;

use super::{Admission, ModeFacts};

const EDIT: &str = "delete_selection";

fn row(id: &str) -> &'static CommandMetadata {
    metadata_for_str(id).expect("a catalog row")
}

fn command(id: &str) -> AppCommandId {
    AppCommandId::new(id).expect("a valid id")
}

fn desktop() -> (Admission, ActorId) {
    let (membership, person) = unrestricted();
    (Admission::desktop(membership).0, person)
}

#[test]
fn an_allow_gives_a_right_that_names_its_subject_and_rule() {
    let (admission, person) = desktop();
    for subject in [Subject::person(person.clone()), Subject::agent(person)] {
        let right = admission
            .admit_run(&subject, Some(row(EDIT)), None)
            .expect("the ceiling holds the row");

        assert_eq!(right.subject(), &subject);
        assert_eq!(right.rule(), RuleId::CeilingHolds);
        assert_eq!(admission.accept_run(&right, &command(EDIT)), Ok(()));
    }
}

#[test]
fn no_catalog_row_gives_no_right() {
    let (admission, person) = desktop();

    let refused = admission.admit_run(&Subject::person(person), None, None);

    assert_eq!(
        refused.expect_err("no row, no right"),
        Decision::deny(RuleId::NoCatalogRow)
    );
}

/// The action decided on is the row's own: a ceiling that holds no edit
/// refuses the edit, whatever the caller meant to ask for.
#[test]
fn a_denied_row_gives_no_right() {
    let person = ActorId::opaque("person").expect("an id");
    let reads_only = Ceiling {
        project_read: true,
        capabilities: [Capability::Read].into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let members = Membership::new([(person.clone(), reads_only)]).expect("one member");
    let (admission, _service) = Admission::desktop(members);

    let refused = admission.admit_run(&Subject::person(person), Some(row(EDIT)), None);

    assert_eq!(
        refused.expect_err("outside the ceiling"),
        Decision::deny(RuleId::OutsideCeiling)
    );
}

/// An Ask is no Allow: an edit in a mode that asks gets its right only once
/// it is answered.
#[test]
fn an_ask_gives_no_right() {
    let (admission, person) = desktop();
    let facts = ModeFacts {
        mode: AgentPermissionMode::Manual,
        allowance: false,
        answered: None,
        owed: None,
    };

    let refused = admission.admit_run(&Subject::agent(person), Some(row(EDIT)), Some(&facts));

    let decision = refused.expect_err("nobody answered");
    assert_eq!(decision.verdict, PermissionVerdict::Ask);
}

#[test]
fn a_right_does_not_run_another_command() {
    let (admission, person) = desktop();
    let right = admission
        .admit_run(&Subject::person(person), Some(row(EDIT)), None)
        .expect("the ceiling holds the row");

    assert_eq!(
        admission.accept_run(&right, &command("rotate_selection")),
        Err(RuleId::DefaultDeny)
    );
}

/// Two admissions with the same members are still two: each accepts only the
/// rights it gave.
#[test]
fn a_right_from_another_admission_is_refused() {
    let (installed, person) = desktop();
    let (other, _) = desktop();
    let right = other
        .admit_run(&Subject::person(person), Some(row(EDIT)), None)
        .expect("the other admission allows it");

    assert_eq!(
        installed.accept_run(&right, &command(EDIT)),
        Err(RuleId::DefaultDeny)
    );
    assert_eq!(other.accept_run(&right, &command(EDIT)), Ok(()));
}
