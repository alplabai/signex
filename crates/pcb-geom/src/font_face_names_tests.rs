//! #4393: the shared walk of a face's family name records, its three
//! bounds, and the font database's rule read within them.

use std::sync::Arc;

use super::*;

const ROBOTO: &[u8] = include_bytes!("../../signex-app/assets/fonts/Roboto-Regular.ttf");

/// The language id of German (Germany) in Windows records.
const GERMAN: u16 = 0x407;

/// A Windows Unicode name record: language, name id and its text.
struct Record {
    language: u16,
    id: u16,
    text: Vec<u8>,
}

fn record_in(language: u16, id: u16, text: &str) -> Record {
    Record {
        language,
        id,
        text: text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
    }
}

/// A family record (name id 1) in US English.
fn family(text: &str) -> Record {
    record_in(0x409, 1, text)
}

/// `records` as a format 0 `name` table.
fn name_table(records: &[Record]) -> Vec<u8> {
    let mut storage: Vec<u8> = Vec::new();
    let mut entries: Vec<u8> = Vec::new();
    for record in records {
        let fields = [
            3,
            1,
            record.language,
            record.id,
            u16::try_from(record.text.len()).expect("short text"),
            u16::try_from(storage.len()).expect("small storage"),
        ];
        entries.extend(fields.iter().flat_map(|field| field.to_be_bytes()));
        storage.extend_from_slice(&record.text);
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

/// The family names `records` give through the walk, decoded as UTF-16.
fn walk(records: &[Record]) -> BoundedNames {
    let table = name_table(records);
    let names = ttf_parser::name::Table::parse(&table)
        .expect("a name table")
        .names;
    bounded_family_names(names, &[ttf_parser::name_id::FAMILY], |record| {
        record.to_string()
    })
}

/// Roboto with its `name` table replaced by one holding `records`.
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

/// [`font_named`] with a PostScript name added.
fn font_with(mut records: Vec<Record>) -> Vec<u8> {
    records.push(record_in(0x409, 6, "Spare-Regular"));
    font_named(&records)
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

#[test]
fn a_record_over_256_bytes_is_skipped_and_cuts_the_walk() {
    let read = walk(&[family(&"L".repeat(129)), family("Alpha")]);
    assert_eq!(read.names, strings(&["Alpha"]));
    assert!(read.cut);

    let read = walk(&[family(&"B".repeat(128)), family("Alpha")]);
    assert_eq!(read.names.len(), 2, "256 bytes is within the bound");
    assert!(!read.cut);
}

#[test]
fn records_past_the_256th_cut_the_walk() {
    let at_bound: Vec<Record> = (0..MAX_NAME_RECORDS).map(|_| family("Alpha")).collect();
    assert!(!walk(&at_bound).cut);

    let mut past = at_bound;
    past.push(family("Beta"));
    let read = walk(&past);
    assert_eq!(read.names, strings(&["Alpha"]));
    assert!(read.cut);
}

#[test]
fn records_left_once_32_names_are_kept_cut_the_walk() {
    let names: Vec<String> = (0..MAX_FAMILY_NAMES + 1)
        .map(|n| format!("Name{n:02}"))
        .collect();
    let at_bound: Vec<Record> = names[..MAX_FAMILY_NAMES]
        .iter()
        .map(|name| family(name))
        .collect();
    assert!(!walk(&at_bound).cut);

    let past: Vec<Record> = names.iter().map(|name| family(name)).collect();
    let read = walk(&past);
    assert_eq!(read.names, names[..MAX_FAMILY_NAMES]);
    assert!(read.cut);
}

#[test]
fn the_first_us_english_record_is_remembered() {
    let read = walk(&[record_in(GERMAN, 1, "Foo"), family("Bar"), family("Foo")]);
    assert_eq!(read.names, strings(&["Foo", "Bar"]));
    assert_eq!(read.first_us_english, Some(1));
}

/// 250 records of Alpha, 10 over 256 bytes and 10 more names go past the
/// bounds, so the fonts tab refuses the file and board strings get no face
/// from it either (#4473): they match the names the tab lists, never a
/// part of the names read as far as a bound.
#[test]
fn board_strings_get_no_face_from_a_file_the_tab_refuses() {
    let mut records: Vec<Record> = (0..250).map(|_| family("Alpha")).collect();
    let long: Vec<String> = (0..10).map(|n| format!("{n}{}", "x".repeat(140))).collect();
    records.extend(long.iter().map(|name| family(name)));
    records.extend((0..10).map(|n| family(&format!("Name{n}"))));
    let bytes = font_with(records);
    let path = format!(
        "assets/fonts/{}.ttf",
        signex_types::image_asset::content_hash(&bytes)
    );

    assert_eq!(font_system_families(&bytes, 0), Err(NamesCut), "refused");
    let faces = crate::project_faces(&path, Arc::new(bytes));
    assert!(faces.is_empty(), "no face: {:?}", faces.len());
}

#[test]
fn the_font_system_rule_reads_within_the_bounds() {
    let bytes = font_with(vec![
        record_in(GERMAN, 1, "Foo"),
        family("Bar"),
        family("Foo"),
        record_in(0x409, 16, "Typo"),
    ]);
    assert_eq!(
        font_system_families(&bytes, 0),
        Ok(Some(strings(&["Typo"]))),
        "the typographic family wins"
    );

    let bytes = font_with(vec![record_in(GERMAN, 1, "Foo"), family("Bar")]);
    assert_eq!(
        font_system_families(&bytes, 0),
        Ok(Some(strings(&["Bar", "Foo"]))),
        "the first US English name first"
    );

    let bytes = font_named(&[family("Unnamed")]);
    assert_eq!(
        font_system_families(&bytes, 0),
        Ok(None),
        "no PostScript name"
    );
}

/// The only typographic family record is over 256 bytes: the walk is cut,
/// not dropped to the family name.
#[test]
fn the_font_system_rule_reports_a_cut_walk() {
    let bytes = font_with(vec![
        record_in(0x409, 16, &"L".repeat(129)),
        family("Alpha"),
    ]);
    assert_eq!(font_system_families(&bytes, 0), Err(NamesCut));

    let records = (0..MAX_NAME_RECORDS + 1).map(|_| family("Alpha")).collect();
    assert_eq!(font_system_families(&font_with(records), 0), Err(NamesCut));
}
