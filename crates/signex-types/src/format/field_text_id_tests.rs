//! Parameter text ids on load and save: a text's uuid shares the sheet's id
//! space (#1830), so one repeating an earlier id is given a new one and
//! reported, and the text is never dropped. A sheet whose texts repeat a
//! uuid saves, and the next load repairs it.

use super::tests::empty_sheet;
use super::*;
use crate::schematic::{
    HAlign, Point, SchematicSheet, Symbol, SymbolFieldText, TextProp, VAlign, Wire,
};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn part(n: u128, reference: &str) -> Symbol {
    let mut symbol = Symbol {
        uuid: id(n),
        reference: reference.into(),
        value: "10k".into(),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol.fields.insert("Power".into(), "0.1W".into());
    symbol
}

fn text(n: u128, name: &str) -> SymbolFieldText {
    SymbolFieldText {
        uuid: id(n),
        name: name.into(),
        show_name: true,
        text: TextProp {
            position: Point::new(11.5, 14.25),
            rotation: 0.0,
            font_size: 2.0,
            font_family: None,
            justify_h: HAlign::Left,
            justify_v: VAlign::Center,
            hidden: false,
        },
    }
}

fn save(sheet: &SchematicSheet) -> String {
    SnxSchematic::new(sheet.clone()).write_string().unwrap()
}

fn load(text: &str) -> SchematicSheet {
    SnxSchematic::parse(text).unwrap().sheet
}

/// The saved text of `sheet` with every `from` id written as `to`: a file
/// whose ids repeat.
fn save_with_id_replaced(sheet: &SchematicSheet, from: u128, to: u128) -> String {
    let text = save(sheet);
    let from = id(from).to_string();
    assert_eq!(text.matches(&from).count(), 1, "{text}");
    text.replace(&from, &id(to).to_string())
}

/// The saved text of `first` with `second`'s component row added after
/// `first`'s. Both carry one uuid, so both read `first`'s one
/// `[extras.symbols.<uuid>]` table, field texts included.
fn save_with_second_row(first: Symbol, second: Symbol) -> String {
    assert_eq!(first.uuid, second.uuid);
    let key = first.uuid.to_string();
    let is_row = |line: &&str| line.trim_start().starts_with(&key);
    let mut sheet = empty_sheet();
    sheet.symbols = vec![second];
    let second_text = save(&sheet);
    let second_row = second_text.lines().find(is_row).expect("second row");
    sheet.symbols = vec![first];
    let mut out = String::new();
    for line in save(&sheet).lines() {
        out.push_str(line);
        out.push('\n');
        if is_row(&line) {
            out.push_str(second_row);
            out.push('\n');
        }
    }
    out
}

/// Every `UuidReminted` repair on `sheet`, as (kind, old, new, owner).
fn remints(sheet: &SchematicSheet) -> Vec<(&'static str, Uuid, Uuid, Option<String>)> {
    (sheet.unknown.load_repairs.iter())
        .filter_map(|repair| match repair {
            SheetLoadRepair::UuidReminted {
                object,
                old,
                new,
                owner,
                ..
            } => Some((object.kind, *old, *new, owner.clone())),
            _ => None,
        })
        .collect()
}

/// Two different parts under one uuid read one extras table, so their texts
/// share uuids too: the second part and both its texts get new ones.
#[test]
fn two_different_symbols_sharing_a_uuid_get_their_texts_reminted_too() {
    let mut first = part(0x10, "R1");
    first.field_texts = vec![text(0x40, "Tolerance"), text(0x41, "Power")];
    let mut second = part(0x10, "R2");
    second.field_texts = first.field_texts.clone();

    let back = load(&save_with_second_row(first, second));
    assert_eq!(back.symbols.len(), 2);
    assert_eq!(back.symbols[1].reference, "R2");
    let made = remints(&back);
    assert_eq!(made.len(), 3, "{:?}", back.unknown.load_repairs);
    assert_eq!((made[0].0, made[0].1), ("symbol", id(0x10)));
    assert_eq!(back.symbols[0].uuid, id(0x10), "the first part keeps it");
    assert_eq!(back.symbols[1].uuid, made[0].2);

    let kept: Vec<Uuid> = back.symbols[0].field_texts.iter().map(|t| t.uuid).collect();
    assert_eq!(
        kept,
        vec![id(0x40), id(0x41)],
        "the first part's texts keep theirs"
    );
    let moved = &back.symbols[1].field_texts;
    assert_eq!(moved.len(), 2, "no text is dropped");
    for (index, (old, name)) in [(0x40, "Tolerance"), (0x41, "Power")]
        .into_iter()
        .enumerate()
    {
        let (kind, from, new, owner) = &made[index + 1];
        assert_eq!((*kind, *from), ("field text", id(old)));
        assert_eq!(owner.as_deref(), Some("R2"));
        assert_eq!(moved[index].uuid, *new);
        assert_eq!(moved[index].name, name);
    }
    saves_clean(&back);
}

/// An exact copy of a part under its uuid is dropped together with its
/// texts, as before: none of them is re-minted or reported.
#[test]
fn an_exact_copy_of_a_symbol_is_dropped_with_its_texts() {
    let mut first = part(0x10, "R1");
    first.field_texts = vec![text(0x40, "Tolerance"), text(0x41, "Power")];

    let back = load(&save_with_second_row(first.clone(), first));
    assert_eq!(back.symbols.len(), 1);
    assert!(remints(&back).is_empty(), "{:?}", back.unknown.load_repairs);
    let dropped: Vec<&str> = (back.unknown.load_repairs.iter())
        .filter_map(|repair| match repair {
            SheetLoadRepair::CopyDropped { object, .. } => Some(object.kind),
            _ => None,
        })
        .collect();
    assert_eq!(dropped, vec!["symbol"]);
    let kept: Vec<Uuid> = back.symbols[0].field_texts.iter().map(|t| t.uuid).collect();
    assert_eq!(kept, vec![id(0x40), id(0x41)]);
    saves_clean(&back);
}

/// The only `UuidReminted` repair on `sheet`, as (kind, old, new, holder,
/// owner).
fn only_remint(sheet: &SchematicSheet) -> (&'static str, Uuid, Uuid, &'static str, Option<String>) {
    let reminted: Vec<_> = (sheet.unknown.load_repairs.iter())
        .filter_map(|repair| match repair {
            SheetLoadRepair::UuidReminted {
                object,
                old,
                new,
                holder,
                owner,
            } => Some((object.kind, *old, *new, *holder, owner.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(reminted.len(), 1, "{:?}", sheet.unknown.load_repairs);
    reminted.into_iter().next().unwrap()
}

/// Saving the repaired sheet works and reads back with no repair left.
fn saves_clean(sheet: &SchematicSheet) -> SchematicSheet {
    let text = SnxSchematic::new(sheet.clone())
        .write_string()
        .expect("the repaired sheet saves");
    let back = load(&text);
    assert!(
        !(back.unknown.load_repairs.iter()).any(|repair| matches!(
            repair,
            SheetLoadRepair::UuidReminted { .. } | SheetLoadRepair::CopyDropped { .. }
        )),
        "{:?}",
        back.unknown.load_repairs
    );
    back
}

#[test]
fn a_field_text_holding_another_symbols_uuid_is_reminted_reported_and_saves() {
    let mut r2 = part(0x20, "R2");
    r2.field_texts.push(text(0x10, "Tolerance"));
    let mut sheet = empty_sheet();
    sheet.symbols = vec![part(0x10, "R1"), r2];

    let back = load(&save(&sheet));

    assert_eq!(back.symbols[0].uuid, id(0x10), "the symbol keeps its id");
    assert_eq!(back.symbols[1].uuid, id(0x20));
    let (kind, old, new, holder, owner) = only_remint(&back);
    assert_eq!((kind, old, holder), ("field text", id(0x10), "symbol"));
    assert_eq!(owner.as_deref(), Some("R2"));
    let moved = &back.symbols[1].field_texts;
    assert_eq!(moved.len(), 1, "the text is kept");
    assert_eq!(moved[0].uuid, new);
    assert_eq!(
        moved[0],
        SymbolFieldText {
            uuid: new,
            ..text(0x10, "Tolerance")
        },
        "only the uuid changed"
    );
    let sentences: Vec<String> = (back.unknown.load_repairs.iter())
        .map(SheetLoadRepair::describe)
        .collect();
    assert!(
        sentences
            .iter()
            .any(|s| s.contains("field text Tolerance #1") && s.contains("on symbol R2")),
        "{sentences:?}"
    );

    let again = saves_clean(&back);
    assert_eq!(again.symbols[1].field_texts, *moved);
}

#[test]
fn of_two_field_texts_sharing_a_uuid_the_first_keeps_it() {
    // One text per symbol, then two texts on one symbol.
    let mut r1 = part(0x10, "R1");
    r1.field_texts.push(text(0x40, "Tolerance"));
    let mut r2 = part(0x20, "R2");
    r2.field_texts.push(text(0x41, "Tolerance"));
    let mut sheet = empty_sheet();
    sheet.symbols = vec![r1, r2];

    let back = load(&save_with_id_replaced(&sheet, 0x41, 0x40));
    assert_eq!(back.symbols[0].field_texts[0].uuid, id(0x40));
    let (kind, old, new, holder, owner) = only_remint(&back);
    assert_eq!((kind, old, holder), ("field text", id(0x40), "field text"));
    assert_eq!(owner.as_deref(), Some("R2"));
    assert_eq!(back.symbols[1].field_texts[0].uuid, new);
    saves_clean(&back);

    let mut one = part(0x10, "R1");
    one.field_texts = vec![text(0x40, "Tolerance"), text(0x41, "Power")];
    let mut sheet = empty_sheet();
    sheet.symbols = vec![one];
    let back = load(&save_with_id_replaced(&sheet, 0x41, 0x40));
    let texts = &back.symbols[0].field_texts;
    assert_eq!(texts[0].uuid, id(0x40), "the first in list order keeps it");
    assert_eq!(texts[0].name, "Tolerance");
    assert_eq!(texts[1].name, "Power");
    assert_eq!(texts[1].uuid, only_remint(&back).2);
    saves_clean(&back);
}

/// An exact copy is re-minted, never dropped as other kinds' copies are.
#[test]
fn an_exact_copy_of_a_field_text_is_kept_with_a_new_uuid() {
    let mut one = part(0x10, "R1");
    one.field_texts = vec![text(0x40, "Tolerance"), text(0x41, "Tolerance")];
    let mut sheet = empty_sheet();
    sheet.symbols = vec![one];

    let back = load(&save_with_id_replaced(&sheet, 0x41, 0x40));
    let texts = &back.symbols[0].field_texts;
    assert_eq!(texts.len(), 2, "{:?}", back.unknown.load_repairs);
    assert_eq!(texts[0], text(0x40, "Tolerance"));
    let new = only_remint(&back).2;
    assert_eq!(
        texts[1],
        SymbolFieldText {
            uuid: new,
            ..text(0x40, "Tolerance")
        }
    );
    saves_clean(&back);
}

#[test]
fn a_field_text_holding_a_wires_uuid_is_reminted_and_the_wire_keeps_it() {
    let mut r1 = part(0x10, "R1");
    r1.field_texts.push(text(0x30, "Tolerance"));
    let mut sheet = empty_sheet();
    sheet.symbols = vec![r1];
    sheet.wires = vec![Wire {
        uuid: id(0x30),
        start: Point::new(1.0, 2.0),
        end: Point::new(5.0, 2.0),
        ..Default::default()
    }];

    let back = load(&save(&sheet));
    assert_eq!(back.wires[0].uuid, id(0x30), "the wire keeps its id");
    let (kind, old, new, holder, _) = only_remint(&back);
    assert_eq!((kind, old, holder), ("field text", id(0x30), "wire"));
    assert_eq!(back.symbols[0].field_texts[0].uuid, new);
    saves_clean(&back);
}

/// A sheet built in memory skips the load repair. Its save writes both
/// texts, and the next load gives the second a new uuid and reports it.
#[test]
fn two_field_texts_sharing_a_uuid_in_memory_save_and_the_next_load_repairs_them() {
    let mut r1 = part(0x10, "R1");
    r1.field_texts.push(text(0x40, "Tolerance"));
    let mut r2 = part(0x20, "R2");
    r2.field_texts.push(text(0x40, "Power"));
    let mut sheet = empty_sheet();
    sheet.symbols = vec![r1, r2];

    let written = SnxSchematic::new(sheet)
        .write_string()
        .expect("a repeated field text uuid saves");
    let back = load(&written);

    assert_eq!(back.symbols.len(), 2);
    let first = &back.symbols[0].field_texts;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0], text(0x40, "Tolerance"), "the first text keeps it");
    let (kind, old, new, holder, owner) = only_remint(&back);
    assert_eq!((kind, old, holder), ("field text", id(0x40), "field text"));
    assert_eq!(owner.as_deref(), Some("R2"));
    let second = &back.symbols[1].field_texts;
    assert_eq!(second.len(), 1, "the second text is kept");
    assert_ne!(new, id(0x40));
    assert_eq!(
        second[0],
        SymbolFieldText {
            uuid: new,
            ..text(0x40, "Power")
        },
        "only the uuid changed"
    );
    let sentences: Vec<String> = (back.unknown.load_repairs.iter())
        .map(SheetLoadRepair::describe)
        .collect();
    assert!(
        sentences
            .iter()
            .any(|s| s.contains("field text Power") && s.contains("on symbol R2")),
        "the repair is reported: {sentences:?}"
    );
    saves_clean(&back);
}
