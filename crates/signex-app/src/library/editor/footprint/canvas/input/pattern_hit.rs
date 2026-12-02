//! Which instance of a sketch pattern a right-click lands on (mockup rows
//! 221 and 126): the slot nearest the click, suppressed or kept, so the
//! menu offers Restore instance or Suppress instance.

use signex_sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use super::super::draw::{PAD_GHOST_RADIUS_MM, source_slots};
use crate::library::editor::footprint::state::PatternInstance;

/// How near `at` a slot must be to be found, mm.
#[derive(Clone, Copy)]
pub(super) enum Reach {
    /// A click: a circle source's radius or the ghost a suppressed pad slot
    /// draws, and never less than the given pick tolerance.
    Click(f64),
    /// A pad's own centre: the slot it stands on, to the micron.
    Pad,
}

/// The instance whose slot is nearest `at` (mm) within `reach`. The
/// source's own slot is no instance and is never found.
pub(super) fn instance_at(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    at: (f64, f64),
    reach: Reach,
) -> Option<PatternInstance> {
    let mut best: Option<(f64, PatternInstance)> = None;
    for array in &sketch.arrays {
        let Some(found) = source_slots(array, sketch, solve) else {
            continue;
        };
        let reach_mm = match reach {
            Reach::Click(tol_mm) => found.radius.unwrap_or(PAD_GHOST_RADIUS_MM).max(tol_mm),
            Reach::Pad => 1e-3,
        };
        for slot in found.slots.iter().filter(|s| (s.i, s.j) != (0, 0)) {
            let distance = (slot.at.0 - at.0).hypot(slot.at.1 - at.1);
            if distance <= reach_mm && best.is_none_or(|(nearest, _)| distance < nearest) {
                let instance = PatternInstance {
                    array_id: array.id,
                    i: slot.i,
                    j: slot.j,
                    is_suppressed: slot.suppressed,
                };
                best = Some((distance, instance));
            }
        }
    }
    best.map(|(_, instance)| instance)
}
