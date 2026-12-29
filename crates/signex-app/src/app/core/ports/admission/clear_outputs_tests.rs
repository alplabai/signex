//! The clear grant (DECISIONS, 2026-12-28): it deletes the files its own run
//! found below that run's folder, and nothing else.

use signex_commands::admission::{RootRole, RuleId, ScopeRefusal, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, ClearOutputs, OldFile, OriginClass, StoreKey};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::package_into;
use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted, ClearGrant, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);
const RUN: Action = Action::Row {
    capability: Some(Capability::Export),
    session_wide: false,
};

fn key(names: &[&str]) -> StoreKey {
    let root = StoreKey::root("/").expect("a root");
    names
        .iter()
        .fold(root, |key, name| key.join(*name).expect("a key"))
}

fn old(names: &[&str]) -> OldFile {
    OldFile {
        key: key(names),
        id: None,
    }
}

fn granted(subject: &Subject, project: ProjectId) -> Result<ClearGrant, NotAdmitted> {
    let mut admission = Admission::desktop(unrestricted().0).0;
    let recorded = (admission.roots).project_bound(P, key(&["p"]), BindEpoch::new(1), true);
    assert_eq!(recorded, Recorded::Bound);
    admission.admit_clear(subject, &RUN, project, key(&["p", "out"]))
}

fn clear(files: Vec<OldFile>) -> Effect {
    Effect::ClearOutputs(ClearOutputs { files })
}

/// An agent may run a job, so the run it asked for clears too, as the agent.
#[test]
fn a_clear_stamp_deletes_the_files_it_names_and_nothing_else() {
    let found = old(&["p", "out", "a.gbr"]);
    let beside = old(&["p", "board.snxpcb"]);
    let grant = granted(&Subject::agent(unrestricted().1), P).expect("granted");

    let stamp = grant.for_files(&[found.clone(), beside.clone()]);

    assert_eq!(stamp.purpose(), Purpose::ClearOutputs);
    assert_eq!(*stamp.scope().origin(), OriginClass::Agent);
    assert!(clear(vec![found]).issue(&stamp).is_ok());
    for other in [beside, old(&["p", "out", "b.gbr"]), old(&["p", "out"])] {
        let outside = IssueRefused::OutsideTarget(other.key.clone());
        assert_eq!(clear(vec![other]).issue(&stamp).err(), Some(outside));
    }
    let exceeds = Some(IssueRefused::Rule(RuleId::EffectExceedsCapability));
    let package = Effect::WritePackage(Box::new(package_into(key(&["p", "out"]))));
    assert_eq!(package.issue(&stamp).err(), exceeds);
}

/// The package's own stamp deletes nothing, not even with a row that deletes.
#[test]
fn no_command_stamp_clears() {
    let grant = granted(&Subject::person(unrestricted().1), P).expect("granted");
    let scope = grant.for_files(&[]).scope().clone();
    for capability in [Capability::Export, Capability::Delete] {
        let on = EffectTarget::Under(key(&["p"]));
        let command = Admitted::for_effect_tests(scope.clone(), capability, on);
        assert_eq!(
            clear(vec![old(&["p", "out", "a.gbr"])])
                .issue(&command)
                .err(),
            Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
        );
    }
}

#[test]
fn a_project_whose_folder_is_not_bound_is_granted_no_clear() {
    let refused = granted(&Subject::person(unrestricted().1), ProjectId::test_id(2));
    assert_eq!(
        refused.err(),
        Some(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Project
        )))
    );
}
