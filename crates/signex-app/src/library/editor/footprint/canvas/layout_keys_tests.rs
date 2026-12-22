//! #2095: the footprint canvas clipboard keys match on any layout through
//! `keymap::shortcut_char`; Russian Ctrl+`с` (the C key) copies the pad.

use super::FootprintCanvas;
use crate::library::editor::footprint::state::{
    BoardBackdrop, FootprintContent, FootprintEditorState,
};
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};
use crate::library::state::EditorAddress;
use iced::Color;
use iced::keyboard::{self, Key, key::Code, key::Physical};
use iced::widget::canvas;

/// The footprint editor message the canvas publishes for `logical` typed
/// on physical `code` with the platform command key held.
fn published(logical: &str, code: Code) -> Option<FootprintEditorMsg> {
    published_on(&FootprintEditorState::empty(), logical, code)
}

/// [`published`] on the canvas drawing `state`.
fn published_on(
    state: &FootprintEditorState,
    logical: &str,
    code: Code,
) -> Option<FootprintEditorMsg> {
    let cache = canvas::Cache::new();
    let fpc = FootprintCanvas {
        state,
        content: &FootprintContent::empty(),
        address: EditorAddress::new(
            std::path::PathBuf::from("/tmp/lib.snxlib"),
            "footprints".to_string(),
            signex_library::RowId::new(),
        ),
        bg_color: Color::WHITE,
        grid_color: Color::BLACK,
        cache: &cache,
        sketch: None,
        silk_f: &[],
        silk_b: &[],
        generated_silk: &[],
        layer_graphics: &[],
        zoom_step: 1.1,
        trackpad_pan: false,
        wheel_mode: Default::default(),
        mirror_card: None,
        body_3d: None,
        grid_visible: true,
    };
    let action = fpc.on_key_pressed(
        &Key::Character(logical.into()),
        Physical::Code(code),
        &keyboard::Modifiers::COMMAND,
        None,
        false,
        false,
    )?;
    match action.into_inner().0? {
        LibraryMessage::EditorEvent {
            msg: EditorMsg::Footprint(msg),
            ..
        } => Some(msg),
        _ => None,
    }
}

#[test]
fn russian_clipboard_keys_cut_copy_and_paste() {
    assert!(matches!(
        published("\u{447}", Code::KeyX),
        Some(FootprintEditorMsg::CutPad)
    ));
    assert!(matches!(
        published("\u{441}", Code::KeyC),
        Some(FootprintEditorMsg::CopyPad)
    ));
    assert!(matches!(
        published("\u{43c}", Code::KeyV),
        Some(FootprintEditorMsg::PastePad)
    ));
}

#[test]
fn a_latin_letter_keeps_its_logical_meaning() {
    // Dvorak types `c` on the physical I key and `j` on the C key.
    assert!(matches!(
        published("c", Code::KeyI),
        Some(FootprintEditorMsg::CopyPad)
    ));
    assert!(published("j", Code::KeyC).is_none());
}

/// #3246: a board sketch has no pads, so its canvas sends no pad clipboard
/// message and leaves Ctrl+X, Ctrl+C and Ctrl+V to the keymap, where Cut and
/// Paste say why they do nothing and Copy is grey while the sketch holds the
/// board.
#[test]
fn the_board_sketch_canvas_leaves_the_clipboard_keys_to_the_keymap() {
    let mut board = FootprintEditorState::empty();
    board.board_backdrop = Some(std::sync::Arc::new(BoardBackdrop::default()));
    for (letter, code) in [("x", Code::KeyX), ("c", Code::KeyC), ("v", Code::KeyV)] {
        let sent = published_on(&board, letter, code);
        assert!(
            !matches!(
                sent,
                Some(
                    FootprintEditorMsg::CutPad
                        | FootprintEditorMsg::CopyPad
                        | FootprintEditorMsg::PastePad
                )
            ),
            "Ctrl+{letter} on a board sketch sent {sent:?}"
        );
    }
}
