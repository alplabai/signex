//! The footprint tab's STEP model flow (#3132): the file dialog, the read off
//! the UI thread and the refusals, then the embed through
//! `step_attach::attach_to_editor` as one undo step.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_library::{MAX_MODEL_BYTES, StepFileRefusal};

use super::step_file_read::read_step_file_to_attach;
use uuid::Uuid;

use super::*;
use crate::library::editor::footprint::step_attach::{
    self, StepModelBytes, StepModelMsg, step_model_msg,
};

/// The name a picked file shows in a refusal and keeps as the model's name.
fn file_name(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.display().to_string())
}

/// Read the picked `file` off the UI thread; the answer goes to the tab at
/// `path`.
fn read_step_task(path: PathBuf, footprint: Uuid, file: PathBuf) -> Task<Message> {
    let reading = file.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                read_step_file_to_attach(&reading).map(|bytes| StepModelBytes(Arc::from(bytes)))
            })
            .await
            .unwrap_or_else(|e| Err(StepFileRefusal::Unreadable(e.to_string())))
        },
        move |read| {
            Message::Library(step_model_msg(
                &path,
                StepModelMsg::FileRead {
                    footprint,
                    file: file.clone(),
                    read,
                },
            ))
        },
    )
}

impl Signex {
    /// One step of the STEP model flow for the footprint tab at `path`.
    pub(super) fn handle_footprint_step_model(
        &mut self,
        path: PathBuf,
        msg: StepModelMsg,
    ) -> Task<Message> {
        handle_footprint_step_model(self, path, msg)
    }

    /// Ask for the STEP file of the footprint being edited at `path`.
    fn pick_footprint_step_file(&self, path: PathBuf) -> Task<Message> {
        pick_footprint_step_file(self, path)
    }

    /// The read answered: embed the model as one undo step, or say in
    /// Messages why it was not attached.
    fn land_footprint_step_file(
        &mut self,
        path: &Path,
        footprint: Uuid,
        file: &Path,
        read: Result<StepModelBytes, StepFileRefusal>,
    ) {
        land_footprint_step_file(self, path, footprint, file, read)
    }
}

fn handle_footprint_step_model(
    app: &mut Signex,
    path: PathBuf,
    msg: StepModelMsg,
) -> Task<Message> {
    match msg {
        StepModelMsg::AttachRequested => app.pick_footprint_step_file(path),
        StepModelMsg::FilePicked { file: None, .. } => Task::none(),
        StepModelMsg::FilePicked {
            footprint,
            file: Some(file),
        } => read_step_task(path, footprint, file),
        StepModelMsg::FileRead {
            footprint,
            file,
            read,
        } => {
            app.land_footprint_step_file(&path, footprint, &file, read);
            Task::none()
        }
        StepModelMsg::RemoveRequested => {
            let Some(editor) = app.document_state.footprint_editors.get_mut(&path) else {
                return Task::none();
            };
            if step_attach::remove_from_editor(editor) {
                app.refresh_panel_ctx();
            }
            Task::none()
        }
    }
}

fn pick_footprint_step_file(app: &Signex, path: PathBuf) -> Task<Message> {
    let Some(editor) = app.document_state.footprint_editors.get(&path) else {
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            "Attach STEP: no footprint editor at this tab",
        );
        return Task::none();
    };
    let footprint = editor.primitive().uuid;
    let i18n = &app.ui_state.i18n;
    let mut dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_ATTACH_STEP)
        .filter_in(i18n, ids::FILE_FILTER_STEP_EXT, &["step", "stp"]);
    if let Some(folder) = path.parent() {
        dialog = dialog.set_directory(folder);
    }
    Task::perform(dialog.pick_file(), move |file| {
        Message::Library(step_model_msg(
            &path,
            StepModelMsg::FilePicked { footprint, file },
        ))
    })
}

fn land_footprint_step_file(
    app: &mut Signex,
    path: &Path,
    footprint: Uuid,
    file: &Path,
    read: Result<StepModelBytes, StepFileRefusal>,
) {
    let name = file_name(file);
    let i18n = &app.ui_state.i18n;
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(refusal) => {
            let line = match refusal {
                StepFileRefusal::NotStep => {
                    t!(i18n, ids::LIBRARY_STEP_NOT_STEP, "file" => name)
                }
                StepFileRefusal::TooLarge { size } => t!(
                    i18n,
                    ids::LIBRARY_STEP_TOO_LARGE,
                    "file" => name,
                    "size" => size,
                    "limit" => MAX_MODEL_BYTES
                ),
                StepFileRefusal::Unreadable(why) => {
                    t!(i18n, ids::LIBRARY_STEP_UNREADABLE, "file" => name, "why" => why)
                }
            };
            crate::diagnostics::log_warning(line.into_string());
            return;
        }
    };
    let gone = || t!(i18n, ids::LIBRARY_STEP_FOOTPRINT_GONE, "file" => name.clone());
    let Some(editor) = app.document_state.footprint_editors.get_mut(path) else {
        crate::diagnostics::log_warning(gone().into_string());
        return;
    };
    if step_attach::attach_to_editor(editor, footprint, &bytes.0, &name).is_none() {
        crate::diagnostics::log_warning(gone().into_string());
        return;
    }
    app.refresh_panel_ctx();
}
