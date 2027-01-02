//! #4383: a board string's face reads its family trimmed, and its inverted
//! margin falls back to a share of the height.

use super::*;

#[test]
fn a_blank_family_is_the_stroke_font() {
    let mut face = BoardTextFace::default();
    assert!(face.is_default());
    assert_eq!(face.family(), None);
    face.font = Some("  ".into());
    assert_eq!(face.family(), None, "blank: stroke font");
    face.font = Some(" Sans Demo ".into());
    assert_eq!(face.family(), Some("Sans Demo"));
    assert!(!face.is_default());
}

#[test]
fn the_inverted_margin_is_its_own_else_a_share_of_the_height() {
    let mut face = BoardTextFace {
        inverted: true,
        ..Default::default()
    };
    assert_eq!(face.inverted_margin_mm(2.0), 2.0 * INVERTED_MARGIN_EM);
    face.inverted_margin = Some(0.5);
    assert_eq!(face.inverted_margin_mm(2.0), 0.5);
    face.inverted_margin = Some(0.0);
    assert_eq!(face.inverted_margin_mm(2.0), 0.0, "0 is a margin");
    face.inverted_margin = Some(-1.0);
    assert_eq!(face.inverted_margin_mm(2.0), 2.0 * INVERTED_MARGIN_EM);
    face.inverted_margin = Some(f64::NAN);
    assert_eq!(face.inverted_margin_mm(2.0), 2.0 * INVERTED_MARGIN_EM);
}

fn string(content: &str, family: Option<&str>) -> crate::pcb::BoardText {
    crate::pcb::BoardText {
        uuid: uuid::Uuid::from_u128(0x4383),
        text: content.into(),
        position: crate::pcb::Point::new(1.0, 2.0),
        layer: "TopOverlay".into(),
        font_size: 1.5,
        rotation: 0.0,
        locked: false,
        face: BoardTextFace {
            font: family.map(str::to_owned),
            ..Default::default()
        },
        mirrored: None,
        drawn_glyphs: None,
    }
}

fn drawn(text: &crate::pcb::BoardText) -> std::sync::Arc<DrawnGlyphs> {
    std::sync::Arc::new(DrawnGlyphs {
        drawn_for: GlyphSource::of(text).expect("a family"),
        regions: Vec::new(),
        width_mm: 1.0,
        drawn_from: None,
        miss: None,
    })
}

/// Glyphs drawn for the string as it is are read; after an edit of its
/// content, family, weight or size they are not, and stroke text has none.
#[test]
fn glyphs_are_read_only_for_what_they_were_drawn_from() {
    let mut text = string("A1", Some("Sans Demo"));
    assert!(text.glyphs().is_none(), "none drawn yet");
    text.drawn_glyphs = Some(drawn(&text));
    assert!(text.glyphs().is_some());
    let moved = crate::pcb::BoardText {
        position: crate::pcb::Point::new(9.0, 9.0),
        rotation: 90.0,
        ..text.clone()
    };
    assert!(moved.glyphs().is_some(), "a move keeps them");
    let edits: [fn(&mut crate::pcb::BoardText); 4] = [
        |t| t.text = "B2".into(),
        |t| t.face.font = Some("Other".into()),
        |t| t.face.bold = true,
        |t| t.font_size = 3.0,
    ];
    for edit in edits {
        let mut edited = text.clone();
        edit(&mut edited);
        assert!(edited.glyphs().is_none(), "{edited:?}");
    }
    let mut stroke = text.clone();
    stroke.face.font = None;
    assert!(stroke.glyphs().is_none(), "stroke text");
}

/// The derived glyphs take no part in equality, so drawing them marks
/// nothing changed.
#[test]
fn drawn_glyphs_are_not_compared() {
    let bare = string("A1", Some("Sans Demo"));
    let mut with = bare.clone();
    with.drawn_glyphs = Some(drawn(&bare));
    assert_eq!(bare, with);
}
