//! Properties-panel Name / File editing for a selected sheet symbol (#794).
//!
//! The text inputs buffer keystrokes; Enter commits one
//! `Command::ModifyChildSheet`, run by the core (undo, dirty, netlist
//! invalidation). A refused edit leaves the document alone and
//! raises an [`ErrorNotice`]. Re-pointing only changes the reference — no
//! file is ever created, moved or renamed here.

use crate::app::command::RunShown;
use crate::app::project_sheets::ownership_reference;
use crate::app::sheet_in_view::opened_sheet_in_view;
use crate::app::state::document_kinds::refuse_other_kinds_name;
use crate::app::state::{ErrorNotice, untranslated};
use signex_i18n::{Translatable, ids};

use super::super::super::*;
use super::row_edit::row_edit_reporting;

impl Signex {
    pub(super) fn type_child_sheet_name(&mut self, id: uuid::Uuid, text: &str) {
        type_child_sheet_name(self, id, text)
    }

    pub(super) fn type_child_sheet_file(&mut self, id: uuid::Uuid, text: &str) {
        type_child_sheet_file(self, id, text)
    }

    /// Commit the buffered Name for sheet `id`. Nothing typed, nothing done.
    /// The Repeat rows of a sheet symbol write through here too (#1279).
    pub(crate) fn commit_child_sheet_name(&mut self, id: uuid::Uuid) {
        commit_child_sheet_name(self, id)
    }

    /// Commit the buffered File reference for sheet `id`.
    pub(super) fn commit_child_sheet_file(&mut self, id: uuid::Uuid) {
        commit_child_sheet_file(self, id)
    }

    /// Browse… beside File: pick a sheet file off the update thread, starting
    /// in the folder of the sheet the edit acts on. Pressed in an undocked
    /// window, the picked file comes back scoped to that window.
    pub(super) fn browse_child_sheet_file(&mut self, id: uuid::Uuid) -> iced::Task<Message> {
        browse_child_sheet_file(self, id)
    }

    /// The browsed file becomes the File reference of the sheet symbol `id`
    /// on the opened sheet `opened`, relative to that sheet's folder, as if
    /// typed and Entered: the same checks refuse a file outside the folder or
    /// used by another symbol. That sheet is edited whichever one is in view
    /// now; closed or reloaded, nothing changes and Messages says so.
    pub(super) fn child_sheet_file_browsed(
        &mut self,
        opened: Option<u64>,
        id: uuid::Uuid,
        picked: Option<&std::path::Path>,
    ) {
        child_sheet_file_browsed(self, opened, id, picked)
    }

    fn apply_child_sheet_edit(
        &mut self,
        id: uuid::Uuid,
        name: Option<String>,
        filename: Option<String>,
    ) {
        apply_child_sheet_edit(self, id, name, filename)
    }

    fn refuse_child_sheet_edit(&mut self, detail: Translatable) {
        refuse_child_sheet_edit(self, detail)
    }

    /// The existing name that `name` of the symbol `id` on `sheet` would
    /// collide with in another open sheet of its project, if any. The engine
    /// only sees its own document, so project-wide uniqueness is checked here.
    pub(crate) fn name_used_by_another_open_sheet(
        &self,
        sheet: &std::path::Path,
        id: uuid::Uuid,
        name: &str,
    ) -> Option<String> {
        name_used_by_another_open_sheet(self, sheet, id, name)
    }

    /// The reference of another open sheet symbol in the project of `sheet`
    /// that resolves to the same file as `filename` (typed against the folder
    /// of `sheet`). Each reference is resolved against the folder of the
    /// sheet that carries it, so `a/x.snxsch` and `x.snxsch` held by sheets
    /// in different folders are told apart. The engine only sees its own
    /// document; the same-document clash is its to refuse.
    fn file_used_by_another_open_sheet(
        &self,
        sheet: &std::path::Path,
        id: uuid::Uuid,
        filename: &str,
    ) -> Option<String> {
        file_used_by_another_open_sheet(self, sheet, id, filename)
    }
}

fn type_child_sheet_name(app: &mut Signex, id: uuid::Uuid, text: &str) {
    app.document_view.panel_ctx.child_sheet_name_buf = Some((id, text.to_string()));
}

fn type_child_sheet_file(app: &mut Signex, id: uuid::Uuid, text: &str) {
    app.document_view.panel_ctx.child_sheet_file_buf = Some((id, text.to_string()));
}

fn commit_child_sheet_name(app: &mut Signex, id: uuid::Uuid) {
    let Some(name) = take_buffer(&mut app.document_view.panel_ctx.child_sheet_name_buf, id) else {
        return;
    };
    let taken = app
        .sheet_in_view()
        .and_then(|sheet| app.name_used_by_another_open_sheet(sheet, id, name.trim()));
    if let Some(taken) = taken {
        app.refuse_child_sheet_edit(
            Translatable::new(ids::NOTICE_SHEET_NAME_TAKEN).arg("name", taken),
        );
        return;
    }
    app.apply_child_sheet_edit(id, Some(name), None);
}

fn commit_child_sheet_file(app: &mut Signex, id: uuid::Uuid) {
    let Some(filename) = take_buffer(&mut app.document_view.panel_ctx.child_sheet_file_buf, id)
    else {
        return;
    };
    let sheet = app.sheet_in_view().map(std::path::Path::to_path_buf);
    repoint_child_sheet(app, sheet, id, filename);
}

/// Make `filename` the File reference of the sheet symbol `id` on `sheet`,
/// the one edits go to, or raise the notice why not.
fn repoint_child_sheet(
    app: &mut Signex,
    sheet: Option<std::path::PathBuf>,
    id: uuid::Uuid,
    filename: String,
) {
    let trimmed = filename.trim();
    if let Err(why) = refuse_other_kinds_name(std::path::Path::new(trimmed)) {
        app.refuse_child_sheet_edit(untranslated(why));
        return;
    }
    // A blank reference is the engine's to refuse (it has the wording);
    // everything else must stay inside the sheet's folder first, by the
    // same resolver navigation and the netlist use.
    if !trimmed.is_empty() && app.resolve_child_sheet_path(trimmed).is_none() {
        app.refuse_child_sheet_edit(
            Translatable::new(ids::NOTICE_SHEET_FILE_OUTSIDE).arg("file", trimmed),
        );
        return;
    }
    // Browse… or typed, a symbol may not hold the sheet it sits on
    // (#2640): `file_used_by_another_open_sheet` skips that sheet.
    if (sheet.as_deref()).is_some_and(|sheet| resolves_to_sheet(sheet, trimmed)) {
        app.refuse_child_sheet_edit(
            Translatable::new(ids::NOTICE_SHEET_FILE_SELF).arg("file", trimmed),
        );
        return;
    }
    let taken = sheet.and_then(|sheet| app.file_used_by_another_open_sheet(&sheet, id, trimmed));
    if let Some(taken) = taken {
        app.refuse_child_sheet_edit(
            Translatable::new(ids::NOTICE_SHEET_FILE_TAKEN).arg("file", taken),
        );
        return;
    }
    app.apply_child_sheet_edit(id, None, Some(filename));
}

fn browse_child_sheet_file(app: &mut Signex, id: uuid::Uuid) -> iced::Task<Message> {
    let dir =
        (app.sheet_in_view()).and_then(|path| path.parent().map(std::path::Path::to_path_buf));
    let window = app.interaction_state.acting_window;
    let sheet = opened_sheet_in_view(app);
    let picker = app.ui_state.io.picker.clone();
    let i18n = app.ui_state.i18n.clone();
    iced::Task::perform(
        async move {
            let mut dialog = picker
                .dialog()
                .title_in(&i18n, ids::PROPERTIES_SHEET_BROWSE_TITLE)
                .filter_in(&i18n, ids::FILE_FILTER_SCHEMATIC, &["snxsch"]);
            if let Some(dir) = dir {
                dialog = dialog.set_directory(dir);
            }
            dialog.pick_file().await
        },
        move |picked| {
            let browsed = crate::dock::DockMessage::Panel(crate::panels::PanelMsg::SelectionForm(
                crate::panels::SelectionFormMsg::SheetFileBrowsed {
                    sheet,
                    symbol: id,
                    picked,
                },
            ));
            Message::Dock(match window {
                Some(window) => crate::dock::DockMessage::ScopedToWindow(window, Box::new(browsed)),
                None => browsed,
            })
        },
    )
}

fn child_sheet_file_browsed(
    app: &mut Signex,
    opened: Option<u64>,
    id: uuid::Uuid,
    picked: Option<&std::path::Path>,
) {
    let Some(picked) = picked else {
        return;
    };
    let engines = &app.document_state.engines;
    let sheet = engines
        .iter()
        .find(|(_, engine)| Some(engine.instance_id()) == opened)
        .map(|(path, _)| path.clone());
    let Some(sheet) = sheet else {
        crate::diagnostics::log_warning(
            "Sheet file not changed: the sheet it was picked for was closed or reloaded meanwhile. Pick it again.",
        );
        return;
    };
    let reference = (sheet.parent())
        .and_then(|dir| picked.strip_prefix(dir).ok())
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| picked.to_string_lossy().into_owned());
    if app.sheet_in_view() == Some(sheet.as_path()) {
        // The picked file replaces text still typed in the File box.
        app.document_view.panel_ctx.child_sheet_file_buf = None;
        repoint_child_sheet(app, Some(sheet), id, reference);
    } else {
        app.on_edit_target(&sheet, |app| {
            repoint_child_sheet(app, Some(sheet.clone()), id, reference);
        });
    }
}

fn apply_child_sheet_edit(
    app: &mut Signex,
    id: uuid::Uuid,
    name: Option<String>,
    filename: Option<String>,
) {
    let command = signex_engine::Command::ModifyChildSheet {
        sheet_id: id,
        name,
        filename,
    };
    // The engine words its own refusals (#2060).
    if let Err(reason) = row_edit_reporting(app, RunShown::ONE_EDIT, vec![command]) {
        app.refuse_child_sheet_edit(crate::app::state::untranslated(reason));
    }
}

fn refuse_child_sheet_edit(app: &mut Signex, detail: Translatable) {
    app.document_view.error_notice = Some(ErrorNotice::sheet_edit(detail));
}

fn name_used_by_another_open_sheet(
    app: &Signex,
    sheet: &std::path::Path,
    id: uuid::Uuid,
    name: &str,
) -> Option<String> {
    app.document_state
        .engine_entries_in_project_of(sheet)
        .into_iter()
        .flat_map(|(_, engine)| engine.document().child_sheets.iter())
        .find(|c| c.uuid != id && c.name.trim().eq_ignore_ascii_case(name))
        .map(|c| c.name.clone())
}

/// Whether `filename`, typed against the folder of `sheet`, resolves to
/// `sheet` itself, the one the edited symbol sits on.
fn resolves_to_sheet(sheet: &std::path::Path, filename: &str) -> bool {
    let target = sheet
        .parent()
        .and_then(|dir| ownership_reference(dir, filename));
    let own = crate::app::project_sheets::normalize_clamped(sheet);
    target.is_some_and(|target| file_identity(&target) == file_identity(&own))
}

fn file_used_by_another_open_sheet(
    app: &Signex,
    sheet: &std::path::Path,
    id: uuid::Uuid,
    filename: &str,
) -> Option<String> {
    let target = file_identity(&ownership_reference(sheet.parent()?, filename)?);
    app.document_state
        .engine_entries_in_project_of(sheet)
        .into_iter()
        .filter(|(path, _)| path.as_path() != sheet)
        .find_map(|(path, engine)| {
            let dir = path.parent()?;
            engine
                .document()
                .child_sheets
                .iter()
                .filter(|c| c.uuid != id)
                .find(|c| {
                    ownership_reference(dir, &c.filename)
                        .is_some_and(|p| file_identity(&p) == target)
                })
                .map(|c| c.filename.clone())
        })
}

/// Case- and separator-insensitive key for a resolved sheet path, matching
/// the engine's own file-reference comparison.
fn file_identity(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

/// The buffered text for sheet `id`, clearing the buffer either way.
fn take_buffer(buf: &mut Option<(uuid::Uuid, String)>, id: uuid::Uuid) -> Option<String> {
    buf.take()
        .and_then(|(owner, text)| (owner == id).then_some(text))
}
