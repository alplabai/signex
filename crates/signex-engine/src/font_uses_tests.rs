//! #3401: the texts of a sheet and the family each asks for, and Replace
//! with another font... as one undo step.

use signex_types::schematic::{
    Graphic, HAlign, Label, LabelType, LibGraphic, LibSymbol, Point, SchematicSheet, SelectedItem,
    SelectedKind, Symbol, SymbolFieldText, TextNote, TextProp, VAlign,
};
use uuid::Uuid;

use super::*;
use crate::Engine;
use crate::test_support::test_sheet;

fn label(id: Uuid, family: Option<&str>) -> Label {
    Label {
        uuid: id,
        font_family: family.map(str::to_string),
        style: Default::default(),
        ..Label::new("VIN", Point { x: 1.0, y: 1.0 }, LabelType::Net)
    }
}

fn note(id: Uuid, family: Option<&str>) -> TextNote {
    TextNote {
        uuid: id,
        text: "n".into(),
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    }
}

fn prop(family: Option<&str>, hidden: bool) -> TextProp {
    TextProp {
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        font_size: 1.27,
        font_family: family.map(str::to_string),
        style: Default::default(),
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        hidden,
    }
}

/// A sheet whose default is "Carrier Sans": one label names it, one label
/// inherits it, a note names another family, and a symbol shows its
/// reference in "carrier sans" and hides its value.
fn sheet(ids: &[Uuid; 4]) -> SchematicSheet {
    let mut sheet = test_sheet();
    sheet.font_family = Some("Carrier Sans".into());
    sheet.labels = vec![label(ids[0], Some("Carrier Sans")), label(ids[1], None)];
    sheet.text_notes = vec![note(ids[2], Some("Fira Mono"))];
    sheet.symbols = vec![Symbol {
        uuid: ids[3],
        reference: "R1".into(),
        ref_text: Some(prop(Some("carrier sans"), false)),
        val_text: Some(prop(Some("Carrier Sans"), true)),
        ..Default::default()
    }];
    sheet
}

fn ids() -> [Uuid; 4] {
    [(); 4].map(|()| Uuid::now_v7())
}

#[test]
fn every_shown_text_is_walked_with_its_family_and_where_it_comes_from() {
    let ids = ids();
    let sheet = sheet(&ids);
    let uses = text_uses(&sheet);
    let found: Vec<(SelectedKind, &str, FamilySource)> = uses
        .iter()
        .map(|text| (text.item.kind, text.family, text.source))
        .collect();
    assert_eq!(
        found,
        vec![
            (
                SelectedKind::Label,
                "Carrier Sans",
                FamilySource::Own(TextTarget::Label(ids[0]))
            ),
            (
                SelectedKind::Label,
                "Carrier Sans",
                FamilySource::SheetDefault
            ),
            (
                SelectedKind::TextNote,
                "Fira Mono",
                FamilySource::Own(TextTarget::TextNote(ids[2]))
            ),
            (
                SelectedKind::SymbolRefField,
                "carrier sans",
                FamilySource::Own(TextTarget::SymbolReference(ids[3]))
            ),
        ],
        "the hidden value field is not drawn, so it is not walked"
    );
}

#[test]
fn a_text_asking_for_nothing_is_left_out() {
    let mut sheet = test_sheet();
    sheet.labels = vec![
        label(Uuid::now_v7(), None),
        label(Uuid::now_v7(), Some("  ")),
    ];
    assert!(text_uses(&sheet).is_empty());
}

#[test]
fn the_texts_asking_for_a_family_match_it_without_case() {
    let ids = ids();
    let sheet = sheet(&ids);
    let items: Vec<SelectedItem> = texts_asking_for(&sheet, "CARRIER SANS")
        .into_iter()
        .map(|text| text.item)
        .collect();
    assert_eq!(
        items,
        vec![
            SelectedItem::new(ids[0], SelectedKind::Label),
            SelectedItem::new(ids[1], SelectedKind::Label),
            SelectedItem::new(ids[3], SelectedKind::SymbolRefField),
        ]
    );
    assert!(texts_asking_for(&sheet, "Ghost").is_empty());
}

#[test]
fn replace_rewrites_every_text_of_the_family_and_the_default_as_one_undo_step() {
    let ids = ids();
    let mut engine = Engine::new(sheet(&ids)).unwrap();
    let commands = replace_family_commands(engine.document(), "Carrier Sans", "Inter");
    let result = engine.execute_batch(commands).unwrap();
    assert!(result.changed);

    let doc = engine.document();
    assert_eq!(doc.font_family.as_deref(), Some("Inter"));
    assert_eq!(doc.labels[0].font_family.as_deref(), Some("Inter"));
    assert_eq!(
        doc.labels[1].font_family, None,
        "still inherits the default"
    );
    assert_eq!(doc.text_notes[0].font_family.as_deref(), Some("Fira Mono"));
    let reference = doc.symbols[0].ref_text.as_ref().unwrap();
    assert_eq!(reference.font_family.as_deref(), Some("Inter"));
    let value = doc.symbols[0].val_text.as_ref().unwrap();
    assert_eq!(
        value.font_family.as_deref(),
        Some("Carrier Sans"),
        "a hidden field is not drawn and is left as it is"
    );

    engine.undo().unwrap();
    let doc = engine.document();
    assert_eq!(doc.font_family.as_deref(), Some("Carrier Sans"));
    assert_eq!(doc.labels[0].font_family.as_deref(), Some("Carrier Sans"));
    let reference = doc.symbols[0].ref_text.as_ref().unwrap();
    assert_eq!(reference.font_family.as_deref(), Some("carrier sans"));
    assert!(!engine.can_undo(), "the whole replace was one step");
}

/// A locked part whose designator names the family and whose shown
/// parameter text names it too.
fn sheet_with_a_parameter_text(part: Uuid, text: Uuid) -> SchematicSheet {
    let mut symbol = Symbol {
        uuid: part,
        reference: "R1".into(),
        ref_text: Some(prop(Some("Ghost"), false)),
        locked: true,
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol.field_texts.push(SymbolFieldText {
        uuid: text,
        name: "Tolerance".into(),
        show_name: false,
        text: prop(Some("ghost"), false),
    });
    let mut sheet = test_sheet();
    sheet.symbols = vec![symbol];
    sheet
}

#[test]
fn a_shown_parameter_text_is_walked_and_replaced_on_a_locked_part() {
    let (part, text) = (Uuid::now_v7(), Uuid::now_v7());
    let sheet = sheet_with_a_parameter_text(part, text);
    let sources: Vec<FamilySource> = texts_asking_for(&sheet, "Ghost")
        .into_iter()
        .map(|t| t.source)
        .collect();
    assert_eq!(
        sources,
        vec![
            FamilySource::Own(TextTarget::SymbolReference(part)),
            FamilySource::OwnFieldText { symbol: part, text },
        ]
    );
    let mut engine = Engine::new(sheet).unwrap();
    let commands = replace_family_commands(engine.document(), "Ghost", "Inter");
    assert!(engine.execute_batch(commands).unwrap().changed);
    let doc = engine.document();
    let shown = &doc.symbols[0].field_texts[0].text;
    assert_eq!(shown.font_family.as_deref(), Some("Inter"));
    assert!(doc.symbols[0].locked, "the part stays locked");
    assert!(texts_asking_for(doc, "Ghost").is_empty());
    engine.undo().unwrap();
    let back = &engine.document().symbols[0].field_texts[0].text;
    assert_eq!(back.font_family.as_deref(), Some("ghost"));
    assert!(!engine.can_undo(), "the whole replace was one step");
}

#[test]
fn replace_with_a_blank_family_or_of_an_unused_one_changes_nothing() {
    let ids = ids();
    let sheet = sheet(&ids);
    assert!(replace_family_commands(&sheet, "Carrier Sans", "  ").is_empty());
    assert!(replace_family_commands(&sheet, "Ghost", "Inter").is_empty());
}

/// A library body with one text per entry of `texts`: its family and unit.
fn body(texts: &[(Option<&str>, u32)]) -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "lib:note" })).expect("lib symbol");
    lib.graphics = texts
        .iter()
        .map(|&(family, unit)| LibGraphic {
            unit,
            body_style: 1,
            graphic: Graphic::Text {
                text: "VREF".into(),
                position: Point { x: 0.0, y: 0.0 },
                rotation: 0.0,
                font_size: 1.27,
                bold: false,
                italic: false,
                font_family: family.map(str::to_string),
                justify_h: HAlign::Left,
                justify_v: VAlign::Bottom,
            },
            authored_fill: None,
        })
        .collect();
    lib
}

/// A placed part is walked for the body texts it draws that name a family.
/// Replace leaves them; a body no part places is not walked.
#[test]
fn a_body_text_naming_a_family_is_walked_and_not_replaced() {
    let part = Uuid::now_v7();
    let mut sheet = test_sheet();
    // Unit 2's text is not drawn by the unit 1 part.
    let texts = [(Some("Ghost"), 0), (None, 0), (Some("Other"), 2)];
    sheet.lib_symbols.insert("lib:note".into(), body(&texts));
    assert!(text_uses(&sheet).is_empty(), "no part places the body");

    sheet.symbols = vec![Symbol {
        uuid: part,
        lib_id: "lib:note".into(),
        unit: 1,
        ..Default::default()
    }];
    assert_eq!(
        text_uses(&sheet),
        vec![TextUse {
            item: SelectedItem::new(part, SelectedKind::Symbol),
            family: "Ghost",
            source: FamilySource::SymbolBody,
        }]
    );
    assert!(!has_replaceable_text(&sheet, "Ghost"));
    assert!(replace_family_commands(&sheet, "Ghost", "Inter").is_empty());
}

/// The body texts a Replace leaves are counted per text, whatever the case
/// of the family, and only those of the family asked.
#[test]
fn body_texts_asking_for_counts_the_body_texts_of_the_family() {
    let mut sheet = test_sheet();
    let texts = [(Some("Ghost"), 0), (Some("ghost"), 0), (Some("Other"), 0)];
    sheet.lib_symbols.insert("lib:note".into(), body(&texts));
    sheet.symbols = vec![Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "lib:note".into(),
        unit: 1,
        ..Default::default()
    }];
    sheet.labels = vec![label(Uuid::now_v7(), Some("Ghost"))];
    assert_eq!(body_texts_asking_for(&sheet, "Ghost"), 2);
    assert_eq!(body_texts_asking_for(&sheet, "Other"), 1);
    assert_eq!(body_texts_asking_for(&sheet, "Inter"), 0);
}
