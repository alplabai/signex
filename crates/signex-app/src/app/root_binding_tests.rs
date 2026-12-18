//! Binding a project's folder as a store root at open, its release at close,
//! a run's roots at its start, and the configurator's ports (write-ledger.md
//! B7; ADR-0006 H6, port table).

use std::path::Path;

use signex_commands::admission::{ConfineReach, Subject};
use signex_io::{BindEpoch, BindOutcome, BindRefusal, StoreKey};

use super::root_binding::{folder_key, refused_message};
use crate::app::{LoadedProject, ProjectId, Signex};
use crate::configure::native::native_ports;
use crate::configure::{MissingPort, PortSet, RequiredPort};
use crate::task_driver::TaskDriver;

/// An app the native configurator set up.
fn configured() -> Box<Signex> {
    let (app, _boot) = Signex::new();
    let mut app = Box::new(app);
    app.configure_ports(native_ports())
        .expect("the native set has every required port");
    app
}

/// A project `name` in `dir`, pushed as loaded (no file is read).
fn loaded(app: &mut Signex, dir: &Path) -> ProjectId {
    let data = serde_json::from_value(serde_json::json!({
        "name": "p",
        "dir": dir.display().to_string(),
        "schematic_root": "a.snxsch",
        "sheets": [],
        "pcb_file": null,
    }))
    .expect("project data");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("p.snxprj"),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    id
}

fn bound_root(app: &Signex, project: ProjectId) -> Option<StoreKey> {
    app.document_state
        .admission
        .roots()
        .project_root(project)
        .cloned()
}

#[test]
fn a_folder_key_names_each_folder_below_its_root() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let key = folder_key(dir.path()).expect("an absolute folder has a key");
    assert!(key.names().next().is_some());
    assert!(folder_key(Path::new("relative/folder")).is_none());
    assert!(folder_key(&dir.path().join("..").join("x")).is_none());
}

/// A loaded project's folder is bound off the update thread, recorded with
/// its epoch, and released when the project closes.
#[test]
fn a_project_folder_is_bound_at_open_and_released_at_close() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let project = loaded(&mut app, dir.path());

    let bind = app.bind_project_root(project, dir.path());
    TaskDriver::new()
        .settle(&mut app, bind)
        .expect("the bind settles");

    assert_eq!(bound_root(&app, project), folder_key(dir.path()));
    assert!(app.document_state.admission.roots().epoch() > BindEpoch::NONE);

    let release = app
        .release_project_root(project)
        .expect("a bound root releases");
    TaskDriver::new()
        .settle(&mut app, release)
        .expect("the release settles");
    assert_eq!(bound_root(&app, project), None);
    assert!(app.release_project_root(project).is_none(), "released once");
}

/// An authorised rename of the project folder moves its root, at a newer
/// epoch.
#[test]
fn a_renamed_project_folder_is_rebound() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    let mut app = configured();
    let project = loaded(&mut app, &old);
    let bind = app.bind_project_root(project, &old);
    TaskDriver::new().settle(&mut app, bind).expect("bound");
    let first = app.document_state.admission.roots().epoch();

    std::fs::rename(&old, &new).expect("the rename succeeds");
    let rebind = app.rebind_project_root(project, &new);
    TaskDriver::new().settle(&mut app, rebind).expect("rebound");

    assert_eq!(bound_root(&app, project), folder_key(&new));
    assert!(app.document_state.admission.roots().epoch() > first);
}

/// A bind that lands after its project closed is not recorded.
#[test]
fn a_bind_that_lands_after_its_project_closed_is_not_recorded() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let project = loaded(&mut app, dir.path());
    let bind = app.bind_project_root(project, dir.path());
    app.document_state.projects.retain(|p| p.id != project);

    TaskDriver::new()
        .settle(&mut app, bind)
        .expect("the bind settles");

    assert_eq!(bound_root(&app, project), None);
}

/// A folder the root store refuses is named in Messages and stays unbound.
#[test]
fn a_refused_folder_stays_unbound() {
    let base = tempfile::tempdir().expect("a temp folder");
    let gone = base.path().join("gone");
    let mut app = configured();
    let project = loaded(&mut app, &gone);

    let bind = app.bind_project_root(project, &gone);
    TaskDriver::new()
        .settle(&mut app, bind)
        .expect("the bind settles");

    assert_eq!(bound_root(&app, project), None);
}

/// A volume without a stable identity is refused before any edit, in words
/// that point at a local copy.
#[test]
fn a_volume_without_stable_identity_points_at_a_local_copy() {
    let root = StoreKey::root("/share").expect("a key");
    let line = refused_message(&root, &BindRefusal::NoStableIdentity);
    assert!(line.contains("/share"), "{line}");
    assert!(line.contains("local"), "{line}");

    let mut app = configured();
    let project = loaded(&mut app, Path::new("/share"));
    let after = app.handle_root_bound(
        project,
        root,
        Ok(BindOutcome::Refused(BindRefusal::NoStableIdentity)),
    );
    TaskDriver::new()
        .settle(&mut app, after)
        .expect("nothing follows a refusal");
    assert_eq!(bound_root(&app, project), None);
}

/// A run's folder and its allowed roots are bound at its start; a folder
/// that cannot be bound refuses the run.
#[test]
fn a_runs_roots_are_bound_at_its_start() {
    let run = tempfile::tempdir().expect("a temp folder");
    let allowed = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();

    app.bind_run_roots(run.path(), &[allowed.path().to_path_buf()])
        .expect("both folders bind");

    let roots = app.document_state.admission.roots().confine_roots(None);
    assert_eq!(roots.run_folder, folder_key(run.path()));
    assert!(
        roots
            .allow
            .contains(&folder_key(allowed.path()).expect("a key"))
    );

    let refused = app.bind_run_roots(&run.path().join("gone"), &[]);
    assert!(refused.is_err());
}

/// An app no configurator set up binds nothing and fails nothing.
#[test]
fn an_unconfigured_app_binds_nothing() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let (app, _boot) = Signex::new();
    let mut app = Box::new(app);
    let project = loaded(&mut app, dir.path());
    let bind = app.bind_project_root(project, dir.path());
    TaskDriver::new()
        .settle(&mut app, bind)
        .expect("nothing to settle");
    assert_eq!(bound_root(&app, project), None);
    assert!(app.bind_run_roots(dir.path(), &[]).is_err());
}

/// The configurator entry Pro uses (`run_configured`) cannot get past the
/// security checks: a set without a required port refuses the launch, and
/// installing ports changes neither admission nor the confine rule.
#[test]
fn the_configured_entry_cannot_bypass_the_security_checks() {
    assert_eq!(
        crate::launch::installed_ports(PortSet::default()).err(),
        Some(MissingPort(RequiredPort::DocumentStore))
    );

    let (unconfigured, _boot) = Signex::new();
    let app = configured();
    let agent = app.agent_subject();
    let reach =
        |app: &Signex, subject: &Subject| app.document_state.admission.confine().reach(subject);
    assert_eq!(reach(&app, &agent), ConfineReach::ProjectRoot);
    assert_eq!(reach(&app, &agent), reach(&unconfigured, &agent));
    assert_eq!(
        app.document_state.admission.confine(),
        unconfigured.document_state.admission.confine()
    );
    // An agent binds no root, ports or not.
    let root = StoreKey::root("/").expect("a key");
    assert!(
        app.document_state
            .admission
            .admit_bind(&agent, root)
            .is_err()
    );
}
