//! The scale grip's drop (#3522, mockup #m231): one `UpdateSchDrawing` with
//! the new scale and the size read again (`edit::edited`), one undo step, as
//! the image handles drop (`images/edit.rs`). A locked diagram, or a scale
//! the drag left as it was, sends nothing. The drop lands on the diagram as
//! it is at the release, as a grip drop does (`canvas::GripMove::onto`): a
//! diagram deleted, or scaled by another edit, while the grip was held is
//! left as it is, with a notice.

use iced::Task;
use signex_types::schematic::{
    SchTimingDiagram, TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};
use uuid::Uuid;

use super::edit::TimingEdit;
use crate::app::{Message, Signex};
use crate::canvas::GripMove;

/// The diagram `id` on `sheet`.
pub(crate) fn timing_diagram_in(
    sheet: &signex_types::schematic::SchematicSheet,
    id: Uuid,
) -> Option<&SchTimingDiagram> {
    sheet.timing_diagrams().find(|diagram| diagram.uuid == id)
}

impl Signex {
    /// The scale grip dropped the diagram `id`: one edit, clamped to the
    /// scale range; a refusal is said in Messages, a cancelled drop in a
    /// notice.
    pub(super) fn timing_scale_dropped(&mut self, id: Uuid, moved: GripMove<u16>) -> Task<Message> {
        timing_scale_dropped(self, id, moved)
    }

    fn set_timing_scale(&mut self, id: Uuid, scale_percent: u16) -> Result<(), String> {
        set_timing_scale(self, id, scale_percent)
    }
}

fn timing_scale_dropped(app: &mut Signex, id: Uuid, moved: GripMove<u16>) -> Task<Message> {
    let current = (app.document_state.edit_engine())
        .and_then(|engine| timing_diagram_in(engine.document(), id))
        .map(|diagram| diagram.scale_percent);
    match moved.onto(current.as_ref()) {
        Ok(scale_percent) => {
            if let Err(reason) = app.set_timing_scale(id, scale_percent) {
                crate::diagnostics::log_warning(reason);
            }
            Task::none()
        }
        Err(why) => app.grip_drop_cancelled(why),
    }
}

fn set_timing_scale(app: &mut Signex, id: Uuid, scale_percent: u16) -> Result<(), String> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    let diagram = timing_diagram_in(engine.document(), id)
        .ok_or_else(|| format!("no timing diagram {id} on this sheet"))?;
    let scale = scale_percent.clamp(TIMING_SCALE_MIN_PERCENT, TIMING_SCALE_MAX_PERCENT);
    if diagram.scale_percent == scale {
        return Ok(());
    }
    // Through `edited`, as every edit, so the stored size is read again.
    let edit = TimingEdit {
        scale_percent: Some(scale),
        ..TimingEdit::default()
    };
    app.edit_timing_diagram(id, &edit).map(|_| ())
}
