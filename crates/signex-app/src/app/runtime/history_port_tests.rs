//! The History panel over the `VersionHistory` port, against real folders no
//! project bound: a repository above the document is found, a missing folder
//! is told as that and once, the history is back with the folder, and only
//! the person in the window causes a read.

use std::path::{Path, PathBuf};

use git2::{IndexAddOption, Repository, Signature};

use super::history_source::{HistorySource, source_of};
use crate::app::core::origin::Origin;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::settle_task;
use crate::app::{Message, ProjectGitMsg, Signex, TabInfo, TabKind, UiMsg};
use crate::panels::history::{
    HistoryCommitMsg, HistoryPanelMsg, HistoryRenderMode, folder_missing_words,
};
use crate::test_scope::OwnLines;

/// A repository with one commit whose sub-folder `board` holds the sheet.
struct Disk {
    dir: tempfile::TempDir,
}

impl Disk {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let disk = Self { dir };
        std::fs::create_dir_all(disk.board()).expect("the project folder");
        std::fs::write(disk.sheet(), "one\n").expect("the sheet");
        let repository = Repository::init(disk.top()).expect("a repository");
        let mut index = repository.index().expect("an index");
        index
            .add_all(["*"], IndexAddOption::DEFAULT, None)
            .expect("staged");
        index.write().expect("the index");
        let tree = index.write_tree().expect("a tree");
        let tree = repository.find_tree(tree).expect("the tree");
        let who = Signature::now("Test", "test@example.invalid").expect("a signature");
        repository
            .commit(Some("HEAD"), &who, &who, "Add the sheet", &tree, &[])
            .expect("a commit");
        disk
    }

    fn top(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    fn board(&self) -> PathBuf {
        self.top().join("board")
    }

    fn sheet(&self) -> PathBuf {
        self.board().join("a.snxsch")
    }

    fn unplug(&self) {
        std::fs::rename(self.top(), self.dir.path().join("away")).expect("it goes");
    }

    fn plug_in(&self) {
        std::fs::rename(self.dir.path().join("away"), self.top()).expect("it is back");
    }
}

fn show(app: &mut Signex, path: &Path, kind: TabKind) {
    app.document_state.tabs.push(TabInfo {
        title: "a".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
}

fn app_showing(path: &Path) -> Signex {
    let (mut app, _boot) = Signex::new();
    show(&mut app, path, TabKind::Schematic);
    app
}

fn refresh(app: &mut Signex) {
    let task = app.refresh_history_panel();
    settle_task(app, task);
}

fn reload(app: &mut Signex) {
    let task = app.reload_all_histories();
    settle_task(app, task);
}

fn mode(app: &Signex) -> &HistoryRenderMode {
    &app.document_view.panel_ctx.history.mode
}

fn agent() -> Origin {
    Origin::agent(Some(7))
}

/// How often the `caught` lines said that `folder`, or one inside it, is
/// missing. Fluent closes the name with U+2069; other lines name the folder
/// too.
fn said_about(caught: &OwnLines, folder: &Path) -> usize {
    let words = folder_missing_words(signex_i18n::I18n::en_us_ref(), folder).into_string();
    let up_to_the_name = words.split('\u{2069}').next().expect("the folder's name");
    assert!(up_to_the_name.ends_with(&folder.display().to_string()));
    caught.count(up_to_the_name)
}

#[test]
fn an_unbound_document_shows_its_history_from_a_repository_above_it() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());

    refresh(&mut app);

    let shown = &app.document_view.panel_ctx.history;
    assert_eq!(shown.mode, HistoryRenderMode::Ready);
    assert_eq!(shown.entries.len(), 1);
    let repo = shown.repo.as_ref().expect("the graph");
    assert_eq!(
        (repo.root.as_path(), repo.tracked.as_str()),
        (disk.top().as_path(), "board/a.snxsch")
    );

    let sha = shown.entries[0].sha.clone();
    let pick = HistoryPanelMsg::Commit(HistoryCommitMsg::Selected(sha));
    let task = app.handle_history_panel(pick);
    settle_task(&mut app, task);
    let differences = HistoryPanelMsg::Commit(HistoryCommitMsg::ShowDifferencesPressed);
    let task = app.handle_history_panel(differences);
    settle_task(&mut app, task);
    let ui = &app.document_view.panel_ctx.history.ui;
    assert_eq!(ui.files.len(), 1);
    let difference = ui.diff.as_ref().and_then(|diff| diff.result.clone());
    assert!(matches!(difference, Some(Ok(_))), "{difference:?}");
}

#[test]
fn a_document_never_saved_lies_in_no_repository() {
    let mut app = app_showing(Path::new("untitled.snxsch"));
    refresh(&mut app);
    assert_eq!(mode(&app), &HistoryRenderMode::NoRepo);
}

/// The drive goes while the project is open and comes back: the panel says
/// so, Messages says it once, and the next normal read shows the history.
#[test]
fn a_missing_folder_is_told_once_and_its_history_is_back_with_it() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());
    refresh(&mut app);
    // The reads answer in `update`, run by `settle_task` on this thread.
    let caught = OwnLines::begin();

    disk.unplug();
    reload(&mut app);
    reload(&mut app);

    let shown = &app.document_view.panel_ctx.history;
    assert_eq!(shown.mode, HistoryRenderMode::FolderMissing(disk.board()));
    assert!(shown.entries.is_empty() && shown.repo.is_none());
    assert_eq!(said_about(&caught, &disk.board()), 1);

    disk.plug_in();
    reload(&mut app);
    let shown = &app.document_view.panel_ctx.history;
    assert_eq!(shown.mode, HistoryRenderMode::Ready);
    assert_eq!(shown.entries.len(), 1);

    disk.unplug();
    reload(&mut app);
    assert_eq!(said_about(&caught, &disk.board()), 2, "it went again");
}

/// A symbol on the same missing drive is read on the library's route, which
/// cannot tell a missing folder: it does not make the sheet's one news again.
#[test]
fn a_library_tab_between_two_looks_does_not_repeat_the_line() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());
    let symbol = disk.board().join("part.snxsym");
    show(&mut app, &symbol, TabKind::SymbolEditor(symbol.clone()));
    // The reads answer in `update`, run by `settle_task` on this thread.
    let caught = OwnLines::begin();
    disk.unplug();

    for (tab, expected) in [
        (0, HistoryRenderMode::FolderMissing(disk.board())),
        (1, HistoryRenderMode::NoRepo),
        (0, HistoryRenderMode::FolderMissing(disk.board())),
    ] {
        app.document_state.active_tab = tab;
        refresh(&mut app);
        assert_eq!(mode(&app), &expected);
    }

    assert_eq!(said_about(&caught, &disk.board()), 1);
}

#[test]
fn picking_a_commit_while_the_folder_is_gone_says_so_too() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());
    refresh(&mut app);
    let sha = app.document_view.history.entries[0].sha.clone();

    disk.unplug();
    let pick = HistoryPanelMsg::Commit(HistoryCommitMsg::Selected(sha));
    let task = app.handle_history_panel(pick);
    settle_task(&mut app, task);

    assert_eq!(
        mode(&app),
        &HistoryRenderMode::FolderMissing(disk.board()),
        "not a commit without files"
    );
    assert_eq!(app.document_view.panel_ctx.history.ui.selected, None);
}

/// The Project tab and the panel share one line, and the tab reads the
/// repository again once the folder is back.
#[test]
fn the_project_tab_adds_no_second_line_about_the_same_folder() {
    let disk = Disk::new();
    let mut app = app_workspace(&disk.top().to_string_lossy(), &["board/a.snxsch"]);
    show(&mut app, &disk.sheet(), TabKind::Schematic);
    let project_id = app.document_state.projects[0].id;
    let read = |app: &mut Signex| {
        let task = app.update(Message::from(ProjectGitMsg::RepoReadRequested {
            project_id,
        }));
        settle_task(app, task);
    };
    // The reads answer in `update`, run by `settle_task` on this thread.
    let caught = OwnLines::begin();

    disk.unplug();
    read(&mut app);
    read(&mut app);
    reload(&mut app);
    assert_eq!(said_about(&caught, &disk.top()), 1);

    disk.plug_in();
    read(&mut app);
    let facts = |app: &Signex| {
        let repo = app.ui_state.project_git.repo(project_id)?;
        repo.facts.clone()?.last_commit
    };
    let commit = facts(&app).expect("the facts are read");
    assert_eq!(commit.subject, "Add the sheet");
}

/// An agent that brings a file up causes no read, and what the panel then
/// shows tells it nothing; the person's next event loads the history.
#[test]
fn a_file_an_agent_brought_up_is_read_at_the_persons_next_event() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());

    let task = app.with_origin(agent(), |app| app.refresh_history_panel());
    assert_eq!(task.units(), 0, "no read starts");
    assert_eq!(mode(&app), &HistoryRenderMode::Loading);
    let task = app.with_origin(agent(), |app| app.refresh_history_panel());
    assert_eq!(task.units(), 0);

    let task = app.update(Message::Ui(UiMsg::DragMove(12.0, 34.0)));
    settle_task(&mut app, task);
    assert_eq!(mode(&app), &HistoryRenderMode::Ready);
}

#[test]
fn an_agent_looking_at_a_missing_folder_reads_and_says_nothing() {
    let disk = Disk::new();
    let mut app = app_workspace(&disk.top().to_string_lossy(), &["board/a.snxsch"]);
    show(&mut app, &disk.sheet(), TabKind::Schematic);
    let project_id = app.document_state.projects[0].id;
    disk.unplug();
    // No task is run, so anything said would be said on this thread.
    let caught = OwnLines::begin();

    let (panel, tab) = app.with_origin(agent(), |app| {
        (
            app.refresh_history_panel(),
            app.read_project_repo(project_id),
        )
    });

    assert_eq!((panel.units(), tab.units()), (0, 0));
    assert_eq!(said_about(&caught, &disk.top()), 0);
}

/// A headless run holds no person the panel could wait for.
#[test]
fn a_headless_run_reads_no_history() {
    let disk = Disk::new();
    let mut app = app_showing(&disk.sheet());
    app.document_state.confine_to_project();

    for _ in 0..2 {
        assert_eq!(app.refresh_history_panel().units(), 0);
    }
    assert_eq!(mode(&app), &HistoryRenderMode::Loading);
}

/// A library's own files stay with the library.
#[test]
fn a_library_tab_does_not_ask_the_port() {
    let library = PathBuf::from("/work/parts.snxlib");
    let mut app = app_showing(Path::new("/work/a.snxsch"));
    let source = source_of(&app, Path::new("/work/a.snxsch"));
    assert!(matches!(source, Some(HistorySource::Port(_))));

    show(&mut app, &library, TabKind::LibraryBrowser(library.clone()));
    let source = source_of(&app, &library);
    assert!(matches!(source, Some(HistorySource::Library)));
}
