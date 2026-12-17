//! A timing diagram's stored `size_mm` is a cache of its frame (#3623): the
//! app lays the frame out from the source and the project's text size and
//! sets it here, outside the history. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Stored fields".

use signex_types::schematic::{SchDrawing, SchTimingDiagram};

use crate::Engine;

impl Engine {
    /// Set each timing diagram's `size_mm` to what `frame` answers for it.
    /// Not an edit: no history entry, and neither [`Self::revision`] nor
    /// [`Self::connectivity_revision`] moves, so a save in flight, an
    /// agent's edit list and the dirty state read the document as unchanged.
    /// When a size changed it answers a fresh stamp, one no engine revision
    /// ever takes, for the caller to stamp the caches of the drawn boxes
    /// with (a canvas snapshot and its hit index); `None` when none changed.
    pub fn refresh_timing_frames(
        &mut self,
        mut frame: impl FnMut(&SchTimingDiagram) -> [f64; 2],
    ) -> Option<u64> {
        let mut changed = false;
        for drawing in &mut self.document.drawings {
            if let SchDrawing::TimingDiagram(diagram) = drawing {
                let size = frame(diagram);
                // Bits, not `==`: a NaN kept as the fallback is no change.
                if size.map(f64::to_bits) != diagram.size_mm.map(f64::to_bits) {
                    diagram.size_mm = size;
                    changed = true;
                }
            }
        }
        changed.then(crate::next_revision)
    }
}

#[cfg(test)]
mod tests {
    use signex_types::schematic::{Point, SchematicSheet};
    use uuid::Uuid;

    use super::*;

    fn engine_with(size: [f64; 2]) -> Engine {
        let diagram = SchTimingDiagram::new(
            Uuid::from_u128(0x3623),
            Point::new(10.0, 20.0),
            "{ signal: [] }".to_string(),
            size,
        );
        let sheet = SchematicSheet {
            drawings: vec![SchDrawing::TimingDiagram(diagram)],
            ..SchematicSheet::default()
        };
        Engine::new(sheet).expect("engine")
    }

    fn size_of(engine: &Engine) -> [f64; 2] {
        let diagram = engine.document().timing_diagrams().next();
        diagram.expect("the diagram").size_mm
    }

    /// A new frame is set outside the history; no revision moves, and the
    /// stamp is none of the engine's revisions.
    #[test]
    fn a_new_frame_is_set_without_an_edit() {
        let mut engine = engine_with([40.0, 10.0]);
        let (revision, wires) = (engine.revision(), engine.connectivity_revision());
        let stamp = engine.refresh_timing_frames(|_| [80.0, 20.0]);
        assert_eq!(size_of(&engine), [80.0, 20.0]);
        assert!(!engine.can_undo(), "no history step");
        assert_eq!(engine.revision(), revision);
        assert_eq!(engine.connectivity_revision(), wires);
        let stamp = stamp.expect("a stamp");
        assert!(stamp != revision && stamp != wires && stamp != 0);
    }

    /// The same frame, a NaN fallback included, changes nothing.
    #[test]
    fn the_same_frame_answers_no_stamp() {
        for size in [[40.0, 10.0], [f64::NAN, 10.0]] {
            let mut engine = engine_with(size);
            let revision = engine.revision();
            assert_eq!(engine.refresh_timing_frames(|d| d.size_mm), None);
            assert_eq!(engine.revision(), revision);
        }
    }
}
