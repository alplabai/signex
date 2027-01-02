//! The board strings the Fonts table's Used by column counts (#4383): the
//! strings of the project's board drawn in a project family. An open board
//! is counted from memory as it is now; a closed one is not read, so Used by
//! never calls a family "Not used" while the board's strings are unknown.

use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::state::LoadedProject;

/// What the Fonts table knows of the project's board strings.
#[derive(Clone, Copy)]
pub(in crate::app::project_tab) enum BoardStrings<'a> {
    /// The project lists no board.
    NoBoard,
    /// The board is open: its strings as they are now.
    Open(&'a PcbBoard),
    /// The board is listed but not open, so its strings are not counted.
    Closed,
}

impl BoardStrings<'_> {
    /// The strings drawn in `family`, without case; `None` while the board
    /// is closed.
    pub(super) fn texts_in(self, family: &str) -> Option<usize> {
        match self {
            Self::NoBoard => Some(0),
            Self::Closed => None,
            Self::Open(board) => {
                let key = family.trim().to_lowercase();
                let drawn = (board.texts.iter())
                    .filter_map(|text| text.face.family())
                    .filter(|own| own.trim().to_lowercase() == key);
                Some(drawn.count())
            }
        }
    }
}

/// The board strings of `project` as the Fonts table counts them.
pub(in crate::app::project_tab) fn board_strings<'a>(
    app: &'a Signex,
    project: &LoadedProject,
) -> BoardStrings<'a> {
    let Some(file) = project.data.pcb_file.as_deref() else {
        return BoardStrings::NoBoard;
    };
    let path = project.dir().join(file);
    match app.document_state.pcb_board(&path) {
        Some(board) => BoardStrings::Open(board),
        None => BoardStrings::Closed,
    }
}

#[cfg(test)]
mod tests {
    use signex_types::pcb::{BoardText, PcbBoard, Point};

    use super::BoardStrings;

    fn string(font: Option<&str>) -> BoardText {
        let mut text = BoardText {
            uuid: uuid::Uuid::from_u128(1),
            text: "A".into(),
            position: Point::new(0.0, 0.0),
            layer: "TopSilkscreen".into(),
            font_size: 1.0,
            rotation: 0.0,
            locked: false,
            face: Default::default(),
            mirrored: None,
            drawn_glyphs: None,
        };
        text.face.font = font.map(Into::into);
        text
    }

    /// An open board's strings count for their family without case; a
    /// closed board's are unknown, never zero.
    #[test]
    fn board_strings_count_for_their_family_only_while_the_board_is_open() {
        let mut board: PcbBoard =
            crate::app::handlers::document_files::save_async_tests::empty_board();
        board.texts = vec![
            string(Some("Roboto")),
            string(Some(" roboto ")),
            string(Some("Inter")),
            string(None),
        ];
        let open = BoardStrings::Open(&board);
        assert_eq!(open.texts_in("ROBOTO"), Some(2));
        assert_eq!(open.texts_in("Inter"), Some(1));
        assert_eq!(open.texts_in("Libertinus"), Some(0));
        assert_eq!(BoardStrings::Closed.texts_in("Roboto"), None);
        assert_eq!(BoardStrings::NoBoard.texts_in("Roboto"), Some(0));
    }
}
