//! #2212: a sheet of a project writes `snxsch/1.5` with refs only; a
//! standalone sheet keeps embedding its bodies, byte for byte.

use super::*;
use crate::format::{FormatError, SNXSCH_FORMAT_V1, SheetLoadRepair, SnxSchematic};
use crate::format_version::{FormatVersion, MissingToken, NewerMinor};
use crate::schematic::{LibSymbol, Symbol};

fn body(id: &str, description: &str) -> LibSymbol {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "description": description,
        "pin_name_offset": 0.5,
    }))
    .expect("lib symbol")
}

/// A sheet placing `L:A` (version "1") as U1 and U2.
fn sheet_with_part() -> (SchematicSheet, String) {
    let mut sheet = crate::format::tests::empty_sheet();
    let key = sheet.embed_body(body("L:A", "1")).unwrap();
    for reference in ["U1", "U2"] {
        sheet.symbols.push(Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "L:A".into(),
            body_ref: key.clone(),
            reference: reference.into(),
            ..Default::default()
        });
    }
    (sheet, key)
}

fn table_of(sheet: &SchematicSheet) -> ProjectLibSymbols {
    let mut table = ProjectLibSymbols::default();
    table.hoist_sheets([("A.snxsch", sheet)]).unwrap();
    table
}

fn project(table: &ProjectLibSymbols) -> BodyStorage<'_> {
    BodyStorage::Project {
        table,
        project_file: "Proj.snxprj",
    }
}

#[test]
fn a_project_sheet_writes_1_5_with_refs_only_and_round_trips() {
    let (sheet, key) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet.clone())
        .write_string_as(project(&table))
        .unwrap();
    assert!(text.starts_with("format = \"snxsch/1.5\""), "{text}");
    assert!(text.contains("body_table = \"Proj.snxprj\""), "{text}");
    assert!(!text.contains("lib_symbols"), "no body in the file: {text}");
    assert!(text.contains(&format!("body_ref = \"{key}\"")), "{text}");

    let read = SnxSchematic::parse(&text).unwrap();
    assert!(read.sheet.unknown.bodies_pending);
    assert!(read.sheet.is_read_only(), "no pins until hydrated");
    assert!(!read.is_from_newer_minor(), "1.5 is this build's own");
    assert!(
        read.sheet.unknown.load_repairs.is_empty(),
        "not dangling yet"
    );
    // Written back unhydrated, the file is unchanged.
    assert_eq!(read.write_string().unwrap(), text);

    let mut hydrated = read.sheet.clone();
    table.hydrate(&mut hydrated);
    assert!(!hydrated.is_read_only());
    assert_eq!(hydrated.lib_symbols.get(&key), sheet.lib_symbols.get(&key));
    let again = SnxSchematic::new(hydrated)
        .write_string_as(project(&table))
        .unwrap();
    assert_eq!(again, text, "byte for byte");
}

#[test]
fn a_standalone_sheet_keeps_embedding_byte_for_byte() {
    let (sheet, key) = sheet_with_part();
    let plain = SnxSchematic::new(sheet.clone()).write_string().unwrap();
    let embedded = SnxSchematic::new(sheet)
        .write_string_as(BodyStorage::Embedded)
        .unwrap();
    assert_eq!(plain, embedded);
    assert!(plain.starts_with(&format!("format = \"{SNXSCH_FORMAT_V1}\"")));
    assert!(!plain.contains("body_table"), "{plain}");
    assert!(plain.contains(&format!("[extras.sheet.lib_symbols.\"{key}\"]")));
    let back = SnxSchematic::parse(&plain).unwrap();
    assert!(!back.sheet.is_read_only());
    assert_eq!(back.write_string().unwrap(), plain);
}

#[test]
fn a_refs_only_save_is_refused_while_the_table_lacks_a_body() {
    let (sheet, key) = sheet_with_part();
    let empty = ProjectLibSymbols::default();
    let err = SnxSchematic::new(sheet)
        .write_string_as(project(&empty))
        .unwrap_err();
    assert!(
        matches!(&err, FormatError::BodyNotInProject { body_ref } if *body_ref == key),
        "{err:?}"
    );
}

#[test]
fn a_sheet_that_never_got_its_bodies_cannot_embed_them() {
    let (sheet, _) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    let read = SnxSchematic::parse(&text).unwrap();
    let err = read.write_string_as(BodyStorage::Embedded).unwrap_err();
    assert!(matches!(err, FormatError::BodiesNotLoaded), "{err:?}");
}

/// Opened without its project (copied out, open point 3): read-only, and a
/// hydrate from a table that lacks the body reports it dangling.
#[test]
fn a_body_the_table_lacks_dangles_after_hydrate_and_is_reported() {
    let (sheet, key) = sheet_with_part();
    let table = table_of(&sheet);
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    let mut alone = SnxSchematic::parse(&text).unwrap().sheet;
    ProjectLibSymbols::default().hydrate(&mut alone);
    let repairs = alone.take_load_repairs();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    assert!(
        repairs.iter().all(|r| matches!(
            r,
            SheetLoadRepair::BodyRefDangling { missing, repointed: None, .. } if *missing == key
        )),
        "{repairs:?}"
    );
    assert!(alone.body_of(&alone.symbols[0]).is_none());
}

/// A body keyed by plain `lib_id` (built in code) is written as its own ref.
#[test]
fn a_body_keyed_by_lib_id_is_named_by_its_ref() {
    let mut sheet = crate::format::tests::empty_sheet();
    let b = body("L:B", "1");
    sheet.lib_symbols.insert("L:B".into(), b.clone());
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: "L:B".into(),
        reference: "U3".into(),
        ..Default::default()
    });
    let table = table_of(&sheet);
    assert!(table.get(&b.body_ref()).is_some());
    let text = SnxSchematic::new(sheet)
        .write_string_as(project(&table))
        .unwrap();
    assert!(
        text.contains(&format!("body_ref = \"{}\"", b.body_ref())),
        "{text}"
    );
    let mut back = SnxSchematic::parse(&text).unwrap().sheet;
    table.hydrate(&mut back);
    assert_eq!(back.body_of(&back.symbols[0]), Some(&b));
}

/// An older build's policy: `snxsch/1.5` is a newer minor, so it opens the
/// sheet read-only and refuses its saves.
#[test]
fn a_1_4_build_opens_1_5_read_only() {
    let older = FormatVersion {
        current: crate::format::SNXSCH_FORMAT_BUS_STYLE,
        readable: &[
            "snxsch/1",
            SNXSCH_FORMAT_V1,
            crate::format::SNXSCH_FORMAT_NO_ERC_RULES,
            crate::format::SNXSCH_FORMAT_REFINEMENT,
            crate::format::SNXSCH_FORMAT_BUS_STYLE,
        ],
        newer_minor: NewerMinor::ReadOnly,
        missing: MissingToken::Refused,
    };
    let token = crate::format::SNXSCH_FORMAT_PROJECT_BODIES;
    assert_eq!(older.read(Some(token)).unwrap(), token);
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(token).is_err());
    assert!(!crate::format::SNXSCH_VERSION.is_newer_minor(token));
}
