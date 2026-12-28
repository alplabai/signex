//! #4394: a label's, a note's and a part text's stored bold and italic reach
//! the text the canvas draws; a plain text draws upright and regular.

use signex_types::schematic::TextStyle;

use super::*;

const BOLD_ITALIC: TextStyle = TextStyle {
    bold: true,
    italic: true,
};

fn drawn_style(text: &TextInput) -> (bool, bool) {
    (text.bold, text.italic)
}

#[test]
fn a_labels_style_is_drawn_for_net_labels_and_ports() {
    for label_type in [LabelType::Net, LabelType::Global, LabelType::Hierarchical] {
        let mut label = Label::new("SDA", Point::new(10.0, 10.0), label_type);
        let (_, plain) = label::label_draw_inputs(None, &label, Color::BLACK, [0.0; 4], None);
        assert_eq!(drawn_style(&plain), (false, false), "{label_type:?}");
        label.style = BOLD_ITALIC;
        let (_, styled) = label::label_draw_inputs(None, &label, Color::BLACK, [0.0; 4], None);
        assert_eq!(drawn_style(&styled), (true, true), "{label_type:?}");
    }
}

#[test]
fn a_notes_style_is_drawn() {
    let mut note = TextNote {
        uuid: uuid::Uuid::now_v7(),
        text: "Place C4 near U1".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        font_size: signex_types::schematic::SCHEMATIC_TEXT_MM,
        font_family: None,
        style: TextStyle {
            bold: false,
            italic: true,
        },
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        locked: false,
        format: Default::default(),
        rich: Default::default(),
    };
    let drawn = text::note_text_input(&note, note.text.clone(), Color::BLACK, None);
    assert_eq!(drawn_style(&drawn), (false, true));
    note.style = TextStyle::default();
    let drawn = text::note_text_input(&note, note.text.clone(), Color::BLACK, None);
    assert_eq!(drawn_style(&drawn), (false, false));
}

fn prop(style: TextStyle) -> TextProp {
    TextProp {
        position: Point::new(12.0, 14.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        style,
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        hidden: false,
    }
}

#[test]
fn a_designators_and_a_values_style_is_drawn() {
    let symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R1".into(),
        value: "10k".into(),
        ref_text: Some(prop(TextStyle {
            bold: true,
            italic: false,
        })),
        val_text: Some(prop(TextStyle::default())),
        ..Default::default()
    };
    let field = |slot, prop: Option<&TextProp>| {
        snapshot::field_text_input(&symbol, "x", prop, slot, [1.0; 4], None)
            .expect("shown field is drawn")
    };
    let reference = field(snapshot::FieldSlot::Reference, symbol.ref_text.as_ref());
    assert_eq!(drawn_style(&reference), (true, false));
    let value = field(snapshot::FieldSlot::Value, symbol.val_text.as_ref());
    assert_eq!(drawn_style(&value), (false, false));
}

#[test]
fn a_parameter_texts_style_is_drawn() {
    let mut symbol = Symbol {
        uuid: uuid::Uuid::now_v7(),
        reference: "R1".into(),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    let mut text = symbol.new_field_text("Tolerance", uuid::Uuid::from_u128(1));
    text.text = prop(BOLD_ITALIC);
    symbol.field_texts.push(text);
    let drawn: Vec<TextInput> =
        snapshot::parameter_text_inputs(&symbol, |_| Some("1%".into()), [1.0; 4], None).collect();
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn_style(&drawn[0]), (true, true));
}
