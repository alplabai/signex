//! The History panel's repository work (mockup row 39): the graph and file
//! loads, the filters, New branch / Tag, and the branch switch. Every git
//! call runs on a worker and comes back as a [`HistoryRepoEvent`].

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::ids;
use signex_vcs::change::{BranchTarget, Change};
use signex_vcs::names::{is_valid_branch_name, is_valid_tag_name};
use signex_vcs::repository::FileDiff;

use super::super::*;
use super::history_source::{HistorySource, folder_of, source_of};
use crate::app::history_port::NoLook;
use crate::app::project_git::{SwitchRequest, SwitchSurface};
use crate::app::repository_port::write_to;
use crate::app::state::{ErrorNotice, verbatim};
use crate::panels::history::{
    HistoryCommitMsg, HistoryDiff, HistoryFilterMsg, HistoryPanelMsg, HistoryRenderMode,
    HistoryRepoEvent, HistoryRepoView, HistorySwitcherMsg, RefPrompt, RefPromptKind,
    can_create_branch, file_to_diff, visible_commits,
};

/// Run `job` on the blocking pool; a failed join reads as `failed`.
async fn on_worker<T: Send + 'static>(
    job: impl FnOnce() -> T + Send + 'static,
    failed: impl FnOnce(String) -> T,
) -> T {
    match crate::io_ports::worker::run_job(job).await {
        Ok(value) => value,
        Err(e) => failed(e),
    }
}

/// Make a new branch or tag in the repository at `root`.
fn create_ref_task(app: &Signex, root: &Path, new_ref: Change) -> Task<Message> {
    let write = write_to(app, root);
    Task::perform(on_worker(|| write?.change(new_ref), Err), |result| {
        Message::Ui(UiMsg::HistoryRepo {
            window: None,
            event: HistoryRepoEvent::RefCreated(result),
        })
    })
}

impl Signex {
    pub(in crate::app) fn publish_history(&mut self) {
        publish_history(self)
    }

    fn history_repo_root(&self) -> Option<PathBuf> {
        history_repo_root(self)
    }

    /// Recompute the rows the graph draws from the filters.
    fn refilter_history(&mut self) {
        refilter_history(self)
    }

    /// Start the graph load of `target` from `source` for the current
    /// generation.
    pub(super) fn load_history_repo_task(
        &self,
        source: HistorySource,
        target: PathBuf,
    ) -> Task<Message> {
        load_history_repo_task(self, source, target)
    }

    /// The panel says that `folder`, where its file lies, is not there, and
    /// Messages says it once.
    pub(super) fn show_history_folder_missing(&mut self, folder: PathBuf) {
        show_history_folder_missing(self, folder)
    }

    fn load_commit_files_task(&self, sha: String) -> Task<Message> {
        load_commit_files_task(self, sha)
    }

    /// A press in the History panel.
    pub(crate) fn handle_history_panel(&mut self, msg: HistoryPanelMsg) -> Task<Message> {
        handle_history_panel(self, msg)
    }

    fn apply_history_filter(&mut self, msg: HistoryFilterMsg) {
        apply_history_filter(self, msg)
    }

    fn handle_history_commit(&mut self, msg: HistoryCommitMsg) -> Task<Message> {
        handle_history_commit(self, msg)
    }

    fn select_history_commit(&mut self, sha: String) -> Task<Message> {
        select_history_commit(self, sha)
    }

    /// A file row of the detail strip: Show differences… compares it, and
    /// open differences switch to it.
    fn pick_history_file(&mut self, path: String) -> Task<Message> {
        pick_history_file(self, path)
    }

    /// Show differences…: read the lines the selected commit changed in the
    /// file it compares. A commit never changes, so the open one is kept.
    fn show_history_differences(&mut self) -> Task<Message> {
        show_history_differences(self)
    }

    /// A finished differences read, kept only while it is still the open one.
    fn apply_history_diff(&mut self, sha: &str, path: &str, result: Result<Arc<FileDiff>, String>) {
        apply_history_diff(self, sha, path, result)
    }

    fn open_ref_prompt(&mut self, kind: RefPromptKind) {
        open_ref_prompt(self, kind)
    }

    /// Create what the name field names. An invalid name keeps the field open.
    fn submit_ref_prompt(&mut self) -> Task<Message> {
        submit_ref_prompt(self)
    }

    fn handle_history_switcher(&mut self, msg: HistorySwitcherMsg) -> Task<Message> {
        handle_history_switcher(self, msg)
    }

    /// New branch here…: create the find field's name at HEAD. HEAD and the
    /// working tree stay where they are.
    fn create_branch_from_query(&mut self) -> Task<Message> {
        create_branch_from_query(self)
    }

    /// A branch row of the History switcher was pressed.
    fn pick_history_branch(&mut self, target: BranchTarget) -> Task<Message> {
        pick_history_branch(self, target)
    }

    /// Reload the History of the main window and of every undocked one.
    pub(in crate::app) fn reload_all_histories(&mut self) -> Task<Message> {
        reload_all_histories(self)
    }

    /// A finished repository job.
    pub(crate) fn apply_history_repo_event(&mut self, event: HistoryRepoEvent) -> Task<Message> {
        apply_history_repo_event(self, event)
    }

    fn apply_history_view(
        &mut self,
        generation: u32,
        result: Result<Option<Arc<HistoryRepoView>>, String>,
    ) -> Task<Message> {
        apply_history_view(self, generation, result)
    }

    fn apply_history_files(
        &mut self,
        generation: u32,
        sha: &str,
        result: Result<Vec<signex_widgets::history_graph::ChangedFile>, String>,
    ) {
        apply_history_files(self, generation, sha, result)
    }

    fn finish_ref_created(&mut self, result: Result<(), String>) -> Task<Message> {
        finish_ref_created(self, result)
    }
}

fn publish_history(app: &mut Signex) {
    app.document_view.panel_ctx.history = app.document_view.history.clone();
}

fn history_repo_root(app: &Signex) -> Option<PathBuf> {
    let repo = app.document_view.history.repo.as_ref()?;
    Some(repo.root.clone())
}

fn refilter_history(app: &mut Signex) {
    let history = &mut app.document_view.history;
    let rows = history
        .repo
        .as_deref()
        .map(|repo| visible_commits(repo, &history.ui.filter))
        .unwrap_or_default();
    history.visible = Arc::new(rows);
}

fn load_history_repo_task(app: &Signex, source: HistorySource, target: PathBuf) -> Task<Message> {
    let generation = app.document_view.history.generation;
    let window = app.interaction_state.acting_window;
    Task::perform(
        on_worker(move || source.graph(&target), Err),
        move |result| {
            Message::Ui(UiMsg::HistoryRepo {
                window,
                event: HistoryRepoEvent::ViewLoaded { generation, result },
            })
        },
    )
}

fn load_commit_files_task(app: &Signex, sha: String) -> Task<Message> {
    let Some(repo) = app.document_view.history.repo.as_ref() else {
        return Task::none();
    };
    let (root, tracked) = (repo.root.clone(), repo.root.join(&repo.tracked));
    let Some(source) = source_of(app, &tracked) else {
        return Task::none();
    };
    let generation = app.document_view.history.generation;
    let reply_sha = sha.clone();
    let job = move || source.changes(root, sha);
    commit_read_task(app, &tracked, job, move |result| {
        HistoryRepoEvent::FilesLoaded {
            generation,
            sha: reply_sha.clone(),
            result,
        }
    })
}

/// Run `job`, a read about a commit of the repository that keeps `tracked`.
/// Its result comes back as `event` makes it, a missing folder as
/// [`HistoryRepoEvent::FolderMissing`].
fn commit_read_task<T: Send + 'static>(
    app: &Signex,
    tracked: &Path,
    job: impl FnOnce() -> Result<T, NoLook> + Send + 'static,
    event: impl Fn(Result<T, String>) -> HistoryRepoEvent + Send + 'static,
) -> Task<Message> {
    let window = app.interaction_state.acting_window;
    let generation = app.document_view.history.generation;
    let folder = folder_of(tracked);
    let failed = |why| Err(NoLook::Failed(why));
    Task::perform(on_worker(job, failed), move |result| {
        let event = match result {
            Ok(read) => event(Ok(read)),
            Err(NoLook::Failed(why)) => event(Err(why)),
            Err(NoLook::FolderMissing) => HistoryRepoEvent::FolderMissing {
                generation,
                folder: folder.clone(),
            },
        };
        Message::Ui(UiMsg::HistoryRepo { window, event })
    })
}

fn show_history_folder_missing(app: &mut Signex, folder: PathBuf) {
    let history = &mut app.document_view.history;
    history.loading = false;
    history.repo_loading = false;
    history.entries = Arc::default();
    history.repo = None;
    history.visible = Arc::default();
    forget_selected_commit(app);
    crate::app::project_git::tell_folder_missing(app, &folder);
    app.document_view.history.mode = HistoryRenderMode::FolderMissing(folder);
}

fn forget_selected_commit(app: &mut Signex) {
    let ui = &mut app.document_view.history.ui;
    ui.selected = None;
    ui.files = Arc::default();
    ui.picked_file = None;
    ui.diff = None;
}

fn handle_history_panel(app: &mut Signex, msg: HistoryPanelMsg) -> Task<Message> {
    let task = match msg {
        HistoryPanelMsg::RefreshPressed => {
            app.document_view.history.active_path = None;
            app.refresh_history_panel()
        }
        HistoryPanelMsg::Filter(msg) => {
            app.apply_history_filter(msg);
            Task::none()
        }
        HistoryPanelMsg::Commit(msg) => app.handle_history_commit(msg),
        HistoryPanelMsg::Switcher(msg) => app.handle_history_switcher(msg),
    };
    app.publish_history();
    task
}

fn apply_history_filter(app: &mut Signex, msg: HistoryFilterMsg) {
    let ui = &mut app.document_view.history.ui;
    match msg {
        HistoryFilterMsg::ScopePicked(scope) => ui.filter.scope = scope,
        HistoryFilterMsg::ThisFileToggled => ui.filter.this_file_only ^= true,
        HistoryFilterMsg::SearchToggled => {
            ui.search_open ^= true;
            if !ui.search_open {
                ui.filter.search.clear();
            }
        }
        HistoryFilterMsg::SearchEdited(text) => ui.filter.search = text,
    }
    app.refilter_history();
}

fn handle_history_commit(app: &mut Signex, msg: HistoryCommitMsg) -> Task<Message> {
    let ui = &mut app.document_view.history.ui;
    match msg {
        HistoryCommitMsg::Selected(sha) => return app.select_history_commit(sha),
        HistoryCommitMsg::CommitPressed => return app.handle_active_document_save_requested(),
        HistoryCommitMsg::ShowDocumentPressed(rel) => {
            let Some(root) = app.history_repo_root() else {
                return Task::none();
            };
            return Task::done(Message::File(FileMsg::Opened(Some(root.join(rel)))));
        }
        HistoryCommitMsg::FilePicked(path) => return app.pick_history_file(path),
        HistoryCommitMsg::ShowDifferencesPressed => return app.show_history_differences(),
        HistoryCommitMsg::DifferencesClosed => ui.diff = None,
        HistoryCommitMsg::MoreToggled => {
            ui.more_open ^= true;
            ui.prompt = None;
        }
        HistoryCommitMsg::NewBranchPressed => app.open_ref_prompt(RefPromptKind::Branch),
        HistoryCommitMsg::TagPressed => app.open_ref_prompt(RefPromptKind::Tag),
        HistoryCommitMsg::CopyShaPressed => {
            ui.more_open = false;
            if let Some(sha) = ui.selected.clone() {
                return iced::clipboard::write(sha).discard();
            }
        }
        HistoryCommitMsg::PromptEdited(name) => {
            if let Some(prompt) = &mut ui.prompt {
                prompt.name = name;
            }
        }
        HistoryCommitMsg::PromptSubmitted => return app.submit_ref_prompt(),
        HistoryCommitMsg::PromptCancelled => ui.prompt = None,
    }
    Task::none()
}

fn select_history_commit(app: &mut Signex, sha: String) -> Task<Message> {
    let ui = &mut app.document_view.history.ui;
    ui.more_open = false;
    ui.prompt = None;
    ui.files = Arc::default();
    ui.picked_file = None;
    ui.diff = None;
    if ui.selected.as_deref() == Some(sha.as_str()) {
        ui.selected = None;
        return Task::none();
    }
    ui.selected = Some(sha.clone());
    app.load_commit_files_task(sha)
}

fn pick_history_file(app: &mut Signex, path: String) -> Task<Message> {
    let ui = &mut app.document_view.history.ui;
    ui.picked_file = Some(path);
    if ui.diff.is_some() {
        return app.show_history_differences();
    }
    Task::none()
}

fn show_history_differences(app: &mut Signex) -> Task<Message> {
    let Some(repo) = app.document_view.history.repo.clone() else {
        return Task::none();
    };
    let ui = &app.document_view.history.ui;
    let Some(sha) = ui.selected.clone() else {
        return Task::none();
    };
    let Some(path) = file_to_diff(&ui.files, ui.picked_file.as_deref(), &repo.tracked) else {
        return Task::none();
    };
    if ui
        .diff
        .as_ref()
        .is_some_and(|open| open.sha == sha && open.path == path)
    {
        return Task::none();
    }
    let tracked = repo.root.join(&repo.tracked);
    let Some(source) = source_of(app, &tracked) else {
        return Task::none();
    };
    app.document_view.history.ui.diff = Some(HistoryDiff {
        sha: sha.clone(),
        path: path.clone(),
        result: None,
    });
    let root = repo.root.clone();
    let (reply_sha, reply_path) = (sha.clone(), path.clone());
    let job = move || source.difference(root, sha, path);
    commit_read_task(app, &tracked, job, move |result| {
        HistoryRepoEvent::DiffLoaded {
            sha: reply_sha.clone(),
            path: reply_path.clone(),
            result,
        }
    })
}

fn apply_history_diff(
    app: &mut Signex,
    sha: &str,
    path: &str,
    result: Result<Arc<FileDiff>, String>,
) {
    let Some(open) = &mut app.document_view.history.ui.diff else {
        return;
    };
    if open.sha != sha || open.path != path {
        return;
    }
    if let Err(error) = &result {
        tracing::warn!(target: "signex::history", %error, "commit differences not read");
    }
    open.result = Some(result);
}

fn open_ref_prompt(app: &mut Signex, kind: RefPromptKind) {
    let ui = &mut app.document_view.history.ui;
    ui.more_open = false;
    ui.prompt = ui.selected.clone().map(|sha| RefPrompt {
        kind,
        sha,
        name: String::new(),
    });
}

fn submit_ref_prompt(app: &mut Signex) -> Task<Message> {
    let Some(root) = app.history_repo_root() else {
        return Task::none();
    };
    let ui = &mut app.document_view.history.ui;
    let Some(prompt) = ui.prompt.clone() else {
        return Task::none();
    };
    let name = prompt.name.trim().to_owned();
    let is_valid = match prompt.kind {
        RefPromptKind::Branch => is_valid_branch_name(&name),
        RefPromptKind::Tag => is_valid_tag_name(&name),
    };
    if !is_valid {
        return Task::none();
    }
    ui.prompt = None;
    let new_ref = match prompt.kind {
        RefPromptKind::Branch => Change::CreateBranch {
            name,
            at: Some(prompt.sha),
        },
        RefPromptKind::Tag => Change::CreateTag {
            name,
            revision: prompt.sha,
        },
    };
    create_ref_task(app, &root, new_ref)
}

fn handle_history_switcher(app: &mut Signex, msg: HistorySwitcherMsg) -> Task<Message> {
    match msg {
        HistorySwitcherMsg::Toggled => {
            app.clear_save_offer();
            let ui = &mut app.document_view.history.ui;
            ui.switcher_open ^= true;
            ui.switcher_query.clear();
            app.sync_switch_block();
        }
        HistorySwitcherMsg::Dismissed => {
            app.clear_save_offer();
            app.document_view.history.ui.switcher_open = false;
        }
        HistorySwitcherMsg::QueryEdited(query) => {
            app.document_view.history.ui.switcher_query = query;
        }
        HistorySwitcherMsg::Picked { name, is_remote } => {
            let target = if is_remote {
                BranchTarget::Remote(name)
            } else {
                BranchTarget::Local(name)
            };
            return app.pick_history_branch(target);
        }
        HistorySwitcherMsg::SaveAndSwitchPressed => return app.save_then_switch(),
        HistorySwitcherMsg::CreatePressed => return app.create_branch_from_query(),
    }
    Task::none()
}

fn create_branch_from_query(app: &mut Signex) -> Task<Message> {
    let Some(repo) = app.document_view.history.repo.clone() else {
        return Task::none();
    };
    let ui = &mut app.document_view.history.ui;
    if !can_create_branch(&repo.branches, &ui.switcher_query) {
        return Task::none();
    }
    let name = ui.switcher_query.trim().to_owned();
    ui.switcher_query.clear();
    create_ref_task(app, &repo.root, Change::CreateBranch { name, at: None })
}

fn pick_history_branch(app: &mut Signex, target: BranchTarget) -> Task<Message> {
    let Some(root) = app.history_repo_root() else {
        return Task::none();
    };
    app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::History,
        root,
        target,
    })
}

fn reload_all_histories(app: &mut Signex) -> Task<Message> {
    for history in app.document_view.window_history.values_mut() {
        history.active_path = None;
    }
    app.document_view.history.active_path = None;
    let main = app.refresh_history_panel();
    Task::batch([main, app.refresh_window_histories()])
}

fn apply_history_repo_event(app: &mut Signex, event: HistoryRepoEvent) -> Task<Message> {
    let task = match event {
        HistoryRepoEvent::ViewLoaded { generation, result } => {
            app.apply_history_view(generation, result)
        }
        HistoryRepoEvent::FilesLoaded {
            generation,
            sha,
            result,
        } => {
            app.apply_history_files(generation, &sha, result);
            Task::none()
        }
        HistoryRepoEvent::DiffLoaded { sha, path, result } => {
            app.apply_history_diff(&sha, &path, result);
            Task::none()
        }
        HistoryRepoEvent::FolderMissing { generation, folder } => {
            if generation == app.document_view.history.generation {
                app.show_history_folder_missing(folder);
            }
            Task::none()
        }
        HistoryRepoEvent::RefCreated(result) => app.finish_ref_created(result),
        HistoryRepoEvent::SwitchFinished(result) => {
            app.finish_branch_switch(SwitchSurface::History, result)
        }
    };
    app.publish_history();
    task
}

fn apply_history_view(
    app: &mut Signex,
    generation: u32,
    result: Result<Option<Arc<HistoryRepoView>>, String>,
) -> Task<Message> {
    if generation != app.document_view.history.generation {
        return Task::none();
    }
    let commits_on_save = app
        .document_view
        .history
        .active_path
        .as_deref()
        .is_some_and(|path| app.git_project_for(path).is_some());
    let history = &mut app.document_view.history;
    history.repo_loading = false;
    history.ui.commits_on_save = commits_on_save;
    // A failed read is reported by the file-history load beside this one.
    history.repo = result.unwrap_or_else(|error| {
        tracing::warn!(target: "signex::history", %error, "repository graph not read");
        None
    });
    app.refilter_history();
    app.sync_switch_block();
    let history = &mut app.document_view.history;
    let kept = history.ui.selected.clone().filter(|sha| {
        history
            .repo
            .as_ref()
            .is_some_and(|repo| repo.commits.iter().any(|c| &c.sha == sha))
    });
    if kept.is_none() {
        forget_selected_commit(app);
    }
    kept.map_or_else(Task::none, |sha| app.load_commit_files_task(sha))
}

fn apply_history_files(
    app: &mut Signex,
    generation: u32,
    sha: &str,
    result: Result<Vec<signex_widgets::history_graph::ChangedFile>, String>,
) {
    let history = &mut app.document_view.history;
    if generation != history.generation || history.ui.selected.as_deref() != Some(sha) {
        return;
    }
    history.ui.files = Arc::new(result.unwrap_or_else(|error| {
        tracing::warn!(target: "signex::history", %error, "commit files not read");
        Vec::new()
    }));
}

fn finish_ref_created(app: &mut Signex, result: Result<(), String>) -> Task<Message> {
    if let Err(error) = result {
        crate::diagnostics::log_warning(format!("[git] {error}"));
        app.document_view.error_notice = Some(ErrorNotice::new(
            ids::PANELS_HISTORY_REF_FAILED,
            verbatim(error),
        ));
    }
    app.reload_all_histories()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::project_git::SwitchBlock;
    use crate::panels::history::HistoryFilter;
    use signex_vcs::change::SwitchRefusal;

    fn app_with_repo(root: &Path) -> Signex {
        let (mut app, _boot) = Signex::new();
        app.document_view.history.repo = Some(Arc::new(HistoryRepoView {
            root: root.to_path_buf(),
            ..HistoryRepoView::default()
        }));
        app
    }

    /// The mockup's rule: unsaved edits block a switch with a plain message
    /// and Signex never saves on its own.
    #[test]
    fn unsaved_edits_in_the_repository_block_a_switch() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        app.document_state
            .mark_document_dirty(&root.join("power.snxsch"));

        let task = app.pick_history_branch(BranchTarget::Local("side".into()));
        drop(task);

        assert!(
            app.document_state.branch_switch.is_none(),
            "nothing started"
        );
        assert_eq!(
            app.document_view.history.ui.switch_block,
            Some(SwitchBlock::UnsavedEdits("power.snxsch".into()))
        );
    }

    #[test]
    fn unsaved_edits_in_another_repository_do_not_block() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        app.document_state
            .mark_document_dirty(Path::new("/work/other/a.snxsch"));
        assert_eq!(app.branch_switch_block(&root), None);
    }

    #[test]
    fn a_running_switch_refuses_saves_in_its_repository_only() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        app.document_state.branch_switch = Some(root.clone());
        assert!(
            app.refuse_during_branch_switch(&root.join("a.snxsch"))
                .is_err()
        );
        assert!(
            app.refuse_during_branch_switch(Path::new("/work/other/a.snxsch"))
                .is_ok()
        );
        assert_eq!(
            app.branch_switch_block(&root),
            Some(SwitchBlock::WorkRunning)
        );
    }

    /// A refused switch still releases the guard, or saves would stay
    /// blocked for the rest of the session.
    #[test]
    fn a_refused_switch_releases_the_guard_and_says_why() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        app.document_state.branch_switch = Some(root);

        let task =
            app.finish_branch_switch(SwitchSurface::History, Err(SwitchRefusal::WouldOverwrite));
        drop(task);

        assert!(app.document_state.branch_switch.is_none());
        assert!(app.document_view.error_notice.is_some());
    }

    #[test]
    fn the_project_file_is_held_and_a_sheet_is_not() {
        let root = PathBuf::from("/work/board");
        let (mut app, _boot) = Signex::new();
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "s".into(),
            path: root.join("power.snxsch"),
            project_id: None,
            kind: TabKind::Schematic,
        });
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "lib".into(),
            path: root.join("parts.snxlib"),
            project_id: None,
            kind: TabKind::LibraryBrowser(root.join("parts.snxlib")),
        });
        assert_eq!(
            app.branch_switch_held_paths(&root),
            vec![PathBuf::from("parts.snxlib")]
        );
    }

    #[test]
    fn a_stale_graph_load_is_dropped() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        app.document_view.history.generation = 7;
        let old = app.document_view.history.repo.clone();

        let task = app.apply_history_view(6, Ok(None));
        drop(task);

        assert_eq!(app.document_view.history.repo, old);
    }

    /// The mockup's commit selected with its three files in, the panel
    /// following `power.snxsch`.
    fn app_with_selected_commit() -> Signex {
        use signex_widgets::history_graph::{ChangedFile, FileStatus};
        let (mut app, _boot) = Signex::new();
        app.document_view.history.repo = Some(Arc::new(HistoryRepoView {
            root: PathBuf::from("/work/board"),
            tracked: "power.snxsch".into(),
            ..HistoryRepoView::default()
        }));
        let ui = &mut app.document_view.history.ui;
        ui.selected = Some("9e01f4d".into());
        let file = |status, path: &str| ChangedFile {
            status,
            path: path.into(),
        };
        ui.files = vec![
            file(FileStatus::Modified, "dcdc-buck.snxpcb"),
            file(FileStatus::Modified, "power.snxsch"),
        ]
        .into();
        app
    }

    /// Publishing the History state shares the selected commit's file list
    /// with the panel context instead of copying it on every update (#3745).
    /// Compared by the list's buffer, so it reads the same on the old `Vec`
    /// field. Mutation: make `HistoryUi::files` a plain `Vec` again; the
    /// publish then copies it and the buffers differ.
    #[test]
    fn the_panel_context_shares_the_selected_commits_files() {
        let mut app = app_with_selected_commit();
        app.publish_history();
        let published = &app.document_view.panel_ctx.history.ui.files;
        assert_eq!(published.len(), 2);
        assert_eq!(
            app.document_view.history.ui.files.as_ptr(),
            published.as_ptr()
        );
    }

    /// Press a commit-strip control. The diff state is set synchronously; the
    /// returned Task (a repository read, if any) is not run by these tests.
    fn commit_press(app: &mut Signex, msg: HistoryCommitMsg) -> usize {
        app.handle_history_panel(HistoryPanelMsg::Commit(msg))
            .units()
    }

    #[test]
    fn copy_sha_puts_the_selected_commit_on_the_clipboard() {
        let mut app = app_with_selected_commit();
        let copy = HistoryPanelMsg::Commit(HistoryCommitMsg::CopyShaPressed);
        let task = app.handle_history_panel(copy);
        let mut driver = crate::task_driver::TaskDriver::new();
        driver.outputs(task).expect("the copy settled");
        assert_eq!(driver.clipboard_text(), Some("9e01f4d"));
    }

    fn open_diff(app: &Signex) -> Option<HistoryDiff> {
        app.document_view.panel_ctx.history.ui.diff.clone()
    }

    fn diff_of(path: &str) -> FileDiff {
        FileDiff {
            path: path.into(),
            added: 1,
            removed: 0,
            body: signex_vcs::repository::FileDiffBody::Binary,
            inside_model_data: false,
        }
    }

    fn diff_landed(app: &mut Signex, path: &str) {
        let event = HistoryRepoEvent::DiffLoaded {
            sha: "9e01f4d".into(),
            path: path.into(),
            result: Ok(Arc::new(diff_of(path))),
        };
        drop(app.apply_history_repo_event(event));
    }

    /// Mockup row 39: Show differences… opens the selected commit's change
    /// to the followed file, reading while the panel says so.
    #[test]
    fn show_differences_opens_the_followed_file_of_the_selected_commit() {
        let mut app = app_with_selected_commit();
        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        assert_eq!(
            open_diff(&app),
            Some(HistoryDiff {
                sha: "9e01f4d".into(),
                path: "power.snxsch".into(),
                result: None,
            })
        );
        diff_landed(&mut app, "power.snxsch");
        let shown = open_diff(&app).and_then(|d| d.result);
        assert_eq!(shown, Some(Ok(Arc::new(diff_of("power.snxsch")))));
    }

    #[test]
    fn a_read_for_a_file_no_longer_open_is_dropped() {
        let mut app = app_with_selected_commit();
        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        diff_landed(&mut app, "dcdc-buck.snxpcb");
        assert_eq!(open_diff(&app).and_then(|d| d.result), None);
    }

    /// A picked row is the file Show differences… compares, and open
    /// differences follow the pick.
    #[test]
    fn picking_a_file_switches_the_open_differences() {
        let mut app = app_with_selected_commit();
        commit_press(
            &mut app,
            HistoryCommitMsg::FilePicked("dcdc-buck.snxpcb".into()),
        );
        assert_eq!(open_diff(&app), None, "a pick alone opens nothing");
        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        assert_eq!(
            open_diff(&app).map(|d| d.path).as_deref(),
            Some("dcdc-buck.snxpcb")
        );
        commit_press(
            &mut app,
            HistoryCommitMsg::FilePicked("power.snxsch".into()),
        );
        let diff = open_diff(&app).expect("still open");
        assert_eq!((diff.path.as_str(), diff.result), ("power.snxsch", None));
    }

    #[test]
    fn close_and_another_commit_close_the_differences() {
        let mut app = app_with_selected_commit();
        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        commit_press(&mut app, HistoryCommitMsg::DifferencesClosed);
        assert_eq!(open_diff(&app), None);

        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        commit_press(&mut app, HistoryCommitMsg::Selected("0b3f9e1".into()));
        let ui = &app.document_view.panel_ctx.history.ui;
        assert_eq!((ui.diff.clone(), ui.picked_file.clone()), (None, None));
    }

    /// With the commit's files not in yet there is nothing to compare.
    #[test]
    fn show_differences_waits_for_the_commit_files() {
        let mut app = app_with_selected_commit();
        app.document_view.history.ui.files = Default::default();
        commit_press(&mut app, HistoryCommitMsg::ShowDifferencesPressed);
        assert_eq!(open_diff(&app), None);
    }

    #[test]
    fn a_filter_press_recomputes_the_rows() {
        let root = PathBuf::from("/work/board");
        let mut app = app_with_repo(&root);
        let task =
            app.handle_history_panel(HistoryPanelMsg::Filter(HistoryFilterMsg::ThisFileToggled));
        drop(task);
        let ui = &app.document_view.panel_ctx.history.ui;
        assert_eq!(
            ui.filter,
            HistoryFilter {
                this_file_only: true,
                ..HistoryFilter::default()
            }
        );
    }
}
