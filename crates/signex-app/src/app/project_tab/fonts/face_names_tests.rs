//! #4393: the fonts tab reads a project font's family names within the
//! bounds board strings read them (#4383), through the one shared walk.

use std::sync::Arc;

use super::super::collection::registered_families;
use signex_types::image_asset::content_hash;

const ROBOTO: &[u8] = include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf");

/// One name record: platform, encoding, language, name id and its bytes.
struct Record {
    platform: u16,
    encoding: u16,
    language: u16,
    id: u16,
    text: Vec<u8>,
}

/// A Windows Unicode record in US English.
fn windows(id: u16, text: &str) -> Record {
    Record {
        platform: 3,
        encoding: 1,
        language: 0x409,
        id,
        text: text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    }
}

/// A family record (name id 1).
fn family(text: &str) -> Record {
    windows(1, text)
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

/// Roboto with its `name` table replaced by one holding `records` and a
/// PostScript name, which the font database needs to load a face.
fn font_with(mut records: Vec<Record>) -> Vec<u8> {
    records.push(windows(6, "Spare-Regular"));
    let table = name_table(&records);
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

/// The fonts tab's names of the file's only face.
fn tab_names(bytes: &[u8]) -> Vec<String> {
    let faces = registered_families(bytes);
    assert_eq!(faces.len(), 1, "one face: {faces:?}");
    faces.into_iter().next().expect("one face").1
}

/// Board strings' names of the file's only face.
fn board_names(bytes: &[u8]) -> Vec<String> {
    let path = format!("assets/fonts/{}.ttf", content_hash(bytes));
    let faces = pcb_geom::project_faces(&path, Arc::new(bytes.to_vec()));
    assert_eq!(faces.len(), 1, "one face");
    faces.into_iter().next().expect("one face").families
}

#[test]
fn more_family_records_than_the_bound_list_only_the_bounded_names() {
    let mut records: Vec<Record> = (0..300).map(|_| family("Alpha")).collect();
    records[pcb_geom::MAX_NAME_RECORDS + 10] = family("Beta");
    let bytes = font_with(records);

    assert_eq!(tab_names(&bytes), ["Alpha"]);
    assert_eq!(board_names(&bytes), ["alpha"]);
}

#[test]
fn a_face_keeps_at_most_the_bounded_number_of_names() {
    let names: Vec<String> = (0..40).map(|n| format!("Name{n:02}")).collect();
    let bytes = font_with(names.iter().map(|name| family(name)).collect());

    let kept = tab_names(&bytes);
    assert_eq!(kept, names[..pcb_geom::MAX_FAMILY_NAMES]);
}

/// A record of 129 UTF-16 units (258 bytes) is skipped, as board strings
/// skip it; one of exactly 256 bytes is read.
#[test]
fn a_family_record_over_256_bytes_is_skipped() {
    let over = "L".repeat(129);
    let at_bound = "B".repeat(128);
    let bytes = font_with(vec![family(&over), family(&at_bound), family("Short")]);

    assert_eq!(tab_names(&bytes), [at_bound.clone(), "Short".to_string()]);
    let board = board_names(&bytes);
    assert_eq!(board, [at_bound.to_lowercase(), "short".to_string()]);
}

/// One file over every bound: both readers see the same records, so they
/// keep the same names (family records only, where their id rules agree).
#[test]
fn one_oversized_file_gives_both_readers_the_same_walk() {
    let mut records: Vec<Record> = (0..250).map(|_| family("Alpha")).collect();
    let long: Vec<String> = (0..10).map(|n| format!("{n}{}", "x".repeat(140))).collect();
    records.extend(long.iter().map(|name| family(name)));
    records.extend((0..10).map(|n| family(&format!("Name{n}"))));
    let bytes = font_with(records);

    let mut tab: Vec<String> = (tab_names(&bytes).iter())
        .map(|name| name.to_lowercase())
        .collect();
    tab.sort();
    let board = board_names(&bytes);
    let expected = [
        "alpha", "name0", "name1", "name2", "name3", "name4", "name5",
    ];
    assert_eq!(
        board, expected,
        "250 records of Alpha and six more are read"
    );
    assert_eq!(tab, board);
}
