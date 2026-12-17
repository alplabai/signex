//! A footprint draft's undo step and the field key that coalesces typing
//! into one step (ADR-0006, "Before 4a: the footprint draft"). Core-bound and
//! UI-free: listed as a UI-free module in `scripts/uifree-state.txt`.

use crate::app::footprint_pad::EditorPad;

/// Identifies one field of one target (a pad index, a sketch entity or
/// array id as `u128`) for `FootprintDocument::record_edit` coalescing.
pub type FieldEditKey = (&'static str, u128);

/// v0.24 Phase 1 (Track B) — coarse-grained undo snapshot. Captures
/// the canonical state needed to roll back any footprint edit:
/// - the full multi-footprint `FootprintFile` (typically <50 KB of
///   in-memory representation),
/// - the active footprint index,
/// - the draft's `EditorPad` list,
/// - the centres a pattern kind switch had minted,
/// - the step's id, under which the editor's view state keeps the
///   selection the step gives back (`state::selection_memo`).
///
/// Stored by-value (not by-Arc) so undo/redo never aliases the live
/// state. Memory cost: ~5 KB × `HISTORY_DEPTH` = ~500 KB per editor.
/// Acceptable for v0.24; fine-grained inverse ops can replace this
/// later if memory becomes load-bearing.
#[derive(Debug, Clone)]
pub struct FootprintHistorySnapshot {
    pub file: signex_library::FootprintFile,
    pub active_idx: usize,
    pub pads: Vec<EditorPad>,
    /// `FootprintContent::switch_minted_centres` when the step was taken.
    pub switch_minted_centres: std::collections::HashSet<signex_sketch::id::SketchEntityId>,
    /// This step's identity, shared by its clones; the selection memo keeps
    /// its entry while any of them is held.
    pub(in crate::app) step_id: std::sync::Arc<u64>,
    /// The save point when the step was captured, i.e. before the edit it
    /// precedes: `FootprintDocument::commit_history` gives it back, so an
    /// edit's own `mark_dirty` cannot cost the point.
    pub(in crate::app) point: signex_history::SavePoint,
    /// Who made the step and the revision it left (#3067).
    pub(in crate::app) stamp: signex_engine::StepStamp,
}

/// Carry the versions a save bumped, by footprint uuid, into `file`.
pub(in crate::app) fn apply_footprint_versions(
    file: &mut signex_library::FootprintFile,
    versions: &std::collections::HashMap<uuid::Uuid, String>,
) {
    for footprint in &mut file.footprints {
        if let Some(version) = versions.get(&footprint.uuid) {
            footprint.version.clone_from(version);
        }
    }
}
