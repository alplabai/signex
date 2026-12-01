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
        match msg {
            StartScreenMsg::ProjectPinned(path) => {
                self.interaction_state.start_row_menu = None;
                if self.ui_state.pinned_projects.pin(&path) {
                    self.persist_pinned_projects()
                } else {
                    iced::Task::none()
                }
            }
            StartScreenMsg::ProjectUnpinned(path) => {
                self.interaction_state.start_row_menu = None;
                if self.ui_state.pinned_projects.unpin(&path) {
                    self.persist_pinned_projects()
                } else {
                    iced::Task::none()
                }
            }
            StartScreenMsg::RecentProjectClicked(path) => {
                self.interaction_state.start_row_menu = None;
                self.handle_open_recent_project(path)
            }
            StartScreenMsg::PinnedProjectClicked(path) => {
                self.interaction_state.start_row_menu = None;
                self.open_pinned_project(path)
            }
            StartScreenMsg::RowRightClicked(path) => {
                self.close_all_context_menus();
                let (x, y) = self.interaction_state.last_mouse_pos;
                self.interaction_state.start_row_menu = Some(StartRowMenu {
                    path,
                    kind: StartRowKind::Project,
                    x,
                    y,
                });
                iced::Task::none()
            }
            StartScreenMsg::RowMenuDismissed => {
                self.interaction_state.start_row_menu = None;
                iced::Task::none()
            }
            StartScreenMsg::PinsChecked(Ok(missing)) => {
                for path in &missing {
                    self.ui_state.pinned_projects.set_missing(path, true);
                }
                iced::Task::none()
            }
            StartScreenMsg::PinsChecked(Err(reason)) => {
                crate::diagnostics::log_warning(
                    t!(self.ui_state.i18n, ids::START_PIN_CHECK_FAILED, "reason" => reason)
                        .into_string(),
                );
                iced::Task::none()
            }
            StartScreenMsg::RecentChecked(Ok(missing)) => {
                // Only what is still listed: the list may have changed while
                // the check ran.
                let recent = self.ui_state.recent_projects.entries();
                self.ui_state.start_screen.missing_recent = missing
                    .into_iter()
                    .filter(|path| recent.contains(path))
                    .collect();
                iced::Task::none()
            }
            StartScreenMsg::RecentChecked(Err(reason)) => {
                crate::diagnostics::log_warning(
                    t!(self.ui_state.i18n, ids::START_RECENT_CHECK_FAILED, "reason" => reason)
                        .into_string(),
                );
                iced::Task::none()
            }
            StartScreenMsg::PageSelected(page) => {
                self.interaction_state.start_row_menu = None;
                self.ui_state.start_screen.page = page;
                match page {
                    StartPage::Libraries => self.read_start_library_vcs(),
                    StartPage::Projects => self.read_project_counts(),
                    StartPage::Home => iced::Task::none(),
                }
            }
            StartScreenMsg::ProjectFilterChanged(filter) => {
                self.ui_state.start_screen.project_filter = filter;
                iced::Task::none()
            }
            StartScreenMsg::ProjectScopePicked(scope) => {
                self.ui_state.start_screen.project_scope = scope;
                iced::Task::none()
            }
            StartScreenMsg::LibraryFilterChanged(filter) => {
                self.ui_state.start_screen.library_filter = filter;
                iced::Task::none()
            }
            StartScreenMsg::ClockTicked(now) => {
                if self.start_screen_shown() {
                    self.ui_state.start_screen.now = Some(now);
                }
                iced::Task::none()
            }
            StartScreenMsg::LibraryVcsRead { generation, result } => {
                self.finish_start_library_vcs_read(generation, result);
                iced::Task::none()
            }
            StartScreenMsg::LibraryVcsEnableClicked(path) => self.enable_start_library_vcs(path),
            StartScreenMsg::LibraryMenuOpened(path) => {
                self.open_start_library_menu(path);
                iced::Task::none()
            }
            StartScreenMsg::LibraryRemoveRequested(path) => {
                self.request_library_removal(path);
                iced::Task::none()
            }
            StartScreenMsg::LibraryRemoveConfirmed(path) => self.confirm_library_removal(path),
            StartScreenMsg::GlobalLibraryUnregistered { saved, failed } => {
                self.finish_global_library_unregister(saved, &failed);
                iced::Task::none()
            }
            StartScreenMsg::ShowInFolderClicked(path) => self.show_project_in_folder(path),
            StartScreenMsg::FolderShown { path, result } => {
                self.finish_folder_shown(&path, result);
                iced::Task::none()
            }
            StartScreenMsg::CopyPathClicked(path) => self.copy_project_path(&path),
            StartScreenMsg::RemoveFromRecentClicked(path) => self.remove_recent_project(&path),
            StartScreenMsg::LocateClicked(path) => self.locate_project(path, None),
            StartScreenMsg::ProjectLocated { old, located } => {
                self.finish_project_located(old, located)
            }
            StartScreenMsg::LocateCheckFailed { picked, reason } => {
                self.finish_locate_check_failed(&picked, reason);
                iced::Task::none()
            }
            StartScreenMsg::ProjectCountsRead { generation, result } => {
                self.finish_project_counts_read(generation, result);
                iced::Task::none()
            }
            StartScreenMsg::RecentDocumentsRead { project, result } => {
                self.finish_recent_documents_read(project, result);
                iced::Task::none()
            }
            StartScreenMsg::FilterCleared => {
                let state = &mut self.ui_state.start_screen;
                match state.page {
                    StartPage::Projects => state.project_filter.clear(),
                    StartPage::Libraries => state.library_filter.clear(),
                    StartPage::Home => {}
                }
                iced::Task::none()
            }
        }
    }

    /// Check which pins are missing on disk on a blocking worker; the
    /// answer comes back as [`StartScreenMsg::PinsChecked`]. Boot runs it
    /// once, so no pin is stat-ed on the UI thread.
    pub fn check_pinned_projects(&self) -> iced::Task<Message> {
        let paths = self.ui_state.pinned_projects.entries().to_vec();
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

    /// Check which recent projects are missing on disk on a blocking worker,
    /// as the pins are checked (#2696); the answer comes back as
    /// [`StartScreenMsg::RecentChecked`]. Boot runs it once.
    pub fn check_recent_projects(&self) -> iced::Task<Message> {
        let paths = self.ui_state.recent_projects.entries().to_vec();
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

    /// Open a pinned project through the File ▸ Open path. One whose file
    /// is gone stays pinned, is shown as missing with Remove, and a warning
    /// goes to Messages; any other refusal is reported as File ▸ Open
    /// reports it. One that opens is shown as present again.
    fn open_pinned_project(&mut self, path: PathBuf) -> iced::Task<Message> {
        self.interaction_state.editing_text = None;
        self.interaction_state.context_menu = None;
        match self.open_document_path(path.clone()) {
            Ok(task) => {
                self.ui_state.pinned_projects.set_missing(&path, false);
                task
            }
            Err(error) if is_not_found(&error) => {
                self.ui_state.pinned_projects.set_missing(&path, true);
                crate::diagnostics::log_warning(
                    t!(
                        self.ui_state.i18n,
                        ids::START_PIN_MISSING_WARNING,
                        "path" => path.display().to_string()
                    )
                    .into_string(),
                );
                iced::Task::none()
            }
            Err(error) => {
                self.report_refused_open(&error);
                iced::Task::none()
            }
        }
    }

    /// Clear a row menu left open after the Start screen went away (a
    /// project or tab opened by any route), so it never comes back or takes
    /// an Esc, and send the screen back to Home, unfiltered, for the next
    /// time it shows. Run from `finish_update`.
    pub(crate) fn drop_start_row_menu_off_screen(&mut self) {
        if self.start_screen_shown() {
            return;
        }
        self.interaction_state.start_row_menu = None;
        if !self.ui_state.start_screen.is_home() {
            self.ui_state.start_screen.go_home();
        }
    }

    /// Stamp the Start screen's clock when the screen shows without one, and
    /// drop it while the screen is off, so `view` reads the time from the
    /// Model. Run after every message, so no route that brings the screen
    /// back (a tab menu, a menu command, a project close) leaves it unset.
    pub(crate) fn sync_start_screen_clock(&mut self) {
        let shown = self.start_screen_shown();
        let clock = &mut self.ui_state.start_screen.now;
        if !shown {
            *clock = None;
        } else if clock.is_none() {
            *clock = Some(chrono::Utc::now());
        }
    }

    /// The Start screen is what the main window's centre shows: no project
    /// is active and no tab is open.
    pub(crate) fn start_screen_shown(&self) -> bool {
        self.document_state.active_project.is_none() && self.document_state.tabs.is_empty()
    }

    /// A project was renamed or moved: its pin follows it, in place. The new
    /// path is spelled as the recent list spells it (canonical), because the
    /// recent list re-spells it the same way in this handler; pinning it
    /// as given would let the two spellings differ and show it twice.
    pub(super) fn replace_pinned_project(&mut self, old: &Path, new: &Path) -> iced::Task<Message> {
        let new = crate::recent_projects::RecentProjects::spelling_of(new);
        if self.ui_state.pinned_projects.replace(old, &new) {
            self.persist_pinned_projects()
        } else {
            iced::Task::none()
        }
    }

    /// The `Task` that writes the pinned list to `prefs.json` off the UI
    /// thread, as the recent list is written (#1351), and prunes the
    /// previews of the projects no longer listed (#2694).
    fn persist_pinned_projects(&self) -> iced::Task<Message> {
        let entries: Vec<_> = self.ui_state.pinned_projects.entries().to_vec();
        let write = crate::fonts::background_pref_write("pinned_projects", move || {
            crate::fonts::write_pinned_projects(&entries)
        });
        iced::Task::batch([write, self.prune_project_thumbnails()])
    }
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
