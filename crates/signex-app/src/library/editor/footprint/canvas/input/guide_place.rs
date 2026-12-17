//! A guide armed from the Guides header's + (#2727) takes the next left
//! press, in either editor mode and before any tool, grab or pick, as the
//! board's Place on Board does. The press snaps as a placement does and the
//! guide goes through the snapped place; the + then releases.

use iced::Point;
use iced::widget::canvas;

use crate::library::editor::footprint::snap;
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};

use super::super::hit_test::sketch_snap;
use super::super::{FootprintCanvas, FootprintCanvasState};

impl FootprintCanvas<'_> {
    /// The press that places an armed guide. `None` when none is armed.
    pub(super) fn try_guide_place(
        &self,
        cstate: &mut FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        self.state.guide_add.armed?;
        let raw_world = cstate.screen_to_world(cursor_pos);
        let point_hit = sketch_snap(self.sketch, cstate, raw_world);
        let result = snap::snap_cursor_among(
            raw_world,
            self.sketch,
            self.state,
            self.content,
            point_hit,
            false,
            Some(self.object_targets(None)),
        );
        cstate.last_snap = Some(result);
        let (x_mm, y_mm) = result.pos;
        self.cache.clear();
        Some(
            canvas::Action::publish(LibraryMessage::EditorEvent {
                library_path: self.address.library_path.clone(),
                table: self.address.table.clone(),
                row_id: self.address.row_id,
                msg: EditorMsg::Footprint(FootprintEditorMsg::GuidePlaced { x_mm, y_mm }),
            })
            .and_capture(),
        )
    }
}
