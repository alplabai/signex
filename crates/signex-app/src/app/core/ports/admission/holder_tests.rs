//! A project-scoped stamp is tied to its project's own bind (ADR-0008 D4,
//! the co-holder criterion; Hakan 2026-12-21): with projects A and B open in
//! one folder, A's stamp is refused once A closes while B's keeps working,
//! and reopening A does not revive the old stamp. A desktop person's
//! whole-store stamp is tied to nothing, as in S1-S3.

use signex_commands::admission::{ScopeTarget, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{BindEpoch, Failure, StoreKey};
use signex_io_native::ScopedFs;

use super::bound_roots::Recorded;
use super::{Action, Admission, Admitted, EffectTarget};
use crate::app::core::project_id::ProjectId;

const A: ProjectId = ProjectId::test_id(1);
const B: ProjectId = ProjectId::test_id(2);
const A_AGAIN: ProjectId = ProjectId::test_id(3);

fn folder_key(dir: &std::path::Path) -> StoreKey {
    StoreKey::root(dir.to_str().expect("a UTF-8 folder")).expect("a root key")
}

/// A and B bound in `dir`, each through its own bind of the store.
fn shared_folder(dir: &std::path::Path) -> (Admission, ScopedFs, BindEpoch) {
    let mut admission = Admission::desktop(unrestricted().0).0;
    let fs = ScopedFs::default();
    let root = folder_key(dir);
    let a = fs.bind(root.clone()).expect("A's bind");
    let b = fs.bind(root.clone()).expect("B's bind");
    let roots = &mut admission.roots;
    assert_eq!(
        roots.project_bound(A, root.clone(), a, true),
        Recorded::Bound
    );
    assert_eq!(roots.project_bound(B, root, b, true), Recorded::Bound);
    (admission, fs, a)
}

fn agent_stamp(admission: &Admission, project: ProjectId, dir: &std::path::Path) -> Admitted {
    let person = unrestricted().1;
    admission
        .admit(
            &Subject::agent(person),
            &Action::Row {
                capability: Some(Capability::Save),
                session_wide: false,
            },
            None,
            Some(project),
            ScopeTarget::ProjectReference,
            EffectTarget::Under(folder_key(dir)),
        )
        .expect("admitted")
}

fn writes(fs: &ScopedFs, stamp: &Admitted, dir: &std::path::Path) -> Result<(), Failure> {
    let key = folder_key(dir).join("a.snxsch").expect("a key");
    fs.for_write(stamp.scope(), &key).map(drop)
}

#[test]
fn an_agent_stamp_is_tied_to_its_projects_bind_and_a_persons_is_not() {
    let dir = tempfile::tempdir().expect("a folder");
    let (admission, _fs, a) = shared_folder(dir.path());

    let agent = agent_stamp(&admission, A, dir.path());
    assert_eq!(agent.scope().holder(), Some((&folder_key(dir.path()), a)));

    let person = admission
        .admit(
            &Subject::person(unrestricted().1),
            &Action::Row {
                capability: Some(Capability::Save),
                session_wide: false,
            },
            None,
            Some(A),
            ScopeTarget::ProjectReference,
            EffectTarget::Under(folder_key(dir.path())),
        )
        .expect("admitted");
    assert_eq!(person.scope().holder(), None, "whole store: no tie");
}

#[test]
fn a_closed_projects_stamp_is_refused_while_its_co_holder_works() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut admission, fs, _) = shared_folder(dir.path());
    let for_a = agent_stamp(&admission, A, dir.path());
    assert_eq!(writes(&fs, &for_a, dir.path()), Ok(()));

    let (root, epoch) = admission.roots.begin_closing(A).expect("A was bound");
    assert!(fs.release(&root, epoch), "A's release completed");
    admission.roots.released(&root, epoch);

    assert_eq!(
        writes(&fs, &for_a, dir.path()),
        Err(Failure::RefusedReference)
    );
    let for_b = agent_stamp(&admission, B, dir.path());
    assert_eq!(writes(&fs, &for_b, dir.path()), Ok(()), "B keeps working");
}

#[test]
fn a_reopen_does_not_revive_the_old_stamp() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut admission, fs, _) = shared_folder(dir.path());
    let old = agent_stamp(&admission, A, dir.path());
    let (root, epoch) = admission.roots.begin_closing(A).expect("A was bound");
    assert!(fs.release(&root, epoch));
    admission.roots.released(&root, epoch);

    let again = fs.bind(root.clone()).expect("A reopened");
    let recorded = admission.roots.project_bound(A_AGAIN, root, again, true);
    assert_eq!(recorded, Recorded::Bound);

    assert_eq!(
        writes(&fs, &old, dir.path()),
        Err(Failure::RefusedReference)
    );
    let new = agent_stamp(&admission, A_AGAIN, dir.path());
    assert_eq!(new.scope().holder().map(|(_, at)| at), Some(again));
    assert_eq!(writes(&fs, &new, dir.path()), Ok(()));
}
