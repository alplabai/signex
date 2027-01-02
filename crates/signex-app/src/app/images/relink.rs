//! Relink and Replace (#1116, mockup row 204). Relink… points every image
//! that names one file, on every sheet of the project, at another file;
//! Replace… points one image at another file. Either is one undo step
//! (`write_sheets_as_group`): a closed sheet is changed in a tabless engine
//! and left unsaved, nothing is written to disk but the picked file's copy
//! into `assets/images/` when a changed sheet is saved. The Properties
//! buttons read the picked file and the project's closed sheets in a
//! `Task`; `relink_image` reads them as an edit's reads. Both are planned in
//! the core (`state/commands/image_files.rs`) and end in
//! [`Signex::run_relink`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use serde_json::Value;
use signex_i18n::{ids, t};
use signex_types::image_asset::{ImageReadError, PickedImage};

use super::ImagesMsg;
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal};
use crate::app::state::commands::image_files::{
    ProjectSheets, RelinkPlan, RelinkScope, relink_commands,
};
use crate::app::{Message, Signex, UndoGroupKind};

/// What a Properties Relink… or Replace… read off the UI thread.
#[derive(Debug, Clone)]
pub struct RelinkRead {
    pub picked: Result<Arc<PickedImage>, ImageReadError>,
    /// The project's sheets; `None` for a loose sheet or a Replace.
    pub project: Option<Arc<ProjectSheets>>,
}

pub(super) fn refusal_text(refusal: SheetWriteRefusal) -> String {
    match refusal {
        SheetWriteRefusal::Busy(path) => format!("{} is being saved or moved", path.display()),
        SheetWriteRefusal::ReadOnly(path) => format!("{} opens read-only", path.display()),
        SheetWriteRefusal::NotLoaded(path) => format!("{} could not be loaded", path.display()),
        SheetWriteRefusal::NotChanged(path) => format!("{} refused the change", path.display()),
    }
}

impl Signex {
    /// Run `plan` as one undo step across its sheets and answer it: how many
    /// images and which sheets changed.
    pub(crate) fn run_relink(&mut self, plan: RelinkPlan) -> Result<Value, String> {
        run_relink(self, plan)
    }

    /// Relink… or Replace… was pressed in Properties: ask for the file.
    pub(super) fn relink_dialog(&mut self, scope: RelinkScope) -> Task<Message> {
        relink_dialog(self, scope)
    }

    /// The relink file was picked: read and check it, and for Relink… the
    /// project's closed sheets, off the UI thread.
    pub(super) fn relink_picked(
        &mut self,
        scope: RelinkScope,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        relink_picked(self, scope, path)
    }

    /// The relink's reads landed: relink, unless the sheet changed or is
    /// gone in between; say the outcome in Messages.
    pub(super) fn relink_read(
        &mut self,
        scope: &RelinkScope,
        target: &Path,
        revision: Option<u64>,
        read: RelinkRead,
    ) {
        relink_read(self, scope, target, revision, read)
    }
}

fn run_relink(app: &mut Signex, plan: RelinkPlan) -> Result<Value, String> {
    let RelinkPlan {
        target: _,
        scope,
        picked,
        sheets,
        loaded,
        answer,
    } = plan;
    let write = SheetWrite {
        label: "relink_image",
        outcome: "relinked",
        kind: UndoGroupKind::ImageRelink,
        loaded: &loaded,
    };
    let edits: BTreeMap<PathBuf, ()> = sheets.into_iter().map(|sheet| (sheet, ())).collect();
    let relinked_to = Arc::clone(&picked);
    app.write_sheets_as_group(&write, edits, move |sheet, _| {
        relink_commands(sheet, &scope, &relinked_to)
    })
    .map_err(refusal_text)?;
    app.document_state.note_image_copy(&picked);
    app.ui_state.image_cache.retry_missing();
    Ok(answer)
}

fn relink_dialog(app: &mut Signex, scope: RelinkScope) -> Task<Message> {
    if app.image_target().is_none() {
        return Task::none();
    }
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::IMAGES_RELINK_TITLE)
        .filter_in(i18n, ids::IMAGES_FILTER, super::place::IMAGE_EXTENSIONS)
        .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
    Task::perform(dialog.pick_file(), move |path| {
        ImagesMsg::RelinkPicked {
            scope: scope.clone(),
            path,
        }
        .into()
    })
}

fn relink_picked(app: &mut Signex, scope: RelinkScope, path: Option<PathBuf>) -> Task<Message> {
    let Some(path) = path else {
        return Task::none();
    };
    let Some(target) = app.image_target() else {
        return Task::none();
    };
    let root = app.image_root(&target);
    let pending = app.pending_image_names(&root);
    let project = match scope {
        RelinkScope::File(_) => app.project_read_of(&target),
        RelinkScope::Image(_) => None,
    };
    let revision = app
        .document_state
        .engines
        .get(&target)
        .map(signex_engine::Engine::revision);
    Task::perform(
        async move {
            let job = move || {
                let picked = super::read::read_picked_image(&path, &root, &pending).map(Arc::new);
                let project = project.map(|read| Arc::new(read.assemble().sheets));
                RelinkRead { picked, project }
            };
            crate::io_ports::worker::run_job(job)
                .await
                .unwrap_or_else(|error| RelinkRead {
                    picked: Err(ImageReadError::Unreadable(error.to_string())),
                    project: None,
                })
        },
        move |read| {
            ImagesMsg::RelinkRead {
                scope: scope.clone(),
                target: target.clone(),
                revision,
                read: Box::new(read),
            }
            .into()
        },
    )
}

fn relink_read(
    app: &mut Signex,
    scope: &RelinkScope,
    target: &Path,
    revision: Option<u64>,
    read: RelinkRead,
) {
    let now = app
        .document_state
        .engines
        .get(target)
        .map(signex_engine::Engine::revision);
    if now.is_none() || now != revision {
        crate::diagnostics::log_info(t!(app.ui_state.i18n, ids::IMAGES_CANCELLED).into_string());
        return;
    }
    let i18n = std::sync::Arc::clone(&app.ui_state.i18n);
    let picked = match read.picked {
        Ok(picked) => picked,
        Err(error) => {
            let reason = super::read_error_text(&i18n, &error);
            crate::diagnostics::log_warning(
                t!(i18n, ids::IMAGES_RELINK_FAILED, "reason" => reason).into_string(),
            );
            return;
        }
    };
    let (scope, project) = (scope.clone(), read.project.as_deref());
    let planned = (app.document_state).plan_relink(target, scope, Arc::clone(&picked), project);
    match planned.and_then(|plan| app.run_relink(plan)) {
        Ok(answer) => {
            let count = answer["relinked"].as_u64().unwrap_or(0);
            crate::diagnostics::log_info(
                t!(i18n, ids::IMAGES_RELINKED, "count" => count, "file" => picked.file.as_str())
                    .into_string(),
            );
        }
        Err(reason) => crate::diagnostics::log_warning(
            t!(i18n, ids::IMAGES_RELINK_FAILED, "reason" => reason).into_string(),
        ),
    }
}
