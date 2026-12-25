//! Start screen project row actions (#2696, mockup row 3): Show in Folder,
//! Copy Path, Remove from Recent and Locate…. The row menu and the catalog
//! commands (`show_project_in_folder`, `copy_project_path`,
//! `remove_recent_project`, `locate_project`) run the same methods here.

use std::path::{Path, PathBuf};

use signex_i18n::{ids, t};

use super::super::super::*;
use crate::start_screen::{StartScreenMsg, message};

impl Signex {
    /// Whether `path` is a recent or pinned project, as the lists spell it.
    pub(crate) fn is_listed_project(&self, path: &Path) -> bool {
        is_listed_project(self, path)
    }

    /// Show the project file `path` in the file manager. The launch blocks,
    /// so it runs off the UI thread; a failure is said in Messages.
    pub(crate) fn show_project_in_folder(&mut self, path: PathBuf) -> iced::Task<Message> {
        show_project_in_folder(self, path)
    }

    /// The file manager launch for `path` finished.
    pub(crate) fn finish_folder_shown(&self, path: &Path, result: Result<(), String>) {
        finish_folder_shown(self, path, result)
    }

    /// Put the project file `path`'s path on the clipboard.
    pub(crate) fn copy_project_path(&mut self, path: &Path) -> iced::Task<Message> {
        copy_project_path(self, path)
    }

    /// Take `path` off the recent list and save the list; a pin stays.
    pub(crate) fn remove_recent_project(&mut self, path: &Path) -> iced::Task<Message> {
        remove_recent_project(self, path)
    }

    /// Locate… on the listed project `old`: the file it moved to is
    /// `located`, or picked in a dialog when `None`, and is checked off the
    /// UI thread; the answer comes back as [`StartScreenMsg::ProjectLocated`],
    /// or [`StartScreenMsg::LocateCheckFailed`] when the check's worker died.
    pub(crate) fn locate_project(
        &mut self,
        old: PathBuf,
        located: Option<PathBuf>,
    ) -> iced::Task<Message> {
        locate_project(self, old, located)
    }

    /// Locate…'s check of `picked` could not run: said in Messages, nothing
    /// changes.
    pub(crate) fn finish_locate_check_failed(&self, picked: &Path, reason: String) {
        finish_locate_check_failed(self, picked, reason)
    }

    /// Locate…'s answer: the listed project `old` follows the file, in
    /// place, in the pinned and recent lists, as a renamed project does; its
    /// preview kept this session follows too. A pick that is not a project
    /// file is said in Messages; a cancelled dialog does nothing.
    pub(crate) fn finish_project_located(
        &mut self,
        old: PathBuf,
        located: Option<Result<PathBuf, PathBuf>>,
    ) -> iced::Task<Message> {
        finish_project_located(self, old, located)
    }
}

fn is_listed_project(app: &Signex, path: &Path) -> bool {
    app.ui_state
        .recent_projects
        .entries()
        .iter()
        .any(|entry| entry == path)
        || app.ui_state.pinned_projects.contains(path)
}

fn show_project_in_folder(app: &mut Signex, path: PathBuf) -> iced::Task<Message> {
    app.interaction_state.start_row_menu = None;
    let opener = app.ui_state.io.opener;
    iced::Task::perform(
        async move {
            let shown = path.clone();
            let result = crate::io_ports::worker::run_job(move || {
                opener.reveal(&shown).map_err(|error| error.to_string())
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            (path, result)
        },
        |(path, result)| message(StartScreenMsg::FolderShown { path, result }),
    )
}

fn finish_folder_shown(app: &Signex, path: &Path, result: Result<(), String>) {
    if let Err(reason) = result {
        // Whole: the reason follows the full path (#3489).
        crate::diagnostics::log_worded_warning(
            t!(
                app.ui_state.i18n,
                ids::START_FOLDER_FAILED,
                "path" => path.display().to_string(),
                "reason" => reason
            )
            .into_string(),
        );
    }
}

fn copy_project_path(app: &mut Signex, path: &Path) -> iced::Task<Message> {
    app.interaction_state.start_row_menu = None;
    iced::clipboard::write(path.display().to_string()).discard()
}

fn remove_recent_project(app: &mut Signex, path: &Path) -> iced::Task<Message> {
    app.interaction_state.start_row_menu = None;
    if app.ui_state.recent_projects.remove(path) {
        app.persist_recent_projects()
    } else {
        iced::Task::none()
    }
}

fn locate_project(app: &mut Signex, old: PathBuf, located: Option<PathBuf>) -> iced::Task<Message> {
    app.interaction_state.start_row_menu = None;
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_LOCATE_PROJECT)
        .filter_in(i18n, ids::FILE_FILTER_PROJECT, &["snxprj"]);
    iced::Task::perform(
        async move {
            let picked = match located {
                Some(path) => Some(path),
                None => dialog.pick_file().await,
            };
            let Some(picked) = picked else {
                return StartScreenMsg::ProjectLocated { old, located: None };
            };
            let checked = picked.clone();
            // ast-grep-ignore: no-raw-blocking-spawn (located_project does file IO itself; census edit rule)
            match tokio::task::spawn_blocking(move || located_project(checked)).await {
                Ok(located) => StartScreenMsg::ProjectLocated {
                    old,
                    located: Some(located),
                },
                Err(error) => StartScreenMsg::LocateCheckFailed {
                    picked,
                    reason: error.to_string(),
                },
            }
        },
        message,
    )
}

fn finish_locate_check_failed(app: &Signex, picked: &Path, reason: String) {
    crate::diagnostics::log_warning(
        t!(
            app.ui_state.i18n,
            ids::START_LOCATE_FAILED,
            "path" => picked.display().to_string(),
            "reason" => reason
        )
        .into_string(),
    );
}

fn finish_project_located(
    app: &mut Signex,
    old: PathBuf,
    located: Option<Result<PathBuf, PathBuf>>,
) -> iced::Task<Message> {
    match located {
        None => iced::Task::none(),
        Some(Err(picked)) => {
            crate::diagnostics::log_warning(
                t!(
                    app.ui_state.i18n,
                    ids::START_LOCATE_NOT_PROJECT,
                    "path" => picked.display().to_string()
                )
                .into_string(),
            );
            iced::Task::none()
        }
        // A list changed while the dialog was up and no longer holds it.
        Some(Ok(_)) if !app.is_listed_project(&old) => iced::Task::none(),
        Some(Ok(new)) => {
            let lists = app.replace_recent_project(&old, &new);
            let counts = app.refresh_project_counts();
            iced::Task::batch([lists, counts])
        }
    }
}

/// The project file Locate… picked, as the recent and pinned lists spell it,
/// or the pick itself when it is not a `.snxprj` file on disk. Blocking.
fn located_project(picked: PathBuf) -> Result<PathBuf, PathBuf> {
    let is_project = picked
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snxprj"));
    if is_project && picked.is_file() {
        Ok(crate::recent_projects::RecentProjects::spelling_of(&picked))
    } else {
        Err(picked)
    }
}
