//! #4582: a footprint's free text (a text drawing of its own, not its
//! designator or comment) takes a board string's face, inversion and
//! mirror keys in the drawing's own table, each written only while set,
//! and needs `snxpcb/1.34`, which an older build opens read-only. A text
//! that sets none keeps the lower token, byte for byte; the derived glyphs
//! are never written. Policy: `docs/FORMAT_VERSIONS.md`.

use std::sync::Arc;

use uuid::Uuid;

use super::{
    SNXPCB_FORMAT_BOARD_TEXT_MIRROR, SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT,
    SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{Footprint, FpGraphic, PcbBoard, Point};
use crate::pcb_text_face::{BoardTextFace, DrawnGlyphs, FreeTextStyle, GlyphSource};
use crate::property::PcbProperty;

fn free_text(text_style: FreeTextStyle) -> FpGraphic {
    FpGraphic {
        graphic_type: "text".into(),
        layer: "TopSilkscreen".into(),
        width: 0.0,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: "1".into(),
        font_size: 1.524,
        position: Some(Point::new(-1.0, 0.5)),
        rotation: 90.0,
        fill: String::new(),
        text_style,
    }
}

fn with(graphic: FpGraphic) -> PcbBoard {
    let mut board = empty_board();
    board.footprints.push(Footprint {
        uuid: Uuid::from_u128(0x4582),
        reference: "J1".into(),
        value: String::new(),
        footprint_id: String::new(),
        position: Point::new(1.0, 2.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: vec![graphic],
        properties: Vec::new(),
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    });
    board
}

fn every_key() -> FreeTextStyle {
    FreeTextStyle {
        face: BoardTextFace {
            font: Some("Sans Demo".into()),
            bold: true,
            italic: true,
            inverted: true,
            inverted_margin: Some(0.3),
            inverted_box: None,
        },
        mirrored: Some(true),
        drawn_glyphs: None,
    }
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn load(text: &str) -> PcbBoard {
    SnxPcb::parse(text).expect("parse").board
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

/// Every key is written once, needs 1.34 and reads back the same; a
/// re-save is byte-identical. A mirror of either way round trips.
#[test]
fn a_free_texts_keys_round_trip_on_their_token() {
    let text = save(&with(free_text(every_key())));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT, "{text}");
    for key in [
        "font = \"Sans Demo\"",
        "bold = true",
        "italic = true",
        "inverted = true",
        "inverted_margin = 0.3",
        "mirrored = true",
    ] {
        assert_eq!(text.matches(key).count(), 1, "{key}: {text}");
    }
    let back = load(&text);
    assert_eq!(back.footprints[0].graphics[0].text_style, every_key());
    assert_eq!(save(&back), text, "a re-save is byte-identical");
    let not_mirrored = FreeTextStyle {
        mirrored: Some(false),
        ..FreeTextStyle::default()
    };
    let text = save(&with(free_text(not_mirrored.clone())));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT, "{text}");
    assert_eq!(text.matches("mirrored = false").count(), 1, "{text}");
    assert_eq!(
        load(&text).footprints[0].graphics[0].text_style,
        not_mirrored
    );
}

/// The drawing's table as a build before the keys wrote it, pinned so a
/// change to how the drawing is written cannot slip past the byte check.
const PLAIN_TEXT_TABLE: &str = "\
[[extras.footprints.00000000-0000-0000-0000-000000004582.graphics]]
graphic_type = \"text\"
layer = \"TopSilkscreen\"
width = 0.0
radius = 0.0
points = []
text = \"1\"
font_size = 1.524
rotation = 90.0
fill = \"\"

[extras.footprints.00000000-0000-0000-0000-000000004582.graphics.position]
x = -1.0
y = 0.5
";

/// A free text that sets nothing writes no key and keeps the lower token;
/// setting a key and clearing it gives back the same bytes, and a file
/// written before the keys reads the text as stroke text by its side.
#[test]
fn a_free_text_with_no_key_keeps_its_bytes_and_token() {
    let mut board = with(free_text(FreeTextStyle::default()));
    let before = save(&board);
    assert_ne!(
        token_of(&before),
        SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT,
        "{before}"
    );
    assert!(before.contains(PLAIN_TEXT_TABLE), "{before}");
    for key in ["font", "bold", "italic", "inverted", "mirrored"] {
        assert!(!before.contains(&format!("{key} =")), "{key}: {before}");
    }
    let back = load(&before);
    assert!(back.footprints[0].graphics[0].text_style.is_default());
    assert_eq!(save(&back), before, "a re-save is byte-identical");
    board.footprints[0].graphics[0].text_style = every_key();
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT);
    board.footprints[0].graphics[0].text_style = FreeTextStyle::default();
    assert_eq!(save(&board), before);
}

/// A designator's face alone still needs only its own token: the free
/// text token is for a free text's keys.
#[test]
fn a_designator_face_alone_keeps_its_token() {
    let mut board = with(free_text(FreeTextStyle::default()));
    board.footprints[0].properties.push(PcbProperty {
        key: "Reference".into(),
        value: "J1".into(),
        face: every_key().face,
        ..Default::default()
    });
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES);
}

/// A build that knows only up to 1.32 (the footprint text faces) or 1.33
/// (the build just before this one) opens a board with a free text's key
/// read-only and refuses its save, so the keys are never dropped.
#[test]
fn an_older_build_opens_a_free_texts_keys_read_only() {
    let text = save(&with(free_text(every_key())));
    let token = token_of(&text);
    for older_current in [
        SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES,
        SNXPCB_FORMAT_BOARD_TEXT_MIRROR,
    ] {
        let cut = (SNXPCB_VERSION.readable.iter())
            .position(|token| *token == older_current)
            .expect("the older token is read");
        let older = FormatVersion {
            current: older_current,
            readable: &SNXPCB_VERSION.readable[..=cut],
            ..SNXPCB_VERSION
        };
        assert!(older.read(Some(token)).is_ok(), "{older_current}");
        assert!(older.is_newer_minor(token), "{older_current}");
        assert!(
            older
                .refuse_save(SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT)
                .is_err(),
            "{older_current}"
        );
    }
    // The saved inverted box (#4585) came after it: this build reads the
    // free text token as its own.
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT));
    assert_eq!(SNXPCB_VERSION.current, super::SNXPCB_FORMAT_INVERTED_BOX);
}

/// The keys are part of the drawing's equality; the derived glyphs are
/// not, and are never written.
#[test]
fn the_keys_are_compared_and_the_glyphs_are_not() {
    let plain = free_text(FreeTextStyle::default());
    assert_ne!(plain, free_text(every_key()));
    let own_mirror = FreeTextStyle {
        mirrored: Some(false),
        ..FreeTextStyle::default()
    };
    assert_ne!(plain, free_text(own_mirror));
    let mut drawn = every_key();
    let source = GlyphSource {
        content: "1".into(),
        family: "Sans Demo".into(),
        bold: true,
        italic: true,
        size_mm: 1.524,
    };
    drawn.drawn_glyphs = Some(Arc::new(DrawnGlyphs {
        drawn_for: source,
        regions: Vec::new(),
        width_mm: 1.0,
        drawn_from: None,
        miss: None,
    }));
    assert_eq!(free_text(drawn.clone()), free_text(every_key()));
    let text = save(&with(free_text(drawn)));
    assert_eq!(text, save(&with(free_text(every_key()))));
}

/// A `mirrored` that is not `true` or `false` is a load error, never read
/// as following the side.
#[test]
fn a_free_text_mirror_that_is_not_a_switch_is_refused_on_load() {
    let style = FreeTextStyle {
        mirrored: Some(true),
        ..FreeTextStyle::default()
    };
    let text = save(&with(free_text(style)));
    assert_eq!(text.matches("mirrored = true").count(), 1, "{text}");
    for bad in ["mirrored = \"yes\"", "mirrored = 1"] {
        let broken = text.replace("mirrored = true", bad);
        assert!(SnxPcb::parse(&broken).is_err(), "{bad} loaded");
    }
}
