//! The sheet's frame template id (#3510): `template` in
//! `[extras.sheet.page]`, written only when set, with no format rung. A file
//! without the key re-saves byte-identical; an id is kept as written whether
//! or not its template exists.

use super::*;
use crate::schematic::{PageOrigin, SchematicSheet, SheetPageSettings};

fn write(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn parse(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).expect("the sheet opens").sheet
}

fn with_template(id: &str) -> SchematicSheet {
    SchematicSheet {
        page_template: Some(id.into()),
        ..Default::default()
    }
}

/// The `[extras.sheet.page]` table of `text`, up to the next table.
fn page_table(text: &str) -> &str {
    let table = &text[text.find("[extras.sheet.page]").expect(text)..];
    table.split("\n[").next().unwrap_or(table)
}

/// The header line that names the file's format token.
fn token_line(text: &str) -> &str {
    text.lines()
        .find(|line| line.contains("snxsch/"))
        .expect("a format token")
}

#[test]
fn a_template_id_round_trips_and_raises_no_rung() {
    let sheet = with_template("iso-a3-landscape");
    let text = write(&sheet);
    assert!(
        page_table(&text).contains("template = \"iso-a3-landscape\""),
        "{text}"
    );
    let back = parse(&text);
    assert_eq!(back.page_template.as_deref(), Some("iso-a3-landscape"));
    assert!(!back.unknown.page.contains_key("template"));
    assert_eq!(write(&back), text, "the encoding must be stable");

    assert_eq!(snxsch_token(&sheet), SNXSCH_FORMAT_V1);
    let plain = write(&SchematicSheet::default());
    assert_eq!(token_line(&text), token_line(&plain));
}

#[test]
fn no_template_writes_no_key_and_re_saves_byte_identical() {
    assert!(!write(&SchematicSheet::default()).contains("template"));
    let old = write(&SchematicSheet {
        page: SheetPageSettings {
            origin: PageOrigin::UpperLeft,
            ..Default::default()
        },
        ..Default::default()
    });
    assert!(!page_table(&old).contains("template"), "{old}");
    let back = parse(&old);
    assert_eq!(back.page_template, None);
    assert_eq!(write(&back), old);
}

/// A build without the field keeps `template` as an unknown page key: what
/// it writes this build reads as the id, and writes back unchanged.
#[test]
fn an_older_builds_kept_key_round_trips() {
    let mut old_view = SchematicSheet::default();
    old_view
        .unknown
        .page
        .insert_value("template", toml::Value::String("company-a4".into()));
    let old_text = write(&old_view);
    assert_eq!(page_table(&old_text).matches("template").count(), 1);

    let back = parse(&old_text);
    assert_eq!(back.page_template.as_deref(), Some("company-a4"));
    assert_eq!(write(&back), old_text);
    assert_eq!(old_text, write(&with_template("company-a4")));
}

/// A `template` value that is not a string, or is empty, reads as no id; it
/// is kept raw and written once, until a chosen id replaces it.
#[test]
fn a_bad_template_value_reads_as_none_and_is_kept_once() {
    let base = write(&SchematicSheet {
        page: SheetPageSettings {
            origin: PageOrigin::UpperLeft,
            ..Default::default()
        },
        ..Default::default()
    });
    for raw in ["template = 7", "template = \"\""] {
        let text = base.replace(
            "[extras.sheet.page]\n",
            &format!("[extras.sheet.page]\n{raw}\n"),
        );
        assert!(text.contains(raw), "{text}");
        let back = parse(&text);
        assert_eq!(back.page_template, None, "{raw}");
        let saved = write(&back);
        assert_eq!(page_table(&saved).matches("template").count(), 1);
        assert!(saved.contains(raw), "{saved}");

        let mut picked = back;
        picked.page_template = Some("iso-a3".into());
        let saved = write(&picked);
        assert_eq!(page_table(&saved).matches("template").count(), 1);
        assert!(saved.contains("template = \"iso-a3\""), "{saved}");
        assert!(!saved.contains(raw), "{saved}");
    }
}

/// A template id alone writes the page table; a later save keeps the id
/// verbatim, whatever templates exist.
#[test]
fn an_id_alone_writes_the_table_and_is_never_rewritten() {
    let text = write(&with_template("Gone A3 (v2)"));
    assert!(page_table(&text).contains("template = \"Gone A3 (v2)\""));
    let again = write(&parse(&write(&parse(&text))));
    assert_eq!(again, text);
}
