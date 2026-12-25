//! A grip drag's drop (#4142): the dropped object becomes its kind's one
//! engine command, one undo step. A kind with grips adds its `GripDrop`
//! variant (`canvas/grips.rs`) and its arm here.

use super::super::super::*;
use crate::canvas::GripDrop;

impl Signex {
    /// Commit what a grip drag left; whether the document changed.
    pub(crate) fn grip_dropped(&mut self, drop: GripDrop) -> bool {
        grip_dropped(self, drop)
    }
}

fn grip_dropped(app: &mut Signex, drop: GripDrop) -> bool {
    match drop {
        // Its own undo step: not merged with a Properties edit run.
        GripDrop::HarnessConnector(connector) => {
            app.end_directive_edit_run();
            let changed = app.update_harness_connector(connector);
            app.end_directive_edit_run();
            changed
        }
        // Its own undo step: the engine records every drawing update apart.
        GripDrop::Drawing(drawing) => app.apply_engine_command(
            signex_engine::Command::UpdateSchDrawing { drawing },
            true,
            true,
        ),
        // New bounds; with the top-left kept, the Size row's resize. The
        // engine moves the entries; a refusal is reported by the gateway.
        GripDrop::ChildSheet(child) => app.apply_engine_command(
            signex_engine::Command::SetChildSheetBounds {
                sheet_id: child.uuid,
                position: child.position,
                size: child.size,
            },
            true,
            true,
        ),
        // Its own undo step: not merged with a Properties edit run.
        GripDrop::Directive(directive) => {
            app.end_directive_edit_run();
            let changed = app.update_directive(directive).is_ok();
            app.end_directive_edit_run();
            changed
        }
        // A project rule, not the sheet: one step of the rule history.
        GripDrop::Keepout(area) => app.keepout_grip_dropped(area),
    }
}
