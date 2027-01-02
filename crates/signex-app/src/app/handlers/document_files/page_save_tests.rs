//! The Design Notebook's files through the document store (write-ledger.md,
//! Stage D): the first Save and its folder, a file changed under the
//! notebook, a lost answer, a folder that is not bound, the design report,
//! and the commands that write notebook files.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use iced::Task;
use iced::widget::text_editor::{Action, Edit};
use signex_i18n::RenderTranslatable as _;
use signex_io::OriginClass;

use super::save_port_tests::{Scene, Watch, scene, unbound_scene, watched_ports};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::notebook_generate::ReportTabMsg;
use crate::app::state::NoticeAction;
use crate::app::{Message, NotebookGenerateMsg, NotebookMsg, OverlayMsg, Signex};
use crate::keymap::AppCommandId;

const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n= Power stage\nText\n";

fn notebook_of(s: &Scene) -> PathBuf {
    s.dir.path().join("notebook").join("design.snxnbk")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the file")
}

fn send(s: &mut Scene, msg: NotebookMsg) {
    let task = s.app.update(Message::from(msg));
    settle(&mut s.app, task);
}

fn type_x(s: &mut Scene) {
    let (project_id, action) = (s.project, Action::Edit(Edit::Insert('x')));
    send(s, NotebookMsg::TextActed { project_id, action });
}

/// Ctrl+S on the notebook, not driven yet.
fn save(s: &mut Scene) -> Task<Message> {
    let project_id = s.project;
    s.app
        .update(Message::from(NotebookMsg::SavePressed { project_id }))
}

fn save_settled(s: &mut Scene) {
    let task = save(s);
    settle(&mut s.app, task);
}

fn overwrite(s: &mut Scene) {
    let chosen = OverlayMsg::DiskConflictOverwriteChosen;
    let task = s.app.update(Message::Overlay(chosen));
    settle(&mut s.app, task);
}

fn is_dirty(s: &Scene) -> bool {
    s.app.document_state.is_document_dirty(&notebook_of(s))
}

fn asks_about_the_notebook(s: &Scene) -> bool {
    let card = s.app.document_view.error_notice.as_ref();
    matches!(
        card.and_then(|card| card.action.as_ref()),
        Some(NoticeAction::DiskChanged { path, .. }) if *path == notebook_of(s)
    )
}

/// `s` with its notebook file on disk, open and typed in.
fn edited(mut s: Scene) -> Scene {
    let path = notebook_of(&s);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, NOTEBOOK).expect("the notebook");
    let project = Some(s.project);
    send(&mut s, NotebookMsg::OpenRequested { project });
    type_x(&mut s);
    assert!(is_dirty(&s));
    s
}

/// A project with no notebook yet, a new one made in the tab.
fn new_notebook(mut s: Scene) -> Scene {
    let project_id = s.project;
    let project = Some(project_id);
    send(&mut s, NotebookMsg::OpenRequested { project });
    let template = signex_notebook::Template::DesignReport;
    let picked = NotebookMsg::TemplatePicked {
        project_id,
        template,
    };
    send(&mut s, picked);
    s
}

#[test]
fn the_first_save_makes_the_notebook_folder_through_the_store() {
    let mut s = new_notebook(scene());
    save_settled(&mut s);
    assert_eq!(s.writes(), 1, "the store wrote it");
    assert!(read(&notebook_of(&s)).contains("snxnbk/1"));
    assert!(!is_dirty(&s));
}

#[test]
fn an_edit_during_the_save_stays_unsaved_and_the_save_counts_as_running() {
    let mut s = edited(scene());
    let task = save(&mut s);
    assert!(s.app.document_state.document_saves.is_any_saving());
    type_x(&mut s);
    settle(&mut s.app, task);
    assert!(!read(&notebook_of(&s)).contains("xx"));
    assert!(is_dirty(&s), "the later edit is unsaved");
    assert!(!s.app.document_state.document_saves.is_any_saving());
    save_settled(&mut s);
    assert!(read(&notebook_of(&s)).contains("xx"));
    assert!(!is_dirty(&s));
}

/// Overwrite replaces the version the card was about: a file changed once
/// more since asks again.
#[test]
fn a_changed_file_is_kept_until_overwrite_and_a_second_change_asks_again() {
    let mut s = edited(scene());
    let path = notebook_of(&s);
    std::fs::write(&path, "theirs 1").expect("written");
    save_settled(&mut s);
    assert_eq!(read(&path), "theirs 1");
    assert!(is_dirty(&s) && asks_about_the_notebook(&s));

    std::fs::write(&path, "theirs 2").expect("written");
    overwrite(&mut s);
    assert_eq!(read(&path), "theirs 2", "not what the card showed");
    assert!(is_dirty(&s) && asks_about_the_notebook(&s));

    overwrite(&mut s);
    assert!(read(&path).contains("Power stage"));
    assert!(!is_dirty(&s));
}

#[test]
fn a_notebook_deleted_on_disk_is_written_again() {
    let mut s = edited(scene());
    std::fs::remove_dir_all(s.dir.path().join("notebook")).expect("deleted");
    save_settled(&mut s);
    assert!(read(&notebook_of(&s)).contains("Power stage"));
    assert!(!is_dirty(&s));
}

/// The project folder itself is not made again, and the text is kept.
#[test]
fn a_missing_project_folder_is_not_made_again() {
    let mut s = edited(scene());
    let moved = s.dir.path().with_extension("moved");
    std::fs::rename(s.dir.path(), &moved).expect("moved away");
    save_settled(&mut s);
    let is_made_again = s.dir.path().exists();
    std::fs::rename(&moved, s.dir.path()).expect("moved back");
    assert!(!is_made_again);
    assert_eq!(read(&notebook_of(&s)), NOTEBOOK);
    assert!(is_dirty(&s));
}

/// The answer is lost and the write did land: the text stays unsaved, and
/// the next save goes on top of it with no card.
#[test]
fn a_lost_answer_leaves_the_notebook_unsaved_and_the_next_save_lands() {
    let mut s = edited(scene());
    s.watch.lands_then_drops.store(1, Ordering::SeqCst);
    save_settled(&mut s);
    assert!(is_dirty(&s), "not known to be saved");
    type_x(&mut s);
    save_settled(&mut s);
    assert!(!asks_about_the_notebook(&s));
    assert!(read(&notebook_of(&s)).contains("xx"));
    assert!(!is_dirty(&s));
}

#[test]
fn an_unbound_folder_refuses_the_notebook_and_offers_the_copy() {
    let mut s = edited(unbound_scene());
    save_settled(&mut s);
    assert_eq!(s.writes(), 0);
    assert_eq!(read(&notebook_of(&s)), NOTEBOOK);
    assert!(is_dirty(&s));
    assert!(s.app.document_view.error_notice.is_some(), "a card says so");
}

/// While the project folder is being renamed the notebook is not saved.
#[test]
fn a_running_folder_rename_refuses_the_save() {
    let mut s = edited(scene());
    let project = s.project;
    let renames = &mut s.app.document_state.project_folder_renames;
    renames.insert(project);
    save_settled(&mut s);
    assert_eq!(s.writes(), 0);
    assert!(is_dirty(&s));

    s.app.document_state.project_folder_renames.clear();
    save_settled(&mut s);
    assert!(!is_dirty(&s), "saved once the rename ended");
}

pub(super) fn report_of(s: &Scene) -> PathBuf {
    s.dir.path().join("notebook/generated/design-report.snxnbk")
}

/// `s` with a report generated from the dialog, held unsaved in its tab.
pub(super) fn generated(mut s: Scene) -> Scene {
    use NotebookGenerateMsg as G;
    for msg in [G::DialogOpened, G::GenerateClicked] {
        let task = s.app.update(Message::from(msg));
        settle(&mut s.app, task);
    }
    s
}

fn held_report(s: &Scene) -> String {
    let held = s.app.document_state.generated_reports.get(&s.project);
    held.expect("a report is held").text.clone()
}

fn press(s: &mut Scene, msg: ReportTabMsg) {
    let task = s.app.update(Message::from(msg));
    settle(&mut s.app, task);
}

/// Save on the report tab makes its folders, and replaces the report that is
/// there, for the person at the window.
#[test]
fn a_report_is_saved_over_the_one_before() {
    let mut s = generated(scene());
    let (project_id, path) = (s.project, report_of(&s));
    for _ in 0..2 {
        let text = held_report(&s);
        press(&mut s, ReportTabMsg::SavePressed { project_id });
        assert_eq!(read(&path), text);
        assert!(s.app.document_state.generated_reports.is_empty());
        assert!(!s.app.document_state.is_document_dirty(&path));
        std::fs::write(&path, "an older report").expect("written");
        press(&mut s, ReportTabMsg::RegeneratePressed { project_id });
    }
    let writers = s.watch.writers.lock().expect("the writers");
    assert_eq!(*writers, [OriginClass::Person, OriginClass::Person]);
}

/// In an unbound folder the report stays held, and the copy the card offers
/// takes it along.
#[test]
fn an_unbound_folder_refuses_the_report_and_offers_the_copy() {
    let mut s = generated(unbound_scene());
    let (project_id, text) = (s.project, held_report(&s));
    press(&mut s, ReportTabMsg::SavePressed { project_id });
    assert_eq!(s.writes(), 0);
    assert!(!report_of(&s).exists());
    assert!(s.app.document_state.is_document_dirty(&report_of(&s)));
    let card = s.app.document_view.error_notice.as_ref();
    let action = card.and_then(|card| card.action.as_ref());
    assert!(
        matches!(action, Some(NoticeAction::SaveProjectAs { project }) if *project == s.project)
    );

    let data = &s.app.document_state.projects[0].data;
    let copied = (s.app.unsaved_copies(data, s.dir.path())).expect("they encode");
    let report = PathBuf::from("notebook/generated/design-report.snxnbk");
    assert!(copied.contains(&(report, text.into_bytes())));
}

/// The measurement fixture's project on watched ports, its folder bound.
fn measured(dir: &tempfile::TempDir) -> (Signex, PathBuf, Arc<Watch>) {
    let (mut app, project) = crate::app::notebook_measurements::tests::project(dir);
    let watch = Arc::new(Watch::default());
    app.configure_ports(watched_ports(&watch)).expect("ports");
    bound_project(&mut app, dir.path());
    (app, project, watch)
}

fn parsed(project: &Path, id: &str, operands: &[&str]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", project.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    (command, args)
}

fn run(app: &mut Signex, project: &Path, id: &str, operands: &[&str]) -> CommandOutcome {
    let (command, args) = parsed(project, id, operands);
    app.run_operands_settled(&command, &args).0
}

/// An agent's command is written as the agent, also when its read lands
/// after the agent's turn ended.
#[test]
fn an_agents_command_writes_as_the_agent() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, watch) = measured(&dir);
    let id = "mark_notebook_attachment_valid";
    let (command, args) = parsed(&project, id, &["id=MEAS-005"]);
    let agent = crate::app::agent::Origin::agent(None);
    let ran = app.with_origin(agent, |app| app.run_operands(&command, &args));
    let (CommandOutcome::Deferred { ticket }, task) = ran else {
        panic!("not deferred");
    };
    let done = app.settle_deferred(ticket, task).0;
    assert!(matches!(done, CommandOutcome::Answered(_)), "{done:?}");
    let writers = watch.writers.lock().expect("the writers");
    assert_eq!(*writers, [OriginClass::Agent]);
}

/// The notebook changed while the command read it: it is kept, and the
/// refusal names the copy that was written before it.
#[test]
fn an_attach_over_a_changed_notebook_names_the_copy_that_stays() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, _watch) = measured(&dir);
    let from = dir.path().join("ripple.csv");
    std::fs::write(&from, "t,v\n0,1\n").expect("the file");
    let path = format!("path={}", from.display());
    let (command, args) = parsed(&project, "attach_notebook_file", &[&path]);
    let (CommandOutcome::Deferred { ticket }, task) = app.run_operands(&command, &args) else {
        panic!("not deferred");
    };
    let read_landed = crate::persist::run_task::outputs(task);
    let notebook = dir.path().join("notebook/design.snxnbk");
    std::fs::write(&notebook, "theirs").expect("written");
    for message in read_landed {
        let task = app.update(message);
        settle(&mut app, task);
    }
    let Some(CommandOutcome::Disabled { reason }) = app.take_finished_edit(ticket) else {
        panic!("not refused");
    };
    let copy = dir.path().join("notebook/attachments/scope/ripple.csv");
    assert!(copy.is_file());
    // Compared as a path: Windows shows its separators mixed.
    let reason = reason.render_en_us();
    let named = (reason.strip_suffix(" was already written and stays"))
        .and_then(|why| why.rsplit_once("; "))
        .map(|(_, copy)| Path::new(copy));
    assert_eq!(named, Some(copy.as_path()), "{reason}");
    assert_eq!(read(&notebook), "theirs");
}

/// Attach writes the copy, then the notebook; a second attach finds the
/// notebook the first one wrote.
#[test]
fn two_attached_files_both_land_through_the_store() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, watch) = measured(&dir);
    let from = dir.path().join("ripple.csv");
    std::fs::write(&from, "t,v\n0,1\n").expect("the file");
    let path = format!("path={}", from.display());
    for _ in 0..2 {
        let done = run(&mut app, &project, "attach_notebook_file", &[&path]);
        assert!(matches!(done, CommandOutcome::Answered(_)), "{done:?}");
    }
    assert_eq!(watch.writes.load(Ordering::SeqCst), 4);
    let notebook = dir.path().join("notebook");
    assert!(notebook.join("attachments/scope/ripple-2.csv").is_file());
    let text = read(&notebook.join("design.snxnbk"));
    assert!(text.contains("ripple.csv") && text.contains("ripple-2.csv"));
}

/// A lost answer is not reported as done.
#[test]
fn a_command_whose_write_was_lost_is_refused() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, watch) = measured(&dir);
    watch.drops.store(1, Ordering::SeqCst);
    let done = run(
        &mut app,
        &project,
        "mark_notebook_attachment_valid",
        &["id=MEAS-005"],
    );
    assert!(matches!(done, CommandOutcome::Disabled { .. }), "{done:?}");
    let marked = run(
        &mut app,
        &project,
        "mark_notebook_attachment_valid",
        &["id=MEAS-005"],
    );
    assert!(matches!(marked, CommandOutcome::Answered(_)), "{marked:?}");
    assert!(read(&dir.path().join("notebook/chapters/bench.snxnbk")).contains("4.7 µH"));
}

/// The report is written once the run landed; one that is there stays
/// without `update`.
#[test]
fn a_generated_report_is_written_through_the_store_and_kept_without_update() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, project, watch) = measured(&dir);
    let id = "generate_design_notebook";
    let report = dir.path().join("notebook/generated/design-report.snxnbk");
    let CommandOutcome::Answered(value) = run(&mut app, &project, id, &["save=true"]) else {
        panic!("not answered");
    };
    assert_eq!(value["written"], true);
    assert_eq!(watch.writes.load(Ordering::SeqCst), 1);

    std::fs::write(&report, "kept").expect("written");
    let CommandOutcome::Disabled { reason } = run(&mut app, &project, id, &["save=true"]) else {
        panic!("not refused");
    };
    assert!(reason.render_en_us().contains("already exists"));
    assert_eq!(read(&report), "kept");

    let replaced = run(&mut app, &project, id, &["save=true", "update=true"]);
    assert!(matches!(replaced, CommandOutcome::Answered(_)));
    assert!(read(&report).contains("snxnbk/1"));
}
