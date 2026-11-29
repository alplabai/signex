//! The sketch fixes Properties offers in the editor in view: Remove and
//! Convert to reference on a conflict row (Caner 2026-11-20), and Close gap on an open
//! outline's check line (mockup row 190). Also the 3D model section's
//! Attach STEP… and Remove (#3132), which send the editor's own messages.

use super::*;
use crate::library::editor::footprint::sketch_mode::SketchCanvasMsg;
use crate::library::editor::footprint::step_attach::StepModelMsg;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::{FpModelMsg, SketchFixMsg};

impl Signex {
    /// `Some(task)` when `panel_msg` is a sketch fix, else `None`.
    pub(super) fn handle_sketch_fix_message(
        &mut self,
        panel_msg: &PanelMsg,
    ) -> Option<Task<Message>> {
        let PanelMsg::SketchFix(fix) = panel_msg else {
            return None;
        };
        Some(match *fix {
            SketchFixMsg::ConflictRemoveClicked { constraint } => {
                self.fp_editor_remove_conflicting_constraint(constraint)
            }
            SketchFixMsg::ConflictConvertClicked(constraint) => {
                self.fp_editor_convert_conflicting_constraint(constraint)
            }
            SketchFixMsg::ConflictsShowClicked(constraint) => self.send_to_footprint_editor(
                FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::ConflictsShown(constraint)),
            ),
            SketchFixMsg::ConstraintSuppressToggled {
                constraint,
                suppressed,
            } => self.send_to_footprint_editor(FootprintEditorMsg::SketchCanvas(
                SketchCanvasMsg::SuppressionChanged {
                    constraint,
                    suppressed,
                },
            )),
            SketchFixMsg::CloseGapClicked { keep, merge } => {
                self.send_to_footprint_editor(FootprintEditorMsg::SketchCloseGapRequested {
                    keep,
                    merge,
                })
            }
            SketchFixMsg::AddFilletsClicked => {
                self.send_to_footprint_editor(FootprintEditorMsg::SketchAddFilletsRequested)
            }
            SketchFixMsg::ProfileRolePicked { seed, role } => {
                self.send_to_footprint_editor(FootprintEditorMsg::SketchProfileRolePicked {
                    seed,
                    role,
                })
            }
            SketchFixMsg::BakePreviewClicked => {
                self.send_to_footprint_editor(FootprintEditorMsg::SketchBakePreviewToggled)
            }
            SketchFixMsg::BakeClicked => {
                self.send_to_footprint_editor(FootprintEditorMsg::SketchBakeRequested)
            }
            SketchFixMsg::EditInSketchClicked => self.send_to_footprint_editor(
                FootprintEditorMsg::SetMode(crate::library::editor::footprint::EditorMode::Sketch),
            ),
            SketchFixMsg::ProfilePadNameEdited { seed, ref value } => self
                .send_to_footprint_editor(FootprintEditorMsg::SketchProfilePadNameEdited {
                    seed,
                    name: value.clone(),
                }),
            SketchFixMsg::JumpToPadClicked { entity } => {
                self.send_to_footprint_editor(FootprintEditorMsg::PadLink(
                    crate::library::editor::footprint::state::PadLinkMsg::PadLinkPressed { entity },
                ))
            }
        })
    }

    /// A press in the 3D model section (#3132): the STEP model flow of the
    /// footprint editor in view.
    pub(super) fn handle_fp_model_press(&mut self, press: FpModelMsg) -> Task<Message> {
        let step = match press {
            FpModelMsg::AttachClicked => StepModelMsg::AttachRequested,
            FpModelMsg::RemoveClicked => StepModelMsg::RemoveRequested,
        };
        self.send_to_footprint_editor(FootprintEditorMsg::StepModel(step))
    }

    /// A press in the Renumber Pads panel (mockup row 220): the editor's own
    /// message.
    pub(super) fn handle_fp_renumber_press(
        &mut self,
        press: crate::library::editor::footprint::RenumberMsg,
    ) -> Task<Message> {
        self.send_to_footprint_editor(FootprintEditorMsg::Renumber(press))
    }

    /// `msg` for the footprint editor in view; nothing without one.
    fn send_to_footprint_editor(&mut self, msg: FootprintEditorMsg) -> Task<Message> {
        let Some(path) = self.active_footprint_editor().map(|e| e.path.clone()) else {
            return Task::none();
        };
        self.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: PrimitiveEdit::Footprint(msg),
        }))
    }
}
