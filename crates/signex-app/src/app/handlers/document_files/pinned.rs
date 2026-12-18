//! Start screen project rows (#2305): pin and unpin a project, open a pinned
//! one, and the row's right-click menu. The Libraries page's own actions
//! (#2591, #2592) are in `app/dispatch/library/start_libraries.rs`.

use std::path::{Path, PathBuf};

use signex_i18n::{ids, t};

use super::super::super::*;
use crate::start_screen::{StartPage, StartRowKind, StartRowMenu, StartScreenMsg};

impl Signex {
    /// Route a Start screen row event. Exhaustive: a new event is a compile
    /// error until it is routed.
    pub(crate) fn dispatch_start_screen_message(
        &mut self,
        msg: StartScreenMsg,
    ) -> iced::Task<Message> {
        dispatch_start_screen_message(self, msg)
    }

    /// Check which pins are missing on disk on a blocking worker; the
    /// answer comes back as [`StartScreenMsg::PinsChecked`]. Boot runs it
    /// once, so no pin is stat-ed on the UI thread.
    pub fn check_pinned_projects(&self) -> iced::Task<Message> {
        check_pinned_projects(self)
    }

    /// Check which recent projects are missing on disk on a blocking worker,
    /// as the pins are checked (#2696); the answer comes back as
    /// [`StartScreenMsg::RecentChecked`]. Boot runs it once.
    pub fn check_recent_projects(&self) -> iced::Task<Message> {
        check_recent_projects(self)
    }

    /// Open a pinned project through the File ▸ Open path. One whose file
    /// is gone stays pinned, is shown as missing with Remove, and a warning
    /// goes to Messages; any other refusal is reported as File ▸ Open
    /// reports it. One that opens is shown as present again.
    fn open_pinned_project(&mut self, path: PathBuf) -> iced::Task<Message> {
        open_pinned_project(self, path)
    }

    /// Clear a row menu left open after the Start screen went away (a
    /// project or tab opened by any route), so it never comes back or takes
    /// an Esc, and send the screen back to Home, unfiltered, for the next
    /// time it shows. Run from `finish_update`.
    pub(crate) fn drop_start_row_menu_off_screen(&mut self) {
        drop_start_row_menu_off_screen(self)
    }

    /// Stamp the Start screen's clock when the screen shows without one, and
    /// drop it while the screen is off, so `view` reads the time from the
    /// Model. Run after every message, so no route that brings the screen
    /// back (a tab menu, a menu command, a project close) leaves it unset.
    pub(crate) fn sync_start_screen_clock(&mut self) {
        sync_start_screen_clock(self)
    }

    /// The Start screen is what the main window's centre shows: no project
    /// is active and no tab is open.
    pub(crate) fn start_screen_shown(&self) -> bool {
        start_screen_shown(self)
    }

    /// A project was renamed or moved: its pin follows it, in place. `listed`
    /// is the new path spelled as the recent list spells it
    /// (`RecentProjects::spelling_of`), so the two lists never show it under
    /// two spellings.
    pub(super) fn replace_pinned_project(
        &mut self,
        old: &Path,
        listed: &Path,
    ) -> iced::Task<Message> {
        replace_pinned_project(self, old, listed)
    }

    /// The `Task` that writes the pinned list to `prefs.json` off the UI
    /// thread, as the recent list is written (#1351), and prunes the
    /// previews of the projects no longer listed (#2694).
    fn persist_pinned_projects(&self) -> iced::Task<Message> {
        persist_pinned_projects(self)
    }
}

fn dispatch_start_screen_message(app: &mut Signex, msg: StartScreenMsg) -> iced::Task<Message> {
    match msg {
        StartScreenMsg::ProjectPinned(path) => {
            app.interaction_state.start_row_menu = None;
            if app.ui_state.pinned_projects.pin(&path) {
                app.persist_pinned_projects()
            } else {
                iced::Task::none()
            }
        }
        StartScreenMsg::ProjectUnpinned(path) => {
            app.interaction_state.start_row_menu = None;
            if app.ui_state.pinned_projects.unpin(&path) {
                app.persist_pinned_projects()
            } else {
                iced::Task::none()
            }
        }
        StartScreenMsg::RecentProjectClicked(path) => {
            app.interaction_state.start_row_menu = None;
            app.handle_open_recent_project(path)
        }
        StartScreenMsg::PinnedProjectClicked(path) => {
            app.interaction_state.start_row_menu = None;
            app.open_pinned_project(path)
        }
        StartScreenMsg::RowRightClicked(path) => {
            app.close_all_context_menus();
            let (x, y) = app.interaction_state.last_mouse_pos;
            app.interaction_state.start_row_menu = Some(StartRowMenu {
                path,
                kind: StartRowKind::Project,
                x,
                y,
            });
            iced::Task::none()
        }
        StartScreenMsg::RowMenuDismissed => {
            app.interaction_state.start_row_menu = None;
            iced::Task::none()
        }
        StartScreenMsg::PinsChecked(Ok(missing)) => {
            for path in &missing {
                app.ui_state.pinned_projects.set_missing(path, true);
            }
            iced::Task::none()
        }
        StartScreenMsg::PinsChecked(Err(reason)) => {
            crate::diagnostics::log_warning(
                t!(app.ui_state.i18n, ids::START_PIN_CHECK_FAILED, "reason" => reason)
                    .into_string(),
            );
            iced::Task::none()
        }
        StartScreenMsg::RecentChecked(Ok(missing)) => {
            // Only what is still listed: the list may have changed while
            // the check ran.
            let recent = app.ui_state.recent_projects.entries();
            app.ui_state.start_screen.missing_recent = missing
                .into_iter()
                .filter(|path| recent.contains(path))
                .collect();
            iced::Task::none()
        }
        StartScreenMsg::RecentChecked(Err(reason)) => {
            crate::diagnostics::log_warning(
                t!(app.ui_state.i18n, ids::START_RECENT_CHECK_FAILED, "reason" => reason)
                    .into_string(),
            );
            iced::Task::none()
        }
        StartScreenMsg::PageSelected(page) => {
            app.interaction_state.start_row_menu = None;
            app.ui_state.start_screen.page = page;
            match page {
                StartPage::Libraries => app.read_start_library_vcs(),
                StartPage::Projects => app.read_project_counts(),
                StartPage::Home => iced::Task::none(),
            }
        }
        StartScreenMsg::ProjectFilterChanged(filter) => {
            app.ui_state.start_screen.project_filter = filter;
            iced::Task::none()
        }
        StartScreenMsg::ProjectScopePicked(scope) => {
            app.ui_state.start_screen.project_scope = scope;
            iced::Task::none()
        }
        StartScreenMsg::LibraryFilterChanged(filter) => {
            app.ui_state.start_screen.library_filter = filter;
            iced::Task::none()
        }
        StartScreenMsg::ClockTicked(now) => {
            if app.start_screen_shown() {
                app.ui_state.start_screen.now = Some(now);
            }
            iced::Task::none()
        }
        StartScreenMsg::LibraryVcsRead { generation, result } => {
            app.finish_start_library_vcs_read(generation, result);
            iced::Task::none()
        }
        StartScreenMsg::LibraryVcsEnableClicked(path) => app.enable_start_library_vcs(path),
        StartScreenMsg::LibraryMenuOpened(path) => {
            app.open_start_library_menu(path);
            iced::Task::none()
        }
        StartScreenMsg::LibraryRemoveRequested(path) => {
            app.request_library_removal(path);
            iced::Task::none()
        }
        StartScreenMsg::LibraryRemoveConfirmed(path) => app.confirm_library_removal(path),
        StartScreenMsg::GlobalLibraryUnregistered { saved, failed } => {
            app.finish_global_library_unregister(saved, &failed);
            iced::Task::none()
        }
        StartScreenMsg::ShowInFolderClicked(path) => app.show_project_in_folder(path),
        StartScreenMsg::FolderShown { path, result } => {
            app.finish_folder_shown(&path, result);
            iced::Task::none()
        }
        StartScreenMsg::CopyPathClicked(path) => app.copy_project_path(&path),
        StartScreenMsg::RemoveFromRecentClicked(path) => app.remove_recent_project(&path),
        StartScreenMsg::LocateClicked(path) => app.locate_project(path, None),
        StartScreenMsg::ProjectLocated { old, located } => app.finish_project_located(old, located),
        StartScreenMsg::LocateCheckFailed { picked, reason } => {
            app.finish_locate_check_failed(&picked, reason);
            iced::Task::none()
        }
        StartScreenMsg::ProjectCountsRead { generation, result } => {
            app.finish_project_counts_read(generation, result);
            iced::Task::none()
        }
        StartScreenMsg::RecentDocumentsRead { project, result } => {
            app.finish_recent_documents_read(project, result);
            iced::Task::none()
        }
        StartScreenMsg::FilterCleared => {
            let state = &mut app.ui_state.start_screen;
            match state.page {
                StartPage::Projects => state.project_filter.clear(),
                StartPage::Libraries => state.library_filter.clear(),
                StartPage::Home => {}
            }
            iced::Task::none()
        }
    }
}

fn check_pinned_projects(app: &Signex) -> iced::Task<Message> {
    let paths = app.ui_state.pinned_projects.entries().to_vec();
    if paths.is_empty() {
        return iced::Task::none();
    }
    iced::Task::perform(
        crate::app::path_op_jobs::run_blocking(move || {
            crate::pinned_projects::missing_files(paths)
        }),
        |result| crate::start_screen::message(StartScreenMsg::PinsChecked(result)),
    )
}

fn check_recent_projects(app: &Signex) -> iced::Task<Message> {
    let paths = app.ui_state.recent_projects.entries().to_vec();
    if paths.is_empty() {
        return iced::Task::none();
    }
    iced::Task::perform(
        crate::app::path_op_jobs::run_blocking(move || {
            crate::pinned_projects::missing_files(paths)
        }),
        |result| crate::start_screen::message(StartScreenMsg::RecentChecked(result)),
    )
}

fn open_pinned_project(app: &mut Signex, path: PathBuf) -> iced::Task<Message> {
    app.interaction_state.editing_text = None;
    app.interaction_state.context_menu = None;
    match app.open_document_path(path.clone()) {
        Ok(task) => {
            app.ui_state.pinned_projects.set_missing(&path, false);
            task
        }
        Err(error) if is_not_found(&error) => {
            app.ui_state.pinned_projects.set_missing(&path, true);
            crate::diagnostics::log_warning(
                t!(
                    app.ui_state.i18n,
                    ids::START_PIN_MISSING_WARNING,
                    "path" => path.display().to_string()
                )
                .into_string(),
            );
            iced::Task::none()
        }
        Err(error) => {
            app.report_refused_open(&error);
            iced::Task::none()
        }
    }
}

fn drop_start_row_menu_off_screen(app: &mut Signex) {
    if app.start_screen_shown() {
        return;
    }
    app.interaction_state.start_row_menu = None;
    if !app.ui_state.start_screen.is_home() {
        app.ui_state.start_screen.go_home();
    }
}

fn sync_start_screen_clock(app: &mut Signex) {
    let shown = app.start_screen_shown();
    let clock = &mut app.ui_state.start_screen.now;
    if !shown {
        *clock = None;
    } else if clock.is_none() {
        *clock = Some(chrono::Utc::now());
    }
}

fn start_screen_shown(app: &Signex) -> bool {
    app.document_state.active_project.is_none() && app.document_state.tabs.is_empty()
}

fn replace_pinned_project(app: &mut Signex, old: &Path, listed: &Path) -> iced::Task<Message> {
    if app.ui_state.pinned_projects.replace(old, listed) {
        app.persist_pinned_projects()
    } else {
        iced::Task::none()
    }
}

fn persist_pinned_projects(app: &Signex) -> iced::Task<Message> {
    let entries: Vec<_> = app.ui_state.pinned_projects.entries().to_vec();
    let write = crate::fonts::background_pref_write("pinned_projects", move || {
        crate::fonts::write_pinned_projects(&entries)
    });
    iced::Task::batch([write, app.prune_project_thumbnails()])
}

/// Whether an open failed because the file is not there.
fn is_not_found(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            || matches!(
                cause.downcast_ref::<signex_types::project::ProjectError>(),
                Some(signex_types::project::ProjectError::NotFound(_))
            )
    })
}
