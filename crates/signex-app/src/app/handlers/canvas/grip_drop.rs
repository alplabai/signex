//! A grip drag's drop (#4142): the drag applied to the object as it is now
//! ([`GripMove::onto`]: only what the drag changed is written, so an edit
//! made while the grip was held stays), as its kind's one engine command,
//! one undo step. A drop whose object is gone, or whose coordinates another
//! edit changed meanwhile, changes nothing and says so in a notice. A kind
//! with grips adds its `GripDrop` variant (`canvas/grips.rs`) and its arm
//! here.

use signex_i18n::{Translatable, ids};
use signex_types::schematic::{
    ChildSheet, HarnessConnector, Point, SchDirective, SchDrawing, SchematicSheet,
};

use super::super::super::*;
use crate::app::sch_tables::AnnotationEdit;
use crate::canvas::{DropCancelled, GripDrop, GripMove};
use crate::ignore::IgnoreResult as _;

impl Signex {
    /// Commit what a grip drag left, over the object as it is now; a
    /// cancelled drop shows why.
    pub(crate) fn grip_dropped(&mut self, drop: GripDrop) -> Task<Message> {
        grip_dropped(self, drop)
    }

    /// Say why a grip or handle drop changed nothing; the image and timing
    /// handles share it.
    pub(crate) fn grip_drop_cancelled(&mut self, why: DropCancelled) -> Task<Message> {
        drop_cancelled(self, why)
    }
}

/// The sheet the drop edits: the one the edit commands act on.
fn edited_sheet(app: &Signex) -> Option<&SchematicSheet> {
    Some(app.document_state.edit_engine()?.document())
}

fn grip_dropped(app: &mut Signex, drop: GripDrop) -> Task<Message> {
    let applied = match drop {
        GripDrop::HarnessConnector(moved) => connector_dropped(app, &moved),
        GripDrop::Drawing(moved) => drawing_dropped(app, &moved),
        GripDrop::ChildSheet(moved) => child_sheet_dropped(app, &moved),
        GripDrop::Directive(moved) => directive_dropped(app, &moved),
        // A project rule, not the sheet: one step of the rule history.
        GripDrop::Keepout(area) => {
            app.keepout_grip_dropped(area);
            Ok(())
        }
    };
    match applied {
        Ok(()) => Task::none(),
        Err(why) => drop_cancelled(app, why),
    }
}

fn connector_dropped(
    app: &mut Signex,
    moved: &GripMove<HarnessConnector>,
) -> Result<(), DropCancelled> {
    let sheet = edited_sheet(app);
    let current = sheet.and_then(|s| s.harness.connector(moved.from.uuid));
    let connector = moved.onto(current)?;
    // Its own undo step: not merged with a Properties edit run.
    app.end_directive_edit_run();
    app.update_harness_connector(connector);
    app.end_directive_edit_run();
    Ok(())
}

fn drawing_dropped(app: &mut Signex, moved: &GripMove<SchDrawing>) -> Result<(), DropCancelled> {
    let id = moved.from.uuid();
    let sheet = edited_sheet(app);
    let current = sheet.and_then(|s| s.drawings.iter().find(|d| d.uuid() == id));
    let drawing = moved.onto(current)?;
    // Its own undo step: the engine records every drawing update apart.
    let command = signex_engine::Command::UpdateSchDrawing { drawing };
    app.apply_engine_command(command, true, true);
    Ok(())
}

fn child_sheet_dropped(
    app: &mut Signex,
    moved: &GripMove<ChildSheet>,
) -> Result<(), DropCancelled> {
    let id = moved.from.uuid;
    let sheet = edited_sheet(app);
    let current = sheet.and_then(|s| s.child_sheets.iter().find(|c| c.uuid == id));
    let child = moved.onto(current)?;
    // New bounds; with the top-left kept, the Size row's resize. The engine
    // moves the entries; a refusal is reported by the gateway.
    let command = signex_engine::Command::SetChildSheetBounds {
        sheet_id: child.uuid,
        position: child.position,
        size: child.size,
    };
    app.apply_engine_command(command, true, true);
    Ok(())
}

fn directive_dropped(
    app: &mut Signex,
    moved: &GripMove<SchDirective>,
) -> Result<(), DropCancelled> {
    let id = moved.from.uuid();
    let sheet = edited_sheet(app);
    let current = sheet.and_then(|s| s.directives.iter().find(|d| d.uuid() == id));
    let directive = moved.onto(current)?;
    // Its own undo step: not merged with a Properties edit run.
    app.end_directive_edit_run();
    app.update_directive(directive)
        .ignore("the gateway logs a refusal itself");
    app.end_directive_edit_run();
    Ok(())
}

/// A Bezier handle drag's drop: only the points the drag moved are written
/// over the curve as it is now, as one undo step; cancelled, with a notice,
/// when the curve is gone or is no longer a Bezier, or another edit moved one
/// of those points meanwhile.
pub(super) fn bezier_points_dropped(
    app: &mut Signex,
    drawing: uuid::Uuid,
    moved: &GripMove<[Point; 4]>,
) -> Task<Message> {
    let sheet = edited_sheet(app);
    let found = sheet.and_then(|s| s.drawings.iter().find(|d| d.uuid() == drawing));
    let points = match found {
        None => Err(DropCancelled::Gone),
        Some(SchDrawing::Bezier(curve)) => moved.onto(Some(&curve.points())),
        Some(_) => Err(DropCancelled::Changed),
    };
    match points {
        Ok(points) => {
            app.apply_annotation_edit_to(drawing, &AnnotationEdit::BezierPoints(points));
            Task::none()
        }
        Err(why) => drop_cancelled(app, why),
    }
}

/// Say why a grip drop changed nothing.
fn drop_cancelled(app: &mut Signex, why: DropCancelled) -> Task<Message> {
    let text = match why {
        DropCancelled::Gone => ids::OVERLAY_GRIP_DROP_GONE,
        DropCancelled::Changed => ids::OVERLAY_GRIP_DROP_CHANGED,
    };
    app.show_notice_toast(Translatable::from(text))
}
