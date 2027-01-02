//! What a person is in the middle of on a document, which a client's step,
//! restore or edit must not cut under: what they draw, type or move is
//! anchored to what is there now (#1831, #2548, #3915). The interface says
//! what it holds; whether that stops the client, and in which words, is
//! decided here.

/// The person's work under way on one document, as the windows hold it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PersonWork {
    /// A wire, a shape or a route is being drawn, or a placement is paused.
    pub(crate) drawing: bool,
    /// Text is typed into an item and not entered.
    pub(crate) typing: bool,
    pub(crate) move_armed: bool,
}

impl PersonWork {
    /// Why a client may not change the sheet under this work. Of several
    /// things the first is named.
    pub(crate) const fn holds_sheet(self) -> Option<&'static str> {
        self.first_of(
            "the person is drawing on this sheet; try again when the wire is done",
            "the person is typing into an item of this sheet; try again when done",
            "the person has a move armed on this sheet; try again when it is done",
        )
    }

    /// [`Self::holds_sheet`] for a board.
    pub(crate) const fn holds_board(self) -> Option<&'static str> {
        self.first_of(
            "the person is drawing on this board; try again when the shape is done",
            "the person is typing into an item of this board; try again when done",
            "the person has a move armed on this board; try again when it is done",
        )
    }

    const fn first_of(
        self,
        drawing: &'static str,
        typing: &'static str,
        move_armed: &'static str,
    ) -> Option<&'static str> {
        if self.drawing {
            Some(drawing)
        } else if self.typing {
            Some(typing)
        } else if self.move_armed {
            Some(move_armed)
        } else {
            None
        }
    }
}

/// Why a client may not put the board called `name` back: its open board
/// sketch would write its copy over it, and what is typed or drawn and not
/// yet on the board would be lost (`busy`, from [`PersonWork::holds_board`]).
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
    use super::{PersonWork, board_held_by_person};

    const MOVING: PersonWork = PersonWork {
        drawing: false,
        typing: false,
        move_armed: true,
    };

    #[test]
    fn of_several_things_the_first_is_named() {
        let typing = PersonWork {
            typing: true,
            ..MOVING
        };
        let all = PersonWork {
            drawing: true,
            ..typing
        };
        for (work, word) in [(MOVING, "move armed"), (typing, "typing"), (all, "drawing")] {
            let sheet = work.holds_sheet().unwrap_or_default();
            assert!(
                sheet.contains(word) && sheet.contains("this sheet"),
                "{sheet}"
            );
            let board = work.holds_board().unwrap_or_default();
            assert!(
                board.contains(word) && board.contains("this board"),
                "{board}"
            );
        }
        assert_eq!(PersonWork::default().holds_sheet(), None);
        assert_eq!(PersonWork::default().holds_board(), None);
    }

    #[test]
    fn an_open_board_sketch_holds_the_board_before_anything_else() {
        let busy = MOVING.holds_board();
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
