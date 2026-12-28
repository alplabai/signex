//! The git writes a person starts, driven through the app on real
//! repositories no bind holds: the branch switch, the commit author, a new
//! branch and a new tag. The project lies in a folder of a larger
//! repository, where the History panel's three work on the whole of it.

use std::path::{Path, PathBuf};

use git2::{BranchType, IndexAddOption, Repository, Signature};
use signex_types::format::SnxSchematic;
use signex_types::schematic::SchematicSheet;
use signex_vcs::change::SwitchRefusal;

use super::{ProjectGitMsg, SwitchBlock};
use crate::app::core::origin::Origin;
use crate::app::core::version_queue::{DeferredCommit, OnMerge, QueuedCommit, RepoFile};
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::path_ops::settle_task;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::panels::history::{HistoryCommitMsg, HistoryPanelMsg, HistorySwitcherMsg};

const SHEET: &str = "a.snxsch";

fn commit_all(repository: &Repository, message: &str) -> git2::Oid {
    let mut index = repository.index().expect("an index");
    index
        .add_all(["*"], IndexAddOption::DEFAULT, None)
        .expect("staged");
    index.write().expect("the index");
    let tree = index.write_tree().expect("a tree");
    let tree = repository.find_tree(tree).expect("the tree");
    let who = Signature::now("Test", "test@example.invalid").expect("a signature");
    let parent = repository.head().ok().and_then(|h| h.peel_to_commit().ok());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repository
        .commit(Some("HEAD"), &who, &who, message, &tree, &parents)
        .expect("a commit")
}

fn a_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        ..SchematicSheet::default()
    }
}

fn text_of(sheet: SchematicSheet) -> String {
    SnxSchematic::new(sheet).write_string().expect("a sheet")
}

/// A repository on `main` with a branch `side`, whose sheet, in the project
/// folder `project`, differs and which adds the file `side-only.txt` there.
struct TwoBranches {
    _dir: tempfile::TempDir,
    top: PathBuf,
    project: PathBuf,
    on_main: SchematicSheet,
    on_side: String,
}

impl TwoBranches {
    /// `below` names the project's folder in the repository, "" for its top.
    fn new(below: &str) -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let top = dir.path().join("work");
        let project = if below.is_empty() {
            top.clone()
        } else {
            top.join(below)
        };
        std::fs::create_dir_all(&project).expect("the project folder");
        let repository = Repository::init(&top).expect("a repository");
        repository.set_head("refs/heads/main").expect("main");
        let mut config = repository.config().expect("its config");
        config.set_bool("core.autocrlf", false).expect("plain text");
        let (on_main, on_side) = (a_sheet(), text_of(a_sheet()));
        std::fs::write(project.join(SHEET), text_of(on_main.clone())).expect("the sheet");
        let base = commit_all(&repository, "Add the sheet");
        let base = repository.find_commit(base).expect("the commit");
        repository.branch("side", &base, false).expect("side");
        repository.set_head("refs/heads/side").expect("on side");
        std::fs::write(project.join(SHEET), &on_side).expect("the sheet again");
        std::fs::write(project.join("side-only.txt"), "side").expect("another file");
        commit_all(&repository, "Side work");
        repository.set_head("refs/heads/main").expect("on main");
        let mut force = git2::build::CheckoutBuilder::new();
        force.force().remove_untracked(true);
        repository
            .checkout_head(Some(&mut force))
            .expect("main's files");
        Self {
            _dir: dir,
            top,
            project,
            on_main,
            on_side,
        }
    }

    fn repository(&self) -> Repository {
        Repository::open(&self.top).expect("the repository")
    }

    fn head(&self) -> String {
        let repository = self.repository();
        let head = repository.head().expect("a head");
        head.shorthand().expect("its name").to_owned()
    }

    fn sheet(&self) -> PathBuf {
        self.project.join(SHEET)
    }

    fn sheet_text(&self) -> String {
        std::fs::read_to_string(self.sheet()).expect("the sheet")
    }

    /// The app with the project open and its sheet in a tab.
    fn open(&self) -> (Signex, ProjectId) {
        let mut app = app_workspace(&self.project.to_string_lossy(), &[SHEET]);
        open_with(&mut app.document_state, &self.sheet(), self.on_main.clone());
        app.document_state.tabs.push(TabInfo {
            title: "a".into(),
            path: self.sheet(),
            project_id: None,
            kind: TabKind::Schematic,
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        let id = app.document_state.projects[0].id;
        (app, id)
    }

    /// Nothing moved: the files, HEAD and the open sheet are main's.
    fn assert_as_it_was(&self, app: &Signex) {
        assert_eq!(self.head(), "main");
        assert_eq!(self.sheet_text(), text_of(self.on_main.clone()));
        assert!(!self.project.join("side-only.txt").exists());
        let statuses = self.repository();
        let statuses = statuses.statuses(None).expect("the status");
        assert!(statuses.is_empty(), "git sees no change");
        assert_eq!(open_sheet(app, &self.sheet()), Some(self.on_main.uuid));
        assert!(!app.document_state.is_document_dirty(&self.sheet()));
        assert!(
            app.document_state.branch_switch.is_none(),
            "saves run again"
        );
        assert!(app.interaction_state.branch_checkout.is_none());
    }
}

fn open_sheet(app: &Signex, path: &Path) -> Option<uuid::Uuid> {
    let engine = app.document_state.engines.get(path)?;
    Some(engine.document().uuid)
}

fn send(app: &mut Signex, message: impl Into<Message>) {
    let task = app.update(message.into());
    settle_task(app, task);
}

fn pick_side(app: &mut Signex, project_id: ProjectId) {
    send(
        app,
        ProjectGitMsg::BranchPicked {
            project_id,
            name: "side".into(),
        },
    );
}

fn block(app: &Signex, id: ProjectId) -> Option<SwitchBlock> {
    app.ui_state.project_git.repo(id)?.block.clone()
}

fn press(app: &mut Signex, message: HistoryPanelMsg) {
    let task = app.handle_history_panel(message);
    settle_task(app, task);
}

fn show_history(app: &mut Signex) {
    let task = app.refresh_history_panel_cheap();
    settle_task(app, task);
}

/// Select the commit `sha`, open its name field with `opens` and enter
/// `name`.
fn name_on_commit(app: &mut Signex, sha: &str, opens: HistoryCommitMsg, name: &str) {
    for message in [
        HistoryCommitMsg::Selected(sha.to_owned()),
        opens,
        HistoryCommitMsg::PromptEdited(name.to_owned()),
        HistoryCommitMsg::PromptSubmitted,
    ] {
        press(app, HistoryPanelMsg::Commit(message));
    }
}

#[test]
fn a_switch_brings_the_branches_files_and_the_open_sheet() {
    let disk = TwoBranches::new("");
    let (mut app, id) = disk.open();

    pick_side(&mut app, id);

    assert_eq!(disk.head(), "side");
    assert_eq!(disk.sheet_text(), disk.on_side);
    assert!(disk.project.join("side-only.txt").exists());
    let open = open_sheet(&app, &disk.sheet()).expect("the sheet is open");
    assert!(disk.on_side.contains(&open.to_string()), "read again");
    assert_eq!(block(&app, id), None);
    assert!(app.document_state.branch_switch.is_none());
}

/// Commit `bytes` as the top file `name` of `side`, which stays not checked
/// out.
fn commit_on_side(disk: &TwoBranches, name: &str, bytes: &[u8]) {
    let repository = disk.repository();
    let side = repository
        .find_branch("side", BranchType::Local)
        .expect("side");
    let parent = side.get().peel_to_commit().expect("its commit");
    let blob = repository.blob(bytes).expect("the bytes");
    let held = parent.tree().expect("its tree");
    let mut files = repository.treebuilder(Some(&held)).expect("its files");
    files.insert(name, blob, 0o100_644).expect("one more");
    let tree = files.write().expect("a tree");
    let tree = repository.find_tree(tree).expect("the tree");
    let who = Signature::now("Test", "test@example.invalid").expect("a signature");
    repository
        .commit(
            Some("refs/heads/side"),
            &who,
            &who,
            "One more file",
            &tree,
            &[&parent],
        )
        .expect("a commit");
}

/// With unsaved edits the branch is read before anything is offered.
#[test]
fn a_pick_over_unsaved_edits_offers_a_save_when_the_project_file_differs() {
    for differs in [true, false] {
        let disk = TwoBranches::new("");
        if differs {
            commit_on_side(&disk, "ProjectA.snxprj", b"{}");
        }
        let (mut app, id) = disk.open();
        app.document_state.mark_document_dirty(&disk.sheet());

        pick_side(&mut app, id);

        let blocked = block(&app, id);
        assert!(
            matches!(blocked, Some(SwitchBlock::UnsavedEdits(_))),
            "{blocked:?}"
        );
        let offers = app.ui_state.project_git.offers_save_and_switch(id);
        assert_eq!(offers, differs);
        assert_eq!(disk.head(), "main", "nothing is switched yet");
    }
}

/// Another git process holds HEAD: the switch fails after the working files
/// were written.
#[test]
fn a_switch_that_fails_halfway_leaves_files_and_open_documents_as_they_were() {
    let disk = TwoBranches::new("");
    let (mut app, id) = disk.open();
    let held = disk.top.join(".git").join("HEAD.lock");
    std::fs::write(&held, "").expect("the lock");

    pick_side(&mut app, id);

    std::fs::remove_file(&held).expect("the lock is still the other's");
    let refused = block(&app, id);
    assert!(
        matches!(
            refused,
            Some(SwitchBlock::Refused(SwitchRefusal::Failed(_)))
        ),
        "{refused:?}"
    );
    disk.assert_as_it_was(&app);

    pick_side(&mut app, id);
    assert_eq!(disk.head(), "side", "the next one lands");
}

/// An extension holds the open sheet, which differs on the other branch.
#[test]
fn a_switch_that_would_change_a_held_sheet_is_refused() {
    use crate::app::document_lease::tests::{hold, holder_host};
    let disk = TwoBranches::new("");
    let (app, id) = disk.open();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &disk.sheet());

    pick_side(&mut app, id);

    assert_eq!(
        block(&app, id),
        Some(SwitchBlock::Refused(SwitchRefusal::HeldFileDiffers(
            SHEET.into()
        )))
    );
    disk.assert_as_it_was(&app);
}

#[test]
fn a_switch_an_agent_caused_does_not_start() {
    let disk = TwoBranches::new("");
    let (mut app, id) = disk.open();

    let task = app.with_origin(Origin::agent(Some(7)), |app| {
        app.dispatch_project_git_message(ProjectGitMsg::BranchPicked {
            project_id: id,
            name: "side".into(),
        })
    });

    assert_eq!(task.units(), 0, "nothing starts");
    let refused = block(&app, id);
    assert!(
        matches!(
            refused,
            Some(SwitchBlock::Refused(SwitchRefusal::Failed(_)))
        ),
        "{refused:?}"
    );
    disk.assert_as_it_was(&app);
}

#[test]
fn a_switch_to_a_branch_that_is_gone_says_so() {
    let disk = TwoBranches::new("");
    let (mut app, id) = disk.open();
    let repository = disk.repository();
    let mut side = repository
        .find_branch("side", BranchType::Local)
        .expect("side");
    side.delete().expect("deleted");

    pick_side(&mut app, id);

    assert_eq!(
        block(&app, id),
        Some(SwitchBlock::Refused(SwitchRefusal::UnknownBranch))
    );
    disk.assert_as_it_was(&app);
}

/// A commit that waits, runs or was put off until the project's folder has
/// moved would record the other branch's file.
#[test]
fn a_switch_is_refused_while_a_commit_is_queued_running_or_deferred() {
    let disk = TwoBranches::new("");
    let file = || RepoFile {
        root: disk.project.clone(),
        path: SHEET.into(),
    };
    let queued = |app: &mut Signex, project: ProjectId| {
        let commit = QueuedCommit {
            project,
            file: file(),
            removed: None,
            message: "Save".into(),
            content: None,
            with_summary: false,
            asked_by: None,
            admitted_at_close: None,
        };
        let _ = app
            .document_state
            .version_queue
            .enqueue(commit, 0, OnMerge::Relabel);
    };
    let running = |app: &mut Signex, project: ProjectId| {
        let queue = &mut app.document_state.version_queue;
        queue.note_running(project, &disk.project, SHEET);
    };
    let deferred = |app: &mut Signex, project: ProjectId| {
        app.document_state.version_queue.defer(DeferredCommit {
            project,
            file: disk.sheet(),
            removed: None,
            message: "Save".into(),
            on_merge: OnMerge::Relabel,
            may_summarise: false,
            asked_by: None,
        });
    };
    for what in ["queued", "running", "deferred"] {
        let (mut app, id) = disk.open();
        match what {
            "queued" => queued(&mut app, id),
            "running" => running(&mut app, id),
            _ => deferred(&mut app, id),
        }

        let task = app.dispatch_project_git_message(ProjectGitMsg::BranchPicked {
            project_id: id,
            name: "side".into(),
        });

        assert_eq!(task.units(), 0, "{what}: nothing starts");
        assert_eq!(block(&app, id), Some(SwitchBlock::WorkRunning), "{what}");
        disk.assert_as_it_was(&app);
    }
}

#[test]
fn the_typed_author_is_written_to_the_repository_and_an_empty_one_removed() {
    let disk = TwoBranches::new("");
    let (mut app, id) = disk.open();
    let submit = |app: &mut Signex, text: &str| {
        let text = text.into();
        send(
            app,
            ProjectGitMsg::AuthorEdited {
                project_id: id,
                text,
            },
        );
        send(app, ProjectGitMsg::AuthorSubmitted { project_id: id });
    };
    let written = |key: &str| {
        let config = disk.repository().config().expect("its config");
        let local = config.open_level(git2::ConfigLevel::Local).expect("local");
        local.get_string(key).ok()
    };

    submit(&mut app, "Jo Berg <jo@example.com>");
    assert_eq!(written("user.name").as_deref(), Some("Jo Berg"));
    assert_eq!(written("user.email").as_deref(), Some("jo@example.com"));

    submit(&mut app, " ");
    assert_eq!((written("user.name"), written("user.email")), (None, None));
}

/// The three writes of the History panel work on the repository the shown
/// document is kept in, which here starts above the project's folder.
#[test]
fn the_history_panel_writes_to_a_repository_above_the_project() {
    let disk = TwoBranches::new("board");
    let (mut app, _) = disk.open();
    show_history(&mut app);
    let first = app.document_view.history.entries[0].sha.clone();

    press(
        &mut app,
        HistoryPanelMsg::Switcher(HistorySwitcherMsg::QueryEdited("fix".into())),
    );
    press(
        &mut app,
        HistoryPanelMsg::Switcher(HistorySwitcherMsg::CreatePressed),
    );

    name_on_commit(&mut app, &first, HistoryCommitMsg::TagPressed, "v1.0");

    let repository = disk.repository();
    let fix = repository
        .find_branch("fix", BranchType::Local)
        .expect("the new branch");
    let main = repository.head().expect("a head").target();
    assert_eq!(fix.get().target(), main);
    let tag = repository
        .revparse_single("refs/tags/v1.0")
        .expect("the tag");
    assert_eq!(tag.id().to_string(), first);
    disk.assert_as_it_was(&app);

    press(
        &mut app,
        HistoryPanelMsg::Switcher(HistorySwitcherMsg::Picked {
            name: "side".into(),
            is_remote: false,
        }),
    );
    assert_eq!(disk.head(), "side");
    assert_eq!(disk.sheet_text(), disk.on_side);
}

#[test]
fn a_branch_name_that_is_taken_is_said_and_changes_nothing() {
    let disk = TwoBranches::new("board");
    let (mut app, _) = disk.open();
    show_history(&mut app);
    let first = app.document_view.history.entries[0].sha.clone();
    let tip = |disk: &TwoBranches| {
        let repository = disk.repository();
        let side = repository.find_branch("side", BranchType::Local);
        side.expect("side").get().target()
    };
    let before = tip(&disk);

    name_on_commit(&mut app, &first, HistoryCommitMsg::NewBranchPressed, "side");

    assert!(app.document_view.error_notice.is_some());
    assert_eq!(tip(&disk), before);
}
