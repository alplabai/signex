//! Import DXF into a sketch: a board's in sketch mode (#2794, mockup row 179c)
//! and a footprint tab's (mockup row 219, #2818), through one flow. The file
//! is picked and read off the UI thread, then the dialog shows its units,
//! scale and layers, and Next the profile check. Nothing changes until Heal
//! and merge or Import as is, which adds the geometry to the sketch as one
//! undo step and shows what landed until Done; Cancel or Esc drops the
//! dialog. A board's working copy reaches the board only at Bake; a
//! footprint is marked dirty by the import itself.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::dxf::DxfSource;
use signex_i18n::{MessageId, RenderTranslatable as _, Translatable, ids, t};
use signex_sketch::import::ImportCheck;
use signex_sketch::plane::PlaneId;

use super::pcb_dxf_import::{file_label, read_text};
use crate::app::state::{
    DxfImportMode, DxfSketchTarget, SketchDxfDialog, SketchDxfMsg, SketchDxfStep,
};
use crate::app::{DxfImportMsg, FootprintDocument, Message, PcbMsg, Signex};
use crate::library::editor::footprint::land_sketch_import;
use crate::library::editor::footprint::sketch_redundancy_task::dispatch_redundancy;
use crate::library::editor::footprint::sketch_solve_task::dispatch_pending;

fn dxf(event: DxfImportMsg) -> Message {
    Message::Pcb(PcbMsg::DxfImport(event))
}

/// `event` in the Import DXF card over `target`'s sketch: the card carries
/// its sketch, so a footprint's card acts on that footprint in whichever
/// window shows it.
pub(crate) fn dialog_event(target: DxfSketchTarget, event: SketchDxfMsg) -> Message {
    dxf(DxfImportMsg::SketchDialog { target, event })
}

/// The message Esc sends while `target`'s dialog is open.
pub(crate) fn dialog_cancelled(target: DxfSketchTarget) -> Message {
    dialog_event(target, SketchDxfMsg::Cancelled)
}

/// Read and parse the picked file off the UI thread.
pub(super) fn read_sketch_dxf(target: DxfSketchTarget, path: PathBuf) -> Task<Message> {
    let reading = path.clone();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let text = read_text(&reading)?;
                DxfSource::read(&text)
                    .map(Arc::new)
                    .map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| format!("the read did not finish: {e}"))
            .and_then(|source| source)
        },
        move |source| {
            dxf(DxfImportMsg::SketchRead {
                target,
                path,
                source,
            })
        },
    )
}

/// Land the dialog's geometry in `editor` as one undo step, on the sketch's
/// first plane. `None` when the dialog is not on its check or its choices do
/// not build; else whether anything landed. When it did, the card shows what
/// landed; when not, the caller drops the dialog.
fn land_dialog(
    editor: &mut FootprintDocument,
    dialog: &mut SketchDxfDialog,
    mode: DxfImportMode,
) -> Option<bool> {
    if dialog.step != SketchDxfStep::Checking {
        return None;
    }
    let plane = editor
        .primitive()
        .sketch
        .as_ref()
        .and_then(|sketch| sketch.planes.first())
        .map_or_else(PlaneId::new, |plane| plane.id);
    let import = dialog.build_as(plane, mode).ok()?;
    let check = import.check;
    let result = SketchDxfDialog::result_of(mode, &import);
    let landed = land_sketch_import(editor, import, plane, |tag| dialog.role_of(tag));
    if landed {
        dialog.land(result);
    }
    log_outcome(&dialog.file, check, landed);
    Some(landed)
}

impl Signex {
    /// Import DXF… in the board sketch bar, or the outline import while in
    /// sketch: ask for the file.
    pub(crate) fn request_sketch_dxf_file(&mut self) -> Task<Message> {
        request_sketch_dxf_file(self)
    }

    /// Import DXF… in the sketch bar of the footprint tab at `path` (mockup
    /// row 219): ask for the file.
    pub(crate) fn request_footprint_sketch_dxf_file(&mut self, path: PathBuf) -> Task<Message> {
        request_footprint_sketch_dxf_file(self, path)
    }

    /// The file dialog of an import into `target`.
    fn pick_sketch_dxf_file(&self, target: DxfSketchTarget) -> Task<Message> {
        pick_sketch_dxf_file(self, target)
    }

    /// The file was read: open the dialog over its sketch, or say why it was
    /// not imported. A sketch that ended meanwhile takes nothing; a
    /// footprint's says so in Messages.
    pub(super) fn open_sketch_dxf(
        &mut self,
        target: DxfSketchTarget,
        path: &Path,
        source: Result<Arc<DxfSource>, String>,
    ) {
        open_sketch_dxf(self, target, path, source)
    }

    /// Whether the footprint at `path` still takes a read DXF: its tab is
    /// open, not parked with unsaved edits after a close, and in sketch mode.
    fn footprint_takes_dxf(&self, path: &Path) -> bool {
        footprint_takes_dxf(self, path)
    }

    fn open_board_sketch_dxf(&mut self, board: &Path, file: String, source: Arc<DxfSource>) {
        open_board_sketch_dxf(self, board, file, source)
    }

    /// The footprint tab in view while its Import DXF card is open.
    pub(crate) fn footprint_dxf_in_view(&self) -> Option<PathBuf> {
        footprint_dxf_in_view(self)
    }

    /// Whether the footprint tab at `path` has its Import DXF card open,
    /// which holds its sketch: no edit, undo or redo lands until it closes.
    pub(crate) fn footprint_dxf_holds(&self, path: &Path) -> bool {
        footprint_dxf_holds(self, path)
    }

    /// The footprint whose Import DXF card the undocked `window` shows.
    pub(crate) fn footprint_dxf_in_window(&self, window: iced::window::Id) -> Option<PathBuf> {
        footprint_dxf_in_window(self, window)
    }

    /// The footprint at `from` is now at `to` (Save As, its rollback, a
    /// rename): its Import DXF card follows it, so the new path keeps the
    /// card and the old one holds nothing.
    pub(crate) fn rekey_footprint_dxf(&mut self, from: &Path, to: &Path) {
        rekey_footprint_dxf(self, from, to)
    }

    /// A choice in the Import DXF card over `target`'s sketch, whatever tab
    /// the main window shows.
    pub(super) fn apply_sketch_dxf(
        &mut self,
        target: DxfSketchTarget,
        event: SketchDxfMsg,
    ) -> Task<Message> {
        apply_sketch_dxf(self, target, event)
    }

    fn apply_footprint_sketch_dxf(
        &mut self,
        footprint: &Path,
        event: SketchDxfMsg,
    ) -> Task<Message> {
        apply_footprint_sketch_dxf(self, footprint, event)
    }

    /// Heal and merge, or Import as is, on the check: the geometry joins the
    /// working copy as one undo step and the card shows what landed. The
    /// board changes only when the sketch is baked.
    fn confirm_sketch_dxf(&mut self, mode: DxfImportMode) -> Task<Message> {
        confirm_sketch_dxf(self, mode)
    }

    /// The footprint tab's Heal and merge, or Import as is: the geometry
    /// joins its sketch as one undo step, which marks the footprint dirty.
    /// The card holds the sketch, so it steps aside while its own import
    /// lands through [`Self::footprint_editor_at_mut`], and comes back to
    /// show what landed.
    fn confirm_footprint_sketch_dxf(
        &mut self,
        footprint: &Path,
        mode: DxfImportMode,
    ) -> Task<Message> {
        confirm_footprint_sketch_dxf(self, footprint, mode)
    }
}

fn request_sketch_dxf_file(app: &mut Signex) -> Task<Message> {
    let Some(board) = app.board_sketch_in_view().map(|s| s.board_path.clone()) else {
        return Task::none();
    };
    app.pick_sketch_dxf_file(DxfSketchTarget::Board(board))
}

fn request_footprint_sketch_dxf_file(app: &mut Signex, path: PathBuf) -> Task<Message> {
    if !app.document_state.footprint_editors.contains_key(&path) {
        return Task::none();
    }
    app.pick_sketch_dxf_file(DxfSketchTarget::Footprint(path))
}

fn pick_sketch_dxf_file(app: &Signex, target: DxfSketchTarget) -> Task<Message> {
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_IMPORT_DXF)
        .filter_in(i18n, ids::FILE_FILTER_DXF, &["dxf"])
        .filter_in(i18n, ids::FILE_FILTER_ALL_FILES, &["*"]);
    Task::perform(dialog.pick_file(), move |path| {
        dxf(DxfImportMsg::SketchPicked { target, path })
    })
}

fn open_sketch_dxf(
    app: &mut Signex,
    target: DxfSketchTarget,
    path: &Path,
    source: Result<Arc<DxfSource>, String>,
) {
    let file = file_label(path);
    let source = match source {
        Ok(source) => source,
        Err(why) => {
            let line = t!(app.ui_state.i18n, ids::PCB_DXF_REFUSED, "file" => file, "why" => why);
            crate::diagnostics::log_warning(line.into_string());
            return;
        }
    };
    match target {
        DxfSketchTarget::Board(board) => app.open_board_sketch_dxf(&board, file, source),
        DxfSketchTarget::Footprint(footprint) => {
            if app.footprint_takes_dxf(&footprint) {
                let dialog = SketchDxfDialog::open_on_footprint(file, source);
                app.interaction_state
                    .footprint_dxf_dialogs
                    .insert(footprint, Box::new(dialog));
            } else {
                let line = Translatable::new(ids::BOARD_SKETCH_DXF_READ_DROPPED)
                    .arg("file", file)
                    .arg("footprint", file_label(&footprint));
                crate::diagnostics::log_warning(line.render_en_us());
            }
        }
    }
}

fn footprint_takes_dxf(app: &Signex, path: &Path) -> bool {
    use crate::library::editor::footprint::EditorMode;
    let tabbed = app
        .document_state
        .tabs
        .iter()
        .any(|tab| tab.kind.as_footprint_editor().is_some_and(|p| p == path));
    let editor = app.document_state.footprint_editors.get(path);
    tabbed && editor.is_some_and(|e| e.gui.state.mode == EditorMode::Sketch)
}

fn open_board_sketch_dxf(app: &mut Signex, board: &Path, file: String, source: Arc<DxfSource>) {
    let origin = app
        .document_state
        .pcb_board(board)
        .map(|b| b.options.origin)
        .unwrap_or_default();
    let Some(session) = app
        .interaction_state
        .board_sketch
        .as_mut()
        .filter(|s| s.board_path == board)
    else {
        return;
    };
    let has_outline = session
        .editor
        .primitive()
        .sketch
        .as_ref()
        .is_some_and(|s| s.entities.iter().any(|e| e.board_outline));
    let dialog = SketchDxfDialog::open(file, source, origin, has_outline);
    session.dxf_dialog = Some(Box::new(dialog));
}

fn footprint_dxf_in_view(app: &Signex) -> Option<PathBuf> {
    app.active_footprint_editor_path()
        .filter(|path| app.footprint_dxf_holds(path))
}

fn footprint_dxf_holds(app: &Signex, path: &Path) -> bool {
    app.interaction_state
        .footprint_dxf_dialogs
        .contains_key(path)
}

fn footprint_dxf_in_window(app: &Signex, window: iced::window::Id) -> Option<PathBuf> {
    let tab = app
        .document_state
        .tab_shown_in_window(window, &app.ui_state)?;
    tab.kind
        .as_footprint_editor()
        .filter(|path| app.footprint_dxf_holds(path))
        .cloned()
}

fn rekey_footprint_dxf(app: &mut Signex, from: &Path, to: &Path) {
    if from == to {
        return;
    }
    let dialogs = &mut app.interaction_state.footprint_dxf_dialogs;
    if let Some(dialog) = dialogs.remove(from) {
        dialogs.insert(to.to_path_buf(), dialog);
    }
}

fn apply_sketch_dxf(
    app: &mut Signex,
    target: DxfSketchTarget,
    event: SketchDxfMsg,
) -> Task<Message> {
    let board = match target {
        DxfSketchTarget::Footprint(footprint) => {
            return app.apply_footprint_sketch_dxf(&footprint, event);
        }
        DxfSketchTarget::Board(board) => board,
    };
    let sketch = app.interaction_state.board_sketch.as_mut();
    let Some(session) = sketch.filter(|s| s.board_path == board) else {
        return Task::none();
    };
    match event {
        SketchDxfMsg::Cancelled | SketchDxfMsg::Dismissed => session.dxf_dialog = None,
        SketchDxfMsg::Confirmed(mode) => return app.confirm_sketch_dxf(mode),
        event => {
            if let Some(dialog) = session.dxf_dialog.as_mut() {
                dialog.apply(event);
            }
        }
    }
    Task::none()
}

fn apply_footprint_sketch_dxf(
    app: &mut Signex,
    footprint: &Path,
    event: SketchDxfMsg,
) -> Task<Message> {
    match event {
        SketchDxfMsg::Cancelled | SketchDxfMsg::Dismissed => {
            app.interaction_state
                .footprint_dxf_dialogs
                .remove(footprint);
        }
        SketchDxfMsg::Confirmed(mode) => {
            return app.confirm_footprint_sketch_dxf(footprint, mode);
        }
        event => {
            if let Some(dialog) = app
                .interaction_state
                .footprint_dxf_dialogs
                .get_mut(footprint)
            {
                dialog.apply(event);
            }
        }
    }
    Task::none()
}

fn confirm_sketch_dxf(app: &mut Signex, mode: DxfImportMode) -> Task<Message> {
    let Some(session) = app.interaction_state.board_sketch.as_mut() else {
        return Task::none();
    };
    let Some(dialog) = session.dxf_dialog.as_deref_mut() else {
        return Task::none();
    };
    let Some(landed) = land_dialog(&mut session.editor, dialog, mode) else {
        return Task::none();
    };
    if !landed {
        session.dxf_dialog = None;
    }
    let path = session.board_path.clone();
    let solve = dispatch_pending(&mut session.editor, &path).map(Message::Library);
    let redundancy = dispatch_redundancy(&mut session.editor, &path).map(Message::Library);
    app.refresh_board_sketch_preview();
    app.refresh_panel_ctx();
    Task::batch([solve, redundancy])
}

fn confirm_footprint_sketch_dxf(
    app: &mut Signex,
    footprint: &Path,
    mode: DxfImportMode,
) -> Task<Message> {
    let dialogs = &mut app.interaction_state.footprint_dxf_dialogs;
    let Some(mut dialog) = dialogs.remove(footprint) else {
        return Task::none();
    };
    let landing = app.footprint_editor_at_mut(footprint).and_then(|editor| {
        let landed = land_dialog(editor, dialog.as_mut(), mode)?;
        let solve = dispatch_pending(editor, footprint).map(Message::Library);
        let redundancy = dispatch_redundancy(editor, footprint).map(Message::Library);
        Some((landed, Task::batch([solve, redundancy])))
    });
    // An import that landed nothing drops the card; else it comes back.
    if landing.as_ref().is_none_or(|(landed, _)| *landed) {
        app.interaction_state
            .footprint_dxf_dialogs
            .insert(footprint.to_path_buf(), dialog);
    }
    let Some((_, tasks)) = landing else {
        return Task::none();
    };
    app.refresh_panel_ctx();
    tasks
}

/// A Messages line `id` about the footprint at `footprint`, by its file
/// name; Messages stays en-US whatever the UI language.
pub(crate) fn log_footprint_line(id: MessageId, footprint: &Path) {
    let line = Translatable::new(id).arg("footprint", file_label(footprint));
    crate::diagnostics::log_warning(line.render_en_us());
}

/// Messages stays en-US whatever the UI language.
fn log_outcome(file: &str, check: ImportCheck, landed: bool) {
    if !landed {
        let line = Translatable::new(ids::BOARD_SKETCH_DXF_REJECTED).arg("file", file);
        crate::diagnostics::log_warning(line.render_en_us());
        return;
    }
    let line = Translatable::new(ids::BOARD_SKETCH_DXF_IMPORTED)
        .arg("file", file)
        .arg(
            "edges",
            (check.lines + check.arcs + check.circles).to_string(),
        )
        .arg("healed", check.healed.to_string())
        .arg("open", check.open_ends.to_string());
    crate::diagnostics::log_info(line.render_en_us());
}

#[cfg(test)]
#[path = "pcb_dxf_sketch_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "footprint_dxf_sketch_tests.rs"]
mod footprint_tests;
