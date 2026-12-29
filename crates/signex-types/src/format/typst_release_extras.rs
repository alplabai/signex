//! `typst_version` in `[extras.sheet]` (#3029): the Typst release a sheet's
//! rich notes were written for. A key of the extras table, so a build that
//! predates it keeps it as an unknown key and writes it back; no format
//! token. Format: `docs/architecture/snxsch-note-format.md`, "Typst release".

use super::unknown::UnknownFields;
use crate::schematic::SchematicSheet;

/// The key in `[extras.sheet]`.
const KEY: &str = "typst_version";

/// Take the release out of the table's unknown keys. A string is the
/// release; any other value stays an unknown key, written back as read.
pub(in crate::format) fn decode(extras: &mut UnknownFields) -> Option<String> {
    let release = extras
        .entries()
        .find(|(key, _)| key.as_str() == KEY)
        .and_then(|(_, value)| value.as_str())
        .map(str::to_string)?;
    extras.remove(KEY);
    Some(release)
}

/// Put the release among the keys a save writes, while a note of the sheet
/// is rich; a sheet without one writes what it always did.
pub(in crate::format) fn encode(sheet: &SchematicSheet, extras: &mut UnknownFields) {
    let has_rich_note = sheet.text_notes.iter().any(|note| !note.format.is_plain());
    if let (true, Some(release)) = (has_rich_note, &sheet.typst_release) {
        extras.insert_value(KEY, toml::Value::String(release.clone()));
    }
}

#[cfg(test)]
mod tests {
    use crate::format::SnxSchematic;
    use crate::format::tests::empty_sheet;
    use crate::schematic::{HAlign, Point, SchematicSheet, TextNote, TextNoteFormat, VAlign};

    fn sheet_with(format: TextNoteFormat, release: Option<&str>) -> SchematicSheet {
        let mut sheet = empty_sheet();
        sheet.text_notes = vec![TextNote {
            uuid: uuid::Uuid::from_u128(8),
            text: "*bold* $x^2$".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format,
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        }];
        sheet.typst_release = release.map(str::to_string);
        sheet
    }

    fn load(text: &str) -> SchematicSheet {
        SnxSchematic::parse(text).expect("reads").sheet
    }

    fn save(sheet: &SchematicSheet) -> String {
        SnxSchematic::new(sheet.clone())
            .write_string()
            .expect("writes")
    }

    fn round_trip(sheet: &SchematicSheet) -> (String, SchematicSheet) {
        let text = save(sheet);
        let read = load(&text);
        (text, read)
    }

    #[test]
    fn a_rich_sheet_keeps_its_release_through_a_round_trip() {
        let (text, read) = round_trip(&sheet_with(TextNoteFormat::Typst, Some("0.14.2")));
        assert!(text.contains("typst_version = \"0.14.2\""), "{text}");
        assert_eq!(read.typst_release.as_deref(), Some("0.14.2"));
        assert!(read.unknown.extras.is_empty(), "owned, not kept as unknown");
        let (again, _) = round_trip(&read);
        assert_eq!(again, text, "a second save writes the same bytes");
    }

    #[test]
    fn a_sheet_without_rich_notes_writes_no_release_and_keeps_its_token() {
        let plain = sheet_with(TextNoteFormat::Plain, None);
        let (before, _) = round_trip(&plain);
        let stamped = sheet_with(TextNoteFormat::Plain, Some("0.15.1"));
        let (text, read) = round_trip(&stamped);
        assert_eq!(text, before, "the same bytes as a sheet that never had one");
        assert!(!text.contains("typst_version"), "{text}");
        assert!(text.contains("snxsch/1.1"), "{text}");
        assert_eq!(read.typst_release, None);
        let (rich, _) = round_trip(&sheet_with(TextNoteFormat::Typst, Some("0.15.1")));
        assert!(rich.contains("snxsch/1.1"), "no token bump: {rich}");
    }

    #[test]
    fn an_older_rich_sheet_reads_with_no_release() {
        let (text, read) = round_trip(&sheet_with(TextNoteFormat::Typst, None));
        assert!(!text.contains("typst_version"), "{text}");
        assert_eq!(read.typst_release, None);
    }

    #[test]
    fn a_release_that_is_not_text_is_kept_as_read() {
        let (text, _) = round_trip(&sheet_with(TextNoteFormat::Typst, Some("0.15.1")));
        let odd = text.replace("typst_version = \"0.15.1\"", "typst_version = 16");
        assert_ne!(odd, text);
        let read = load(&odd);
        assert_eq!(read.typst_release, None);
        let written = save(&read);
        assert!(written.contains("typst_version = 16"), "{written}");
    }
}
