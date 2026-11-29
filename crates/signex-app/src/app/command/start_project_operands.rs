//! The Start screen project row commands (#2696, mockup row 3). Each runs
//! the method its row menu pick runs, for the recent or pinned project
//! `path` names (as the lists spell it), and answers what it did or
//! started:
//!
//! - `show_project_in_folder path=..`: the paths; in a window the file
//!   manager shows the file too, a headless run launches nothing.
//! - `copy_project_path path=..`: the path, put on the clipboard.
//! - `remove_recent_project path=..`: the project leaves the recent list; a
//!   pin stays.
//! - `locate_project path=.. [located=..]`: the project follows the
//!   `.snxprj` it moved to, checked off the UI thread. Without `located` a
//!   window asks for the file; a headless run needs it.

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::json;
use signex_i18n::{Translatable, ids};

use super::library_dialog_operands::{needs, path, refuse};
use super::{CommandArgs, CommandOutcome};
use crate::app::{Message, Signex};
use crate::io_ports::{Opener, Picker};

type Ran = (CommandOutcome, Task<Message>);

fn not_listed(project: &Path) -> Ran {
    refuse(
        Translatable::new(ids::START_PROJECT_NOT_LISTED)
            .arg("path", project.display().to_string()),
    )
}

/// The recent or pinned project `path` names, or the refusal.
fn listed(app: &Signex, args: &CommandArgs, command: &str) -> Result<PathBuf, Ran> {
    let Some(project) = path(args, "path") else {
        return Err(needs(command, "path"));
    };
    if app.is_listed_project(&project) {
        Ok(project)
    } else {
        Err(not_listed(&project))
    }
}

/// `show_project_in_folder path=..`.
pub(super) fn show_project_in_folder(app: &mut Signex, args: &CommandArgs) -> Ran {
    let project = match listed(app, args, "show_project_in_folder") {
        Ok(project) => project,
        Err(ran) => return ran,
    };
    let shown = app.ui_state.io.opener == Opener::Native;
    let folder = project.parent().map(Path::to_path_buf).unwrap_or_default();
    let answer = json!({ "path": project, "folder": folder, "shown": shown });
    let task = if shown {
        app.show_project_in_folder(project)
    } else {
        Task::none()
    };
    (CommandOutcome::Answered(answer), task)
}

/// `copy_project_path path=..`.
pub(super) fn copy_project_path(app: &mut Signex, args: &CommandArgs) -> Ran {
    let project = match listed(app, args, "copy_project_path") {
        Ok(project) => project,
        Err(ran) => return ran,
    };
    let task = app.copy_project_path(&project);
    let answer = json!({ "path": project, "copied": true });
    (CommandOutcome::Answered(answer), task)
}

/// `remove_recent_project path=..`: the project must be on the recent list.
pub(super) fn remove_recent_project(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(project) = path(args, "path") else {
        return needs("remove_recent_project", "path");
    };
    let is_recent = app
        .ui_state
        .recent_projects
        .entries()
        .iter()
        .any(|entry| *entry == project);
    if !is_recent {
        return not_listed(&project);
    }
    let task = app.remove_recent_project(&project);
    let answer = json!({ "path": project, "removed": true });
    (CommandOutcome::Answered(answer), task)
}

/// `locate_project path=.. [located=..]`: answers what was started; the
/// lists change when the check lands.
pub(super) fn locate_project(app: &mut Signex, args: &CommandArgs) -> Ran {
    let project = match listed(app, args, "locate_project") {
        Ok(project) => project,
        Err(ran) => return ran,
    };
    let located = path(args, "located");
    let headless = matches!(app.ui_state.io.picker, Picker::Headless(_));
    if located.is_none() && headless {
        return needs("locate_project", "located");
    }
    let task = app.locate_project(project.clone(), located.clone());
    let answer = json!({ "path": project, "located": located, "started": true });
    (CommandOutcome::Answered(answer), task)
}
