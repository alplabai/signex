//! Rooms in the Projects tree (#3305, mockup row 163): each sheet lists its
//! rooms, one row per channel of a sheet placed several times; rooms drawn by
//! hand sit in a "Board rooms" group under the PCB row. A row shows the
//! room's area and a chip of its own colour; a click selects it on the board.

use iced::Color;
use signex_i18n::{Arg, I18n, ids};
use signex_types::pcb::Room;
use signex_widgets::tree_view::{TreeIcon, TreeNode};
use uuid::Uuid;

/// Key of the group of rooms with no source sheet, under the PCB row.
pub(crate) const BOARD_ROOMS_KEY: &str = "board-rooms";
/// A room row's key is this followed by the room's uuid.
const ROOM_KEY_PREFIX: &str = "room:";

/// One room of a project's board, as the tree lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomRow {
    pub id: Uuid,
    pub name: String,
    /// The room's own `#RRGGBB` colour; `None` when it is not one.
    pub colour: Option<[u8; 3]>,
    pub area_mm2: f64,
    /// The placements from the root down to the sheet the room was made
    /// for; empty for a hand-drawn room.
    pub chain: Vec<Uuid>,
    /// The placement whose sheet row lists the room: the room's own, else
    /// the nearest listed ancestor's ([`Self::owned_by`]). `None` for a
    /// hand-drawn room.
    pub placement: Option<Uuid>,
}

impl RoomRow {
    pub fn of(room: &Room) -> Self {
        let chain = room
            .source
            .as_ref()
            .map_or_else(Vec::new, |s| s.sheet.chain().to_vec());
        RoomRow {
            id: room.uuid,
            name: room.name.clone(),
            colour: room.colour_rgb(),
            area_mm2: room.outline.area_mm2(),
            placement: chain.last().copied(),
            chain,
        }
    }

    /// The room with its sheet row settled: the deepest placement of its
    /// chain that a row of the tree carries (`listed`). A room whose sheet
    /// is nested deeper than the tree lists, or deduped under another
    /// parent, so goes under its nearest listed ancestor.
    pub fn owned_by(mut self, listed: &[Uuid]) -> Self {
        self.placement = self
            .chain
            .iter()
            .rev()
            .find(|p| listed.contains(p))
            .copied();
        self
    }
}

/// The room a tree row key names.
pub(crate) fn room_id_of_key(key: &str) -> Option<Uuid> {
    Uuid::parse_str(key.strip_prefix(ROOM_KEY_PREFIX)?).ok()
}

/// Whether `node` is a room row or the Board rooms group: neither is a
/// document, so counts and page numbers leave them out.
pub(crate) fn is_room_row(node: &TreeNode) -> bool {
    node.key == BOARD_ROOMS_KEY || room_id_of_key(&node.key).is_some()
}

/// `area` as the row's meta: whole numbers bare, else one decimal.
fn area_label(i18n: &I18n, area_mm2: f64) -> String {
    let rounded = (area_mm2 * 10.0).round() / 10.0;
    let number = if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    };
    i18n.message_plain(
        ids::PANELS_PROJECTS_ROOM_AREA,
        &[("area", Arg::from(number))],
    )
}

fn room_node(i18n: &I18n, room: &RoomRow) -> TreeNode {
    let node = TreeNode::leaf(room.name.clone(), TreeIcon::File)
        .with_key(format!("{ROOM_KEY_PREFIX}{}", room.id))
        .with_meta(area_label(i18n, room.area_mm2));
    match room.colour {
        Some(rgb) => {
            let swatch: Color = crate::kit::swatch::opaque(rgb);
            node.with_swatch(swatch)
        }
        None => node,
    }
}

/// The room rows of a sheet row: the rooms made for any of its
/// `placements`, one row each, in board order.
pub(super) fn sheet_room_nodes(
    i18n: &I18n,
    rooms: &[RoomRow],
    placements: &[Uuid],
) -> Vec<TreeNode> {
    rooms
        .iter()
        .filter(|r| r.placement.is_some_and(|p| placements.contains(&p)))
        .map(|r| room_node(i18n, r))
        .collect()
}

/// The "Board rooms" group: the rooms with no source sheet (`rooms` are
/// settled by [`RoomRow::owned_by`]). A sourced room whose every ancestor is
/// unlisted has no row to sit under, so it lands here too. `None` when there
/// is no such room.
pub(super) fn board_rooms_group(i18n: &I18n, rooms: &[RoomRow]) -> Option<TreeNode> {
    let kids: Vec<TreeNode> = rooms
        .iter()
        .filter(|r| r.placement.is_none())
        .map(|r| room_node(i18n, r))
        .collect();
    if kids.is_empty() {
        return None;
    }
    let label = i18n.message_plain(ids::PANELS_PROJECTS_BOARD_ROOMS, &[]);
    Some(TreeNode::branch(label, TreeIcon::Folder, kids).with_key(BOARD_ROOMS_KEY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb::{Point, RoomOutline, RoomSource};
    use signex_types::schematic::InstancePath;

    fn i18n() -> I18n {
        I18n::new(&signex_i18n::LanguagePref::Locale("en-US".to_owned()))
    }

    fn rect(w: f64, h: f64) -> RoomOutline {
        RoomOutline::rect_between(Point::new(0.0, 0.0), Point::new(w, h))
    }

    #[test]
    fn a_room_row_has_its_area_and_its_own_colour() {
        let room = Room::drawn(
            Uuid::from_u128(7),
            "Power".into(),
            "#C8A02C",
            rect(20.0, 15.0),
        );
        let node = room_node(&i18n(), &RoomRow::of(&room));
        assert_eq!(node.meta.as_deref(), Some("300 mm²"));
        assert_eq!(node.swatch, Some(Color::from_rgb8(0xC8, 0xA0, 0x2C)));
        assert_eq!(room_id_of_key(&node.key), Some(Uuid::from_u128(7)));
        assert!(is_room_row(&node));
    }

    #[test]
    fn a_fractional_area_keeps_one_decimal() {
        assert_eq!(area_label(&i18n(), 12.54), "12.5 mm²");
    }

    #[test]
    fn a_room_with_a_source_names_its_placement_and_a_drawn_one_none() {
        let mut room = Room::drawn(Uuid::nil(), "A".into(), "#2CA8B8", rect(1.0, 1.0));
        assert_eq!(RoomRow::of(&room).placement, None);
        let at = Uuid::from_u128(0xA);
        room.source = Some(RoomSource {
            sheet: InstancePath::from_chain(vec![at]),
            channel: Some(1),
        });
        assert_eq!(RoomRow::of(&room).placement, Some(at));
    }

    #[test]
    fn a_nested_room_goes_to_its_nearest_listed_ancestor() {
        let (a, b) = (Uuid::from_u128(0xA), Uuid::from_u128(0xB));
        let mut room = Room::drawn(Uuid::nil(), "A".into(), "#2CA8B8", rect(1.0, 1.0));
        room.source = Some(RoomSource {
            sheet: InstancePath::from_chain(vec![a, b, Uuid::from_u128(0xC)]),
            channel: None,
        });
        let row = RoomRow::of(&room);
        assert_eq!(row.clone().owned_by(&[a, b]).placement, Some(b));
        assert_eq!(row.clone().owned_by(&[a]).placement, Some(a));
        assert_eq!(row.owned_by(&[]).placement, None);
    }
}
