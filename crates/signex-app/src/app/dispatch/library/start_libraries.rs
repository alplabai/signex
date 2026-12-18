//! The Start screen's Libraries page actions: the off-thread read of each
//! library's version control and Enable Version Control from its row
//! (#2591), and Remove from Signex (#2592). Design:
//! `docs/architecture/start-screen-libraries.md`.

use std::path::{Path, PathBuf};

use super::*;
use crate::app::state::scope::CaseFold;
use crate::app::state::{ErrorNotice, NoticeAction};
use crate::panels::components_panel::global_prefs::{self, GlobalLibraryEntry};
use crate::start_screen::{
    StartPage, StartRowKind, StartRowMenu, StartScreenMsg, is_removable, library_folder, message,
};
use signex_library::library_vcs::{LibraryVcsState, ToolsOnPath, read_library_vcs_state};

impl Signex {
    /// Read the version control of every mounted library but Stock on a
    /// blocking worker; the answer lands as [`StartScreenMsg::LibraryVcsRead`].
    /// Run when the Libraries page opens.
    pub(crate) fn read_start_library_vcs(&mut self) -> Task<Message> {
        read_start_library_vcs(self)
    }

    /// Read the libraries' version control again when the Libraries page
    /// shows: Enable Version Control just finished on one of them.
    pub(crate) fn refresh_start_library_vcs(&mut self) -> Task<Message> {
        refresh_start_library_vcs(self)
    }

    /// The read of `generation` finished. An older read's answer is dropped;
    /// a failed read keeps the last states and says why in Messages.
    pub(crate) fn finish_start_library_vcs_read(
        &mut self,
        generation: u64,
        result: Result<Vec<(PathBuf, LibraryVcsState)>, String>,
    ) {
        finish_start_library_vcs_read(self, generation, result)
    }

    /// "off" was pressed on the row of the library file `path`: open the
    /// library's Enable Version Control, as the project tree opens it. A
    /// press the last read no longer backs (the library is gone, or its
    /// folder has a `.git` now) does nothing.
    pub(crate) fn enable_start_library_vcs(&mut self, path: PathBuf) -> Task<Message> {
        enable_start_library_vcs(self, path)
    }

    /// The ⋯ button of the row of the library file `path` was pressed: its
    /// menu opens at the pointer.
    pub(crate) fn open_start_library_menu(&mut self, path: PathBuf) {
        open_start_library_menu(self, path)
    }

    /// Remove from Signex was picked: the confirm card asks first and says
    /// the files stay on disk. Only a mounted Global or Installed library.
    pub(crate) fn request_library_removal(&mut self, path: PathBuf) {
        request_library_removal(self, path)
    }

    /// The confirm was accepted: the library closes through the existing
    /// Close Library (at once, once its writes are done, or after its
    /// unsaved-edits prompt), and leaves the registry once it is unmounted
    /// (see [`Self::unregister_removed_libraries`]). A cancelled close removes
    /// nothing.
    pub(crate) fn confirm_library_removal(&mut self, path: PathBuf) -> Task<Message> {
        confirm_library_removal(self, path)
    }

    /// Whether `path` is a mounted library Remove from Signex applies to.
    fn is_removable_library(&self, path: &Path) -> bool {
        is_removable_library(self, path)
    }

    /// The Close Library of a library being removed stopped (Cancel in its
    /// prompt, a failed Save All, a deferred close that found new edits):
    /// the removal is dropped too, so a later plain close does not remove it.
    pub(crate) fn drop_library_removal(&mut self, root: &Path) {
        drop_library_removal(self, root)
    }

    /// Libraries were unmounted: each one being removed leaves the session's
    /// Installed list, and the Global entries leave `global_libraries.toml`
    /// on one worker. Their files on disk are not touched. A
    /// removal whose library is still mounted keeps waiting.
    pub(super) fn unregister_removed_libraries(&mut self, unmounted: &[PathBuf]) -> Task<Message> {
        unregister_removed_libraries(self, unmounted)
    }

    /// The Global entries' removals were written, some or all of them: the
    /// list the last landed write saved replaces the in-memory one, so a
    /// library that did leave the file leaves the list too. Each failed one
    /// keeps its entry (the library mounts again at the next start), and the
    /// notice names it.
    pub(crate) fn finish_global_library_unregister(
        &mut self,
        saved: Option<Vec<GlobalLibraryEntry>>,
        failed: &[(PathBuf, String)],
    ) {
        finish_global_library_unregister(self, saved, failed)
    }
}

fn read_start_library_vcs(app: &mut Signex) -> Task<Message> {
    let mut dirs: Vec<PathBuf> = app
        .library
        .open_libraries
        .iter()
        .filter(|lib| !app.library.is_stock_root(&lib.root))
        // A library-server library has no folder of its own to read.
        .filter(|lib| !app.library.is_server_library_at(&lib.root))
        .filter_map(|lib| library_folder(&lib.root).map(Path::to_path_buf))
        .collect();
    dirs.sort();
    dirs.dedup();
    let state = &mut app.ui_state.start_screen;
    state.library_vcs_generation += 1;
    let generation = state.library_vcs_generation;
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || {
            let tools = ToolsOnPath::find();
            dirs.into_iter()
                .map(|dir| {
                    let vcs = read_library_vcs_state(&dir, has_git_dir(&dir), tools);
                    (dir, vcs)
                })
                .collect::<Vec<_>>()
        }),
        move |result| message(StartScreenMsg::LibraryVcsRead { generation, result }),
    )
}

fn refresh_start_library_vcs(app: &mut Signex) -> Task<Message> {
    if app.start_screen_shown() && app.ui_state.start_screen.page == StartPage::Libraries {
        app.read_start_library_vcs()
    } else {
        Task::none()
    }
}

fn finish_start_library_vcs_read(
    app: &mut Signex,
    generation: u64,
    result: Result<Vec<(PathBuf, LibraryVcsState)>, String>,
) {
    let state = &mut app.ui_state.start_screen;
    if generation != state.library_vcs_generation {
        return;
    }
    match result {
        Ok(states) => state.library_vcs = states.into_iter().collect(),
        Err(reason) => crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::START_LIBRARIES_VCS_READ_FAILED,
                "reason" => reason
            )
            .into_string(),
        ),
    }
}

fn enable_start_library_vcs(app: &mut Signex, path: PathBuf) -> Task<Message> {
    let Some(dir) = library_folder(&path).map(Path::to_path_buf) else {
        return Task::none();
    };
    let off = app.ui_state.start_screen.library_vcs.get(&dir) == Some(&LibraryVcsState::Off);
    if !off || app.library.library_at(&path).is_none() {
        return Task::none();
    }
    app.open_library_vcs_dialog_at(path, dir)
}

fn open_start_library_menu(app: &mut Signex, path: PathBuf) {
    app.close_all_context_menus();
    let (x, y) = app.interaction_state.last_mouse_pos;
    app.interaction_state.start_row_menu = Some(StartRowMenu {
        path,
        kind: StartRowKind::Library,
        x,
        y,
    });
}

fn request_library_removal(app: &mut Signex, path: PathBuf) {
    app.interaction_state.start_row_menu = None;
    if !app.is_removable_library(&path) {
        return;
    }
    let name = app.library.library_label(&path);
    app.document_view.error_notice = Some(ErrorNotice::remove_library_from_signex(&name, &path));
}

fn confirm_library_removal(app: &mut Signex, path: PathBuf) -> Task<Message> {
    let asked = app
        .document_view
        .error_notice
        .as_ref()
        .and_then(|n| n.action.as_ref())
        .is_some_and(|a| matches!(a, NoticeAction::RemoveLibraryFromSignex { .. }));
    if asked {
        app.document_view.close_error_notice();
    }
    if !app.is_removable_library(&path) {
        return Task::none();
    }
    app.ui_state
        .start_screen
        .removing_libraries
        .insert(path.clone());
    app.handle_close_library(path)
}

fn is_removable_library(app: &Signex, path: &Path) -> bool {
    app.library.library_at(path).is_some() && is_removable(app.library.mount_source_for(path, &[]))
}

fn drop_library_removal(app: &mut Signex, root: &Path) {
    app.ui_state.start_screen.removing_libraries.remove(root);
}

fn unregister_removed_libraries(app: &mut Signex, unmounted: &[PathBuf]) -> Task<Message> {
    let removed: Vec<PathBuf> = unmounted
        .iter()
        .filter(|p| app.ui_state.start_screen.removing_libraries.contains(*p))
        .filter(|p| app.library.library_at(p).is_none())
        .cloned()
        .collect();
    for path in &removed {
        app.ui_state.start_screen.removing_libraries.remove(path);
    }
    app.library
        .installed_libraries
        .retain(|p| !removed.contains(p));
    let global: Vec<PathBuf> = removed
        .into_iter()
        .filter(|p| app.library.global_libraries.iter().any(|e| e.path == *p))
        .collect();
    if global.is_empty() {
        return Task::none();
    }
    // Resolved here, not on the worker, so the write goes to the file
    // this update reads (a test's isolated config root included).
    let prefs = global_prefs::prefs_path();
    let folds: Vec<CaseFold> = global.iter().map(|p| app.listed_path_fold(p)).collect();
    Task::perform(
        async move {
            let paths = global.clone();
            let run = move || remove_global_paths(prefs, &global, &folds);
            crate::io_ports::worker::run_job(run)
                .await
                .unwrap_or_else(|e| (None, all_failed(&paths, &e)))
        },
        |(saved, failed)| message(StartScreenMsg::GlobalLibraryUnregistered { saved, failed }),
    )
}

fn finish_global_library_unregister(
    app: &mut Signex,
    saved: Option<Vec<GlobalLibraryEntry>>,
    failed: &[(PathBuf, String)],
) {
    if let Some(saved) = saved {
        app.library.global_libraries = saved;
    }
    if failed.is_empty() {
        return;
    }
    let system: Vec<String> = failed
        .iter()
        .map(|(path, e)| format!("{}: {e}", path.display()))
        .collect();
    tracing::warn!(
        target: "signex::library",
        failed = %system.join("; "),
        "global_libraries.toml save failed (remove library)"
    );
    let detail =
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_GLOBAL_LIBRARIES_STILL_LISTED)
            .arg("count", failed.len());
    app.document_view.error_notice =
        Some(ErrorNotice::save_with_no_open_edits(detail).with_system(system.join("\n")));
}

/// Every one of `paths` failed for the same `reason`.
fn all_failed(paths: &[PathBuf], reason: &str) -> Vec<(PathBuf, String)> {
    paths
        .iter()
        .map(|path| (path.clone(), reason.to_string()))
        .collect()
}

/// Whether the folder `dir` has a `.git` entry (a directory, or the file
/// of a linked worktree). Only a missing one reads off; any other answer,
/// a denied stat included, lets git say what is wrong. Blocking.
fn has_git_dir(dir: &Path) -> bool {
    !matches!(
        std::fs::symlink_metadata(dir.join(".git")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
}

/// Remove every one of `paths` from the `global_libraries.toml` at `prefs`,
/// one locked write each, so a failed one does not keep the others. The list
/// saved by the last write that landed (`None` when none did; it still lists
/// any path whose write failed, as the file does), and each failed path with
/// why. `folds` holds each path's identity rule, in `paths` order. Blocking.
fn remove_global_paths(
    prefs: Option<PathBuf>,
    paths: &[PathBuf],
    folds: &[CaseFold],
) -> (Option<Vec<GlobalLibraryEntry>>, Vec<(PathBuf, String)>) {
    let Some(prefs) = prefs else {
        return (None, all_failed(paths, "no user config dir available"));
    };
    let mut saved = None;
    let mut failed = Vec::new();
    for (path, fold) in paths.iter().zip(folds) {
        match global_prefs::remove_path_at(&prefs, path, *fold) {
            Ok(list) => saved = Some(list),
            Err(e) => failed.push((path.clone(), e)),
        }
    }
    (saved, failed)
}

#[cfg(test)]
#[path = "start_libraries_tests.rs"]
mod tests;
