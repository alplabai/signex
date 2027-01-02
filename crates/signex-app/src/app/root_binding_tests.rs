//! Binding a project's folder as a store root at open, its release at close,
//! a run's roots at its start, and the configurator's ports (write-ledger.md
//! B7; ADR-0006 H6, port table).

use std::path::Path;
use std::time::Instant;

use iced::Task;
use signex_commands::admission::ScopeTarget;
use signex_commands::capability::Capability;
use signex_io::{
    ActorId, BindEpoch, BindOutcome, BindRefusal, DocumentWrite, Expect, Failure, StoreKey,
    VersionToken, WriteOutcome,
};

use super::root_binding::{folder_key, refused_message, run_effect};
use crate::app::core::ports::admission::{Action, BindCompletion, BindHolder, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult, Issued};
use crate::app::path_ops::PathOpKind;
use crate::app::{LoadedProject, Message, ProjectId, Signex};
use crate::configure::native::native_ports;
use crate::configure::{MissingPort, PortSet, RequiredPort};
use crate::task_driver::TaskDriver;

#[cfg(all(test, target_os = "macos"))]
mod eject_tests;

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
    assert!(is_written(&save_into(
        &app,
        project,
        dir.path(),
        "a.snxsch"
    )));
    let admitted_before = issue_save(&app, project, dir.path(), "b.snxsch");

    let release = app
        .release_project_root(project)
        .expect("a bound root releases");
    TaskDriver::new()
        .settle(&mut app, release)
        .expect("the release settles");
    assert_eq!(bound_root(&app, project), None);
    assert!(app.release_project_root(project).is_none(), "released once");
    // The store let the folder go: a save admitted before the close lands
    // nowhere.
    assert_eq!(
        perform_write(&app, admitted_before),
        WriteOutcome::Failed(Failure::RefusedReference)
    );
    assert!(!dir.path().join("b.snxsch").exists());
}

/// A project closed while a rename works in its folder keeps its root until
/// the rename ends: it may have to be undone there.
#[test]
fn a_closed_projects_root_is_held_until_its_rename_ends() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let project = opened(&mut app, dir.path());
    let rename = app.document_state.pending_path_ops.begin(
        PathOpKind::RenameLibrary,
        vec![dir.path().join("a.snxlib")],
        Default::default(),
    );

    app.document_state.projects.clear();
    let folder = Some(dir.path().to_path_buf());
    let release = app.release_closed_project(project, folder);
    settle(&mut app, release);
    assert_eq!(bound_root(&app, project), folder_key(dir.path()));

    app.document_state.pending_path_ops.finish(rename);
    let after = app.update(Message::noop());
    settle(&mut app, after);
    assert_eq!(bound_root(&app, project), None);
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
    // The rename handler moves the project before it rebinds its root.
    for loaded in &mut app.document_state.projects {
        if loaded.id == project {
            loaded.path = new.join("p.snxprj");
        }
    }
    let rebind = app.rebind_project_root(project, &new);
    TaskDriver::new().settle(&mut app, rebind).expect("rebound");

    assert_eq!(bound_root(&app, project), folder_key(&new));
    assert!(app.document_state.admission.roots().epoch() > first);
}

/// A rebind the root store refuses (the folder at the new path is not the
/// one bound) creates no authority (Hakan, 2026-12-20): the old bind is
/// released, nothing is bound at the new path, and Messages says the
/// project stays unbound until it is closed and opened again.
#[test]
fn a_refused_rebind_leaves_the_project_unbound() {
    let _ = crate::diagnostics::init_logging();
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    std::fs::create_dir(&new).expect("another folder is made");
    let mut app = configured();
    let project = loaded(&mut app, &old);
    let bind = app.bind_project_root(project, &old);
    settle(&mut app, bind);
    let admitted_before = issue_save(&app, project, &old, "b.snxsch");
    move_project(&mut app, project, &new);

    // The rebind's result is handled on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let rebind = app.rebind_project_root(project, &new);
    settle(&mut app, rebind);

    // The store let the old folder go: a save admitted before lands nowhere.
    assert_eq!(
        perform_write(&app, admitted_before),
        WriteOutcome::Failed(Failure::RefusedReference)
    );
    assert!(!old.join("b.snxsch").exists());
    assert_eq!(bound_root(&app, project), None);
    assert_unreached(&app, project, &new);
    assert_unreached(&app, project, &old);
    assert!(
        said_unbound_until_reopened(&caught, &new),
        "Messages names why"
    );
}

/// A bind that lands after its project's folder moved is released, and no
/// bind of the folder the project is in now is made in its place: a late
/// result creates no authority (Hakan, 2026-12-20).
#[test]
fn a_bind_that_lands_after_the_folder_moved_binds_nothing() {
    let _ = crate::diagnostics::init_logging();
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("the folder is made");
    std::fs::create_dir(&new).expect("the folder is made");
    let mut app = configured();
    let project = loaded(&mut app, &old);
    // The late result is handled on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let late = app.bind_project_root(project, &old);
    move_project(&mut app, project, &new);

    TaskDriver::new().settle(&mut app, late).expect("settles");

    assert_eq!(bound_root(&app, project), None);
    assert_unreached(&app, project, &new);
    assert_unreached(&app, project, &old);
    assert!(
        said_unbound_until_reopened(&caught, &new),
        "Messages names why"
    );
}

/// The open project `project` now lives in `dir`, as the rename handler
/// leaves it before it rebinds.
fn move_project(app: &mut Signex, project: ProjectId, dir: &Path) {
    for loaded in &mut app.document_state.projects {
        if loaded.id == project {
            loaded.path = dir.join("p.snxprj");
        }
    }
}

/// A person's save on `project` into `dir` is refused, at admission (no
/// root is bound at all) or by the store, and nothing lands.
fn assert_unreached(app: &Signex, project: ProjectId, dir: &Path) {
    let row = Action::Row {
        capability: Some(Capability::Save),
        session_wide: false,
    };
    let key = folder_key(dir)
        .and_then(|root| root.join("a.snxsch").ok())
        .expect("a key");
    let admitted = app.document_state.admission.admit(
        &app.window_subject(),
        &row,
        None,
        Some(project),
        ScopeTarget::ProjectReference,
        EffectTarget::Exact(key),
    );
    if admitted.is_ok() {
        let refused = save_into(app, project, dir, "a.snxsch");
        assert_eq!(refused, WriteOutcome::Failed(Failure::RefusedReference));
    }
    assert!(!dir.join("a.snxsch").exists());
}

/// Messages said that the project in `dir` stays unbound until it is
/// closed and opened again.
fn said_unbound_until_reopened(caught: &crate::test_scope::OwnLines, dir: &Path) -> bool {
    let named = dir.display().to_string();
    caught.lines().iter().any(|entry| {
        entry.message.contains(&named)
            && entry
                .message
                .contains("until it is closed and opened again")
    })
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
    let refused = BindCompletion::for_tests(
        BindHolder::Project(project),
        root,
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );
    let after = app.handle_root_bound(project, Ok(refused));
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

/// Write `name` under `dir` through the installed ports, as a person's
/// `save` command on `project` admitted now: the store's answer.
fn save_into(app: &Signex, project: ProjectId, dir: &Path, name: &str) -> WriteOutcome {
    perform_write(app, issue_save(app, project, dir, name))
}

/// The store's answer to `issued`, performed now.
fn perform_write(app: &Signex, issued: Issued) -> WriteOutcome {
    match futures::executor::block_on(run_effect(app.effect_ports.clone(), issued)) {
        Ok(EffectResult::WriteDocument(outcome)) => outcome,
        Ok(_) => panic!("the store answered something else"),
        Err(why) => panic!("the write did not run: {why}"),
    }
}

/// A person's save of `name` under `dir` on `project`, admitted now.
fn issue_save(app: &Signex, project: ProjectId, dir: &Path, name: &str) -> Issued {
    let row = Action::Row {
        capability: Some(Capability::Save),
        session_wide: false,
    };
    let key = folder_key(dir)
        .and_then(|root| root.join(name).ok())
        .expect("a key");
    let admitted = app
        .document_state
        .admission
        .admit(
            &app.window_subject(),
            &row,
            None,
            Some(project),
            ScopeTarget::ProjectReference,
            EffectTarget::Exact(key.clone()),
        )
        .expect("a person's save is admitted");
    let write = DocumentWrite {
        key,
        bytes: b"x".to_vec(),
        expect: Expect::VersionOrAbsent(VersionToken::new(*b"none")),
        deadline: Instant::now(),
    };
    Effect::WriteDocument(write)
        .issue(&admitted)
        .expect("a save row issues a write")
}

fn settle(app: &mut Signex, task: Task<Message>) {
    TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn is_written(outcome: &WriteOutcome) -> bool {
    matches!(outcome, WriteOutcome::Written { .. })
}

/// Two projects in one folder each hold its root: closing one leaves the
/// other's saves landing.
#[test]
fn closing_one_of_two_projects_in_a_folder_keeps_the_others_root() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let first = loaded(&mut app, dir.path());
    let second = loaded(&mut app, dir.path());
    let bind = app.bind_project_root(first, dir.path());
    settle(&mut app, bind);
    let bind = app.bind_project_root(second, dir.path());
    settle(&mut app, bind);

    app.document_state.projects.retain(|p| p.id != first);
    let release = app
        .release_project_root(first)
        .expect("a bound root releases");
    settle(&mut app, release);

    assert!(is_written(&save_into(&app, second, dir.path(), "a.snxsch")));
}

/// A bind that lands after its project closed and the folder was opened
/// again is released alone: the reopened project's saves still land.
#[test]
fn a_stale_bind_after_a_reopen_leaves_the_new_bind_held() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let closed = loaded(&mut app, dir.path());
    let late = app.bind_project_root(closed, dir.path());
    app.document_state.projects.retain(|p| p.id != closed);
    let reopened = loaded(&mut app, dir.path());
    let bind = app.bind_project_root(reopened, dir.path());
    settle(&mut app, bind);

    settle(&mut app, late);

    assert_eq!(bound_root(&app, closed), None);
    assert!(is_written(&save_into(
        &app,
        reopened,
        dir.path(),
        "a.snxsch"
    )));
}

/// The configurator entry Pro uses (`run_configured`) cannot get past the
/// security checks: a set without a required port refuses the launch, and
/// through the ports `configure_ports` installed an agent can neither
/// issue a root effect with its command stamp nor get a root grant, so the
/// person's root stays held and the person's save still lands.
#[test]
fn the_configured_entry_cannot_bypass_the_security_checks() {
    assert_eq!(
        crate::launch::installed_ports(PortSet::default()).err(),
        Some(MissingPort(RequiredPort::DocumentStore))
    );
    let (unconfigured, _boot) = Signex::new();
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    assert_eq!(
        app.document_state.admission.confine(),
        unconfigured.document_state.admission.confine(),
        "installing ports leaves the confine rule as it was"
    );
    let project = loaded(&mut app, dir.path());
    let bind = app.bind_project_root(project, dir.path());
    settle(&mut app, bind);
    let root = bound_root(&app, project).expect("bound");

    let agent = app.agent_subject();
    let row = Action::Row {
        capability: Some(Capability::Read),
        session_wide: false,
    };
    let agents = app
        .document_state
        .admission
        .admit(
            &agent,
            &row,
            None,
            Some(project),
            ScopeTarget::ProjectReference,
            EffectTarget::Under(root.clone()),
        )
        .expect("an agent's read is admitted");
    for effect in [
        Effect::ReleaseRoot(root.clone()),
        Effect::BindRoot {
            root: root.clone(),
            holder: BindHolder::Project(project),
        },
        Effect::RebindRoot {
            from: root.clone(),
            to: root.clone(),
            project,
        },
    ] {
        assert!(
            effect.issue(&agents).is_err(),
            "an agent's stamp acts on no root"
        );
    }
    let admission = &app.document_state.admission;
    let holder = BindHolder::Project(project);
    assert!(admission.issue_bind(&agent, root.clone(), holder).is_err());
    assert!(admission.issue_rebind(&agent, project, root).is_err());

    assert!(is_written(&save_into(
        &app,
        project,
        dir.path(),
        "a.snxsch"
    )));
}

/// Close `project` while the window's person is not a member, so its
/// release cannot be stamped and stays owed.
fn close_with_its_release_refused(app: &mut Signex, project: ProjectId) {
    let person = app.configured_person.clone();
    app.configured_person = ActorId::opaque("not-a-member").expect("an id");
    app.document_state.projects.retain(|p| p.id != project);
    let release = app.release_project_root(project).expect("a bound root");
    settle(app, release);
    app.configured_person = person;
}

/// Bind a new project at `dir` and settle it: its id.
fn opened(app: &mut Signex, dir: &Path) -> ProjectId {
    let project = loaded(app, dir);
    let bind = app.bind_project_root(project, dir);
    settle(app, bind);
    project
}

/// Move `dir` aside and put another folder at its path: binding that path
/// works only when no bind still holds the folder that was there.
fn another_folder_at(dir: &Path) {
    std::fs::rename(dir, dir.with_extension("aside")).expect("moved aside");
    std::fs::create_dir(dir).expect("another folder in its place");
}

/// A closed project's folder leaves every reach at once, even when the
/// release of its bind cannot be stamped: a save admitted after the close
/// does not land there.
#[test]
fn after_a_refused_release_no_scope_reaches_the_closed_folder() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (closed, other) = (base.path().join("closed"), base.path().join("other"));
    std::fs::create_dir(&closed).expect("made");
    std::fs::create_dir(&other).expect("made");
    let mut app = configured();
    let gone = opened(&mut app, &closed);
    let open = opened(&mut app, &other);

    close_with_its_release_refused(&mut app, gone);

    assert_eq!(bound_root(&app, gone), None);
    let refused = save_into(&app, open, &closed, "a.snxsch");
    assert_eq!(refused, WriteOutcome::Failed(Failure::RefusedReference));
    assert!(!closed.join("a.snxsch").exists());
}

/// The person's next action stamps the owed release, and the key can then
/// be bound again, even to another folder at the same path.
#[test]
fn a_later_person_action_releases_the_owed_bind() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (closed, other) = (base.path().join("closed"), base.path().join("other"));
    std::fs::create_dir(&closed).expect("made");
    std::fs::create_dir(&other).expect("made");
    let mut app = configured();
    let gone = opened(&mut app, &closed);
    let open = opened(&mut app, &other);
    close_with_its_release_refused(&mut app, gone);

    app.document_state.projects.retain(|p| p.id != open);
    let close = app.release_project_root(open).expect("a bound root");
    settle(&mut app, close);
    another_folder_at(&closed);
    let again = opened(&mut app, &closed);

    assert_eq!(bound_root(&app, again), folder_key(&closed));
}

/// A new bind of a folder whose release is still owed waits for that
/// release: refused while it cannot be stamped, run after it once it can,
/// so the folder is never held by two binds.
#[test]
fn a_bind_while_its_release_is_owed_does_not_double_hold() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let gone = opened(&mut app, dir.path());
    close_with_its_release_refused(&mut app, gone);

    let person = app.configured_person.clone();
    app.configured_person = ActorId::opaque("not-a-member").expect("an id");
    let refused = opened(&mut app, dir.path());
    app.configured_person = person;
    assert_eq!(bound_root(&app, refused), None, "refused while owed");

    let reopened = opened(&mut app, dir.path());
    assert_eq!(bound_root(&app, reopened), folder_key(dir.path()));
    // Closing the reopened project leaves no bind behind: another folder at
    // the path binds.
    app.document_state.projects.retain(|p| p.id != reopened);
    let close = app.release_project_root(reopened).expect("a bound root");
    settle(&mut app, close);
    another_folder_at(dir.path());
    let fresh = opened(&mut app, dir.path());
    assert_eq!(bound_root(&app, fresh), folder_key(dir.path()));
}

/// A stamped release whose job fails (the port lost its work) stays owed:
/// the person's next open releases it first, so another folder at the path
/// binds and nothing holds the old one.
#[test]
fn a_release_whose_job_fails_stays_owed_and_is_released_at_the_next_open() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = configured();
    let gone = opened(&mut app, dir.path());
    let epoch = app.document_state.admission.roots().epoch();
    let root = folder_key(dir.path()).expect("a key");
    app.document_state.projects.retain(|p| p.id != gone);
    let never_run = app.release_project_root(gone).expect("a bound root");
    drop(never_run);

    let failed = app.handle_root_released(&root, epoch, Err("the port lost its work".into()));
    settle(&mut app, failed);
    assert!(
        app.document_state.admission.is_release_owed(&root),
        "a release that did not complete stays owed"
    );

    another_folder_at(dir.path());
    let again = opened(&mut app, dir.path());
    assert_eq!(bound_root(&app, again), folder_key(dir.path()));
    assert!(!app.document_state.admission.is_release_owed(&root));
}

/// A rebind onto a folder whose release is still owed waits, as a bind
/// does: said in Messages, and the project keeps the root it had.
#[test]
fn a_rebind_while_the_targets_release_is_owed_waits() {
    let base = tempfile::tempdir().expect("a temp folder");
    let (old, new) = (base.path().join("old"), base.path().join("new"));
    std::fs::create_dir(&old).expect("made");
    std::fs::create_dir(&new).expect("made");
    let mut app = configured();
    let project = opened(&mut app, &old);
    let gone = opened(&mut app, &new);
    close_with_its_release_refused(&mut app, gone);
    for loaded in &mut app.document_state.projects {
        if loaded.id == project {
            loaded.path = new.join("p.snxprj");
        }
    }
    let to = folder_key(&new).expect("a key");
    let waits = format!("{to} was not bound: the release of its last bind");
    // The wait is said by `rebind_project_root` itself, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    let person = app.configured_person.clone();
    app.configured_person = ActorId::opaque("not-a-member").expect("an id");
    let rebind = app.rebind_project_root(project, &new);
    settle(&mut app, rebind);
    app.configured_person = person;

    assert_eq!(caught.count(&waits), 1);
    assert_eq!(bound_root(&app, project), folder_key(&old));
}
