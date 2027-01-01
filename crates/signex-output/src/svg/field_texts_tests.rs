//! #4070: a part's parameter texts print with the words, point and size the
//! canvas draws them with; hidden ones and those of a power port print
//! nothing.

use std::path::PathBuf;

use signex_types::schematic::{Point, SchematicSheet, Symbol, TextProp};

use super::*;
use crate::SheetSnapshot;
use crate::pdf::PdfOptions;

fn prop(y: f64, font_size: f64) -> TextProp {
    TextProp {
        position: Point::new(40.0, y),
        rotation: 0.0,
        font_size,
        font_family: None,
        style: Default::default(),
        justify_h: Default::default(),
        justify_v: Default::default(),
        hidden: false,
    }
}

fn resistor() -> Symbol {
    let mut symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R1".into(),
        value: "10k".into(),
        val_text: Some(prop(40.0, signex_types::schematic::SCHEMATIC_TEXT_MM)),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let mut text = symbol.new_field_text("Tolerance", uuid::Uuid::from_u128(1));
    text.show_name = true;
    text.text = prop(50.0, 2.0 * signex_types::schematic::SCHEMATIC_TEXT_MM);
    symbol.field_texts.push(text);
    symbol
}

/// `(text, x, y, size_pt)` of every printed text.
fn printed(symbol: Symbol) -> Vec<(String, f32, f32, f32)> {
    let sheet = SheetSnapshot {
        path: PathBuf::from("/p/a.snxsch"),
        schematic: SchematicSheet {
            symbols: vec![symbol],
            ..Default::default()
        },
        sheet_name: "A".into(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = PdfOptions::default();
    let ctx = SvgRenderContext::from_sheet(&sheet, &opts, 297.0, 210.0, 1.0, None);
    ctx.elements
        .into_iter()
        .filter_map(|e| match e {
            SvgElement::Text {
                text,
                x,
                y,
                size_pt,
                ..
            } => Some((text, x, y, size_pt)),
            _ => None,
        })
        .collect()
}

fn find<'a>(texts: &'a [(String, f32, f32, f32)], words: &str) -> &'a (String, f32, f32, f32) {
    texts
        .iter()
        .find(|(text, ..)| text == words)
        .unwrap_or_else(|| panic!("{words} not printed: {texts:?}"))
}

#[test]
fn a_shown_parameter_prints_at_its_own_point_and_size() {
    let texts = printed(resistor());
    let value = find(&texts, "10k");
    let tolerance = find(&texts, "Tolerance: 1%");
    assert!((tolerance.1 - value.1).abs() < 1e-3, "same x: {texts:?}");
    assert!((tolerance.2 - value.2).abs() > 1.0, "its own y: {texts:?}");
    let ratio = tolerance.3 / value.3;
    assert!(
        (ratio - 2.0).abs() < 1e-3,
        "twice the value's size: {ratio}"
    );
}

#[test]
fn a_hidden_parameter_or_one_on_a_power_port_prints_nothing() {
    let mut hidden = resistor();
    hidden.field_texts[0].text.hidden = true;
    assert!(
        printed(hidden)
            .iter()
            .all(|(t, ..)| !t.contains("Tolerance")),
        "hidden"
    );
    let mut port = resistor();
    port.is_power = true;
    assert!(
        printed(port).iter().all(|(t, ..)| !t.contains("Tolerance")),
        "power port"
    );
}

/// The face each printed text of `symbol` is drawn in, by its words.
fn faces(symbol: Symbol) -> Vec<(String, &'static str)> {
    let sheet = SheetSnapshot {
        path: PathBuf::from("/p/a.snxsch"),
        schematic: SchematicSheet {
            symbols: vec![symbol],
            ..Default::default()
        },
        sheet_name: "A".into(),
        sheet_number: 1,
        sheet_count: 1,
        placement: Default::default(),
    };
    let opts = PdfOptions::default();
    let ctx = SvgRenderContext::from_sheet(&sheet, &opts, 297.0, 210.0, 1.0, None);
    (ctx.elements.into_iter())
        .filter_map(|e| match e {
            SvgElement::Text {
                text, font_alias, ..
            } => Some((text, font_alias)),
            _ => None,
        })
        .collect()
}

/// #4070: a parameter text picks its export face as the value does: its own
/// family when bundled, the bundled default for a missing one, and the
/// value's face when it names none; the layout box measures that face.
#[test]
fn a_parameter_text_prints_in_the_face_the_value_prints_in() {
    for family in [None, Some("Roboto"), Some("No Such Face")] {
        let mut symbol = resistor();
        let family = family.map(str::to_string);
        if let Some(val) = symbol.val_text.as_mut() {
            val.font_family.clone_from(&family);
        }
        symbol.field_texts[0].text.font_family.clone_from(&family);
        let printed = faces(symbol);
        let face = |words: &str| {
            (printed.iter())
                .find(|(t, _)| t == words)
                .map(|(_, f)| *f)
                .unwrap_or_else(|| panic!("{words} not printed: {printed:?}"))
        };
        assert_eq!(face("Tolerance: 1%"), face("10k"), "{family:?}");
    }
}
