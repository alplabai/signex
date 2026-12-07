//! The stored frame of every timing diagram on the open sheets follows its
//! source and its project's text size (#3623): run before the drawings sync
//! after every update, so a text size change, a sheet that opens, an undo
//! or a reload all end on the laid-out frame (`timing_frame_mm`). The size
//! is a cache, set outside the history (`Engine::refresh_timing_frames`).
//! Rules: `docs/architecture/snxsch-timing-diagram.md`, "Stored fields".

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

use signex_output::timing::timing_frame_mm;
use signex_types::schematic::SchTimingDiagram;

use crate::app::Signex;
use crate::schematic_runtime::RenderInvalidation;

/// A diagram's source, stored size and text em, hashed: what its frame
/// depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FrameKey(u64);

fn frame_key(diagram: &SchTimingDiagram, text_mm: f64) -> FrameKey {
    let mut hasher = std::hash::DefaultHasher::new();
    diagram.source.hash(&mut hasher);
    diagram.size_mm.map(f64::to_bits).hash(&mut hasher);
    text_mm.to_bits().hash(&mut hasher);
    FrameKey(hasher.finish())
}

/// The frames laid out so far, kept while an open sheet asks for them, so a
/// source is laid out once per text size, not once per update.
#[derive(Debug, Default)]
pub(crate) struct FrameCache(HashMap<FrameKey, [f64; 2]>);

impl FrameCache {
    fn frame(&mut self, diagram: &SchTimingDiagram, text_mm: f64) -> (FrameKey, [f64; 2]) {
        let key = frame_key(diagram, text_mm);
        let frame = *self
            .0
            .entry(key)
            .or_insert_with(|| timing_frame_mm(diagram, text_mm));
        (key, frame)
    }
}

impl Signex {
    /// Set each open sheet's timing frames from their sources at their
    /// project's text size, and redraw the canvases of a sheet that moved.
    pub(super) fn sync_timing_frames(&mut self) {
        let cache = &mut self.ui_state.timing.frames;
        let mut in_use = HashSet::new();
        let mut moved: Vec<(PathBuf, f64)> = Vec::new();
        for (path, engine) in &self.document_state.engines {
            let text_mm = (self.document_state.schematic_defaults_for(path)).placed_text_mm();
            let mut stale = false;
            for diagram in engine.document().timing_diagrams() {
                let (key, frame) = cache.frame(diagram, text_mm);
                in_use.insert(key);
                stale |= frame.map(f64::to_bits) != diagram.size_mm.map(f64::to_bits);
            }
            if stale {
                moved.push((path.clone(), text_mm));
            }
        }
        cache.0.retain(|key, _| in_use.contains(key));
        for (path, text_mm) in moved {
            let cache = &mut self.ui_state.timing.frames;
            let Some(engine) = self.document_state.engines.get_mut(&path) else {
                continue;
            };
            if engine.refresh_timing_frames(|diagram| cache.frame(diagram, text_mm).1) {
                let shown = self.document_state.active_path.as_deref() == Some(path.as_path());
                self.refresh_slots_from_engine(&path, shown, RenderInvalidation::DRAWINGS, false);
            }
        }
    }
}
