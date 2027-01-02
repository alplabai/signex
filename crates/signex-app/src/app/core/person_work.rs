//! What a person is in the middle of on a document, which a client's step,
//! restore or edit must not cut under: what they draw, type or move is
//! anchored to what is there now (#1831, #2548, #3915). The interface says
//! what it holds; whether that stops the client, and in which words, is
//! decided here.

/// Why a client may not change the sheet a person works on. `drawing`: a
/// wire or a shape is being drawn. `typing`: text is typed into an item and
/// not entered. `move_armed`: a move waits for its click. Of several things
/// the first is named.
pub(crate) const fn sheet_held_by_person(
    drawing: bool,
    typing: bool,
    move_armed: bool,
) -> Option<&'static str> {
    if drawing {
        Some("the person is drawing on this sheet; try again when the wire is done")
    } else if typing {
        Some("the person is typing into an item of this sheet; try again when done")
    } else if move_armed {
        Some("the person has a move armed on this sheet; try again when it is done")
    } else {
        None
    }
}

/// [`sheet_held_by_person`] for a board, where a route being drawn and a
/// paused placement are `drawing` too.
pub(crate) const fn board_work_of_person(
    drawing: bool,
    typing: bool,
    move_armed: bool,
) -> Option<&'static str> {
    if drawing {
        Some("the person is drawing on this board; try again when the shape is done")
    } else if typing {
        Some("the person is typing into an item of this board; try again when done")
    } else if move_armed {
        Some("the person has a move armed on this board; try again when it is done")
    } else {
        None
    }
}

/// Why a client may not put the board called `name` back: its open board
/// sketch would write its copy over it, and what is typed or drawn and not
/// yet on the board would be lost (`busy`, from [`board_work_of_person`]).
pub(crate) fn board_held_by_person(
    name: &str,
    has_sketch_open: bool,
    busy: Option<&'static str>,
) -> Option<String> {
    if has_sketch_open {
        return Some(format!(
            "{name} has its board sketch open; nothing was changed. Ask the person to close it"
        ));
    }
    busy.map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::{board_held_by_person, board_work_of_person, sheet_held_by_person};

    #[test]
    fn of_several_things_the_first_is_named() {
        for (drawing, typing, word) in [
            (false, false, "move armed"),
            (false, true, "typing"),
            (true, true, "drawing"),
        ] {
            let sheet = sheet_held_by_person(drawing, typing, true).unwrap_or_default();
            assert!(
                sheet.contains(word) && sheet.contains("this sheet"),
                "{sheet}"
            );
            let board = board_work_of_person(drawing, typing, true).unwrap_or_default();
            assert!(
                board.contains(word) && board.contains("this board"),
                "{board}"
            );
        }
        assert_eq!(sheet_held_by_person(false, false, false), None);
        assert_eq!(board_work_of_person(false, false, false), None);
    }

    #[test]
    fn an_open_board_sketch_holds_the_board_before_anything_else() {
        let busy = board_work_of_person(false, false, true);
        let why = board_held_by_person("top.snxpcb", true, busy).unwrap_or_default();
        assert!(
            why.starts_with("top.snxpcb has its board sketch open"),
            "{why}"
        );
        let why = board_held_by_person("top.snxpcb", false, busy);
        assert_eq!(why.as_deref(), busy);
        assert_eq!(board_held_by_person("top.snxpcb", false, None), None);
    }
}
