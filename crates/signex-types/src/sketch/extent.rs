//! The extent of a set of sketch entities in world mm, from their stored
//! coordinates: what a view frames (#3015, Show conflicts).

use std::collections::HashSet;

use crate::sketch::data::SketchData;
use crate::sketch::entity::EntityKind;
use crate::sketch::id::SketchEntityId;

impl SketchData {
    /// The box `(min_x, min_y, max_x, max_y)` around the entities `ids`
    /// name: each point, the points a line, arc or circle is drawn
    /// through, and a circle's full radius. `None` when none of them is in
    /// the sketch.
    pub fn extent_mm(&self, ids: &[SketchEntityId]) -> Option<(f64, f64, f64, f64)> {
        let wanted: HashSet<SketchEntityId> = ids.iter().copied().collect();
        let mut points: HashSet<SketchEntityId> = HashSet::new();
        let mut boxes: Vec<(f64, f64, f64, f64)> = Vec::new();
        for entity in self.entities.iter().filter(|e| wanted.contains(&e.id)) {
            points.extend(entity.point_refs());
            if let EntityKind::Circle { center, radius } = entity.kind
                && let Some((x, y)) = self.point_mm(center)
            {
                boxes.push((x - radius, y - radius, x + radius, y + radius));
            }
        }
        boxes.extend(
            points
                .into_iter()
                .filter_map(|id| self.point_mm(id))
                .map(|(x, y)| (x, y, x, y)),
        );
        boxes
            .into_iter()
            .reduce(|(a, b, c, d), (x0, y0, x1, y1)| (a.min(x0), b.min(y0), c.max(x1), d.max(y1)))
    }

    /// The stored coordinates of point `id`.
    fn point_mm(&self, id: SketchEntityId) -> Option<(f64, f64)> {
        self.entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| match e.kind {
                EntityKind::Point { x, y } => Some((x, y)),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::entity::Entity;
    use crate::sketch::plane::PlaneId;

    #[test]
    fn the_extent_covers_points_lines_and_a_circle_radius() {
        let plane = PlaneId::new();
        let (a, b, c) = (
            SketchEntityId::new(),
            SketchEntityId::new(),
            SketchEntityId::new(),
        );
        let (line, circle) = (SketchEntityId::new(), SketchEntityId::new());
        let sketch = SketchData {
            entities: vec![
                Entity::new(a, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
                Entity::new(b, plane, EntityKind::Point { x: 4.0, y: 1.0 }),
                Entity::new(c, plane, EntityKind::Point { x: 10.0, y: 10.0 }),
                Entity::new(line, plane, EntityKind::Line { start: a, end: b }),
                Entity::new(
                    circle,
                    plane,
                    EntityKind::Circle {
                        center: c,
                        radius: 2.0,
                    },
                ),
            ],
            ..SketchData::default()
        };
        assert_eq!(sketch.extent_mm(&[line]), Some((0.0, 0.0, 4.0, 1.0)));
        assert_eq!(sketch.extent_mm(&[circle]), Some((8.0, 8.0, 12.0, 12.0)));
        assert_eq!(sketch.extent_mm(&[b]), Some((4.0, 1.0, 4.0, 1.0)));
        assert_eq!(sketch.extent_mm(&[SketchEntityId::new()]), None);
        assert_eq!(sketch.extent_mm(&[]), None);
    }
}
