//! The scale grip's drop (#3522, mockup #m231): one `UpdateSchDrawing` with
//! the new scale and the size read again (`edited`), one undo step, as the
//! image handles drop (`images/edit.rs`). A locked diagram, or a scale the
//! drag left as it was, sends nothing.

use signex_types::schematic::{TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::core::schematic::timing_diagrams::{TimingEdit, timing_diagram_in};

impl Signex {
    /// The scale grip dropped the diagram `id` at `scale_percent`: one edit,
    /// clamped to the scale range; a refusal is said in Messages.
    pub(super) fn timing_scale_dropped(&mut self, id: Uuid, scale_percent: u16) {
        timing_scale_dropped(self, id, scale_percent)
    }

    fn set_timing_scale(&mut self, id: Uuid, scale_percent: u16) -> Result<(), String> {
        set_timing_scale(self, id, scale_percent)
    }
}

fn timing_scale_dropped(app: &mut Signex, id: Uuid, scale_percent: u16) {
    if let Err(reason) = app.set_timing_scale(id, scale_percent) {
        crate::diagnostics::log_warning(reason);
    }
}

fn set_timing_scale(app: &mut Signex, id: Uuid, scale_percent: u16) -> Result<(), String> {
    // The sheet of the window whose grip was dropped.
    let sheet = app.sheet_in_view().ok_or("no schematic is open")?;
    let sheet = sheet.to_path_buf();
    let engine = (app.document_state.engines.get(&sheet)).ok_or("no schematic is open")?;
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
    app.edit_timing_diagram(&sheet, id, &edit)
}
