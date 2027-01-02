//! The app side of a sheet's save: it answers what only the app can see,
//! asks the core for the next step (`state/sheet_save.rs`) and carries that
//! step out. What is written, refused or waits, and in which order, is the
//! core's.

use std::path::Path;

use anyhow::Result;
use iced::Task;

use super::save_port::{
    SheetSave, StoreSave, no_store, save_queued, save_waits_for_bind, verify_after_lost,
};
use crate::app::document_lease::LeaseHook;
use crate::app::engine_ids::app_ids;
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::images::CopiesFor;
use crate::app::images::reencode::Reencode;
use crate::app::project_bodies::say_bodies_collision;
use crate::app::state::{
    PlannedSheetSave, SaveAnswers, SaveRequest, SheetSaveStep, SheetSaveWrite, StepLease,
};
use crate::app::{DocumentState, Message, Signex};
use crate::extension::EditKind;
use crate::schematic_runtime::text_width::live_extent_measure;

/// Save a sheet, or the copy a Save As of one makes, as `request` asks.
pub(crate) fn begin_sheet_save(app: &mut Signex, request: SaveRequest) -> Result<Task<Message>> {
    let source = request.source().to_path_buf();
    let target = request.target.clone();
    let PlannedSheetSave { collision, next } = plan_sheet_save(app, request);
    if let Some(collision) = collision {
        say_bodies_collision(app, &source, collision.body_ref);
    }
    match next? {
        SheetSaveStep::AsksTheFolder => Ok(app.probe_dir_case_if_unknown(&target)),
        SheetSaveStep::NothingToWrite => Ok(Task::none()),
        SheetSaveStep::Queued => Ok(save_queued(&target)),
        SheetSaveStep::WaitsForBind => Ok(save_waits_for_bind(&target)),
        SheetSaveStep::ReadFirst(save) => {
            let ports = app.effect_ports.clone().ok_or_else(no_store)?;
            verify_after_lost(&target, StoreSave::new(ports, *save))
        }
        SheetSaveStep::Write(write) => write_sheet(app, *write),
    }
}

/// The core's next step of `request`, its questions answered: the folders a
/// rename left on the disk, the store, the running binds, the lease hook.
fn plan_sheet_save(app: &mut Signex, request: SaveRequest) -> PlannedSheetSave {
    let left = |path: &Path| folder_moved_away(app, path).cloned();
    let (left_source, left_target) = (left(request.source()), left(&request.target));
    let binds = &app.agent.journal_binds_running;
    let hook = LeaseHook::new(&app.extensions, &app.library, &app.ui_state.i18n);
    let lease = |docs: &DocumentState, path: &Path| {
        StepLease::of((hook.lease_refusal_line(docs, path, EditKind::Edit)).is_none())
    };
    let answers = SaveAnswers {
        has_store: app.effect_ports.is_some(),
        is_binding: &|project| binds.contains(&project),
        left_source,
        left_target,
        lease: &lease,
        ids: &mut app_ids(),
        measure: &mut live_extent_measure(),
    };
    app.document_state.plan_sheet_save(request, answers)
}

/// Write a sheet, its pictures first (#1116). The copies say which were
/// renamed; the write encodes the sheet again so it names them, or is
/// refused when it cannot (#3275).
fn write_sheet(app: &mut Signex, write: SheetSaveWrite) -> Result<Task<Message>> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let SheetSaveWrite {
        save,
        source,
        target,
        save_as_from,
        form,
        bytes,
        revision,
        expect,
        recorded,
        copies,
    } = write;
    let reencode = (app.document_state.engines.get(&source))
        .filter(|_| !copies.is_empty())
        .map(|engine| app.reencode_for(engine, form.is_copy(), &bytes, form.refs_only(), &target));
    let renamed = reencode.as_ref().map(Reencode::renamed);
    let copies_for = CopiesFor {
        source,
        target: target.clone(),
    };
    let image_copies = app.begin_image_copies(copies_for, copies);
    let sheet = SheetSave {
        target,
        save_as_from,
        bytes,
        reencode,
        revision,
        expect,
        recorded,
    };
    // The write's token is taken here, before its picture copies run, so
    // the quit waits for both, and its completion keeps the sheet unsaved
    // while a copy is still owed (#3249).
    let write = app.begin_store_write(StoreSave::new(ports, save), sheet);
    Ok(Signex::noting_renamed_copies(image_copies, renamed).chain(write))
}
