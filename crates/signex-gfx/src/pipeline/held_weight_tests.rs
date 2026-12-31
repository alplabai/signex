//! #4403 review: a bold text asks for the weight its family really holds.

use super::*;

const JB_REGULAR: &[u8] =
    include_bytes!("../../../signex-app/assets/fonts/JetBrainsMono-Regular.ttf");
const JB_MEDIUM: &[u8] =
    include_bytes!("../../../signex-app/assets/fonts/JetBrainsMono-Medium.ttf");
const IOSEVKA_REGULAR: &[u8] =
    include_bytes!("../../../signex-app/assets/fonts/Iosevka-Regular.ttf");
const IOSEVKA_BOLD: &[u8] = include_bytes!("../../../signex-app/assets/fonts/Iosevka-Bold.ttf");

fn db(fonts: &[&'static [u8]]) -> fontdb::Database {
    let mut db = fontdb::Database::new();
    for font in fonts {
        db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(*font)));
    }
    db
}

/// [`held_weight`] with ranges of its own.
fn held(
    db: &fontdb::Database,
    family: &str,
    italic: bool,
    asked: fontdb::Weight,
) -> Option<fontdb::Weight> {
    held_weight(db, &mut WeightRanges::default(), family, italic, asked)
}

#[test]
fn a_family_with_no_bold_face_gives_its_nearest_weight() {
    let db = db(&[JB_REGULAR, JB_MEDIUM]);
    let held = held(&db, "JetBrains Mono", false, fontdb::Weight::BOLD);
    assert_eq!(held, Some(fontdb::Weight::MEDIUM));
}

#[test]
fn a_family_with_a_bold_face_keeps_bold() {
    let db = db(&[IOSEVKA_REGULAR, IOSEVKA_BOLD]);
    let held = held(&db, "Iosevka", false, fontdb::Weight::BOLD);
    assert_eq!(held, Some(fontdb::Weight::BOLD));
}

/// Variable Exo 2, `wght` axis 100 to 900 with its default at 400, the
/// weight OS/2 names. See `tests/fonts/README.md`.
const EXO2_VARIABLE: &[u8] = include_bytes!("../../tests/fonts/Exo2-wght-subset.ttf");
/// The same font with its axis cut to 100 to 500.
const EXO2_VARIABLE_TO_500: &[u8] = include_bytes!("../../tests/fonts/Exo2-wght100-500-subset.ttf");

#[test]
fn a_variable_family_holds_every_weight_of_its_axis() {
    let db = db(&[EXO2_VARIABLE]);
    let held_bold = held(&db, "Exo 2", false, fontdb::Weight::BOLD);
    assert_eq!(held_bold, Some(fontdb::Weight::BOLD));
    let held_thin = held(&db, "Exo 2", false, fontdb::Weight::THIN);
    assert_eq!(held_thin, Some(fontdb::Weight::THIN));
}

#[test]
fn a_variable_family_gives_the_nearest_end_of_its_axis() {
    let db = db(&[EXO2_VARIABLE_TO_500]);
    let held = held(&db, "Exo 2", false, fontdb::Weight::BOLD);
    assert_eq!(held, Some(fontdb::Weight::MEDIUM));
}

#[test]
fn a_bold_item_in_a_variable_family_asks_for_bold() {
    let db = db(&[EXO2_VARIABLE]);
    let item = TextItem {
        content: "VOLTAGE REFERENCE".into(),
        family: Some("Exo 2".into()),
        bold: true,
        ..Default::default()
    };
    let mut ranges = WeightRanges::default();
    assert_eq!(
        held_attrs(&db, &mut ranges, &item, "Iosevka").weight,
        fontdb::Weight::BOLD
    );
}

#[test]
fn a_family_the_database_lacks_gives_none() {
    let db = db(&[IOSEVKA_REGULAR]);
    assert_eq!(
        held(&db, "Surely Not Installed", false, fontdb::Weight::BOLD),
        None
    );
}

#[test]
fn only_a_bold_item_changes_weight() {
    let db = db(&[JB_REGULAR, JB_MEDIUM]);
    let item = |bold: bool| TextItem {
        content: "R1".into(),
        family: Some("JetBrains Mono".into()),
        bold,
        ..Default::default()
    };
    let plain = item(false);
    let bold = item(true);
    let mut ranges = WeightRanges::default();
    assert_eq!(
        held_attrs(&db, &mut ranges, &plain, "Iosevka").weight,
        fontdb::Weight::NORMAL
    );
    assert_eq!(
        held_attrs(&db, &mut ranges, &bold, "Iosevka").weight,
        fontdb::Weight::MEDIUM
    );
}

/// Each face is read once, however often its family is asked for, and a
/// family holding the asked weight in a face is answered without a read.
#[test]
fn each_face_is_read_once() {
    let mut db = db(&[JB_REGULAR, JB_MEDIUM, IOSEVKA_REGULAR, IOSEVKA_BOLD]);
    let mut ranges = WeightRanges::default();
    let bold = fontdb::Weight::BOLD;
    for _ in 0..3 {
        let held = held_weight(&db, &mut ranges, "JetBrains Mono", false, bold);
        assert_eq!(held, Some(fontdb::Weight::MEDIUM));
    }
    assert_eq!(ranges.reads, 2, "the two JetBrains Mono faces, once each");
    let held = held_weight(&db, &mut ranges, "Iosevka", false, bold);
    assert_eq!(held, Some(bold));
    assert_eq!(ranges.reads, 2, "Iosevka has a bold face: nothing read");

    // A face added to the database starts the ranges over.
    db.load_font_source(fontdb::Source::Binary(std::sync::Arc::new(EXO2_VARIABLE)));
    let held = held_weight(&db, &mut ranges, "JetBrains Mono", false, bold);
    assert_eq!(held, Some(fontdb::Weight::MEDIUM));
    assert_eq!(ranges.reads, 4);
}
