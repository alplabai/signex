//! #4393: the fonts tab reads a project font's family names within the
//! bounds board strings read them (#4383), and refuses a file whose names go
//! past them. Within the bounds its names are the ones the font database
//! (fontdb, which the font system uses) registers, checked against it here.

use std::collections::HashSet;
use std::sync::Arc;

use signex_i18n::RenderTranslatable;
use signex_types::image_asset::content_hash;
use signex_types::project::{FontEmbedding, ProjectFontFamily, ProjectFontFile};

use super::collection::registered_families;
use super::collection_tests::folder_with_extension;
use super::load::{ProjectFontRead, ReadPlan, read_font_files};
use super::tests::collection;
use crate::fonts::project_fonts::LoadedContent;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

const BUNDLED: [&[u8]; 10] = [
    include_bytes!("../../../../assets/fonts/Inter-Bold.ttf"),
    include_bytes!("../../../../assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../../assets/fonts/Iosevka-Bold.ttf"),
    include_bytes!("../../../../assets/fonts/Iosevka-BoldItalic.ttf"),
    include_bytes!("../../../../assets/fonts/Iosevka-Italic.ttf"),
    include_bytes!("../../../../assets/fonts/Iosevka-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Medium.ttf"),
    include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf"),
];

/// A bundled family: a project font may not register it.
const RESERVED: &str = "Iosevka";

/// The language id of German (Germany) in Windows records.
const GERMAN: u16 = 0x407;

/// One name record: platform, encoding, language, name id and its bytes.
struct Record {
    platform: u16,
    encoding: u16,
    language: u16,
    id: u16,
    text: Vec<u8>,
}

/// A Windows Unicode record in `language`.
fn windows_in(language: u16, id: u16, text: &str) -> Record {
    Record {
        platform: 3,
        encoding: 1,
        language,
        id,
        text: text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    }
}

/// A Windows Unicode record in US English.
fn windows(id: u16, text: &str) -> Record {
    windows_in(0x409, id, text)
}

/// A family record (name id 1) in US English.
fn family(text: &str) -> Record {
    windows(1, text)
}

/// A Mac Roman record in English.
fn mac(id: u16, text: &[u8]) -> Record {
    Record {
        platform: 1,
        encoding: 0,
        language: 0,
        id,
        text: text.to_vec(),
    }
}

/// `records` as a format 0 `name` table, equal texts sharing their bytes.
fn name_table(records: &[Record]) -> Vec<u8> {
    let mut storage: Vec<u8> = Vec::new();
    let mut stored: Vec<(&[u8], usize)> = Vec::new();
    let mut entries: Vec<u8> = Vec::new();
    for record in records {
        let offset = match stored
            .iter()
            .find(|(text, _)| *text == record.text.as_slice())
        {
            Some((_, at)) => *at,
            None => {
                stored.push((&record.text, storage.len()));
                storage.extend_from_slice(&record.text);
                stored.last().expect("just stored").1
            }
        };
        let fields = [
            record.platform,
            record.encoding,
            record.language,
            record.id,
            u16::try_from(record.text.len()).expect("short text"),
            u16::try_from(offset).expect("small storage"),
        ];
        entries.extend(fields.iter().flat_map(|field| field.to_be_bytes()));
    }
    let count = u16::try_from(records.len()).expect("few records");
    let mut table = Vec::new();
    for field in [0, count, 6 + 12 * count] {
        table.extend(field.to_be_bytes());
    }
    table.extend(entries);
    table.extend(storage);
    table
}

/// Roboto with its `name` table replaced by one holding only `records`.
fn font_named(records: &[Record]) -> Vec<u8> {
    let table = name_table(records);
    let mut font = ROBOTO.to_vec();
    font.resize(font.len().next_multiple_of(4), 0);
    let start = u32::try_from(font.len()).expect("small font");
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let entry = (0..tables)
        .map(|index| 12 + 16 * index)
        .find(|&at| &font[at..at + 4] == b"name")
        .expect("Roboto has a name table");
    let length = u32::try_from(table.len()).expect("small table");
    font[entry + 8..entry + 12].copy_from_slice(&start.to_be_bytes());
    font[entry + 12..entry + 16].copy_from_slice(&length.to_be_bytes());
    font.extend(table);
    font
}

/// [`font_named`] with a PostScript name added, which the font database
/// needs to load a face.
fn font_with(mut records: Vec<Record>) -> Vec<u8> {
    records.push(windows(6, "Spare-Regular"));
    font_named(&records)
}

/// A face as both sides are compared: its index, its names as a sorted
/// set, and its first name.
type Face = (usize, Vec<String>, String);

fn face(index: usize, names: Vec<String>) -> Face {
    let first = names.first().cloned().unwrap_or_default();
    let mut set = names;
    set.sort();
    set.dedup();
    (index, set, first)
}

/// The fonts tab's faces of `bytes`.
fn tab_faces(bytes: &[u8]) -> Vec<Face> {
    let faces = registered_families(bytes).expect("names within the bounds");
    (faces.into_iter())
        .map(|(index, names)| face(index, names))
        .collect()
}

/// The font database's faces of `bytes`, as the font system loads them: its
/// own fontdb, the one cosmic-text uses.
fn database_faces(bytes: &[u8]) -> Vec<Face> {
    let mut db = iced::advanced::graphics::text::cosmic_text::fontdb::Database::new();
    db.load_font_data(bytes.to_vec());
    let mut faces: Vec<Face> = (db.faces())
        .map(|info| {
            let names = info.families.iter().map(|(name, _)| name.clone()).collect();
            face(info.index as usize, names)
        })
        .collect();
    faces.sort();
    faces
}

/// The fonts tab's faces of `bytes`, once they are shown to be the font
/// database's.
fn agreed_faces(bytes: &[u8]) -> Vec<Face> {
    let tab = tab_faces(bytes);
    assert_eq!(tab, database_faces(bytes), "the tab against the database");
    tab
}

/// Board strings' faces of `bytes`, stored under its hash name.
fn board_faces(bytes: &[u8]) -> Vec<pcb_geom::ProjectFace> {
    let path = format!("assets/fonts/{}.ttf", content_hash(bytes));
    pcb_geom::project_faces(&path, Arc::new(bytes.to_vec()))
}

/// Board strings' names of the file's only face; none when board strings
/// take no face of it.
fn board_names(bytes: &[u8]) -> Vec<String> {
    let faces = board_faces(bytes);
    assert!(faces.len() <= 1, "at most one face");
    faces
        .into_iter()
        .next()
        .map_or_else(Vec::new, |face| face.families)
}

/// Whether a board string of `family` finds a face of `bytes` when the
/// project lists the file under that family.
fn board_string_finds(bytes: &[u8], family: &str) -> bool {
    let faces = board_faces(bytes);
    let listed = vec![pcb_geom::listed_family(family)];
    let files = [pcb_geom::ListedFile {
        faces: &faces,
        listed: &listed,
    }];
    let wanted = pcb_geom::FaceWanted {
        family: pcb_geom::listed_family(family),
        bold: false,
        italic: false,
    };
    matches!(
        pcb_geom::project_face_lookup(files, &wanted),
        pcb_geom::FaceLookup::Ready(_)
    )
}

/// `bytes` read as the project font file of `family`, with [`RESERVED`] and
/// `reserved` taken, and the file's path.
fn load(bytes: &[u8], family: &str, reserved: &str) -> (ProjectFontRead, String) {
    let (dir, path) = folder_with_extension(bytes, "ttf");
    let fonts = [ProjectFontFamily {
        family: family.into(),
        files: vec![ProjectFontFile {
            path: path.clone(),
            style: String::new(),
            embedding: FontEmbedding::Installable,
            unknown: Default::default(),
        }],
        license: None,
        unknown: Default::default(),
    }];
    let none = HashSet::new();
    let loaded = |_: &str| -> Option<LoadedContent> { None };
    let plan = ReadPlan::new(&fonts, &none, &loaded);
    let is_reserved = |name: &str| name == RESERVED || name == reserved;
    (read_font_files(dir.path(), &plan, &is_reserved), path)
}

/// The file at `path` was refused, unloaded, because its names go past the
/// bounds.
fn assert_refused_past_the_bounds(read: &ProjectFontRead, path: &str) {
    assert_eq!(read.refused, [path]);
    assert!(read.files.is_empty() && read.names.is_empty());
    let said = read.warnings[0].why.render_en_us();
    assert!(
        said.contains("go past what a project font may hold"),
        "{said}"
    );
}

/// The names the font database registers for the file's only face.
fn database_names(bytes: &[u8]) -> Vec<String> {
    let faces = database_faces(bytes);
    assert_eq!(faces.len(), 1, "one face");
    faces.into_iter().next().expect("one face").1
}

#[test]
fn a_reserved_name_past_the_record_bound_refuses_the_file() {
    let mut records: Vec<Record> = (0..300).map(|_| family("Alpha")).collect();
    records[pcb_geom::MAX_NAME_RECORDS + 10] = family(RESERVED);
    let bytes = font_with(records);
    assert!(database_names(&bytes).contains(&RESERVED.to_string()));

    let (read, path) = load(&bytes, "Alpha", "");
    assert_refused_past_the_bounds(&read, &path);
    assert_eq!(
        board_names(&bytes),
        Vec::<String>::new(),
        "#4473: as the tab"
    );
    assert_eq!(read.board_faceless, [path], "the faceless note's file");
}

#[test]
fn a_reserved_name_past_the_name_bound_refuses_the_file() {
    let mut names: Vec<String> = (0..pcb_geom::MAX_FAMILY_NAMES)
        .map(|n| format!("Name{n:02}"))
        .collect();
    names.push(RESERVED.to_string());
    let bytes = font_with(names.iter().map(|name| family(name)).collect());
    assert!(database_names(&bytes).contains(&RESERVED.to_string()));

    let (read, path) = load(&bytes, "Name00", "");
    assert_refused_past_the_bounds(&read, &path);
    assert_eq!(
        board_names(&bytes),
        Vec::<String>::new(),
        "#4473: as the tab"
    );
    assert_eq!(read.board_faceless, [path], "the faceless note's file");
}

/// The face's only typographic family record is over 256 bytes: the font
/// database registers it, so the tab may not fall back to the family name.
#[test]
fn a_reserved_name_in_a_record_over_256_bytes_refuses_the_file() {
    let long = "L".repeat(129);
    let bytes = font_with(vec![windows(16, &long), family("Alpha")]);
    assert_eq!(database_names(&bytes), std::slice::from_ref(&long));

    let (read, path) = load(&bytes, "Alpha", &long);
    assert_refused_past_the_bounds(&read, &path);
    assert_eq!(
        board_names(&bytes),
        Vec::<String>::new(),
        "#4473: as the tab"
    );
    assert_eq!(read.board_faceless, [path], "the faceless note's file");
}

/// 256 family records, 32 names and one record of exactly 256 bytes: the
/// file loads, with the names the font database gives.
#[test]
fn a_file_at_every_bound_still_loads() {
    let mut names: Vec<String> = (0..pcb_geom::MAX_FAMILY_NAMES - 2)
        .map(|n| format!("Name{n:02}"))
        .collect();
    names.push("B".repeat(128));
    let fill = pcb_geom::MAX_NAME_RECORDS - names.len();
    let mut records: Vec<Record> = (0..fill).map(|_| family("Alpha")).collect();
    records.extend(names.iter().map(|name| family(name)));
    let bytes = font_with(records);
    let faces = agreed_faces(&bytes);
    assert_eq!(faces[0].1.len(), pcb_geom::MAX_FAMILY_NAMES);

    let (read, path) = load(&bytes, "Alpha", "");
    assert!(read.refused.is_empty(), "{:?}", read.refused);
    let loaded = read.names.get(&path).map(Vec::len);
    assert_eq!(loaded, Some(pcb_geom::MAX_FAMILY_NAMES));
}

#[test]
fn the_bundled_fonts_name_their_families_as_the_font_database_does() {
    for bytes in BUNDLED {
        assert!(!agreed_faces(bytes).is_empty());
    }
}

#[test]
fn a_typographic_family_name_wins_over_the_family_name() {
    let bytes = font_with(vec![family("Plain"), windows(16, "Typo")]);
    let typo = vec!["Typo".to_string()];
    assert_eq!(agreed_faces(&bytes), [(0, typo, "Typo".to_string())]);
}

/// A Mac Roman name is read only when no name is in US English; it is in
/// English, so it comes first.
#[test]
fn a_mac_roman_name_counts_only_without_a_us_english_one() {
    let bytes = font_with(vec![windows_in(GERMAN, 1, "Kaffee"), mac(1, b"Caf\x8e")]);
    let faces = agreed_faces(&bytes);
    assert_eq!(faces[0].1.len(), 2, "{faces:?}");
    assert!(faces[0].2.starts_with("Caf"), "{faces:?}");

    let bytes = font_with(vec![family("Alpha"), mac(1, b"Beta")]);
    let alpha = vec!["Alpha".to_string()];
    assert_eq!(agreed_faces(&bytes), [(0, alpha, "Alpha".to_string())]);
}

/// #4473: a face whose typographic family name differs from its family
/// name is listed on the tab, and found by a board string, by the
/// typographic name only.
#[test]
fn a_board_string_matches_the_typographic_name_the_tab_lists() {
    let bytes = font_with(vec![family("Plain"), windows(16, "Typo")]);
    let typo = vec!["Typo".to_string()];
    assert_eq!(agreed_faces(&bytes), [(0, typo, "Typo".to_string())]);

    assert_eq!(board_names(&bytes), ["typo"]);
    assert!(board_string_finds(&bytes, "Typo"));
    assert!(!board_string_finds(&bytes, "Plain"));

    let (read, path) = load(&bytes, "Typo", "");
    assert!(read.refused.is_empty(), "{:?}", read.refused);
    assert_eq!(read.board_faces.len(), 1, "{path}: board strings take it");
    assert!(read.board_faceless.is_empty());
}

/// #4473: a face whose only family record is Mac Roman is listed on the
/// tab by that name, and a board string naming it finds it.
#[test]
fn a_board_string_matches_a_mac_roman_only_family() {
    let bytes = font_with(vec![mac(1, b"Beta")]);
    let beta = vec!["Beta".to_string()];
    assert_eq!(agreed_faces(&bytes), [(0, beta, "Beta".to_string())]);

    assert_eq!(board_names(&bytes), ["beta"]);
    assert!(board_string_finds(&bytes, "Beta"));
}

/// #4473: a face the font database does not load for want of a readable
/// PostScript name gives board strings no face either.
#[test]
fn a_face_without_a_readable_post_script_name_gives_board_strings_none() {
    let bytes = font_named(&[family("Unnamed")]);
    assert!(agreed_faces(&bytes).is_empty());
    assert!(board_faces(&bytes).is_empty());
    assert!(!board_string_finds(&bytes, "Unnamed"));

    let control = font_with(vec![family("Unnamed")]);
    assert!(board_string_finds(&control, "Unnamed"), "control");
}

/// The bytes 0x11 to 0x14 are the key symbols the font database maps them
/// to, not control characters.
#[test]
fn mac_roman_key_symbols_decode_as_the_font_database_maps_them() {
    let keys = [b'K', 0x11, 0x12, 0x13, 0x14];
    let bytes = font_with(vec![windows_in(GERMAN, 1, "Keys"), mac(1, &keys)]);
    let symbols: String = (['K' as u32, 0x2318, 0x21E7, 0x2325, 0x2303].into_iter())
        .filter_map(char::from_u32)
        .collect();
    assert_eq!(agreed_faces(&bytes)[0].2, symbols);
}

/// No PostScript name, one in an encoding neither side reads, and a first
/// one that does not decode (a later good one does not count): the font
/// database loads no face, and the tab finds none.
#[test]
fn a_face_without_a_readable_post_script_name_is_not_loaded() {
    let shift_jis = Record {
        platform: 3,
        encoding: 2,
        language: 0x409,
        id: 6,
        text: b"Odd-Regular".to_vec(),
    };
    let lone_surrogate = Record {
        platform: 3,
        encoding: 1,
        language: 0x409,
        id: 6,
        text: vec![0xD8, 0x00],
    };
    let fonts = [
        font_named(&[family("Unnamed")]),
        font_named(&[family("Odd"), shift_jis]),
        font_named(&[family("Bad"), lone_surrogate, windows(6, "Bad-Regular")]),
    ];
    for bytes in fonts {
        assert!(agreed_faces(&bytes).is_empty());
    }
}

/// The font database puts first the name the first US English record
/// gives, not the first name that has a US English record somewhere.
#[test]
fn the_first_us_english_record_names_the_face_first() {
    let bytes = font_with(vec![
        windows_in(GERMAN, 1, "Foo"),
        family("Bar"),
        family("Foo"),
    ]);
    assert_eq!(agreed_faces(&bytes)[0].2, "Bar");
}

#[test]
fn each_face_of_a_collection_keeps_its_index() {
    let bytes = collection(&[
        font_with(vec![family("Alpha")]),
        font_named(&[family("Unnamed")]),
        font_with(vec![family("Gamma")]),
    ]);
    let indices: Vec<usize> = agreed_faces(&bytes).iter().map(|face| face.0).collect();
    assert_eq!(indices, [0, 2]);
}
