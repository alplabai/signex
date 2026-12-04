//! What Measure holds on the open package: whether it is on, its mode and
//! snap switch, the measurement half made, and the results. Pure data and
//! pure rules; where a click lands is `pick.rs`.

use pcb_geom::PointNm;
use signex_gerber::{Gap, Reading, SnapKind};

use crate::app::gerber_viewer::ObjectRef;

/// What a click measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeasureMode {
    /// Two points, each snapped to the nearest pad, hole or track corner.
    #[default]
    PointToPoint,
    /// Two objects: the gap between their edges and between their centres.
    ObjectToObject,
}

/// What a point landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject {
    pub object: ObjectRef,
    pub kind: SnapKind,
}

/// One end of a point-to-point measurement: where it is, and the object it
/// snapped to (`None`: a free point).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub at: PointNm,
    pub subject: Option<Subject>,
}

/// One result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measurement {
    Points {
        from: Anchor,
        to: Anchor,
    },
    Objects {
        first: ObjectRef,
        second: ObjectRef,
        /// The closest approach of their edges; `None` when one has no shape.
        gap: Option<Gap>,
        /// Between their centres, where both have one.
        centres: Option<Reading>,
    },
}

impl Measurement {
    /// The two points the dimension runs between: the snapped points, or
    /// the nearest edges (the centres when no gap could be taken).
    pub fn ends(&self) -> (PointNm, PointNm) {
        match *self {
            Self::Points { from, to } => (from.at, to.at),
            Self::Objects { gap: Some(gap), .. } => (gap.from, gap.to),
            Self::Objects {
                centres: Some(centres),
                ..
            } => (centres.from, centres.to),
            Self::Objects { .. } => (PointNm::ORIGIN, PointNm::ORIGIN),
        }
    }

    /// The straight reading between [`Self::ends`].
    pub fn reading(&self) -> Reading {
        let (from, to) = self.ends();
        Reading { from, to }
    }

    /// Where the dimension's label sits: the middle of its ends.
    pub fn label_at(&self) -> PointNm {
        let (from, to) = self.ends();
        PointNm::new(from.x + (to.x - from.x) / 2, from.y + (to.y - from.y) / 2)
    }
}

/// The measurement half made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    /// The first point is placed.
    Point(Anchor),
    /// The first object is picked.
    Object(ObjectRef),
}

/// Measure on one open package. Tab only: nothing here is saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasureState {
    /// Measuring: clicks measure instead of selecting.
    pub active: bool,
    pub mode: MeasureMode,
    pub snap: bool,
    pub pending: Option<Pending>,
    /// Where the pointer is after the first point, snapped as a click
    /// would be, for the live readout.
    pub cursor: Option<Anchor>,
    pub items: Vec<Measurement>,
    /// The result picked in the list or on the board, by its place.
    pub selected: Option<usize>,
}

impl Default for MeasureState {
    fn default() -> Self {
        Self {
            active: false,
            mode: MeasureMode::default(),
            snap: true,
            pending: None,
            cursor: None,
            items: Vec::new(),
            selected: None,
        }
    }
}

impl MeasureState {
    /// Measuring starts, or stops with a half-made measurement let go.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        self.drop_pending();
    }

    pub fn toggle(&mut self) {
        self.set_active(!self.active);
    }

    /// A mode change lets go of a half-made measurement, which the other
    /// mode cannot finish.
    pub fn set_mode(&mut self, mode: MeasureMode) {
        if self.mode != mode {
            self.mode = mode;
            self.drop_pending();
        }
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Cancel the half-made measurement. Whether there was one.
    pub fn cancel_pending(&mut self) -> bool {
        let had = self.has_pending();
        self.drop_pending();
        had
    }

    fn drop_pending(&mut self) {
        self.pending = None;
        self.cursor = None;
    }

    /// A finished result is kept and selected.
    pub fn push(&mut self, item: Measurement) {
        self.drop_pending();
        self.items.push(item);
        self.selected = Some(self.items.len() - 1);
    }

    pub fn select(&mut self, place: usize) {
        if place < self.items.len() {
            self.selected = Some(place);
        }
    }

    /// The selected result goes. Whether there was one.
    pub fn delete_selected(&mut self) -> bool {
        let Some(place) = self.selected.filter(|place| *place < self.items.len()) else {
            return false;
        };
        self.items.remove(place);
        self.selected = None;
        true
    }

    /// The result at `place` goes (its row's trash button). The selection
    /// stays on the same result, or goes with it. Whether there was one.
    pub fn remove(&mut self, place: usize) -> bool {
        if place >= self.items.len() {
            return false;
        }
        self.items.remove(place);
        self.selected = match self.selected {
            Some(picked) if picked == place => None,
            Some(picked) if picked > place => Some(picked - 1),
            other => other,
        };
        true
    }

    /// Every result and a half-made one go.
    pub fn clear_all(&mut self) {
        self.items.clear();
        self.selected = None;
        self.drop_pending();
    }
}
