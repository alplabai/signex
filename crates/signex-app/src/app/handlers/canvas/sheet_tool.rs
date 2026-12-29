//! Place Sheet tool: two clicks (opposite corners) place a hierarchical
//! sheet symbol. The rules (minimum size, unique default name) live in
//! `signex_engine`; this only collects the corners and dispatches
//! `Command::PlaceChildSheet` through the normal mutation path.

use std::path::PathBuf;

use crate::app::engine_ids::app_ids;
use iced::Task;
use signex_types::object_id::IdSource;
use signex_types::schematic::{ChildSheet, Point, SchematicSheet, SheetPin};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// The Place Sheet commit waiting for the listing of the `.snxsch` files in
/// the sheet's and the project's folder (#859). At most one: a second commit
/// while it waits is refused, since both would pick the same default name.
#[derive(Debug, Default)]
pub struct SheetPlaceJobs {
    ticket: u64,
    waiting: Option<WaitingPlace>,
}

#[derive(Debug)]
struct WaitingPlace {
    ticket: u64,
    anchor: Point,
    corner: Point,
    /// The sheet the corners were drawn on, and that engine instance: the
    /// placement lands only on that very sheet.
    sheet: PathBuf,
    engine: u64,
}

impl Signex {
    /// Handle one canvas click while `Tool::Sheet` is active.
    ///
    /// The caller has already snapped the point. First click arms the ghost
    /// rectangle at that corner. The
    /// second commits, or drops the gesture with a warning when the drag is
    /// under the minimum size. No file is created on disk.
    pub(super) fn place_sheet_click(&mut self, world_x: f64, world_y: f64) -> Task<Message> {
        place_sheet_click(self, world_x, world_y)
    }

    /// Ask a worker which `.snxsch` files already sit beside the sheet; the
    /// completion places it. Nothing is read in `update`.
    fn begin_sheet_place(&mut self, anchor: Point, corner: Point) -> Task<Message> {
        begin_sheet_place(self, anchor, corner)
    }

    /// The listing arrived: place the sheet unless the user moved on.
    pub(crate) fn handle_sheet_files_listed(
        &mut self,
        ticket: u64,
        result: Result<Vec<String>, String>,
    ) -> Task<Message> {
        handle_sheet_files_listed(self, ticket, result)
    }

    fn place_sheet(&mut self, anchor: Point, corner: Point, on_disk: Vec<String>) {
        place_sheet(self, anchor, corner, on_disk)
    }

    /// One click while `Tool::SheetEntry` is active: put an entry on the border
    /// of the sheet symbol under the cursor, snapped to its nearest edge. The
    /// name (`P1`, `P2`, ...) and the direction (by edge) are defaults the user
    /// edits afterwards; the rules live in `signex_engine`.
    pub(super) fn place_sheet_entry_click(&mut self, world_x: f64, world_y: f64) {
        place_sheet_entry_click(self, world_x, world_y)
    }

    /// `sheetN` not used as a name or file by the children of any open sheet
    /// in the active document's project, by any sheet the project lists, or
    /// by a `.snxsch` already sitting in the sheet's or the project's folder
    /// (#876) — an unlisted file there would otherwise be adopted silently.
    fn unused_child_sheet_stem(&self, on_disk: Vec<String>) -> String {
        unused_child_sheet_stem(self, on_disk)
    }

    /// The folders whose `.snxsch` files a new sheet name must not collide
    /// with: the active sheet's and the project's. Memory only.
    fn sheet_scan_dirs(&self) -> Vec<PathBuf> {
        sheet_scan_dirs(self)
    }
}

fn place_sheet_click(app: &mut Signex, world_x: f64, world_y: f64) -> Task<Message> {
    let corner = Point::new(world_x, world_y);
    let Some(anchor) = app.interaction_state.shape_anchor.take() else {
        // The preview names the symbol as the sheets in memory leave free;
        // the folder listing at the commit can still take that name.
        let stem = app.unused_child_sheet_stem(Vec::new());
        let stem_number = stem_number(&stem);
        let preview = crate::canvas::ShapePreviewKind::ChildSheet { stem_number };
        app.set_shape_anchor(Some((corner, preview)));
        return Task::none();
    };
    app.set_shape_anchor(None);
    app.begin_sheet_place(anchor, corner)
}

/// The `n` of a default stem `sheet<n>`; 0 for the bare `sheet` the stem
/// falls back to.
fn stem_number(stem: &str) -> u32 {
    stem.strip_prefix(DEFAULT_STEM)
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// The symbol the Place Sheet preview shows from the corner `anchor` to
/// `cursor`, named by `stem_number` (see [`stem_number`]): the one the
/// second click places, or `None` under the minimum size (#4142).
pub(crate) fn previewed_child_sheet(
    anchor: Point,
    cursor: Point,
    stem_number: u32,
) -> Option<signex_types::schematic::ChildSheet> {
    let stem = match stem_number {
        0 => DEFAULT_STEM.to_string(),
        n => format!("{DEFAULT_STEM}{n}"),
    };
    signex_engine::child_sheet_from_corners(
        anchor,
        cursor,
        &stem,
        &mut crate::app::engine_ids::app_ids(),
    )
}

/// The word `signex_engine::unused_sheet_stem` numbers.
const DEFAULT_STEM: &str = "sheet";

fn begin_sheet_place(app: &mut Signex, anchor: Point, corner: Point) -> Task<Message> {
    let (Some(sheet), Some(engine)) = (
        app.active_tab_path(),
        app.document_state.active_engine().map(|e| e.instance_id()),
    ) else {
        crate::diagnostics::log_warning("Sheet not placed: no sheet is open");
        return Task::none();
    };
    if app.ui_state.sheet_place.waiting.is_some() {
        crate::diagnostics::log_warning(
            "Sheet not placed: the previous sheet is still being placed",
        );
        return Task::none();
    }
    let runs = &mut app.ui_state.sheet_place;
    runs.ticket += 1;
    let ticket = runs.ticket;
    runs.waiting = Some(WaitingPlace {
        ticket,
        anchor,
        corner,
        sheet,
        engine,
    });
    let dirs = app.sheet_scan_dirs();
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || list_sheet_files(&dirs)),
        move |result| Message::Project(ProjectMsg::SheetFilesListed { ticket, result }),
    )
}

fn handle_sheet_files_listed(
    app: &mut Signex,
    ticket: u64,
    result: Result<Vec<String>, String>,
) -> Task<Message> {
    let waiting = &mut app.ui_state.sheet_place.waiting;
    let Some(place) = waiting.take_if(|w| w.ticket == ticket) else {
        return Task::none();
    };
    let on_disk = match result {
        Ok(names) => names,
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Sheet not placed: the folder could not be listed ({why})"
            ));
            return Task::none();
        }
    };
    let still_there = app.active_tab_path().as_deref() == Some(place.sheet.as_path())
        && app
            .document_state
            .active_engine()
            .is_some_and(|e| e.instance_id() == place.engine);
    if !still_there {
        crate::diagnostics::log_warning(
            "Sheet not placed: the sheet it was drawn on is no longer the active one",
        );
        return Task::none();
    }
    app.place_sheet(place.anchor, place.corner, on_disk);
    Task::none()
}

fn place_sheet(app: &mut Signex, anchor: Point, corner: Point, on_disk: Vec<String>) {
    let stem = app.unused_child_sheet_stem(on_disk);
    match signex_engine::child_sheet_from_corners(anchor, corner, &stem, &mut app_ids()) {
        Some(child_sheet) => {
            let symbol = child_sheet.uuid;
            let placed = row_edit(
                app,
                RunShown::ONE_EDIT_OVERLAY_KEPT,
                vec![signex_engine::Command::PlaceChildSheet { child_sheet }],
            );
            if placed {
                // Ask where the new sheet's file goes (Later keeps the
                // symbol alone); the tool stays armed for the next one.
                app.open_create_child_sheet_dialog(symbol, false);
            } else {
                crate::diagnostics::log_warning("Sheet not placed: the edit was refused");
            }
        }
        None => crate::diagnostics::log_warning(format!(
            "Sheet not placed: each edge must be at least {} mm",
            signex_engine::MIN_CHILD_SHEET_EDGE_MM
        )),
    }
}

fn place_sheet_entry_click(app: &mut Signex, world_x: f64, world_y: f64) {
    let cursor = Point::new(world_x, world_y);
    let Some(engine) = app.document_state.active_engine() else {
        return;
    };
    let Some((symbol, pin)) = sheet_entry_at(engine.document(), cursor, &mut app_ids()) else {
        crate::diagnostics::log_info("Sheet entry not placed: click on or next to a sheet symbol");
        return;
    };
    let command = signex_engine::Command::PlaceSheetPin {
        sheet_id: symbol.uuid,
        pin,
    };
    row_edit(app, RunShown::ONE_EDIT_OVERLAY_KEPT, vec![command]);
}

/// What a Sheet Entry click at `cursor` adds to `sheet`: the sheet symbol it
/// lands on and the entry on that symbol's nearest edge, its id from `ids`.
/// `None` off every sheet symbol.
pub(crate) fn sheet_entry_at<'a>(
    sheet: &'a SchematicSheet,
    cursor: Point,
    ids: &mut dyn IdSource,
) -> Option<(&'a ChildSheet, SheetPin)> {
    let symbol = signex_engine::sheet_symbol_at(sheet, cursor)?;
    let name = signex_engine::unused_entry_name(symbol);
    let pin = signex_engine::new_sheet_entry(symbol, cursor, &name, None, ids);
    Some((symbol, pin))
}

fn unused_child_sheet_stem(app: &Signex, on_disk: Vec<String>) -> String {
    let mut taken: Vec<&str> = on_disk.iter().map(String::as_str).collect();
    for engine in app.document_state.engines_in_active_document_project() {
        for child in &engine.document().child_sheets {
            taken.push(&child.name);
            taken.push(&child.filename);
        }
    }
    if let Some(project) = app.document_state.active_document_project() {
        for sheet in &project.data.sheets {
            taken.push(&sheet.filename);
        }
    }
    signex_engine::unused_sheet_stem(taken)
}

fn sheet_scan_dirs(app: &Signex) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(path) = app.active_tab_path()
        && let Some(parent) = path.parent()
    {
        dirs.push(parent.to_path_buf());
    }
    if let Some(project_dir) = app
        .document_state
        .active_loaded_project()
        .and_then(|p| p.path.parent())
    {
        dirs.push(project_dir.to_path_buf());
    }
    dirs.dedup();
    dirs
}

/// File names of the `.snxsch` files in `dirs`. Blocking: run it off the UI
/// thread. An unreadable folder contributes nothing.
fn list_sheet_files(dirs: &[PathBuf]) -> Vec<String> {
    dirs.iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.to_ascii_lowercase().ends_with(".snxsch"))
        .collect()
}
