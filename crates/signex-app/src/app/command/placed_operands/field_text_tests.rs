use super::*;

fn part() -> Symbol {
    let mut symbol = Symbol {
        reference: "R1".into(),
        ..Default::default()
    };
    symbol.fields.insert("Tolerance".into(), "1%".into());
    symbol
}

#[test]
fn a_first_show_places_a_new_shown_text() {
    let text = shown_field_text(&part(), "Tolerance", true, Uuid::from_u128(7));
    assert_eq!(text.uuid, Uuid::from_u128(7));
    assert_eq!(text.name, "Tolerance");
    assert!(!text.text.hidden);
}

#[test]
fn hiding_and_showing_again_keep_the_text_and_its_place() {
    let mut symbol = part();
    let mut placed = symbol.new_field_text("Tolerance", Uuid::from_u128(1));
    placed.text.position.x = 42.0;
    placed.show_name = true;
    symbol.field_texts.push(placed.clone());

    let hidden = shown_field_text(&symbol, "Tolerance", false, Uuid::from_u128(9));
    assert!(hidden.text.hidden);
    assert_eq!(hidden.uuid, placed.uuid, "the text keeps its id");
    assert_eq!(hidden.text.position, placed.text.position);
    assert!(hidden.show_name);

    symbol.field_texts[0] = hidden;
    let again = shown_field_text(&symbol, "Tolerance", true, Uuid::from_u128(9));
    assert_eq!(again, placed);
}
