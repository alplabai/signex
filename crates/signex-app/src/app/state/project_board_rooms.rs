//! The rooms of each project's closed board, for the Projects tree (#3381).
//!
//! The tree never reads the disk, so the project-tree probe
//! ([`super::project_fs`]) reads a closed board's rooms off the UI thread. A
//! board is parsed again only when its modification time moved: the poll tick
//! would otherwise parse every closed board every time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_types::pcb::Room;

/// The rooms one read of a board found, and the file time it read.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardRooms {
    /// `None` where the platform gives no time: such a board is read on
    /// every probe.
    pub modified: Option<SystemTime>,
    pub rooms: Vec<Room>,
}

/// Read the rooms of each board in `boards`, reusing the `known` read of a
/// board whose file time is unchanged. A board that is missing or does not
/// parse has no entry, so the tree lists no rooms for it. Blocking: call it
/// off the UI thread.
pub fn read_board_rooms(
    boards: &[PathBuf],
    known: &HashMap<PathBuf, BoardRooms>,
) -> HashMap<PathBuf, BoardRooms> {
    let mut found = HashMap::new();
    for board in boards {
        let Ok(meta) = std::fs::metadata(board) else {
            continue;
        };
        let modified = meta.modified().ok();
        let unchanged = known
            .get(board)
            .filter(|read| modified.is_some() && read.modified == modified);
        let read = match unchanged {
            Some(read) => Some(read.clone()),
            None => parse_rooms(board).map(|rooms| BoardRooms { modified, rooms }),
        };
        if let Some(read) = read {
            found.insert(board.clone(), read);
        }
    }
    found
}

/// The rooms of the board file at `path`; `None` when it has no board's name
/// or cannot be read or parsed (the open reports that, the tree only leaves
/// the rooms out).
fn parse_rooms(path: &Path) -> Option<Vec<Room>> {
    signex_types::listed_files::may_read_as_board(path).ok()?;
    let text = std::fs::read_to_string(path).ok()?;
    let pcb = signex_types::format::SnxPcb::parse(&text).ok()?;
    Some(pcb.board.rooms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb::{PcbBoard, Point, RoomOutline};
    use uuid::Uuid;

    fn write_board(path: &Path, names: &[&str]) {
        let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(0xB0),
            "setup": {"grid_size": 0.5},
            "outline": [],
            "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
            "footprints": []
        }))
        .expect("the fixture board");
        for (n, name) in names.iter().enumerate() {
            let outline = RoomOutline::rect_between(Point::new(0.0, 0.0), Point::new(4.0, 5.0));
            let id = Uuid::from_u128(n as u128 + 1);
            board
                .rooms
                .push(Room::drawn(id, (*name).into(), "#2CA8B8", outline));
        }
        let text = signex_types::format::SnxPcb::new(board)
            .write_string()
            .expect("the board writes");
        std::fs::write(path, text).expect("write the board");
    }

    fn names(read: &HashMap<PathBuf, BoardRooms>, path: &Path) -> Vec<String> {
        read[path].rooms.iter().map(|r| r.name.clone()).collect()
    }

    /// #3381: a closed board's rooms come from its file; an unchanged file
    /// keeps the last read, a rewritten one is read again.
    #[test]
    fn a_closed_boards_rooms_are_read_and_reread_only_when_it_changes() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let board = tmp.path().join("b.snxpcb");
        write_board(&board, &["Power"]);
        let boards = vec![board.clone()];

        let first = read_board_rooms(&boards, &HashMap::new());
        assert_eq!(names(&first, &board), ["Power"]);

        // A known read with the file's time is reused, not parsed again.
        let mut known = first.clone();
        known.get_mut(&board).expect("read").rooms.clear();
        assert!(read_board_rooms(&boards, &known)[&board].rooms.is_empty());

        write_board(&board, &["Power", "Radio"]);
        let file = std::fs::File::options()
            .write(true)
            .open(&board)
            .expect("open");
        file.set_modified(SystemTime::now() + std::time::Duration::from_secs(60))
            .expect("set mtime");
        assert_eq!(
            names(&read_board_rooms(&boards, &known), &board),
            ["Power", "Radio"]
        );
    }

    #[test]
    fn a_missing_or_unreadable_board_lists_no_rooms() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let broken = tmp.path().join("broken.snxpcb");
        std::fs::write(&broken, "not a board").expect("write");
        // A whole board under a name no board has is not read.
        let misnamed = tmp.path().join("board.txt");
        write_board(&misnamed, &["Power"]);
        let boards = vec![tmp.path().join("gone.snxpcb"), broken, misnamed];
        assert!(read_board_rooms(&boards, &HashMap::new()).is_empty());
    }
}
