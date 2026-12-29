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

#[test]
fn a_family_with_no_bold_face_gives_its_nearest_weight() {
    let db = db(&[JB_REGULAR, JB_MEDIUM]);
    let held = held_weight(&db, "JetBrains Mono", false, fontdb::Weight::BOLD);
    assert_eq!(held, Some(fontdb::Weight::MEDIUM));
}

#[test]
fn a_family_with_a_bold_face_keeps_bold() {
    let db = db(&[IOSEVKA_REGULAR, IOSEVKA_BOLD]);
    let held = held_weight(&db, "Iosevka", false, fontdb::Weight::BOLD);
    assert_eq!(held, Some(fontdb::Weight::BOLD));
}

#[test]
fn a_family_the_database_lacks_gives_none() {
    let db = db(&[IOSEVKA_REGULAR]);
    assert_eq!(
        held_weight(&db, "Surely Not Installed", false, fontdb::Weight::BOLD),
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
    assert_eq!(
        held_attrs(&db, &plain, "Iosevka").weight,
        fontdb::Weight::NORMAL
    );
    assert_eq!(
        held_attrs(&db, &bold, "Iosevka").weight,
        fontdb::Weight::MEDIUM
    );
}
