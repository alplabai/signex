//! The folders a headless run was given: its project folder and each
//! `--allow-path`, as the runner judges a path (links followed, `..`
//! resolved). A command client of the run reads no library outside them,
//! and the project walks its answers are built from read no sheet outside
//! them. A desktop session and an attached run have none. Rules:
//! `docs/CLI.md`, "Only this run's folders are shown".

use std::path::{Path, PathBuf};

pub(crate) use crate::app::core::run_folders::RunFolders;
use crate::app::project_sheets::{
    OpenSheets, ProjectSheetSet, assemble_project_sheets_guarded_from,
    assemble_project_sheets_quiet_from,
};
use crate::app::state::scope::CaseFold;
use crate::app::{Message, Signex};

impl Signex {
    /// The folders a headless run was given; `None` in the window and in an
    /// attached run.
    pub(crate) fn run_folders(&self) -> Option<&RunFolders> {
        run_folders(self)
    }

    /// Mount `paths` off the UI thread; in a headless run each preparing
    /// worker also judges its library against the run's folders.
    pub(crate) fn spawn_library_mounts(&self, paths: Vec<PathBuf>) -> iced::Task<Message> {
        spawn_library_mounts(self, paths)
    }
}

fn run_folders(app: &Signex) -> Option<&RunFolders> {
    app.library.run_scope.folders()
}

fn spawn_library_mounts(app: &Signex, paths: Vec<PathBuf>) -> iced::Task<Message> {
    let run = app.run_folders().cloned();
    crate::library::mount::spawn_pending_mounts_for(paths, run)
}

/// Why the sheet at `path`, which the project lists, is not read.
pub(crate) fn outside_sheet(path: &Path) -> String {
    let folder = path.parent().unwrap_or(path);
    format!(
        "{} is outside the folders this run was given; give its folder with `--allow-path {}`",
        path.display(),
        folder.display()
    )
}

/// [`assemble_project_sheets_quiet_from`] for an answer to a command client:
/// in a headless run a sheet outside its folders is neither taken as held
/// nor read from disk, and is unreadable with why. Without `run` (a desktop
/// session, an attached run) the walk is the quiet one, unchanged.
pub(crate) fn assemble_project_sheets_for_run(
    open: &OpenSheets,
    pages: &[PathBuf],
    root: &Path,
    fold: CaseFold,
    run: Option<&RunFolders>,
) -> ProjectSheetSet {
    let Some(run) = run else {
        return assemble_project_sheets_quiet_from(open, pages, root, fold);
    };
    let held = open_sheets_inside_run(open, run);
    let guard = |path: &Path| {
        if run.holds(path) {
            Ok(())
        } else {
            Err(outside_sheet(path))
        }
    };
    assemble_project_sheets_guarded_from(&held, pages, root, fold, &guard)
}

/// The open sheets inside `run`'s folders, which a walk may take as held: an
/// open sheet outside them is left out, so the walk refuses it. Reads the
/// disk.
pub(crate) fn open_sheets_inside_run(open: &OpenSheets, run: &RunFolders) -> OpenSheets {
    (open.iter())
        .filter(|(path, _)| run.holds(path))
        .map(|(path, sheet)| (path.clone(), sheet.clone()))
        .collect()
}

/// The first sheet [`assemble_project_sheets_for_run`] left out of `set`
/// because it is outside `run`'s folders, with why. Reads the disk.
pub(crate) fn sheet_outside_run(set: &ProjectSheetSet, run: &RunFolders) -> Option<String> {
    let mut unread = set.unreadable.iter().map(|(path, _)| path);
    unread
        .find(|path| !run.holds(path))
        .map(|path| outside_sheet(path))
}
