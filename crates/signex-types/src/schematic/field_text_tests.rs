use super::*;

fn prop(y: f64) -> TextProp {
    TextProp {
        position: Point::new(5.0, y),
        rotation: 0.0,
        font_size: 1.5,
        font_family: Some("Inter".into()),
        justify_h: HAlign::Left,
        justify_v: VAlign::Top,
        hidden: false,
    }
}

fn part() -> Symbol {
    let mut symbol = Symbol {
        reference: "R1".into(),
        value: "10k".into(),
        ref_text: Some(prop(1.0)),
        val_text: Some(prop(3.0)),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol
}

#[test]
fn a_new_text_sits_one_line_below_the_lowest_text_in_the_value_style() {
    let symbol = part();
    let text = symbol.new_field_text("Tolerance", Uuid::from_u128(1));
    assert_eq!(text.name, "Tolerance");
    assert_eq!(text.text.position, Point::new(5.0, 3.0 + 1.5 * 1.5));
    assert_eq!(text.text.font_size, 1.5);
    assert_eq!(text.text.font_family.as_deref(), Some("Inter"));
    assert_eq!(text.text.justify_v, VAlign::Top);
    assert!(!text.text.hidden);
    assert!(!text.show_name);
}

#[test]
fn set_field_text_adds_replaces_and_removes_by_name() {
    let mut symbol = part();
    let text = symbol.new_field_text("Tolerance", Uuid::from_u128(1));
    assert!(symbol.set_field_text("Tolerance", Some(text.clone())));
    assert!(!symbol.set_field_text("Tolerance", Some(text.clone())));
    assert!(symbol.shows_field_text("Tolerance"));
    let mut hidden = text;
    hidden.text.hidden = true;
    assert!(symbol.set_field_text("Tolerance", Some(hidden)));
    assert_eq!(symbol.field_texts.len(), 1);
    assert!(!symbol.shows_field_text("Tolerance"));
    assert!(symbol.set_field_text("Tolerance", None));
    assert!(symbol.field_texts.is_empty());
    assert!(!symbol.set_field_text("Tolerance", None));
}

#[test]
fn only_shown_texts_of_present_parameters_are_drawn_and_never_on_a_power_port() {
    let mut symbol = part();
    let shown = symbol.new_field_text("Tolerance", Uuid::from_u128(1));
    let orphan = symbol.new_field_text("Gone", Uuid::from_u128(2));
    symbol.field_texts = vec![shown, orphan];
    let drawn: Vec<&str> = symbol
        .drawn_field_texts()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(drawn, ["Tolerance"]);
    symbol.is_power = true;
    assert_eq!(symbol.drawn_field_texts().count(), 0);
}

#[test]
fn part_texts_mut_reaches_designator_value_and_every_parameter_text() {
    let mut symbol = part();
    let text = symbol.new_field_text("Tolerance", Uuid::from_u128(1));
    symbol.field_texts.push(text);
    for t in symbol.part_texts_mut() {
        t.position.x += 2.0;
    }
    assert_eq!(symbol.ref_text.as_ref().unwrap().position.x, 7.0);
    assert_eq!(symbol.val_text.as_ref().unwrap().position.x, 7.0);
    assert_eq!(symbol.field_texts[0].text.position.x, 7.0);
}

#[test]
fn show_name_puts_the_name_in_front() {
    let mut text = part().new_field_text("Tolerance", Uuid::from_u128(1));
    assert_eq!(text.drawn_words("1%"), "1%");
    text.show_name = true;
    assert_eq!(text.drawn_words("1%"), "Tolerance: 1%");
}
