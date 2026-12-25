use super::super::*;
use super::history_source::{folder_of, source_of};
use crate::app::history_port::may_look;
use crate::app::project_git::folder_reached;
use crate::panels::history::HistoryPanelState;

impl Signex {
    fn history_source_key(&self) -> Option<std::path::PathBuf> {
        history_source_key(self)
    }

    /// The tab the History panel in the main slots tracks: inside an
    /// undocked window's swap, the tab of the file that window shows (never
    /// main's active tab, so a restore cannot reach main's file); otherwise
    /// the active tab.
    pub(crate) fn history_tab(&self) -> Option<&crate::app::TabInfo> {
        history_tab(self)
    }

    /// The file the History panel in the main slots tracks.
    pub(crate) fn history_target_path(&self) -> Option<std::path::PathBuf> {
        history_target(self)
    }

    /// Whether the History state in the main slots is a loaded list issued
    /// for the file `history_tab` resolves to.
    pub(crate) fn history_lists_target(&self) -> bool {
        history_lists_target(self)
    }

    /// The tab an undocked document window shows, without swapping it in.
    fn window_history_tab(&self, window: iced::window::Id) -> Option<&crate::app::TabInfo> {
        window_history_tab(self, window)
    }

    /// Whether a window's History state already matches what a refresh would
    /// leave: same tab, same target, same dirty bit. Such a window needs no swap.
    fn window_history_is_current(&self, window: iced::window::Id) -> bool {
        window_history_is_current(self, window)
    }

    /// Re-target the History panel of every undocked document window, each
    /// in its own swap, so it shows and restores that window's file (#2067).
    /// A window whose History is already current is not swapped, and none is
    /// touched while the dock shows no panel.
    pub(in crate::app) fn refresh_window_histories(&mut self) -> Task<Message> {
        refresh_window_histories(self)
    }

    /// Idle-cursor-move variant of [`Self::refresh_history_panel`]: only
    /// re-target when the active tab changed (a new target starts a history
    /// load); otherwise just refresh the dirty bit (#111).
    pub(in crate::app) fn refresh_history_panel_cheap(&mut self) -> Task<Message> {
        refresh_history_panel_cheap(self)
    }

    /// Force a reload of the History panel when a git commit just landed
    /// for the file it is showing. `refresh_history_panel` skips an
    /// unchanged target, so without this the new commit never appears
    /// until the user switches tabs.
    pub(in crate::app) fn reload_history_if_showing(
        &mut self,
        committed: &std::path::Path,
    ) -> Task<Message> {
        reload_history_if_showing(self, committed)
    }

    /// Recompute the History panel's target from the active tab, bump the
    /// generation counter on change, and return a `Task::perform` that
    /// finds the file's repository and loads its git history off the UI
    /// thread. Called from [`Self::finish_update`] so every dispatch path
    /// that ends with a `finish_update()` call refreshes the panel
    /// automatically. Returns `Task::none()` when the target hasn't
    /// changed since the last refresh. Reads only Model state: the `.git`
    /// search and the Library Browser's directory check run in the task
    /// (#1107).
    pub(super) fn refresh_history_panel(&mut self) -> Task<Message> {
        refresh_history_panel(self)
    }

    /// Apply an async per-file history load, discarding results from a
    /// previous tab (stale `generation`).
    pub(crate) fn apply_history_loaded(
        &mut self,
        generation: u32,
        path: std::path::PathBuf,
        result: Result<crate::panels::history::HistoryLoad, String>,
    ) -> Task<Message> {
        apply_history_loaded(self, generation, path, result)
    }
}

fn history_source_key(app: &Signex) -> Option<std::path::PathBuf> {
    app.history_tab().map(|t| t.path.clone())
}

fn history_tab(app: &Signex) -> Option<&crate::app::TabInfo> {
    use crate::app::state::WindowKind;
    let d = &app.document_state;
    let Some(window) = app.interaction_state.acting_window else {
        return d.tabs.get(d.active_tab);
    };
    let Some(WindowKind::UndockedTab { path, .. }) = app.ui_state.windows.get(&window) else {
        return None;
    };
    d.tabs.iter().find(|tab| &tab.path == path)
}

fn history_lists_target(app: &Signex) -> bool {
    let history = &app.document_view.history;
    history.mode == crate::panels::history::HistoryRenderMode::Ready
        && history.active_path.is_some()
        && history.active_path == app.history_target_path()
}

fn window_history_tab(app: &Signex, window: iced::window::Id) -> Option<&crate::app::TabInfo> {
    use crate::app::state::WindowKind;
    let Some(WindowKind::UndockedTab { path, .. }) = app.ui_state.windows.get(&window) else {
        return None;
    };
    app.document_state.tabs.iter().find(|tab| &tab.path == path)
}

fn window_history_is_current(app: &Signex, window: iced::window::Id) -> bool {
    let d = &app.document_state;
    let document_view = &app.document_view;
    let (Some(history), Some(tab)) = (
        document_view.window_history.get(&window),
        app.window_history_tab(window),
    ) else {
        return false;
    };
    let target = history_target_of(&app.library, tab);
    history.source_key.as_deref() == Some(tab.path.as_path())
        && history.active_path == target
        && !is_due(app, history)
        && target
            .as_deref()
            .is_none_or(|t| history.dirty == history_dirty_of(d, &tab.kind, t))
}

fn refresh_window_histories(app: &mut Signex) -> Task<Message> {
    if app.interaction_state.acting_window.is_some() || !app.dock_has_panels() {
        return Task::none();
    }
    let windows: Vec<iced::window::Id> = app
        .ui_state
        .windows
        .keys()
        .copied()
        .filter(|w| app.is_document_window(*w) && !app.window_history_is_current(*w))
        .collect();
    Task::batch(
        windows
            .into_iter()
            .map(|window| app.run_in_window(window, false, |app| app.refresh_history_panel())),
    )
}

fn refresh_history_panel_cheap(app: &mut Signex) -> Task<Message> {
    let history = &app.document_view.history;
    if app.history_source_key() != history.source_key || is_due(app, history) {
        return app.refresh_history_panel();
    }
    let dirty = app
        .document_view
        .history
        .active_path
        .as_deref()
        .map(|p| history_dirty(app, p));
    let d = &mut app.document_view;
    if let Some(dirty) = dirty
        && dirty != d.history.dirty
    {
        d.history.dirty = dirty;
        d.panel_ctx.history = d.history.clone();
    }
    Task::none()
}

fn reload_history_if_showing(app: &mut Signex, committed: &std::path::Path) -> Task<Message> {
    // A window showing the file reloads on the next refresh.
    for history in app.document_view.window_history.values_mut() {
        if history.active_path.as_deref() == Some(committed) {
            history.active_path = None;
        }
    }
    if app.document_view.history.active_path.as_deref() != Some(committed) {
        return Task::none();
    }
    app.document_view.history.active_path = None;
    app.refresh_history_panel()
}

fn refresh_history_panel(app: &mut Signex) -> Task<Message> {
    app.document_view.history.source_key = app.history_source_key();
    let target = history_target(app);

    // No change → nothing to do. Comparing on the target path keeps
    // the panel from re-fetching when an unrelated refresh fires
    // (selection change, theme change, etc.).
    let is_due = is_due(app, &app.document_view.history);
    if app.document_view.history.active_path == target && !is_due {
        // Mirror into the panel ctx in case generation/loading
        // bookkeeping was clobbered by a prior path-less branch.
        // Also refresh the dirty bit — the user may have just
        // saved/edited the active file without switching tabs.
        if let Some(p) = app.document_view.history.active_path.clone() {
            app.document_view.history.dirty = history_dirty(app, &p);
        }
        app.sync_switch_block();
        app.document_view.panel_ctx.history = app.document_view.history.clone();
        return Task::none();
    }

    app.document_view.history.generation = app.document_view.history.generation.wrapping_add(1);
    app.document_view.history.active_path = target.clone();
    app.document_view.history.pending_restore = None;
    app.document_view.history.entries = Default::default();
    app.document_view.history.repo = None;
    app.document_view.history.visible = Default::default();
    app.document_view.history.repo_loading = target.is_some();
    app.document_view.history.awaits_person = false;

    let Some(target) = target else {
        app.document_view.history.loading = false;
        app.document_view.history.dirty = false;
        app.document_view.history.mode = crate::panels::history::HistoryRenderMode::NoActiveFile;
        app.document_view.panel_ctx.history = app.document_view.history.clone();
        return Task::none();
    };

    app.document_view.history.dirty = history_dirty(app, &target);
    app.document_view.history.loading = true;
    app.document_view.history.mode = crate::panels::history::HistoryRenderMode::Loading;
    app.document_view.panel_ctx.history = app.document_view.history.clone();

    let loads = start_loads(app, target);
    app.document_view.history.awaits_person = loads.is_none();
    loads.unwrap_or_else(Task::none)
}

/// Start the file list and the graph of `target`. `None` when only the
/// person in the window may look and somebody else brought the file up.
fn start_loads(app: &Signex, target: std::path::PathBuf) -> Option<Task<Message>> {
    let source = source_of(app, &target)?;
    let graph = app.load_history_repo_task(source_of(app, &target)?, target.clone());
    let generation = app.document_view.history.generation;
    let response_path = target.clone();
    let window = app.interaction_state.acting_window;
    let entries = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || source.versions(&target))
                .await
                .unwrap_or_else(Err)
        },
        move |result| {
            Message::Ui(UiMsg::HistoryLoaded {
                window,
                generation,
                path: response_path.clone(),
                result,
            })
        },
    );
    Some(Task::batch([entries, graph]))
}

/// The panel's load waited for the person, whose event this is.
fn is_due(app: &Signex, history: &HistoryPanelState) -> bool {
    history.awaits_person && may_look(app)
}

fn apply_history_loaded(
    app: &mut Signex,
    generation: u32,
    path: std::path::PathBuf,
    result: Result<crate::panels::history::HistoryLoad, String>,
) -> Task<Message> {
    // Drop stale results from a previous tab — the
    // generation token compares cheaply and is the
    // authoritative staleness check (the path field
    // is informational only).
    if generation != app.document_view.history.generation {
        return Task::none();
    }
    app.document_view.history.loading = false;
    match result {
        Ok(crate::panels::history::HistoryLoad::FolderMissing(folder)) => {
            app.show_history_folder_missing(folder);
        }
        Ok(crate::panels::history::HistoryLoad::Entries(entries)) => {
            folder_reached(app, &folder_of(&path));
            app.document_view.history.mode = crate::panels::history::HistoryRenderMode::Ready;
            app.document_view.history.entries = std::sync::Arc::new(entries);
        }
        Ok(crate::panels::history::HistoryLoad::NoRepo) => {
            folder_reached(app, &folder_of(&path));
            app.document_view.history.mode = crate::panels::history::HistoryRenderMode::NoRepo;
            app.document_view.history.entries = Default::default();
        }
        // A failed revwalk used to be `unwrap_or_default()`d
        // into an empty `Ready`, which the panel renders as
        // the "No history yet." card — a corrupt object or an
        // unreadable `.git/` presented as "this file has no
        // commits" (#599).
        Err(error) => {
            // `error` before `path`: the Messages panel
            // compacts a record to 160 characters
            // (`diagnostics::compact_message`), and the
            // diagnosis is worth more there than the path,
            // which the panel itself is already showing.
            tracing::error!(
                target: "signex::history",
                error = %error,
                path = %path.display(),
                "git history could not be read; Restore is unavailable"
            );
            app.document_view.history.mode =
                crate::panels::history::HistoryRenderMode::Error(error);
            app.document_view.history.entries = Default::default();
            // This arm does not run `finish_update`, so
            // republish here or the failure sits in the ring
            // buffer until some unrelated later message
            // happens to flush it.
            app.sync_diagnostics_panel_ctx();
        }
    }
    app.document_view.panel_ctx.history = app.document_view.history.clone();
    Task::none()
}

/// Whether the file the History panel tracks has unsaved edits. A Library
/// Browser tab is keyed on its `.snxlib` directory, but the library is
/// tracked (and marked dirty) through its `library.toml`, so both keys are
/// consulted for that tab kind. Pure: no filesystem access.
fn history_dirty(app: &Signex, path: &std::path::Path) -> bool {
    match app.history_tab() {
        Some(tab) => history_dirty_of(&app.document_state, &tab.kind, path),
        None => app.document_state.is_document_dirty(path),
    }
}

fn history_dirty_of(
    d: &crate::app::DocumentState,
    kind: &crate::app::TabKind,
    path: &std::path::Path,
) -> bool {
    d.is_document_dirty(path)
        || (matches!(kind, crate::app::TabKind::LibraryBrowser(_))
            && d.is_document_dirty(&path.join("library.toml")))
}

/// The file the History panel tracks for the active tab, from Model state
/// alone. `None` when there is no active tab or it has no addressable
/// file (a ComponentEditor tab: the row-shaped editor doesn't write an
/// addressable file in v1; a Project tab: see the arm).
///
/// A Library Browser tab is keyed on its `.snxlib` directory (or the file
/// itself, depending on entry point); whether it is a directory is decided
/// by [`load_history`], off the UI thread.
fn history_target(app: &super::super::Signex) -> Option<std::path::PathBuf> {
    history_target_of(&app.library, app.history_tab()?)
}

fn history_target_of(
    library: &crate::library::state::LibraryState,
    active: &crate::app::TabInfo,
) -> Option<std::path::PathBuf> {
    match &active.kind {
        // Fabrication files are read, never written: nothing to restore.
        crate::app::TabKind::GerberViewer => None,
        // An Export Job is not restored from History yet.
        crate::app::TabKind::OutputJob => None,
        // A library on a server keeps no git history to list.
        crate::app::TabKind::LibraryBrowser(p) if library.is_server_library_at(p) => None,
        crate::app::TabKind::LibraryBrowser(p) => Some(p.clone()),
        crate::app::TabKind::ComponentEditor(_) => None,
        // A board page; its board's tab offers the board's history.
        crate::app::TabKind::PolygonManager | crate::app::TabKind::LengthMatching => None,
        // A restored `.snxprj` would replace the whole loaded project
        // (libraries, sheets, variants) under every open document; not
        // offered until the Project tab can reload it safely (#1084).
        crate::app::TabKind::Project(_)
        | crate::app::TabKind::Rules(_)
        | crate::app::TabKind::LayerStack
        | crate::app::TabKind::PinTable
        | crate::app::TabKind::VariantManager(_)
        | crate::app::TabKind::BomStudio(_)
        | crate::app::TabKind::DesignChecklist(_) => None,
        // The diagram's own file; a restore reads it back into the tab.
        crate::app::TabKind::BlockDiagram(path) => Some(path.clone()),
        // A notebook restore would replace text the tab holds; not offered
        // until the tab can reload a restored file.
        crate::app::TabKind::Notebook(_) => None,
        // Regenerate makes the design report; nothing to restore (#2978).
        crate::app::TabKind::DesignReport(_) => None,
        _ => Some(active.path.clone()),
    }
}

/// Blocking: find the repository a library's own file `target` belongs to and
/// read its history. Run on the worker runner.
pub(super) fn load_history(
    target: &std::path::Path,
) -> Result<crate::panels::history::HistoryLoad, String> {
    use crate::panels::history::HistoryLoad;
    let full_path = tracked_file(target);
    let Some((project_dir, rel_path)) = locate_in_repo(&full_path) else {
        return Ok(HistoryLoad::NoRepo);
    };
    signex_library::project_file_history(&project_dir, &rel_path)
        .map(|entries| {
            HistoryLoad::Entries(
                entries
                    .into_iter()
                    .map(|e| signex_widgets::HistoryEntry {
                        sha: e.sha,
                        author_name: e.author_name,
                        author_email: e.author_email,
                        time: e.time,
                        subject: e.subject,
                    })
                    .collect(),
            )
        })
        .map_err(|e| e.to_string())
}

/// The file whose history `target` shows: a library directory is
/// represented by its `library.toml` (mirrors `LocalGitAdapter::history`'s
/// pathspec handling). Blocking.
pub(super) fn tracked_file(target: &std::path::Path) -> std::path::PathBuf {
    if target.is_dir() {
        target.join("library.toml")
    } else {
        target.to_path_buf()
    }
}

/// The git working tree `full_path` participates in, as
/// `(project_dir, rel_path)` for `signex_library::project_file_history`.
///
/// Discovery walks parent directories looking for a `.git/`. We stop at
/// the first ancestor that has one. For library-rooted files (`.snxsym` /
/// `.snxfpt` etc.) the `.git/` typically sits at the `.snxlib` directory;
/// for project files it sits at the project root. The walk is capped at
/// 12 levels so a misrooted path can't climb forever. Blocking.
pub(super) fn locate_in_repo(
    full_path: &std::path::Path,
) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let mut current = full_path.parent();
    for _ in 0..12 {
        let dir = current?;
        if crate::app::state::project_fs::dir_has_git(dir) {
            let rel = full_path.strip_prefix(dir).ok()?;
            return Some((dir.to_path_buf(), rel.to_path_buf()));
        }
        current = dir.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::history::{HistoryLoad, HistoryRenderMode};

    fn tmp() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("snx-1107")
            .tempdir()
            .unwrap()
    }

    fn app_with_tab(path: &std::path::Path) -> crate::app::Signex {
        let (mut app, _boot) = crate::app::Signex::new();
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "s".into(),
            path: path.to_path_buf(),
            project_id: None,
            kind: crate::app::TabKind::Schematic,
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        app
    }

    /// The target comes from the tab alone: whether the file is in a
    /// repository is the task's answer, not something `update` looks up.
    /// (A file outside any repository used to be resolved to NoRepo on the
    /// UI thread, by walking its parents.)
    #[test]
    fn the_target_is_resolved_from_model_state_alone() {
        let dir = tmp();
        let sheet = dir.path().join("untracked.snxsch");
        let mut app = app_with_tab(&sheet);

        let _task = app.refresh_history_panel();

        let history = &app.document_view.history;
        assert_eq!(history.active_path.as_deref(), Some(sheet.as_path()));
        assert_eq!(history.mode, HistoryRenderMode::Loading);
        assert!(history.loading);
    }

    #[test]
    fn a_file_outside_any_repository_loads_as_no_repo() {
        let dir = tmp();
        let sheet = dir.path().join("loose.snxsch");
        std::fs::write(&sheet, "").unwrap();
        assert_eq!(load_history(&sheet), Ok(HistoryLoad::NoRepo));
    }

    #[test]
    fn a_file_in_a_repository_is_found_relative_to_its_root() {
        let dir = tmp();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let sheet = dir.path().join("sheets").join("main.snxsch");
        assert_eq!(
            locate_in_repo(&sheet),
            Some((
                dir.path().to_path_buf(),
                std::path::PathBuf::from("sheets/main.snxsch")
            ))
        );
    }

    #[test]
    fn a_library_directory_is_tracked_by_its_library_toml() {
        let dir = tmp();
        let library = dir.path().join("parts.snxlib");
        let repo = git2::Repository::init(&library).unwrap();
        // `load_history` maps the directory to its `library.toml`; the
        // repository found for that file is the library itself.
        let full_path = library.join("library.toml");
        assert_eq!(
            locate_in_repo(&full_path),
            Some((library.clone(), std::path::PathBuf::from("library.toml")))
        );
        // A real, empty repository: the directory loads as an empty history.
        assert_eq!(load_history(&library), Ok(HistoryLoad::Entries(Vec::new())));

        // One commit touching library.toml yields exactly one entry.
        std::fs::write(
            &full_path,
            "name = \"parts\"
",
        )
        .unwrap();
        let mut index = repo.index().unwrap();
        index
            .add_path(std::path::Path::new("library.toml"))
            .unwrap();
        index.write().unwrap();
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig = git2::Signature::now("Test", "test@example.com").unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "add library.toml", &tree, &[])
            .unwrap();
        match load_history(&library) {
            Ok(HistoryLoad::Entries(entries)) => assert_eq!(entries.len(), 1),
            other => panic!("expected one entry, got {other:?}"),
        }
    }

    /// The panel context shares the loaded commit list with the Model
    /// instead of deep-copying it on every publish (#3745). Compared by the
    /// list's buffer, so it reads the same on the old `Vec` field. Mutation:
    /// make `HistoryPanelState::entries` a plain `Vec` again; the publish
    /// then copies it and the buffers differ.
    #[test]
    fn the_panel_context_shares_the_loaded_commit_entries() {
        let (mut app, _boot) = crate::app::Signex::new();
        let generation = app.document_view.history.generation;
        let entry = signex_widgets::HistoryEntry {
            sha: "a3bbcc6".to_owned(),
            author_name: "A".to_owned(),
            author_email: "a@example.com".to_owned(),
            time: chrono::Utc::now(),
            subject: "Raise L1".to_owned(),
        };
        let _task = app.apply_history_loaded(
            generation,
            std::path::PathBuf::new(),
            Ok(HistoryLoad::Entries(vec![entry])),
        );
        app.publish_history();
        // The shared list is the loaded one, not two empty defaults.
        assert_eq!(app.document_view.panel_ctx.history.entries.len(), 1);
        assert_eq!(
            app.document_view.history.entries.as_ptr(),
            app.document_view.panel_ctx.history.entries.as_ptr()
        );
    }

    /// A Library Browser tab is keyed on the `.snxlib` directory; its dirty
    /// bit lives on `library.toml`.
    #[test]
    fn a_library_browser_tab_reads_dirty_from_library_toml() {
        let dir = tmp();
        let library = dir.path().join("parts.snxlib");
        let (mut app, _boot) = crate::app::Signex::new();
        app.document_state.tabs.push(crate::app::TabInfo {
            title: "parts".into(),
            path: library.clone(),
            project_id: None,
            kind: crate::app::TabKind::LibraryBrowser(library.clone()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        app.document_state
            .mark_document_dirty(&library.join("library.toml"));

        let _task = app.refresh_history_panel();

        assert!(app.document_view.history.dirty);
    }
}
