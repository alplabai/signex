//! The Guides section's + (#2727, Caner 2026-12-16): whether its menu of
//! Vertical and Horizontal is open, and the guide a pick armed. The next
//! canvas click places the armed guide there, once; Esc drops it. Guides
//! stay session-only: none of this is stored or undone.

use super::{FootprintEditorState, Guide, GuideAxis};
use crate::panels::FpGuideMsg;

/// The + menu and the guide it armed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GuideAdd {
    /// The menu under the + is open.
    pub menu_open: bool,
    /// The direction the next canvas click places a guide of.
    pub armed: Option<GuideAxis>,
}

impl GuideAdd {
    /// One message of the + and its menu. A pick closes the menu and arms
    /// the guide.
    pub fn apply(&mut self, msg: FpGuideMsg) {
        match msg {
            FpGuideMsg::MenuToggled => self.menu_open = !self.menu_open,
            FpGuideMsg::MenuClosed => self.menu_open = false,
            FpGuideMsg::VerticalPicked => self.arm(GuideAxis::Vertical),
            FpGuideMsg::HorizontalPicked => self.arm(GuideAxis::Horizontal),
        }
    }

    fn arm(&mut self, axis: GuideAxis) {
        self.menu_open = false;
        self.armed = Some(axis);
    }

    /// Neither the menu open nor a guide armed: Esc has nothing here.
    pub fn is_idle(&self) -> bool {
        *self == Self::default()
    }

    /// Esc: close the menu and drop the armed guide; nothing is added.
    /// Whether there was either.
    pub fn cancel(&mut self) -> bool {
        let had = !self.is_idle();
        *self = Self::default();
        had
    }
}

impl FootprintEditorState {
    /// A canvas click at `at` (model mm) while a guide is armed: the guide
    /// goes through it, x for a vertical one and y for a horizontal one,
    /// and the + releases. Whether a guide was placed.
    pub fn place_armed_guide(&mut self, at: (f64, f64)) -> bool {
        let Some(axis) = self.guide_add.armed.take() else {
            return false;
        };
        let position_mm = match axis {
            GuideAxis::Vertical => at.0,
            GuideAxis::Horizontal => at.1,
        };
        self.guides.push(Guide {
            axis,
            position_mm,
            enabled: true,
        });
        true
    }
}
