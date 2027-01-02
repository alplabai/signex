//! #3743: font file work that outlives its project's state. An add whose
//! project closes during the copy is answered and its copy removed; a branch
//! switch does not start while a font file is being copied or removed. And
//! #3483: the copy and its removal go through the document store, so they
//! need the project's folder bound.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::RenderTranslatable;
use signex_io::OriginClass;
use signex_types::project::write_project;

use super::ProjectFontsMsg;
use crate::app::agent::Origin;
use crate::app::agent::journal::tests_support::{bound_project, with_native_ports};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::document_files::save_port_tests::{Watch, watched_ports};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

/// The project of `app` on disk, its tab open, its folder not bound.
fn open_unbound(mut app: Signex) -> (Signex, ProjectId) {
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("the project file");
    with_native_ports(&mut app);
    app.open_project_tab(0);
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn unbound_app() -> (Signex, ProjectId, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("a folder");
    let (app, id) = open_unbound(app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]));
    (app, id, dir)
}

fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let (mut app, id, dir) = unbound_app();
    bound_project(&mut app, dir.path());
    (app, id, dir)
}

fn is_copy_landing(message: &Message) -> bool {
    matches!(
        message,
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts {
            msg: ProjectFontsMsg::FileStored { .. } | ProjectFontsMsg::InstalledFilesStored { .. },
            ..
        }))
    )
}

/// A bound project whose file was taken by an extension while the font was
/// copied: the copy that landed, not handed to `update` yet. The file is not
/// listed, so the landing removes it.
fn copy_landed_on_a_held_project() -> (Signex, Message, PathBuf, tempfile::TempDir) {
    copy_landed_after(&Arc::default(), |app, id, font| {
        app.update(fonts_message(id, ProjectFontsMsg::FilePicked(Some(font))))
    })
}

/// [`copy_landed_on_a_held_project`] for the add `ask` starts, the store
/// watched by `watch`.
fn copy_landed_after(
    watch: &Arc<Watch>,
    ask: impl FnOnce(&mut Signex, ProjectId, PathBuf) -> iced::Task<Message>,
) -> (Signex, Message, PathBuf, tempfile::TempDir) {
    let _ = crate::diagnostics::init_logging();
    let (host, book) = holder_host();
    let dir = tempfile::tempdir().expect("a folder");
    let mut workspace =
        app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]).with_extensions(host);
    workspace
        .configure_ports(watched_ports(watch))
        .expect("every required port");
    let (mut app, id) = open_unbound(workspace);
    bound_project(&mut app, dir.path());
    let outside = tempfile::tempdir().expect("a folder");
    let copy = ask(&mut app, id, font_file(outside.path()));
    let landed = crate::task_driver::TaskDriver::new()
        .outputs(copy)
        .expect("the copy ends")
        .into_iter()
        .find(is_copy_landing)
        .expect("the copy's landing");
    let project_file = app.document_state.projects[0].path.clone();
    hold(&book, &project_file);
    let copy = copies(dir.path()).pop().expect("the copy is written");
    (app, landed, copy, dir)
}

fn font_file(outside: &Path) -> PathBuf {
    let path = outside.join("House.ttf");
    std::fs::write(&path, ROBOTO).expect("a font file");
    path
}

fn copies(project_dir: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(project_dir.join("assets").join("fonts")) {
        Ok(entries) => entries.map(|entry| entry.expect("entry").path()).collect(),
        Err(_) => Vec::new(),
    }
}

fn fonts_message(project_id: ProjectId, msg: ProjectFontsMsg) -> Message {
    Message::Project(ProjectMsg::Tab(ProjectTabMsg::Fonts { project_id, msg }))
}

fn settle(app: &mut Signex, task: iced::Task<Message>) {
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

/// `project_add_font` of `font`: the ticket it waits under and its task.
fn begin_add(app: &mut Signex, font: &Path) -> (u64, iced::Task<Message>) {
    let operands = [
        format!("document={}", app.document_state.projects[0].path.display()),
        format!("path={}", font.display()),
    ];
    let command = AppCommandId::new("project_add_font").expect("a catalog id");
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    let (outcome, task) = super::project_add_font(app, &args);
    let CommandOutcome::Deferred { ticket } = outcome else {
        panic!("the add did not wait for its copy: {outcome:?}");
    };
    (ticket, task)
}

/// #4025: a project folder that is not bound is never written another way.
#[test]
fn an_add_in_an_unbound_project_is_refused_and_writes_nothing() {
    let (mut app, id, dir) = unbound_app();
    let outside = tempfile::tempdir().expect("a folder");
    let (ticket, task) = begin_add(&mut app, &font_file(outside.path()));

    settle(&mut app, task);

    let answered = app.document_state.agent_edits.finished.get(&ticket);
    let Some(CommandOutcome::Disabled { reason }) = answered else {
        panic!("the add is answered Disabled: {answered:?}");
    };
    let why = reason.render_en_us();
    assert!(why.contains("is not bound for writing"), "{why}");
    assert!(!dir.path().join("assets").exists(), "nothing is written");
    assert!(!app.document_view.project_tabs[&id].fonts.adding);
}

#[test]
fn an_add_asked_while_the_bind_runs_waits_for_it() {
    let (mut app, id, dir) = unbound_app();
    let outside = tempfile::tempdir().expect("a folder");
    let bind = app.bind_project_root(id, dir.path());
    let picked = ProjectFontsMsg::FilePicked(Some(font_file(outside.path())));
    let add = app.update(fonts_message(id, picked));
    assert!(copies(dir.path()).is_empty(), "not before the bind");
    assert!(app.a_write_is_running(), "the add still waits");

    settle(&mut app, iced::Task::batch([bind, add]));

    assert_eq!(copies(dir.path()).len(), 1);
    assert!(app.document_view.project_tabs[&id].fonts.problem.is_none());
}

#[test]
fn an_add_whose_project_closes_during_the_copy_is_answered_and_leaves_no_file() {
    let (mut app, _id, dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let (ticket, task) = begin_add(&mut app, &font_file(outside.path()));

    app.document_state.projects.clear();
    settle(&mut app, task);

    let answered = app.document_state.agent_edits.finished.get(&ticket);
    assert!(
        matches!(answered, Some(CommandOutcome::Disabled { .. })),
        "the add is answered Disabled: {answered:?}"
    );
    assert!(copies(dir.path()).is_empty(), "the copy is removed");
}

#[test]
fn a_font_copy_in_flight_counts_as_a_write_for_a_branch_switch() {
    let (mut app, id, _dir) = app();
    let outside = tempfile::tempdir().expect("a folder");
    let picked = ProjectFontsMsg::FilePicked(Some(font_file(outside.path())));
    assert!(!app.a_write_is_running());

    let task = app.update(fonts_message(id, picked));
    assert!(app.a_write_is_running(), "the copy is a running write");

    settle(&mut app, task);
    assert!(!app.a_write_is_running(), "the copy finished");
}

#[test]
fn a_font_removal_in_flight_counts_as_a_write_for_a_branch_switch() {
    let (mut app, landed, copy, _dir) = copy_landed_on_a_held_project();

    let task = app.update(landed);
    assert!(app.a_write_is_running(), "the removal is a running write");

    settle(&mut app, task);
    assert!(!app.a_write_is_running(), "the removal finished");
    assert!(!copy.exists(), "the copy is removed");
}

/// ADR-0008 D3: the removal is stamped for who asked for the add, not for
/// the window it lands in.
#[test]
fn an_agents_unlisted_copy_is_taken_back_as_the_agent() {
    let watch = Arc::<Watch>::default();
    let (mut app, landed, copy, _dir) = copy_landed_after(&watch, |app, _, font| {
        app.with_origin(Origin::agent(None), |app| begin_add(app, &font).1)
    });

    let task = app.update(landed);
    settle(&mut app, task);

    assert!(!copy.exists(), "the copy is removed");
    let writers = watch.writers.lock().expect("the writers");
    assert_eq!(*writers, [OriginClass::Agent], "the copy");
    let takers = watch.takers.lock().expect("the takers");
    assert_eq!(*takers, [OriginClass::Agent], "its removal");
}

/// Add installed font... is the window's: its removal is the person's, also
/// when it lands while an agent's command runs.
#[test]
fn a_persons_unlisted_family_copy_is_taken_back_as_the_person() {
    let watch = Arc::<Watch>::default();
    let (mut app, landed, copy, _dir) = copy_landed_after(&watch, |app, id, font| {
        super::installed::copy_family_files(app, id, "Roboto".into(), move |_: &str| vec![font])
    });

    let task = app.with_origin(Origin::agent(None), |app| app.update(landed));
    settle(&mut app, task);

    assert!(!copy.exists(), "the copy is removed");
    let takers = watch.takers.lock().expect("the takers");
    assert_eq!(*takers, [OriginClass::Person]);
}

/// Only the copy the add made is removed: a file another program put at its
/// name since stays.
#[test]
fn a_copy_another_program_changed_is_left_alone() {
    let (mut app, landed, copy, _dir) = copy_landed_on_a_held_project();
    std::fs::write(&copy, b"theirs").expect("another program's file");

    let task = app.update(landed);
    settle(&mut app, task);

    assert_eq!(std::fs::read(&copy).expect("still there"), b"theirs");
}

/// A folder stands where the copy was, so the store cannot remove it as a
/// file on any platform.
#[test]
fn a_copy_the_store_cannot_remove_is_said_in_messages() {
    let (mut app, landed, copy, _dir) = copy_landed_on_a_held_project();
    std::fs::remove_file(&copy).expect("the copy");
    std::fs::create_dir(&copy).expect("a folder at its name");

    // The removal's outcome is said from `update`, on this thread.
    let caught = OwnLines::begin();
    let task = app.update(landed);
    settle(&mut app, task);

    assert!(!app.a_write_is_running(), "the removal ended");
    // Its name alone: the line spells the path with the project list's `/`.
    assert!(caught.said_whole(
        Path::new(copy.file_name().expect("a name")),
        "was copied for a font that was not added and could not be removed: "
    ));
}
