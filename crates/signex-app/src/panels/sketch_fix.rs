//! The sketch fixes the Properties panel offers in the editor in view:
//! Remove, Convert to reference, Show conflicts and Suppressed on a
//! conflict row (Caner 2026-11-20, #2687, #3015), Suppressed in the
//! Suppressed constraints section (#2687),
//! and Close gap on an open outline's check line (mockup row 190).

use signex_sketch::id::{ConstraintId, SketchEntityId};

/// The user picked a fix for the sketch in view.
#[derive(Debug, Clone, PartialEq)]
pub enum SketchFixMsg {
    /// Remove on a conflict row: delete that constraint, one undo step.
    ConflictRemoveClicked { constraint: ConstraintId },
    /// Convert to reference on a conflict row of a dimension (mockup row
    /// 187, item E4): that dimension measures from now on, one undo step.
    ConflictConvertClicked(ConstraintId),
    /// Show conflicts on a conflict row (#3015): select and frame the
    /// conflict, as the constraint menu's row does.
    ConflictsShowClicked(ConstraintId),
    /// The Suppressed check box on a conflict row or in the Suppressed
    /// constraints section (#2687): suppress that constraint, or switch it
    /// on again, one undo step.
    ConstraintSuppressToggled {
        constraint: ConstraintId,
        suppressed: bool,
    },
    /// Close gap on an open outline's check line: join the two open ends,
    /// one undo step.
    CloseGapClicked {
        keep: SketchEntityId,
        merge: SketchEntityId,
    },
    /// Add fillets on the failing inside corners (mockup row 179d), one undo
    /// step.
    AddFilletsClicked,
    /// A role picked on a row of the Roles section (mockup row 190): the
    /// closed profile through `seed` takes it, one undo step.
    ProfileRolePicked {
        seed: SketchEntityId,
        role: crate::library::messages::RoleTag,
    },
    /// Bake preview in the Roles section.
    BakePreviewClicked,
    /// Bake in the Roles section.
    BakeClicked,
    /// Edit in Sketch on the Bake outcome (mockup row 190).
    EditInSketchClicked,
    /// Jump to pad on the Linked pad row (mockup row 192, item D6): show the
    /// pad `entity` drives, in Footprint mode.
    JumpToPadClicked { entity: SketchEntityId },
    /// The Name field of a row of the Bake as list was typed in (mockup row
    /// 219): the pad of the profile through `seed` takes `value`.
    ProfilePadNameEdited {
        seed: SketchEntityId,
        value: String,
    },
}
