//! #4383: the glyph work a board owes. The face is one the app already
//! ships; no font is added for the tests.

use std::sync::Arc;

use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::{GlyphMiss, GlyphSource};
use uuid::Uuid;

use super::*;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

fn face() -> FaceBytes {
    face_in("assets/fonts/a.ttf")
}

/// The same face as the font file `file`.
fn face_in(file: &str) -> FaceBytes {
    FaceBytes::checked(file, Arc::new(ROBOTO.to_vec()), 0).expect("a font")
}

/// Why `work` left the string `id` with no glyphs, if it did.
fn miss_of(work: &GlyphWork, id: u128) -> Option<GlyphMiss> {
    let (_, drawn) = work
        .updates
        .iter()
        .find(|(t, _)| *t == GlyphTarget::Text(Uuid::from_u128(id)))?;
    drawn.as_deref()?.miss.clone()
}

fn text(id: u128, family: Option<&str>) -> BoardText {
    let mut text = BoardText {
        uuid: Uuid::from_u128(id),
        text: "AB".into(),
        position: Point::new(0.0, 0.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    };
    text.face.font = family.map(str::to_string);
    text
}

fn board(texts: Vec<BoardText>) -> PcbBoard {
    PcbBoard {
        stackup: None,
        rooms: Vec::new(),
        free: Default::default(),
        sketch: None,
        options: Default::default(),
        uuid: Uuid::from_u128(1),
        version: 1,
        generator: String::new(),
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
        unknown: Default::default(),
    }
}

/// Put `work`'s glyphs on `board`, after checking each update names a text
/// the board holds: an update for a text that is gone would land nowhere
/// and the test would read stale glyphs as drawn.
fn apply(board: &mut PcbBoard, work: &GlyphWork) {
    for (target, _) in &work.updates {
        let held = match *target {
            GlyphTarget::Text(id) => board.texts.iter().any(|t| t.uuid == id),
            GlyphTarget::Footprint { footprint, field } => board
                .footprints
                .iter()
                .find(|f| f.uuid == footprint)
                .is_some_and(|f| crate::text::property_index(f, field).is_some()),
            GlyphTarget::FreeText { footprint, graphic } => (board.footprints.iter())
                .find(|f| f.uuid == footprint)
                .and_then(|f| f.graphics.get(graphic))
                .is_some_and(|g| g.graphic_type == "text"),
        };
        assert!(
            held,
            "an update for a text the board does not hold: {target:?}"
        );
    }
    put_glyphs(board, work.updates.clone());
}

#[test]
fn a_face_not_looked_for_yet_is_wanted_once_and_nothing_is_drawn() {
    let board = board(vec![text(2, Some(" Roboto ")), text(3, Some("roboto"))]);

    let work = glyph_work(&board, |_| FaceLookup::Unknown);

    // No glyphs: each string says its fonts are still loading.
    assert_eq!(miss_of(&work, 2), Some(GlyphMiss::FontsLoading));
    assert_eq!(miss_of(&work, 3), Some(GlyphMiss::FontsLoading));
    let wanted: Vec<_> = work.wanted.iter().map(|w| w.family.as_str()).collect();
    assert_eq!(wanted, ["roboto"], "one face for both spellings");
}

#[test]
fn a_face_at_hand_draws_the_strings_and_a_second_run_finds_nothing() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto")), text(3, None)]);

    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 1, "the stroke string owes nothing");
    assert!(work.updates[0].1.is_some());
    apply(&mut board, &work);
    assert!(board.texts[0].glyphs().is_some());

    let again = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(again.updates.is_empty() && again.wanted.is_empty());
}

#[test]
fn an_edited_string_is_drawn_again() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);

    board.texts[0].text = "ABC".into();
    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));

    assert_eq!(work.updates.len(), 1);
    let drawn = work.updates[0].1.as_deref().expect("drawn");
    assert_eq!(drawn.drawn_for, GlyphSource::of(&board.texts[0]).unwrap());
}

#[test]
fn a_missing_face_drops_old_glyphs_so_the_stroke_font_draws() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);
    board.texts[0].face.font = Some("Other".into());

    let work = glyph_work(&board, |_| FaceLookup::Missing);

    assert_eq!(miss_of(&work, 2), Some(GlyphMiss::NotInProject));
    apply(&mut board, &work);
    assert!(board.texts[0].glyphs().is_none(), "the stroke font draws");
    assert!(work.wanted.is_empty());
    let missing: Vec<_> = work.missing.iter().map(|w| w.family.as_str()).collect();
    assert_eq!(missing, ["other"]);
}

#[test]
fn a_string_back_in_the_stroke_font_drops_its_glyphs() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &first);
    board.texts[0].face.font = None;

    let work = glyph_work(&board, |_| FaceLookup::Unknown);

    assert_eq!(
        work.updates,
        vec![(GlyphTarget::Text(Uuid::from_u128(2)), None)]
    );
}

#[test]
fn bytes_that_are_no_font_are_refused_once() {
    let refused = FaceBytes::checked("assets/fonts/x.ttf", Arc::new(b"not a font".to_vec()), 0);
    assert!(matches!(refused, Err(GlyphFault::NotAFont)));
}

/// Review #4383 item 2: the glyphs record the face file they came from,
/// so a font that leaves the project, or a file replaced by another, is
/// seen on the next pass, whatever the session did before.
#[test]
fn glyphs_from_a_face_the_project_no_longer_holds_are_dropped() {
    let face = face();
    let mut board = board(vec![text(2, Some("Roboto"))]);
    let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
    apply(&mut board, &work);
    let drawn = board.texts[0].glyphs().expect("drawn");
    assert_eq!(drawn.drawn_from.as_ref(), Some(face.id()));

    // The font left the project while the board is open.
    let gone = glyph_work(&board, |_| FaceLookup::Missing);
    assert_eq!(miss_of(&gone, 2), Some(GlyphMiss::NotInProject));

    // The family's file was replaced by another (a new hash name).
    let other = face_in("assets/fonts/b.ttf");
    let replaced = glyph_work(&board, |_| FaceLookup::Ready(&other));
    let (_, redrawn) = &replaced.updates[0];
    let redrawn = redrawn.as_deref().expect("drawn again");
    assert_eq!(redrawn.drawn_from.as_ref(), Some(other.id()));
}

/// Review #4383 item 2: a string pasted with glyphs drawn in another
/// project keeps them only while this project draws the same face.
#[test]
fn pasted_glyphs_are_dropped_in_a_project_without_the_font() {
    let face = face();
    let mut source = board(vec![text(2, Some("Roboto"))]);
    let work = glyph_work(&source, |_| FaceLookup::Ready(&face));
    apply(&mut source, &work);
    // A paste clones the string with its derived glyphs.
    let mut pasted = board(vec![source.texts[0].clone()]);
    assert!(pasted.texts[0].glyphs().is_some());

    let work = glyph_work(&pasted, |_| FaceLookup::Missing);
    apply(&mut pasted, &work);

    assert!(pasted.texts[0].glyphs().is_none());
    assert_eq!(pasted.texts[0].glyph_miss(), Some(&GlyphMiss::NotInProject));
}

/// Review #4383 item 4: a board past one pass's point budget is not a
/// fault; the strings left are owed to the next pass, and passes repeated
/// until none is owed draw them all.
#[test]
fn a_spent_budget_defers_the_rest_without_a_fault() {
    let face = face();
    let long = "W".repeat(500);
    let texts = (0..120)
        .map(|i| {
            let mut t = text(100 + i, Some("Roboto"));
            t.text = long.clone();
            t
        })
        .collect();
    let mut board = board(texts);

    let first = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(first.deferred, "one pass cannot draw them all");
    assert!(first.faults.is_empty(), "a spent budget is no fault");
    assert!(
        first
            .updates
            .iter()
            .all(|(_, d)| d.as_ref().is_none_or(|d| d.miss.is_none()))
    );
    apply(&mut board, &first);
    for _ in 0..10 {
        let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
        apply(&mut board, &work);
        if !work.deferred {
            break;
        }
    }
    assert!(board.texts.iter().all(|t| t.glyphs().is_some()));
}

/// A refusal names its face, so a string past the bounds is refused once
/// and charged once: the passes after it reach the strings behind it and
/// end, rather than refusing the same strings forever.
#[test]
fn refused_strings_are_refused_once_and_the_rest_still_draw() {
    let face = face();
    let mut texts: Vec<BoardText> = (0..8)
        .map(|i| {
            let mut t = text(200 + i, Some("Roboto"));
            t.text = "A".repeat(600);
            t
        })
        .collect();
    texts.push(text(300, Some("Roboto")));
    let mut board = board(texts);

    let mut passes = 0;
    loop {
        let work = glyph_work(&board, |_| FaceLookup::Ready(&face));
        apply(&mut board, &work);
        passes += 1;
        if !work.deferred {
            break;
        }
        assert!(passes < 10, "every pass makes progress");
    }

    assert!(
        board.texts[8].glyphs().is_some(),
        "the string behind them draws"
    );
    let again = glyph_work(&board, |_| FaceLookup::Ready(&face));
    assert!(again.updates.is_empty() && again.faults.is_empty());
    assert!(!again.deferred);
}

/// #4497: a CFF face that states no cap height has it from the top of its
/// "H", worked out once when the face is read. Every string drawn from
/// the face after that reads the height kept with it: changed there, the
/// strings follow it, which a string walking the "H" again would not.
#[test]
fn a_faces_cap_height_is_worked_out_once_not_per_string() {
    use crate::cff_cost::tests::{cff, cff_face, h_glyph, op};
    let bytes = cff_face(cff(&[op(&[], 14), h_glyph()], &[], &[]), 2);
    let mut face = FaceBytes::checked("assets/fonts/h.otf", Arc::new(bytes), 0).expect("a font");
    let outlines = face.outlines.as_mut().expect("CFF outlines");
    assert_eq!(outlines.cap_height, 700.0, "the top of its \"H\"");
    outlines.cap_height = 1400.0;
    let texts: Vec<BoardText> = (0..50)
        .map(|i| {
            let mut t = text(400 + i, Some("Built"));
            t.text = "H".into();
            t
        })
        .collect();
    let work = glyph_work(&board(texts), |_| FaceLookup::Ready(&face));
    assert_eq!(work.updates.len(), 50);
    for (_, drawn) in &work.updates {
        let drawn = drawn.as_deref().expect("glyphs");
        assert!(drawn.miss.is_none(), "{drawn:?}");
        let outlines = drawn.regions.iter().map(|r| &r.outline);
        let ys = outlines.flat_map(|ring| ring.iter().map(|p| p.y));
        let (low, high) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
        // Size 1 at a cap height of 1400: the 700-high "H" is 0.5 high.
        assert!((high - low - 0.5).abs() < 1e-6, "ink {low}..{high}");
    }
}

#[test]
fn a_regular_face_says_it_is_neither_bold_nor_italic() {
    let face = face();
    assert!(!face.is_bold());
    assert!(!face.is_italic());
}

const LIBERTINUS: &[u8] = include_bytes!("../../signex-notebook/fonts/LibertinusSerif-Regular.otf");

/// A CFF face the app ships, as the font file `file`.
fn cff_face_in(file: &str) -> FaceBytes {
    FaceBytes::checked(file, Arc::new(LIBERTINUS.to_vec()), 0).expect("a font")
}

/// Strings of `contents` in the family `family`, ids from `first` on.
fn texts_of(first: u128, family: &str, contents: &[String]) -> Vec<BoardText> {
    (contents.iter().enumerate())
        .map(|(n, content)| {
            let mut text = text(first + n as u128, Some(family));
            text.text = content.clone();
            text
        })
        .collect()
}

/// #4545: drawn with the face parsed once for the pass, each string gets
/// the glyphs, or the refusal, a parse of its own gives, for a CFF face
/// and a TrueType one.
#[test]
fn strings_sharing_a_parse_draw_as_each_parsed_alone() {
    // A private use character of the last plane: neither font has it.
    let lacking = char::from_u32(0x10FFFD).expect("a character");
    let contents = ["AB".to_string(), "Hello".to_string(), format!("A{lacking}")];
    for (face, font) in [
        (face_in("assets/fonts/r.ttf"), ROBOTO),
        (cff_face_in("assets/fonts/l.otf"), LIBERTINUS),
    ] {
        let texts = texts_of(10, "f", &contents);
        let work = glyph_work(&board(texts.clone()), |_| FaceLookup::Ready(&face));
        assert_eq!(work.updates.len(), contents.len());
        for text in &texts {
            let source = GlyphSource::of(text).expect("a face");
            let mut alone = crate::truetype_glyphs::draw_glyphs(font, 0, source).expect("drawn");
            alone.drawn_from = Some(face.id().clone());
            let (_, drawn) = (work.updates.iter())
                .find(|(id, _)| *id == GlyphTarget::Text(text.uuid))
                .expect("an update");
            assert_eq!(drawn.as_deref(), Some(&alone), "{}", text.text);
        }
        let faults: Vec<GlyphTarget> = work.faults.iter().map(|(id, _)| *id).collect();
        assert_eq!(faults, [GlyphTarget::Text(Uuid::from_u128(12))]);
        assert!(matches!(
            work.faults[0].1,
            GlyphFault::MissingCharacters(ref chars) if chars == &[lacking]
        ));
    }
}

/// #4545 review: two files holding one copy of the same bytes are parsed
/// once, and each string names the file it was drawn from.
#[test]
fn faces_sharing_bytes_parse_once_and_each_string_names_its_file() {
    let bytes = Arc::new(ROBOTO.to_vec());
    let first = FaceBytes::checked("assets/fonts/a.ttf", bytes.clone(), 0).expect("a font");
    let second = FaceBytes::checked("assets/fonts/b.ttf", bytes, 0).expect("a font");
    let contents: Vec<String> = ["A", "B"].map(str::to_string).to_vec();
    let mut texts = texts_of(10, "Roboto", &contents);
    texts.extend(texts_of(20, "Copy", &contents));
    let lookup = |wanted: &FaceWanted| {
        let face = if wanted.family == "roboto" {
            &first
        } else {
            &second
        };
        FaceLookup::Ready(face)
    };
    let mut parsed = ParsedFaces::default();
    let work = glyph_work_parsing(&board(texts), lookup, &mut parsed);
    assert_eq!(parsed.parsed(), 1);
    assert_eq!(work.updates.len(), 4);
    for (target, drawn) in &work.updates {
        let GlyphTarget::Text(id) = *target else {
            panic!("a board string: {target:?}");
        };
        let file = if id.as_u128() < 20 { &first } else { &second };
        let drawn = drawn.as_deref().expect("drawn");
        assert_eq!(drawn.drawn_from.as_ref(), Some(&file.id), "{id}");
    }
}

/// #4545: a pass parses each face once, however many strings it draws.
#[test]
fn a_pass_parses_each_face_once_for_its_strings() {
    let (roboto, libertinus) = (
        face_in("assets/fonts/r.ttf"),
        cff_face_in("assets/fonts/l.otf"),
    );
    let contents: Vec<String> = ["A", "B", "AB", "BA", "H"].map(str::to_string).to_vec();
    let mut texts = texts_of(10, "Roboto", &contents);
    let mut parsed = ParsedFaces::default();
    let work = glyph_work_parsing(
        &board(texts.clone()),
        |_| FaceLookup::Ready(&roboto),
        &mut parsed,
    );
    assert_eq!(work.updates.len(), 5);
    assert_eq!(parsed.parsed(), 1);

    texts.extend(texts_of(20, "Libertinus", &contents));
    let mut parsed = ParsedFaces::default();
    let lookup = |wanted: &FaceWanted| {
        let face = if wanted.family == "roboto" {
            &roboto
        } else {
            &libertinus
        };
        FaceLookup::Ready(face)
    };
    let work = glyph_work_parsing(&board(texts), lookup, &mut parsed);
    assert_eq!(work.updates.len(), 10);
    assert!(work.faults.is_empty(), "{:?}", work.faults);
    assert_eq!(parsed.parsed(), 2);
}

/// #4581: a board draw takes from the pass's budget what a counted draw
/// is charged: drawn, a missing character, an empty string, a size that
/// does not fit, a string too long for the whole budget, and one too
/// complex for a short budget.
#[test]
fn a_board_draw_is_charged_as_a_counted_draw() {
    let face = face();
    let at = |content: &str, size_mm: f64| GlyphSource {
        content: content.into(),
        family: "Roboto".into(),
        bold: false,
        italic: false,
        size_mm,
    };
    let (_, walked) = crate::draw_glyphs_counted(ROBOTO, 0, at("OO", 1.0), MAX_GLYPH_POINTS);
    let whole = MAX_BOARD_GLYPH_POINTS;
    // 600 characters: past the most a board string is drawn with.
    let long = "O".repeat(600);
    let cases = [
        (at("OO", 1.0), whole),
        (at("O\u{4E2D}", 1.0), whole),
        (at("", 1.0), whole),
        (at("O", 0.0), whole),
        (at(&long, 1.0), whole),
        (at("OO", 1.0), walked - 1),
    ];
    for (source, budget) in cases {
        let (mut parsed, mut left) = (ParsedFaces::default(), budget);
        draw_within(&face, &mut parsed, source.clone(), &mut left);
        let (_, charged) = crate::draw_glyphs_counted(ROBOTO, 0, source.clone(), budget);
        assert_eq!(
            budget - left,
            charged,
            "{:?} within {budget}",
            source.content
        );
    }
}

/// #4497 review: between a TrueType face and a CFF one of the same slant
/// and weight (both upright, 400), the TrueType one is picked, in either
/// order, as it was before CFF outlines were drawn; a CFF face alone is
/// still picked.
#[test]
fn a_truetype_face_is_picked_before_a_cff_one_of_its_slant_and_weight() {
    let (truetype, cff) = (
        face_in("assets/fonts/b.ttf"),
        cff_face_in("assets/fonts/a.otf"),
    );
    assert!(truetype.is_truetype() && !cff.is_truetype());
    assert_eq!((truetype.weight, cff.weight), (400, 400));
    for bold in [false, true] {
        let wanted = FaceWanted {
            family: "f".into(),
            bold,
            italic: false,
        };
        for faces in [[&cff, &truetype], [&truetype, &cff]] {
            let picked = pick_face(&faces, &wanted).expect("a face");
            assert_eq!(picked.id(), truetype.id(), "bold {bold}");
        }
        let alone = pick_face(&[&cff], &wanted).expect("a face");
        assert_eq!(alone.id(), cff.id());
    }
}
