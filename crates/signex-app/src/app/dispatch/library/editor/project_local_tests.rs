//! #3835: a footprint save through a library on disk that the owning project
//! does not list as project-local. An agent's save is refused; a person's
//! goes through with a warning in Messages. A listed library saves for both.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile};
use signex_types::project::{LibraryEntry, LibraryEntryKind};
use uuid::Uuid;

use crate::app::agent::Origin;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::library::NewLibraryDefaults;
use crate::persist::run_task::outputs;

const UNLISTED: &str = "not listed as project-local";

/// A project in `dir` and, under its folder, a library on disk named
/// uniquely, listed by the project as project-local when `listed`. Its
/// footprint is open in a tab with an unsaved edit. Returns the app, the
/// footprint file and the library's name.
fn project_with_library_footprint(dir: &Path, listed: bool) -> (Signex, PathBuf, String) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let name = format!("vendor-{}", Uuid::now_v7().simple());
    let file_name = format!("{name}.snxlib");
    std::fs::create_dir_all(dir.join("vendor")).expect("vendor folder");
    crate::library::commands::create_library_file(
        &dir.join("vendor").join(&file_name),
        &NewLibraryDefaults::default(),
    )
    .expect("library");
    if listed {
        app.document_state.projects[0]
            .data
            .libraries
            .push(LibraryEntry {
                path: PathBuf::from("vendor").join(&file_name),
                kind: LibraryEntryKind::ProjectLocal,
                library_id: None,
                unknown: Default::default(),
            });
    }
    let path = dir.join("vendor").join("footprints").join("X.snxfpt");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("footprints folder");
    let file = FootprintFile::from_footprint(Footprint::empty("X"));
    std::fs::write(&path, file.to_toml_string().expect("encode")).expect("footprint");
    let mut editor = FootprintDocument::new(path.clone(), file);
    editor.draft.file.footprints[0].description = "edited".into();
    editor.mark_dirty();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.mark_document_dirty(&path);
    app.document_state.tabs.push(TabInfo {
        title: "X".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    (app, path, file_name)
}

fn land(app: &mut Signex, task: iced::Task<crate::app::Message>) {
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

fn agent_saves(app: &mut Signex, path: &Path) {
    let task = app
        .with_origin(Origin::agent(Some(7)), |app| {
            app.save_primitive_tab_at(path)
        })
        .expect("save starts");
    land(app, task);
}

fn person_saves(app: &mut Signex, path: &Path) {
    let task = app
        .save_primitive_tab_explicitly(path)
        .expect("save starts");
    land(app, task);
}

fn description_on_disk(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("footprint on disk");
    let file = FootprintFile::from_bytes(&bytes).expect("decode");
    file.footprints[0].description.clone()
}

/// Whether Messages holds the unlisted-library line naming `library`.
fn messages_name_unlisted(app: &Signex, library: &str) -> bool {
    (app.document_view.panel_ctx.diagnostics.iter())
        .any(|entry| entry.message.contains(library) && entry.message.contains(UNLISTED))
}

#[test]
fn an_agent_save_through_an_unlisted_library_is_refused_with_the_reason_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, library) = project_with_library_footprint(dir.path(), false);

    agent_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(app.document_state.footprint_editors[&path].is_dirty());
    assert!(app.document_state.is_document_dirty(&path));
    assert!(
        messages_name_unlisted(&app, &library),
        "the refusal must reach the Messages panel"
    );
}

#[test]
fn a_person_save_through_an_unlisted_library_is_written_with_a_warning() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, library) = project_with_library_footprint(dir.path(), false);

    person_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "edited");
    assert!(!app.document_state.footprint_editors[&path].is_dirty());
    assert!(
        messages_name_unlisted(&app, &library),
        "the warning must reach the Messages panel"
    );
}

#[test]
fn a_listed_project_local_library_saves_for_an_agent_and_a_person() {
    let _ = crate::diagnostics::init_logging();
    for agent in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, path, library) = project_with_library_footprint(dir.path(), true);

        if agent {
            agent_saves(&mut app, &path);
        } else {
            person_saves(&mut app, &path);
        }

        assert_eq!(description_on_disk(&path), "edited", "agent: {agent}");
        assert!(
            !app.document_state.footprint_editors[&path].is_dirty(),
            "agent: {agent}"
        );
        assert!(!messages_name_unlisted(&app, &library), "agent: {agent}");
    }
}

/// In a project whose folder is not bound, nobody's footprint save is
/// written another way: the typed refusal comes back and the edit stays.
/// Once the folder is bound the same save lands.
#[test]
fn a_save_in_an_unbound_project_is_refused_until_the_folder_is_bound() {
    use crate::app::agent::journal::tests_support::{bound_project, with_native_ports};
    use crate::app::handlers::document_files::UnboundSave;
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = project_with_library_footprint(dir.path(), true);
    with_native_ports(&mut app);

    let person = app.save_primitive_tab_explicitly(&path);
    let agent = app.with_origin(Origin::agent(Some(7)), |app| {
        app.save_primitive_tab_at(&path)
    });
    for refused in [person, agent] {
        let error = refused.expect_err("refused");
        assert!(UnboundSave::find(&error).is_some(), "{error:#}");
    }
    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(app.document_state.is_document_dirty(&path));

    bound_project(&mut app, dir.path());
    person_saves(&mut app, &path);
    assert_eq!(description_on_disk(&path), "edited");
    assert!(!app.document_state.is_document_dirty(&path));
}

/// The completion a container save task emits.
fn completion(task: iced::Task<crate::app::Message>) -> crate::persist::PrimitiveSaveDone {
    match outputs(task).pop() {
        Some(crate::app::Message::File(crate::app::FileMsg::PrimitiveSaved(done))) => *done,
        other => panic!("expected a container save completion, got {other:?}"),
    }
}

/// A footprint file a Save All writes after its folders were probed is the
/// save of who asked for the Save All, not of the message that starts it.
#[test]
fn a_save_all_writes_a_footprint_for_who_asked_after_its_probe() {
    use crate::app::contracts::{SaveAllNext, SaveAllPlan};
    use crate::app::{FileMsg, Message};
    for as_agent in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, path, _) = project_with_library_footprint(dir.path(), true);
        let asked_by = match as_agent {
            true => app.agent_subject(),
            false => app.window_subject(),
        };
        app.document_state.begin_save_all_probe();
        let plan = SaveAllPlan {
            context: "Save All".into(),
            asked_by: asked_by.clone(),
            paths: vec![path],
            rows: Vec::new(),
            next: SaveAllNext::Nothing,
            probes: Default::default(),
            undecided: Vec::new(),
        };
        let task = app.update(Message::File(FileMsg::SaveAllProbed(Box::new(plan))));
        let askers: Vec<_> = (outputs(task).into_iter())
            .filter_map(|message| match message {
                Message::File(FileMsg::PrimitiveSaved(done)) => Some(done.asked_by),
                _ => None,
            })
            .collect();
        assert_eq!(askers, [asked_by], "agent: {as_agent}");
    }
}

/// An agent's save asked while the person's write of the file still runs is
/// queued and runs after the agent's request returned: it is still the
/// agent's, and refused.
#[test]
fn an_agent_save_queued_behind_a_running_write_is_refused_when_it_runs() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, library) = project_with_library_footprint(dir.path(), false);
    let running = app
        .save_primitive_tab_explicitly(&path)
        .expect("save starts");
    let editor = (app.document_state.footprint_editors.get_mut(&path)).expect("editor");
    editor.draft.file.footprints[0].description = "agent edit".into();
    editor.mark_dirty();
    app.document_state.mark_document_dirty(&path);

    let queued = app
        .with_origin(Origin::agent(Some(7)), |app| {
            app.save_primitive_tab_at(&path)
        })
        .expect("queued, not refused");
    assert_eq!(queued.units(), 0, "nothing starts yet");
    let follow_up = app.handle_primitive_saved(completion(running));
    assert_eq!(follow_up.units(), 1, "the agent's follow-up starts");
    let settled = app.handle_primitive_saved(completion(follow_up));
    land(&mut app, settled);

    assert_eq!(
        description_on_disk(&path),
        "edited",
        "only the person's save"
    );
    assert!(app.document_state.is_document_dirty(&path));
    assert!(
        (app.document_view.panel_ctx.diagnostics.iter()).any(|entry| {
            entry.message.contains(&library) && entry.message.contains("an agent may not save")
        }),
        "the refusal must reach the Messages panel"
    );
}

/// Review of #3835: the refusal comes before the library is opened, since
/// opening a library with a repository writes its Git settings.
#[test]
fn a_refused_agent_save_leaves_the_unlisted_librarys_repository_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = project_with_library_footprint(dir.path(), false);
    let vendor = dir.path().join("vendor");
    git2::Repository::init(&vendor).expect("git init");
    let config = vendor.join(".git").join("config");
    let attributes = vendor.join(".git").join("info").join("attributes");
    let config_before = std::fs::read(&config).expect("config");
    assert!(!attributes.exists(), "git init writes no attributes");

    agent_saves(&mut app, &path);

    assert_eq!(description_on_disk(&path), "", "nothing was written");
    assert!(
        !attributes.exists(),
        "the repository's attributes untouched"
    );
    assert_eq!(std::fs::read(&config).expect("config"), config_before);
}
