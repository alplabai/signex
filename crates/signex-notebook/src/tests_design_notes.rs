//! Notes placed on sheets and boards (#2679).

use signex_types::pcb::{BoardText, PcbBoard};
use signex_types::schematic::{Point, SchematicSheet, TextNote};
use uuid::Uuid;

use crate::{DateWindow, DesignNoteKind, Filter, Status, board_notes, sheet_notes};

fn text_note(id: u128, text: &str) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(id),
        text: text.into(),
        position: Point::new(10.0, 20.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn board_text(id: u128, layer: &str, text: &str) -> BoardText {
    BoardText {
        uuid: Uuid::from_u128(id),
        text: text.into(),
        position: Point::new(5.0, 6.0),
        layer: layer.into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn board(texts: Vec<BoardText>) -> PcbBoard {
    PcbBoard {
        uuid: Uuid::from_u128(1),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: Vec::new(),
        layers: Vec::new(),
        setup: None,
        nets: Vec::new(),
        footprints: Vec::new(),
        segments: Vec::new(),
        vias: Vec::new(),
        zones: Vec::new(),
        graphics: Vec::new(),
        texts,
        free: Default::default(),
        sketch: None,
        options: Default::default(),
        stackup: None,
        rooms: Vec::new(),
        unknown: Default::default(),
    }
}

#[test]
fn a_sheets_text_notes_are_listed_with_a_title_and_a_snippet() {
    let sheet = SchematicSheet {
        text_notes: vec![
            text_note(7, "\n  Check the LDO dropout  \nat 3.0 V in\nand 85 °C"),
            text_note(8, ""),
        ],
        ..Default::default()
    };
    let notes = sheet_notes(&sheet);
    assert_eq!(notes.len(), 2);
    let first = &notes[0];
    assert_eq!(first.kind, DesignNoteKind::Sheet);
    assert_eq!(first.object, Uuid::from_u128(7));
    assert_eq!(first.title, "Check the LDO dropout");
    assert_eq!(first.snippet, "at 3.0 V in and 85 °C");
    assert_eq!(first.at, Point::new(10.0, 20.0));
    assert_eq!(notes[1].title, "", "an empty note is still listed");
}

#[test]
fn only_the_strings_on_the_boards_notes_layer_are_notes() {
    let board = board(vec![
        board_text(1, "TopSilkscreen", "REV A"),
        board_text(2, "Notes", "Keep the antenna area clear"),
        board_text(3, "TopCopper", "GND"),
    ]);
    let notes = board_notes(&board);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].kind, DesignNoteKind::Board);
    assert_eq!(notes[0].object, Uuid::from_u128(2));
    assert_eq!(notes[0].title, "Keep the antenna area clear");
    assert_eq!(notes[0].at, Point::new(5.0, 6.0));
}

#[test]
fn a_long_first_line_is_cut_with_an_ellipsis() {
    let long = "x".repeat(crate::TITLE_MAX_CHARS + 5);
    let sheet = SchematicSheet {
        text_notes: vec![text_note(1, &long)],
        ..Default::default()
    };
    let title = &sheet_notes(&sheet)[0].title;
    assert_eq!(title.chars().count(), crate::TITLE_MAX_CHARS + 1);
    assert!(title.ends_with('…'));
}

#[test]
fn the_text_filter_reads_a_placed_notes_whole_text_and_the_others_leave_it_out() {
    let sheet = SchematicSheet {
        text_notes: vec![text_note(1, "Title\nmentions the Crystal load")],
        ..Default::default()
    };
    let note = &sheet_notes(&sheet)[0];
    assert!(Filter::default().shows_design_note(note));
    let query = |q: &str| Filter {
        query: q.into(),
        ..Filter::default()
    };
    assert!(query("CRYSTAL").shows_design_note(note));
    assert!(!query("ferrite").shows_design_note(note));
    let part = Filter {
        part: Some("U3".into()),
        ..Filter::default()
    };
    assert!(!part.shows_design_note(note), "a note names no part");
    let status = Filter {
        status: Some(Status::Open),
        ..Filter::default()
    };
    assert!(!status.shows_design_note(note), "a note has no status");
    let dated = Filter {
        date: DateWindow::Last30Days,
        ..Filter::default()
    };
    assert!(!dated.shows_design_note(note), "a note is undated");
}
