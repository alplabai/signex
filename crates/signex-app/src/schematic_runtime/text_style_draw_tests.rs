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
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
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

const BOLD: TextStyle = TextStyle {
    bold: true,
    italic: false,
};

/// The width of an AABB, mm.
fn width(b: Aabb) -> f64 {
    b.max_x - b.min_x
}

/// Bold Roboto is wider than regular: a port's flag body and its hit box
/// are sized to the bold glyphs, as the canvas draws them.
#[test]
fn a_bold_ports_flag_is_measured_in_the_bold_cut() {
    crate::fonts::measure::install_hermetic();
    for label_type in [LabelType::Global, LabelType::Hierarchical, LabelType::Net] {
        let measure = |style: TextStyle| {
            let mut label = Label::new("VOLTAGE REFERENCE", Point::new(10.0, 10.0), label_type);
            label.font_family = Some("Roboto".into());
            label.style = style;
            label_aabb(&label, None)
        };
        let (regular, bold) = (width(measure(TextStyle::default())), width(measure(BOLD)));
        assert!(
            bold > regular + 0.05,
            "{label_type:?}: regular {regular} mm, bold {bold} mm"
        );
    }
}

#[test]
fn a_bold_notes_box_is_measured_in_the_bold_cut() {
    crate::fonts::measure::install_hermetic();
    let measure = |style: TextStyle| {
        let note = TextNote {
            uuid: uuid::Uuid::now_v7(),
            text: "VOLTAGE REFERENCE".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            font_size: signex_types::schematic::SCHEMATIC_TEXT_MM,
            font_family: Some("Roboto".into()),
            style,
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        };
        width(note_aabb(&note, None))
    };
    let (regular, bold) = (measure(TextStyle::default()), measure(BOLD));
    assert!(
        bold > regular + 0.05,
        "regular {regular} mm, bold {bold} mm"
    );
}

/// One sheet cache serves both cuts: a text measured plain and then bold is
/// measured again, not read back at its plain width.
#[test]
fn the_width_cache_measures_a_restyled_text_again() {
    crate::fonts::measure::install_hermetic();
    let mut sheet = SchematicSheet::default();
    let mut label = Label::new("VOLTAGE REFERENCE", Point::new(10.0, 10.0), LabelType::Net);
    label.font_family = Some("Roboto".into());
    sheet.labels.push(label);
    let boxed = |sheet: &SchematicSheet| {
        let widths = Some(text_width::WidthSources::of(sheet));
        width(label_aabb_with(widths, &sheet.labels[0], None))
    };
    let regular = boxed(&sheet);
    sheet.labels[0].style = BOLD;
    let bold = boxed(&sheet);
    assert!(
        bold > regular + 0.05,
        "regular {regular} mm, bold {bold} mm"
    );
}
