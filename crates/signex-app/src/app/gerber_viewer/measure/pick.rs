//! Where a Measure click lands: a snap to the nearest pad, hole or track
//! corner on a visible layer, or the object under it, and what a click or a
//! move does to the measurement under way.

use pcb_geom::PointNm;
use signex_gerber::{Polarity, Reading, Snap, edge_gap};

use super::state::{Anchor, MeasureMode, Measurement, Pending, Subject};
use crate::app::gerber_viewer::state::covers;
use crate::app::gerber_viewer::{ObjectRef, OpenPackage};

/// How far a snap reaches, in times the click's own tolerance: a centre
/// pulls from further than an object is hit.
const SNAP_REACH: i64 = 3;
/// How far from a pinned label a click selects it, in times the tolerance.
const LABEL_REACH: i64 = 2;

impl OpenPackage {
    /// Where a click at `at` lands as a point: snapped to the nearest
    /// anchor or edge of a visible layer's objects (the top layer wins a
    /// tie), or `at` itself with Snap off or nothing near.
    pub fn measure_anchor(&self, at: PointNm, tolerance: i64) -> Anchor {
        let free = Anchor { at, subject: None };
        if !self.measure.snap {
            return free;
        }
        let reach = tolerance.saturating_mul(SNAP_REACH);
        let mut best: Option<(Snap, ObjectRef)> = None;
        for layer in self.measure_layers() {
            for (index, object) in self.package.layers[layer].image.objects.iter().enumerate() {
                if object.polarity == Polarity::Clear || !covers(object, at, reach) {
                    continue;
                }
                let Some(snap) = object.snap(at, reach) else {
                    continue;
                };
                if best.is_none_or(|(held, _)| snap.distance_sq <= held.distance_sq) {
                    best = Some((
                        snap,
                        ObjectRef {
                            layer,
                            object: index,
                        },
                    ));
                }
            }
        }
        match best {
            Some((snap, object)) => Anchor {
                at: snap.at,
                subject: Some(Subject {
                    object,
                    kind: snap.kind,
                }),
            },
            None => free,
        }
    }

    /// The topmost visible object at `at` that Object to object can take:
    /// not a plane (a region) and not a clear-polarity cut-out.
    pub fn measure_pick(&self, at: PointNm, tolerance: i64) -> Option<ObjectRef> {
        self.measure_layers().into_iter().rev().find_map(|layer| {
            let objects = &self.package.layers[layer].image.objects;
            objects
                .iter()
                .enumerate()
                .rev()
                .find(|(_, object)| {
                    !object.is_region()
                        && object.polarity == Polarity::Dark
                        && covers(object, at, tolerance)
                })
                .map(|(object, _)| ObjectRef { layer, object })
        })
    }

    /// The visible layers, bottom first as they draw.
    fn measure_layers(&self) -> Vec<usize> {
        self.draw_order()
            .into_iter()
            .filter(|layer| self.looks.get(*layer).is_some_and(|look| look.visible))
            .collect()
    }

    /// A click while measuring: it picks a pinned label to select, else
    /// places the first or the second point or object.
    pub fn measure_click(&mut self, at: PointNm, tolerance: i64) {
        if !self.measure.active {
            return;
        }
        if !self.measure.has_pending()
            && let Some(place) = self.measure_label_at(at, tolerance)
        {
            self.measure.select(place);
            return;
        }
        match self.measure.mode {
            MeasureMode::PointToPoint => {
                let anchor = self.measure_anchor(at, tolerance);
                self.measure_place_point(anchor);
            }
            MeasureMode::ObjectToObject => {
                if let Some(object) = self.measure_pick(at, tolerance) {
                    self.measure_place_object(object);
                }
            }
        }
    }

    /// The pointer moved: after the first point the live readout follows.
    pub fn measure_move(&mut self, at: PointNm, tolerance: i64) {
        if self.measure.active && matches!(self.measure.pending, Some(Pending::Point(_))) {
            self.measure.cursor = Some(self.measure_anchor(at, tolerance));
        }
    }

    fn measure_place_point(&mut self, anchor: Anchor) {
        let pending = self.measure.pending;
        match pending {
            Some(Pending::Point(from)) => {
                self.measure.push(Measurement::Points { from, to: anchor });
            }
            _ => self.measure.pending = Some(Pending::Point(anchor)),
        }
    }

    fn measure_place_object(&mut self, object: ObjectRef) {
        let Some(Pending::Object(first)) = self.measure.pending else {
            self.measure.pending = Some(Pending::Object(object));
            return;
        };
        if first == object {
            return;
        }
        if let Some(item) = self.measure_objects(first, object) {
            self.measure.push(item);
        }
    }

    /// The gap and the centre distance of two objects; `None` when neither
    /// can be taken (no shapes, no centres).
    fn measure_objects(&self, first: ObjectRef, second: ObjectRef) -> Option<Measurement> {
        let (a, b) = (self.object(first)?, self.object(second)?);
        let gap = edge_gap(a, b);
        let centres = match (a.centre(), b.centre()) {
            (Some(from), Some(to)) => Some(Reading { from, to }),
            _ => None,
        };
        (gap.is_some() || centres.is_some()).then_some(Measurement::Objects {
            first,
            second,
            gap,
            centres,
        })
    }

    /// The result whose label a click at `at` is near.
    fn measure_label_at(&self, at: PointNm, tolerance: i64) -> Option<usize> {
        let reach = i128::from(tolerance.saturating_mul(LABEL_REACH)).pow(2);
        self.measure
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.label_at().distance_sq(at) <= reach)
            .min_by_key(|(_, item)| item.label_at().distance_sq(at))
            .map(|(place, _)| place)
    }
}
