//! S5a option C: the standalone journal read binds the one folder at its
//! start, stamps the agent's read of the one journal, reads through the
//! native port and leaves the folder byte for byte as it found it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::{Decision, RuleId, Subject};
use signex_io::{ActorId, OriginClass};

use super::standalone_journal::{admitted_read, read_edit_journal, read_standalone};
use crate::app::agent::journal::Journal;
use crate::app::agent::journal::summary_read::AdmittedRead;
use crate::app::core::ports::admission::{Admission, BindHolder, NotAdmitted};
use crate::app::core::ports::effect::InstalledPorts;
use crate::app::core::project_id::ProjectId;
use crate::app::root_binding::folder_key;
use crate::configure::native::native_ports_holding;

const LINE: &str = r#"{"v":1,"ts":"2026-11-10T12:00:00.000Z","pid":7,"client":"a","document":null,"path":"/p/x.snxsch","command":"color_net","operands":{},"revision_before":1,"revision_after":2,"group":3,"outcome":"ran","reason":null,"truncated":false,"replayable":true}"#;

/// Every file and folder under `dir`, with each file's bytes.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut seen = BTreeMap::new();
    let mut walk = vec![dir.to_path_buf()];
    while let Some(at) = walk.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk.push(path.clone());
                seen.insert(path, None);
            } else {
                seen.insert(path.clone(), Some(std::fs::read(&path).unwrap()));
            }
        }
    }
    seen
}

fn project_with_journal() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".signex")).unwrap();
    std::fs::write(
        dir.path().join(".signex").join(Journal::Edits.file_name()),
        format!("{LINE}\n"),
    )
    .unwrap();
    std::fs::write(dir.path().join("p.snxprj"), "{}").unwrap();
    dir
}

fn local_agent() -> Subject {
    Subject::agent(super::new::standalone_member().1)
}

#[test]
fn a_run_reads_the_one_journal_and_leaves_the_folder_byte_for_byte() {
    let dir = project_with_journal();
    let before = snapshot(dir.path());

    let report = read_edit_journal(dir.path()).expect("read");

    assert_eq!(report.entries.len(), 1);
    assert_eq!(snapshot(dir.path()), before, "nothing made or changed");
}

#[test]
fn a_run_on_a_folder_with_no_journal_makes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("p.snxprj"), "{}").unwrap();
    let before = snapshot(dir.path());

    let report = read_edit_journal(dir.path()).expect("an empty journal");

    assert!(report.entries.is_empty());
    assert_eq!(snapshot(dir.path()), before, "no .signex, no lock file");
}

#[test]
fn a_missing_folder_is_refused_and_its_parents_journal_is_not_read() {
    let parent = project_with_journal();

    let read = read_edit_journal(&parent.path().join("missing"));

    assert!(read.is_err(), "{read:?}");
}

#[test]
fn the_read_stamp_is_the_agents_with_the_local_user_at_the_configurators_bind() {
    let dir = project_with_journal();
    let root = folder_key(dir.path()).unwrap();

    let read = admitted_read(dir.path(), Journal::Edits).expect("admitted");

    let scope = read.admitted().scope();
    assert_eq!(*scope.origin(), OriginClass::Agent);
    assert_eq!(*scope.actor(), ActorId::default_local());
    assert_eq!(scope.holder().map(|(key, _)| key), Some(&root));
    assert_eq!(
        read.admitted().journal_read_kind(),
        Some(Journal::Edits.kind())
    );
}

#[test]
fn the_agent_gets_no_bind_rebind_or_release_from_a_standalone_admission() {
    let dir = project_with_journal();
    let other = tempfile::tempdir().unwrap();
    let root = folder_key(dir.path()).unwrap();
    let elsewhere = folder_key(other.path()).unwrap();
    let (_ports, epoch) = native_ports_holding(root.clone()).unwrap();
    let project = ProjectId::test_id(1);
    let mut admission =
        Admission::standalone_read(super::new::standalone_member().0, project, root, epoch);
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));

    let bind = admission
        .issue_bind(&local_agent(), elsewhere.clone(), BindHolder::Run)
        .err();
    let rebind = admission
        .issue_rebind(&local_agent(), project, elsewhere)
        .err();
    let release = admission
        .close_project_root(&local_agent(), project)
        .and_then(|owed| owed.release.err());

    assert_eq!(
        [bind, rebind, release],
        [person_only.clone(), person_only.clone(), person_only]
    );
}

/// A root or epoch the store does not hold gains nothing: the store reaches
/// only what the configurator bound.
#[test]
fn a_made_up_root_or_epoch_reads_nothing() {
    let dir = project_with_journal();
    let other = project_with_journal();
    let root = folder_key(dir.path()).unwrap();
    let elsewhere = folder_key(other.path()).unwrap();
    let read_with = |admitted_root: signex_io::StoreKey, epoch: Option<signex_io::BindEpoch>| {
        let (ports, held_epoch) = native_ports_holding(root.clone()).unwrap();
        let epoch = epoch.unwrap_or(held_epoch);
        let ports = Arc::new(InstalledPorts::install(ports).unwrap());
        let project = ProjectId::test_id(1);
        let admission = Admission::standalone_read(
            super::new::standalone_member().0,
            project,
            admitted_root.clone(),
            epoch,
        );
        let admitted = admission
            .admit_journal_read(&local_agent(), project, Journal::Edits.kind())
            .expect("admitted");
        let folder = PathBuf::from(admitted_root.to_string());
        AdmittedRead::new(ports, admitted, admitted_root, &folder, Journal::Edits).run()
    };

    let made_up_root = read_with(elsewhere, None);
    let made_up_epoch = read_with(root.clone(), Some(signex_io::BindEpoch::new(9_999)));

    assert!(made_up_root.is_err(), "{made_up_root:?}");
    assert!(made_up_epoch.is_err(), "{made_up_epoch:?}");
    assert!(
        read_standalone(dir.path(), Journal::Edits).is_ok(),
        "the real one reads"
    );
}
