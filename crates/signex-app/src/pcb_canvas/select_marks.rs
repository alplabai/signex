//! The shapes a paint marks for the selection, kept between paints (#3744):
//! a pointer step that changes neither the index, the selection nor what
//! moves shares the last lists instead of cloning every selected shape.

use std::collections::BTreeSet;
use std::sync::Arc;

use pcb_geom::{ItemRef, Selection, Shape};
use uuid::Uuid;

use super::{MovingItems, PcbSelectionState};

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread built the selection's marks.
    pub(crate) static MARK_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The marks of the last paint and what they were built for.
#[derive(Debug)]
pub(super) struct MarkCache {
    index_build: u32,
    selection: Selection,
    moving: MovingItems,
    selected: Arc<[Shape]>,
    bodies: Arc<[Shape]>,
}

impl PcbSelectionState {
    /// The selected shapes and the bodies of selected footprints, without
    /// what is `moving`. Built once per index build, selection and carry.
    pub(super) fn marked_shapes(&mut self, moving: &MovingItems) -> (Arc<[Shape]>, Arc<[Shape]>) {
        if let Some(marks) = &self.marks
            && marks.index_build == self.index_builds
            && marks.selection == self.selection
            && marks.moving == *moving
        {
            return (Arc::clone(&marks.selected), Arc::clone(&marks.bodies));
        }
        let Some(index) = &self.index else {
            return Default::default();
        };
        #[cfg(test)]
        MARK_BUILDS.with(|n| n.set(n.get() + 1));
        let whole: BTreeSet<Uuid> = self
            .selection
            .items()
            .filter_map(|item| match item {
                ItemRef::Footprint(id) => Some(id),
                _ => None,
            })
            .collect();
        let (mut selected, mut bodies) = (Vec::new(), Vec::new());
        for indexed in index.items().filter(|i| !moving.holds(i.item)) {
            match indexed.item {
                ItemRef::Footprint(id) if whole.contains(&id) => {
                    bodies.push(indexed.shape.clone());
                }
                ItemRef::Pad { footprint, .. } if whole.contains(&footprint) => {
                    selected.push(indexed.shape.clone());
                }
                item if self.selection.contains(item) => selected.push(indexed.shape.clone()),
                _ => {}
            }
        }
        let (selected, bodies): (Arc<[Shape]>, Arc<[Shape]>) = (selected.into(), bodies.into());
        self.marks = Some(MarkCache {
            index_build: self.index_builds,
            selection: self.selection.clone(),
            moving: moving.clone(),
            selected: Arc::clone(&selected),
            bodies: Arc::clone(&bodies),
        });
        (selected, bodies)
    }
}
