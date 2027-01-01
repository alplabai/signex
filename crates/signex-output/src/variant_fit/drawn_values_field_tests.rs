//! #4070: a variant that gives a part's shown parameter a value of its own
//! changes the drawn text, on the canvas's map and on the SVG page, as it
//! changes the drawn value; a parameter the part does not show is not drawn.

use std::collections::{BTreeMap, HashMap};

use signex_types::project::{VariantPart, VariantSettings};
use signex_types::schematic::{InstancePath, Point, SchematicSheet, Symbol, TextProp};
use uuid::Uuid;

use super::*;
use crate::pdf::PdfOptions;
use crate::svg::{SvgElement, SvgEvaluatorInputs, SvgRenderContext};
use crate::{ExportContext, ProjectMetadata, SheetSnapshot};

/// R1, 10k, with `Tolerance` 1% shown as its own text and `Power` not.
fn resistor() -> Symbol {
    let mut symbol = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: "R1".to_string(),
        value: "10k".to_string(),
        val_text: Some(TextProp {
            position: Point::new(40.0, 40.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: Default::default(),
            justify_v: Default::default(),
            hidden: false,
        }),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol.fields.insert("Power".into(), "0.1W".into());
    let text = symbol.new_field_text("Tolerance", Uuid::now_v7());
    symbol.field_texts.push(text);
    symbol
}

/// Lite gives R1 `parameters`.
fn lite(parameters: &[(&str, &str)]) -> VariantSettings {
    let parameters = parameters
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect::<BTreeMap<_, _>>();
    VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            parameters,
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    }
}

fn context(symbol: Symbol, settings: VariantSettings) -> ExportContext {
    ExportContext {
        sheets: vec![SheetSnapshot {
            path: "main.snxsch".into(),
            schematic: SchematicSheet {
                symbols: vec![symbol],
                ..Default::default()
            },
            sheet_name: "Main".to_string(),
            sheet_number: 1,
            sheet_count: 1,
            placement: InstancePath::root(),
        }],
        metadata: ProjectMetadata {
            variant_settings: settings,
            ..ProjectMetadata::default()
        },
        netlist: None,
        netlist_sheets: Vec::new(),
        netlist_placements: Vec::new(),
        current_sheet: None,
    }
}

fn values_of(ctx: &ExportContext, variant: Option<&str>) -> HashMap<Uuid, String> {
    DrawnValues::of_context(ctx, variant)
        .at(&InstancePath::root())
        .cloned()
        .unwrap_or_default()
}

#[test]
fn a_shown_parameter_takes_the_variant_value_by_its_text_id() {
    let r1 = resistor();
    let text_id = r1.field_texts[0].uuid;
    let ctx = context(r1, lite(&[("Tolerance", "5%"), ("Power", "0.25W")]));
    assert_eq!(
        values_of(&ctx, Some("Lite")),
        HashMap::from([(text_id, "5%".to_string())]),
        "only the shown parameter is drawn, keyed by its text"
    );
    assert!(values_of(&ctx, None).is_empty());
}

#[test]
fn a_variant_value_and_a_parameter_value_are_both_given() {
    let r1 = resistor();
    let (part_id, text_id) = (r1.uuid, r1.field_texts[0].uuid);
    let ctx = context(r1, lite(&[("Value", "47k"), ("Tolerance", "5%")]));
    assert_eq!(
        values_of(&ctx, Some("Lite")),
        HashMap::from([(part_id, "47k".to_string()), (text_id, "5%".to_string())])
    );
}

#[test]
fn drawn_field_symbol_sets_the_shown_parameter_and_borrows_otherwise() {
    let r1 = resistor();
    let text_id = r1.field_texts[0].uuid;
    let values = HashMap::from([(text_id, "5%".to_string())]);
    let drawn = drawn_field_symbol(&r1, Some(&values));
    assert_eq!(
        drawn.fields.get("Tolerance").map(String::as_str),
        Some("5%")
    );
    assert_eq!(drawn.value, "10k", "the value is the part's own");
    assert!(matches!(
        drawn_field_symbol(&r1, None),
        std::borrow::Cow::Borrowed(_)
    ));
    let same = HashMap::from([(text_id, "1%".to_string())]);
    assert!(matches!(
        drawn_field_symbol(&r1, Some(&same)),
        std::borrow::Cow::Borrowed(_)
    ));
}

/// The texts the SVG page of `ctx`'s first sheet prints in `variant`.
fn svg_texts(ctx: &ExportContext, variant: Option<&str>) -> Vec<String> {
    let values = DrawnValues::of_context(ctx, variant);
    let (refdes, nets) = (HashMap::new(), HashMap::new());
    let inputs = SvgEvaluatorInputs {
        special_strings: None,
        global_refdes: &refdes,
        net_name_by_symbol_pin: &nets,
        cell: "",
        variant_settings: None,
        placed_fits: None,
        drawn_values: Some(&values),
    };
    let page = SvgRenderContext::from_sheet(
        &ctx.sheets[0],
        &PdfOptions::default(),
        297.0,
        210.0,
        1.0,
        Some(&inputs),
    );
    page.elements
        .into_iter()
        .filter_map(|e| match e {
            SvgElement::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn the_svg_page_prints_the_variant_parameter_value() {
    let ctx = context(resistor(), lite(&[("Tolerance", "5%")]));
    let lite = svg_texts(&ctx, Some("Lite"));
    assert!(lite.iter().any(|t| t == "5%"), "{lite:?}");
    assert!(!lite.iter().any(|t| t == "1%"), "{lite:?}");
    let base = svg_texts(&ctx, None);
    assert!(base.iter().any(|t| t == "1%"), "{base:?}");
    assert!(!base.iter().any(|t| t == "5%"), "{base:?}");
}
