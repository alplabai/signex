//! The box around one board object, found by its uuid (#3068): what a mark
//! keyed by an object id is drawn around.

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::index::{ItemRef, entries};
use crate::rect::RectNm;

/// The box around the object of `board` whose uuid is `id`, from the shapes
/// the selection index holds for it ([`BoardIndex::build_selectable`]): a
/// footprint's body, a pad, a track, a via, a free pad, arc or dimension, a
/// board text or drawing, or a zone's or room's outline. A footprint's
/// designator and comment are left out. `None` when nothing selectable has
/// the id or its geometry is out of range.
///
/// [`BoardIndex::build_selectable`]: crate::BoardIndex::build_selectable
pub fn item_box(board: &PcbBoard, id: Uuid) -> Option<RectNm> {
    let found = entries(board, true, &|uuid| uuid == id);
    found
        .items
        .iter()
        .filter(|entry| !matches!(entry.item, ItemRef::FootprintText { .. }))
        .map(|entry| entry.shape.aabb())
        .chain(found.areas.iter().map(|area| area.bounds))
        .reduce(|a, b| a.union(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::PointNm;
    use signex_types::pcb::{Point, Room, RoomOutline, Segment};

    fn board(segments: Vec<Segment>) -> PcbBoard {
        PcbBoard {
            sketch: None,
            stackup: None,
            rooms: Vec::new(),
            options: Default::default(),
            uuid: Uuid::nil(),
            version: 1,
            generator: String::new(),
            thickness: 1.6,
            outline: Vec::new(),
            layers: Vec::new(),
            setup: None,
            nets: Vec::new(),
            footprints: Vec::new(),
            segments,
            vias: Vec::new(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            free: Default::default(),
            unknown: Default::default(),
        }
    }

    #[test]
    fn a_track_is_boxed_with_its_width_and_an_unknown_id_is_not() {
        let id = Uuid::from_u128(1);
        let board = board(vec![Segment {
            locked: false,
            attributes: Default::default(),
            uuid: id,
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            width: 0.2,
            layer: "TopCopper".into(),
            net: 0,
            unknown_columns: Default::default(),
        }]);
        let boxed = item_box(&board, id).expect("the track");
        assert_eq!(boxed.min, PointNm::new(-100_000, -100_000));
        assert_eq!(boxed.max, PointNm::new(10_100_000, 100_000));
        assert_eq!(item_box(&board, Uuid::from_u128(2)), None);
    }

    /// A room is not copper: its box comes from the selection index's
    /// entries for it, as a dimension's or a drawing's does.
    #[test]
    fn a_room_is_boxed_by_its_outline() {
        let id = Uuid::from_u128(9);
        let mut board = board(Vec::new());
        board.rooms.push(Room::drawn(
            id,
            "dcdc".into(),
            "#A058C8",
            RoomOutline::Rect {
                x_mm: -5.0,
                y_mm: -5.0,
                w_mm: 50.0,
                h_mm: 30.0,
            },
        ));
        let boxed = item_box(&board, id).expect("the room");
        assert_eq!(boxed.min, PointNm::new(-5_000_000, -5_000_000));
        assert_eq!(boxed.max, PointNm::new(45_000_000, 25_000_000));
    }
}
