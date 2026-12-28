//! #3156: `find_similar_items` on a schematic sheet answers with the
//! properties and the Same/Any choices of the Find Similar dialog.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_engine::{SimilarProperty, find_similar, properties_of};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, SelectedItem, Symbol};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::queries::tests::{answer, refusal};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::find_similar::FindSimilarState;

fn part(n: u128, reference: &str, value: &str, footprint: &str) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(0x3156_0000 + n),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        value: value.into(),
        footprint: footprint.into(),
        ..Default::default()
    }
}

fn path() -> PathBuf {
    std::env::temp_dir().join("snx-3156").join("sheet.snxsch")
}

/// R1 10k 0603, R2 10k 0402, R3 4k7 0603 and a `VCC` label.
fn app() -> (Signex, SchematicSheet) {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet.symbols = vec![
        part(1, "R1", "10k", "R_0603"),
        part(2, "R2", "10k", "R_0402"),
        part(3, "R3", "4k7", "R_0603"),
    ];
    sheet
        .labels
        .push(Label::new("VCC", Point::new(0.0, 0.0), LabelType::Net));
    let (mut app, _task) = Signex::new();
    add_sheet_with(&mut app, &path(), sheet.clone());
    (app, sheet)
}

fn ids(parts: &[&Symbol]) -> Value {
    json!(parts.iter().map(|p| p.uuid.to_string()).collect::<Vec<_>>())
}

fn query(app: &mut Signex, id: Uuid, fields: Option<&str>) -> Value {
    let document = format!("document={}", path().display());
    let id = format!("id={id}");
    let mut operands = vec![document.as_str(), id.as_str()];
    let fields = fields.map(|f| format!("fields={f}"));
    operands.extend(fields.as_deref());
    answer(app, "find_similar_items", &operands)
}

#[test]
fn a_sheet_answers_with_what_agrees_with_the_seed() {
    let (mut app, sheet) = app();
    let [r1, r2, r3] = [&sheet.symbols[0], &sheet.symbols[1], &sheet.symbols[2]];

    let by_kind = query(&mut app, r1.uuid, None);
    assert_eq!(by_kind["kind"], "schematic");
    assert_eq!(by_kind["seed"], "Symbol R1");
    assert_eq!(by_kind["count"], 3, "Kind alone is Same by default");
    assert_eq!(by_kind["ids"], ids(&[r1, r2, r3]));
    assert_eq!(
        by_kind["criteria"],
        json!([{"property": "kind", "value": "Symbol"}])
    );

    // The whole answer, so no key is added or dropped unseen (#2326).
    let by_value = query(&mut app, r1.uuid, Some("kind,value"));
    assert_eq!(
        by_value,
        json!({
            "document": "sheet",
            "kind": "schematic",
            "seed": "Symbol R1",
            "criteria": [
                {"property": "kind", "value": "Symbol"},
                {"property": "value", "value": "10k"},
            ],
            "count": 2,
            "ids": ids(&[r1, r2]),
        })
    );
    let by_footprint = query(&mut app, r1.uuid, Some("footprint"));
    assert_eq!(by_footprint["ids"], ids(&[r1, r3]));
}

/// The answer is what the dialog's Same choices select: the same values
/// and the same objects.
#[test]
fn the_answer_matches_the_dialogs_criteria_and_matches() {
    let (mut app, sheet) = app();
    let seed = SelectedItem::new(
        sheet.symbols[0].uuid,
        signex_types::schematic::SelectedKind::Symbol,
    );
    let mut dialog = FindSimilarState::new("Symbol R1".into(), properties_of(&sheet, &seed), None);
    dialog.same.insert(SimilarProperty::Value);
    let criteria = dialog.criteria();
    let expected: Vec<String> = find_similar(&sheet, &criteria)
        .iter()
        .map(|item| item.uuid.to_string())
        .collect();

    let got = query(&mut app, sheet.symbols[0].uuid, Some("kind,value"));
    assert_eq!(got["ids"], json!(expected));
    let listed: Vec<(String, String)> = criteria
        .iter()
        .map(|c| (c.property.key().to_owned(), c.value.clone()))
        .collect();
    let answered: Vec<(String, String)> = got["criteria"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["property"].as_str().unwrap().to_owned(),
                c["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(answered, listed);
}

#[test]
fn a_label_seed_offers_the_label_properties() {
    let (mut app, sheet) = app();
    let found = query(&mut app, sheet.labels[0].uuid, Some("net_name"));
    assert_eq!(found["seed"], "Label VCC");
    assert_eq!(found["ids"], json!([sheet.labels[0].uuid.to_string()]));
}

#[test]
fn a_seed_or_field_the_sheet_cannot_use_is_refused_with_the_reason() {
    let (mut app, sheet) = app();
    let document = format!("document={}", path().display());
    let id = format!("id={}", sheet.symbols[0].uuid);
    let missing = format!("id={}", Uuid::from_u128(0x3156_ffff));
    let refused = |app: &mut Signex, operands: &[&str]| {
        let mut all = vec![document.as_str()];
        all.extend(operands);
        refusal(app, "find_similar_items", &all)
    };
    assert!(refused(&mut app, &[&missing]).contains("nothing on the sheet has the id"));
    assert!(refused(&mut app, &["id=R1"]).contains("is not an id"));
    assert!(refused(&mut app, &[&id, "fields=colour"]).contains("`colour` is not a property"));
    assert!(refused(&mut app, &[&id, "fields=net_name"]).contains("the seed has no `net_name`"));
}
