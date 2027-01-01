//! Journal lines across a rename of their project's folder (IO grant
//! series S4): a commit's mark taken for the new folder waits for the
//! project's lines; a line made while the rebind runs waits for it and
//! lands once, in order, in the new folder; a refused or lost rebind, a
//! close and a quit during it neither hang nor drop a line in silence; a
//! rebind never issued leaves nothing waiting.

use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::Task;

use super::super::Journal;
use super::super::tests_support::{bind, loaded, queue_line_for};
use super::edit;
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, ProjectId, ProjectMsg, ProjectRenameJob, Signex};
use crate::configure::PortSet;
use crate::configure::native::native_ports;
use crate::test_scope::OwnLines;

fn new_app() -> Signex {
    let _ = crate::diagnostics::init_logging();
    Signex::new().0
}

pub(super) fn edit_line(command: &str) -> String {
    edit(command, 1).to_line()
}

pub(super) fn edits_in(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(".signex").join(Journal::Edits.file_name()))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// A project `Foo` open and bound in `<base>/Foo` (its file on disk), one
/// line written there, and the Messages lines this thread logs from its
/// start. The journal's lines are logged in `update`, on this thread.
pub(super) struct Scene {
    _base: tempfile::TempDir,
    pub(super) app: Signex,
    pub(super) project: ProjectId,
    pub(super) old: PathBuf,
    pub(super) new: PathBuf,
    pub(super) lines: OwnLines,
}

pub(super) fn scene() -> Scene {
    scene_with(native_ports())
}

/// [`scene`] over the ports `ports`.
pub(super) fn scene_with(ports: PortSet) -> Scene {
    let scene = unbound_scene_with(ports);
    let Scene { mut app, .. } = scene;
    bind(&mut app, scene.project, &scene.old);
    let first = queue_line_for(&mut app, scene.project, Journal::Edits, edit_line("before"));
    settle(&mut app, first);
    assert_eq!(edits_in(&scene.old).len(), 1);
    Scene { app, ..scene }
}

/// [`scene`] before its bind and its first line.
pub(super) fn unbound_scene() -> Scene {
    unbound_scene_with(native_ports())
}

fn unbound_scene_with(ports: PortSet) -> Scene {
    let lines = OwnLines::begin();
    let base = tempfile::tempdir().unwrap();
    let (old, new) = (base.path().join("Foo"), base.path().join("Bar"));
    std::fs::create_dir(&old).unwrap();
    std::fs::write(old.join("Foo.snxprj"), b"{}").unwrap();
    let mut app = new_app();
    app.configure_ports(ports).expect("every required port");
    let project = loaded(&mut app, &old.join("Foo.snxprj"));
    Scene {
        _base: base,
        app,
        project,
        old,
        new,
        lines,
    }
}

impl Scene {
    /// The person submits Rename Project to `Bar`: the task that waits
    /// for the project's journal writes in flight, then moves the folder.
    pub(super) fn submit(&mut self) -> Task<Message> {
        self.app.ui_state.rename_dialog = Some(Box::new(crate::app::RenameDialogState {
            project_id: None,
            target_path: self.old.join("Foo.snxprj"),
            tree_path: vec![0],
            buffer: "Bar".to_string(),
            error: None,
            is_project_rename: true,
            placing_symbols: Vec::new(),
            name_clash: None,
            placing_known: true,
        }));
        let task = (self.app).update(Message::Rename(crate::app::RenameMsg::Submit));
        assert!(
            (self.app.document_state.project_folder_renames).contains(&self.project),
            "the folder rename began"
        );
        task
    }

    /// How often Messages said a line for the old folder's edit journal.
    pub(super) fn said_for_old(&self) -> usize {
        let needle = self.old.join(".signex").join("agent-edits.jsonl");
        self.lines.count(&needle.display().to_string())
    }

    /// The rename handler's answer that the folder moved: it re-keys the
    /// project and returns the task that rebinds its root (not run).
    fn renamed(&mut self) -> Task<Message> {
        let job = ProjectRenameJob {
            project_id: self.project,
            old_dir: self.old.clone(),
            new_dir: self.new.clone(),
            old_stem: "Foo".to_string(),
            new_stem: "Bar".to_string(),
            recent_key: PathBuf::new(),
        };
        self.app
            .update(Message::Project(ProjectMsg::ProjectFolderRenamed {
                job,
                result: Ok(()),
            }))
    }

    pub(super) fn line(&mut self, command: &str) -> Task<Message> {
        queue_line_for(
            &mut self.app,
            self.project,
            Journal::Edits,
            edit_line(command),
        )
    }

    /// Queue a line for `project` with no task started for it: it waits on
    /// the queue as one behind a running write does.
    pub(super) fn held(&mut self, project: ProjectId, command: &str) {
        let file = (self.app.document_state.projects.iter())
            .find(|open| open.id == project)
            .map(|open| open.path.clone())
            .expect("the project is open");
        let subject = self.app.agent_subject();
        self.app
            .hold_journal_line(&file, Journal::Edits, edit_line(command), subject);
    }

    /// How often Messages said a line for the new folder's edit journal.
    pub(super) fn said_for_new(&self) -> usize {
        let needle = self.new.join(".signex").join("agent-edits.jsonl");
        self.lines.count(&needle.display().to_string())
    }
}

#[test]
fn a_commit_mark_for_the_renamed_folder_waits_for_the_projects_lines() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let rename = scene.renamed();
    settle(&mut scene.app, rename);

    let unwritten = scene.line("after");
    let mark = scene.app.agent.journal.mark(&scene.new);

    assert!(
        !mark.wait(Duration::from_millis(50)),
        "the mark for the new folder waits for the line not written yet"
    );
    settle(&mut scene.app, unwritten);
    assert!(mark.wait(Duration::from_secs(5)));
    assert_eq!(edits_in(&scene.new).len(), 2);
}

#[test]
fn lines_made_while_the_rebind_runs_land_once_in_order_in_the_new_folder() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let rename = scene.renamed();

    let second = scene.line("second");
    let third = scene.line("third");
    settle(&mut scene.app, second);
    settle(&mut scene.app, third);
    assert!(scene.app.agent.journal_waiting.contains_key(&scene.project));
    settle(&mut scene.app, rename);

    let lines = edits_in(&scene.new);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("before"));
    assert!(lines[1].contains("second"));
    assert!(lines[2].contains("third"));
    assert!(!scene.old.exists());
    assert!(scene.app.agent.journal_binds_running.is_empty());
}

#[test]
fn a_refused_rebind_writes_none_of_the_lines_made_during_it_and_says_each() {
    let mut scene = scene();
    // The folder is not moved on disk: the store refuses the rebind, and the
    // old folder's root, still recorded while it runs, stamps nothing.
    std::fs::create_dir(&scene.new).unwrap();
    let before = scene.said_for_new();
    let rename = scene.renamed();
    let during = scene.line("during");
    settle(&mut scene.app, during);

    settle(&mut scene.app, rename);

    assert_eq!(scene.said_for_new() - before, 1);
    // The project is still open: the line is out of reach, not closed.
    let new = scene.new.join(".signex").join("agent-edits.jsonl");
    let said =
        |why: &str| (scene.lines).count(&format!("{} was not written: {why}", new.display()));
    assert_eq!(said("the journal cannot be"), 1);
    assert_eq!(said("the project closed"), 0);
    assert_eq!(edits_in(&scene.old).len(), 1, "the old folder got nothing");
    assert!(!scene.new.join(".signex").exists(), "nothing was made");
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal.is_settled());
}

#[test]
fn a_rebind_whose_answer_is_lost_says_its_waiting_lines_and_holds_nothing() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let before = scene.said_for_new();
    let _rename_never_runs = scene.renamed();
    let during = scene.line("during");
    settle(&mut scene.app, during);

    let answer = scene.app.update(Message::Project(ProjectMsg::RootBound {
        project_id: scene.project,
        result: Err("the answer was lost".to_string()),
    }));
    settle(&mut scene.app, answer);

    assert_eq!(scene.said_for_new() - before, 1);
    assert_eq!(edits_in(&scene.new).len(), 1, "only the line from before");
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal_binds_running.is_empty());
    assert!(scene.app.agent.journal.is_settled());
}

#[test]
fn a_close_during_the_rebind_says_its_waiting_lines_and_holds_nothing() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let before = scene.said_for_new();
    let rename = scene.renamed();
    let during = scene.line("during");
    settle(&mut scene.app, during);

    let close = scene
        .app
        .release_project_root(scene.project)
        .expect("a bound root");
    settle(&mut scene.app, close);
    settle(&mut scene.app, rename);

    assert_eq!(scene.said_for_new() - before, 1);
    assert!(scene.app.agent.journal_waiting.is_empty());
    assert!(scene.app.agent.journal_binds_running.is_empty());
    assert!(scene.app.agent.journal.is_settled());
}

#[test]
fn a_quit_during_the_rebind_writes_the_waiting_line_once_the_rebind_answers() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let rename = scene.renamed();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    let admission = scene.app.agent.admission_journal.take_for_quit();
    let flush = scene.app.agent.journal.take_for_quit().and(admission);
    let folder = scene.new.clone();

    let quit = std::thread::spawn(move || {
        let failures = flush.run();
        (failures, edits_in(&folder))
    });
    settle(&mut scene.app, rename);
    let (failures, at_quit) = quit.join().expect("the flush ran");

    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(at_quit.len(), 2, "{at_quit:?}");
    assert!(at_quit[1].contains("during"));
}

#[test]
fn a_rebind_never_issued_leaves_nothing_waiting_for_it() {
    let mut scene = scene();
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let person = scene.app.configured_person.clone();
    scene.app.configured_person = signex_io::ActorId::opaque("not-a-member").expect("an id");

    let rename = scene.renamed();
    scene.app.configured_person = person;
    let old = scene.old.join(".signex").join("agent-edits.jsonl");
    let said = |scene: &Scene| scene.said_for_new() + scene.lines.count(&old.display().to_string());
    let before = said(&scene);

    assert!(scene.app.agent.journal_binds_running.is_empty());
    let line = scene.line("after");
    assert!(scene.app.agent.journal_waiting.is_empty(), "nothing waits");
    settle(&mut scene.app, line);
    settle(&mut scene.app, rename);

    // Stamped under the old folder's root, which the store refuses now.
    assert_eq!(said(&scene) - before, 1, "said once");
    assert!(
        !(edits_in(&scene.new).iter()).any(|line| line.contains("\"command\":\"after\"")),
        "not written"
    );
}

/// Hakan, 2026-12-22: lines queued before, during and after a rename are
/// written once each, to the project, in event order, and the commit
/// summary waits for all of them.
#[test]
fn lines_before_during_and_after_a_rename_land_once_in_order_and_a_commit_waits_for_them() {
    let mut scene = scene();
    let project = scene.project;
    scene.held(project, "queued-before");
    std::fs::rename(&scene.old, &scene.new).unwrap();
    let rename = scene.renamed();
    let during = scene.line("during");
    settle(&mut scene.app, during);
    let mark_before_rebind = scene.app.agent.journal.mark(&scene.new);
    assert!(!mark_before_rebind.wait(Duration::from_millis(50)));

    settle(&mut scene.app, rename);
    let after = scene.line("after");
    let mark_after = scene.app.agent.journal.mark(&scene.new);
    assert!(!mark_after.wait(Duration::from_millis(50)));
    settle(&mut scene.app, after);

    assert!(mark_before_rebind.wait(Duration::from_secs(5)));
    assert!(mark_after.wait(Duration::from_secs(5)));
    let lines = edits_in(&scene.new);
    assert_eq!(lines.len(), 4, "{lines:?}");
    for (line, command) in lines
        .iter()
        .zip(["before", "queued-before", "during", "after"])
    {
        assert!(line.contains(&format!("\"{command}\"")), "{lines:?}");
    }
}

/// Two projects in one folder, one of them renamed: the other's lines stay
/// its own, never stamped again under the renamed one's bind.
#[test]
fn a_rename_takes_only_the_renamed_projects_lines() {
    let mut scene = scene();
    let other = loaded(&mut scene.app, &scene.old.join("Other.snxprj"));
    bind(&mut scene.app, other, &scene.old);
    scene.held(other, "other-before");
    scene.held(scene.project, "mine-before");
    std::fs::rename(&scene.old, &scene.new).unwrap();

    let rename = scene.renamed();

    let waiting = &scene.app.agent.journal_waiting;
    assert!(
        !waiting.contains_key(&other),
        "the other's lines are not taken"
    );
    assert!(waiting.contains_key(&scene.project));
    settle(&mut scene.app, rename);
    let started = scene.app.agent.journal.start_idle();
    settle(&mut scene.app, started);
    let lines = edits_in(&scene.new);
    let mine = lines
        .iter()
        .filter(|line| line.contains("\"mine-before\""))
        .count();
    assert_eq!(mine, 1, "{lines:?}");
}
