//! The sheet looks of #4423: a rich note's sticky frame, an image border's
//! own width and colour, and a Net Blanket's own colour, fill and line
//! style. Each is written only while set, round-trips, and writes
//! `snxsch/1.21`; a sheet that sets none saves as it did before.

use super::tests::empty_sheet;
use super::*;
use crate::net_class::NetLineStyle;
use crate::schematic::{
    BlanketPour, HAlign, NoteFrame, Point, RichNoteLayout, SchDirective, SchDrawing, SchImage,
    SchematicSheet, TextNote, TextNoteFormat, VAlign,
};
use crate::theme::Color;

fn rich_note(frame: NoteFrame) -> TextNote {
    TextNote {
        uuid: Uuid::from_u128(1),
        text: "check the pull-up".into(),
        position: Point::new(3.0, 4.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: TextNoteFormat::Typst,
        rich: RichNoteLayout {
            frame,
            ..RichNoteLayout::default()
        },
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn image() -> SchImage {
    let mut image = SchImage::new(
        Uuid::from_u128(2),
        Point::new(10.0, 20.0),
        (40.0, 20.0),
        "assets/images/logo.png".into(),
        "00".into(),
    );
    image.border = true;
    image
}

fn blanket() -> SchDirective {
    SchDirective::Blanket {
        uuid: Uuid::from_u128(3),
        start: Point::new(10.16, 12.7),
        end: Point::new(50.8, 38.1),
        net_class: None,
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    }
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

fn starts_with_token(text: &str, token: &str) -> bool {
    text.starts_with(&format!("format = \"{token}\""))
}

#[test]
fn a_sheet_without_the_looks_keeps_its_token() {
    let mut sheet = empty_sheet();
    sheet.text_notes.push(rich_note(NoteFrame::Filled));
    sheet.drawings.push(SchDrawing::Image(image()));
    sheet.directives.push(blanket());
    assert_ne!(snxsch_token(&sheet), SNXSCH_FORMAT_SCH_LOOKS);
    let text = save(&sheet);
    assert!(!starts_with_token(&text, SNXSCH_FORMAT_SCH_LOOKS), "{text}");
    assert!(!text.contains("border_width_mm"), "{text}");
    assert!(!text.contains("line_style"), "{text}");
    assert_eq!(save(&load(&text)), text, "a second save is byte-identical");
}

#[test]
fn a_sticky_note_round_trips_under_the_looks_token() {
    let mut sheet = empty_sheet();
    sheet.text_notes.push(rich_note(NoteFrame::Sticky));
    let text = save(&sheet);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_SCH_LOOKS), "{text}");
    assert!(text.contains("\"sticky\""), "{text}");
    let back = load(&text);
    assert_eq!(back.text_notes, sheet.text_notes);
    assert_eq!(save(&back), text, "a second save is byte-identical");
}

#[test]
fn an_image_border_look_round_trips_under_the_looks_token() {
    let one_each = [
        SchImage {
            border_width_mm: Some(0.5),
            ..image()
        },
        SchImage {
            border_color: Some(Color::new(0x12, 0x34, 0x56, 0xff)),
            ..image()
        },
    ];
    for one in one_each {
        let mut sheet = empty_sheet();
        sheet.drawings.push(SchDrawing::Image(one));
        assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_SCH_LOOKS);
        let text = save(&sheet);
        let back = load(&text);
        assert_eq!(back.drawings, sheet.drawings);
        assert_eq!(save(&back), text, "a second save is byte-identical");
    }
}

#[test]
fn an_image_border_width_it_cannot_take_reads_as_unset() {
    let mut sheet = empty_sheet();
    sheet.drawings.push(SchDrawing::Image(SchImage {
        border_width_mm: Some(0.5),
        ..image()
    }));
    let text = save(&sheet);
    assert!(text.contains("border_width_mm = 0.5"), "{text}");
    for bad in ["-1.0", "0.0", "50.0"] {
        let back =
            load(&text.replace("border_width_mm = 0.5", &format!("border_width_mm = {bad}")));
        let Some(SchDrawing::Image(read)) = back.drawings.first() else {
            panic!("the image reads: {:?}", back.drawings);
        };
        assert_eq!(read.border_width_mm, None, "{bad}");
    }
}

#[test]
fn a_blanket_look_round_trips_under_the_looks_token() {
    let mut one_each = [blanket(), blanket(), blanket()];
    one_each[0].set_color(Some(Color::new(255, 0, 0, 255)));
    one_each[1].set_region_fill(Some(Color::new(0xe0, 0xf0, 0xff, 255)));
    one_each[2].set_region_line_style(Some(NetLineStyle::Dotted));
    for one in one_each {
        let mut sheet = empty_sheet();
        sheet.directives.push(one);
        assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_SCH_LOOKS);
        let text = save(&sheet);
        assert!(starts_with_token(&text, SNXSCH_FORMAT_SCH_LOOKS), "{text}");
        let back = load(&text);
        assert_eq!(back.directives, sheet.directives);
        assert_eq!(save(&back), text, "a second save is byte-identical");
    }
}

#[test]
fn clearing_the_last_look_lowers_the_token() {
    let mut sheet = empty_sheet();
    let mut styled = blanket();
    styled.set_region_line_style(Some(NetLineStyle::Solid));
    sheet.directives.push(styled);
    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_SCH_LOOKS);
    sheet.directives[0].set_region_line_style(None);
    assert_ne!(snxsch_token(&sheet), SNXSCH_FORMAT_SCH_LOOKS);
}

/// The looks take the minor right after 1.20 (#4394, #4400 and #4401 took
/// 1.18 to 1.20), and a build that reads up to 1.20 drops a blanket's look
/// keys on save, so it must see this token as a newer minor.
#[test]
fn a_1_20_build_opens_the_looks_read_only() {
    assert_eq!(SNXSCH_FORMAT_SCH_LOOKS, "snxsch/1.21");
    let older = FormatVersion {
        current: SNXSCH_FORMAT_BODY_TEXT_FAMILY,
        readable: &["snxsch/1", SNXSCH_FORMAT_V1, SNXSCH_FORMAT_BODY_TEXT_FAMILY],
        ..SNXSCH_VERSION
    };
    assert!(older.is_newer_minor(SNXSCH_FORMAT_SCH_LOOKS));
    assert!(older.refuse_save(SNXSCH_FORMAT_SCH_LOOKS).is_err());
    assert!(!SNXSCH_VERSION.is_newer_minor(SNXSCH_FORMAT_SCH_LOOKS));
}

/// The looks outrank a bold note (#4394, 1.18): a sheet with both writes
/// the looks token, and taking only the sticky frame off gives back the
/// text style token.
#[test]
fn the_looks_outrank_a_text_style() {
    let mut sheet = empty_sheet();
    let mut note = rich_note(NoteFrame::Sticky);
    note.style.bold = true;
    sheet.text_notes.push(note);
    let text = save(&sheet);
    assert!(starts_with_token(&text, SNXSCH_FORMAT_SCH_LOOKS), "{text}");
    let mut back = load(&text);
    back.text_notes[0].rich.frame = NoteFrame::Filled;
    let lower = save(&back);
    assert!(
        starts_with_token(&lower, SNXSCH_FORMAT_TEXT_STYLE),
        "{lower}"
    );
}
