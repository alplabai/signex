use super::*;
use signex_library::{PinDirection, PinOrientation, SymbolPin};

fn opamp() -> Symbol {
    let mut sym = Symbol::empty("OPA2333");
    for (i, (number, name)) in [("1", "OUTA"), ("2", "INA"), ("3", "VCC")]
        .into_iter()
        .enumerate()
    {
        let mut pin = SymbolPin::new(number, name);
        pin.position = [0.0, -2.54 * i as f64];
        sym.pins.push(pin);
    }
    sym
}

fn rows(of: &[usize]) -> BTreeSet<usize> {
    of.iter().copied().collect()
}

#[test]
fn apply_to_selected_writes_the_set_fields_and_keeps_the_rest() {
    let mut sym = opamp();
    let bulk = BulkEdit {
        electrical: Some(PinDirection::Input),
        part: "2".into(),
        length: String::new(),
        orientation: None,
        hidden: Some(true),
    };
    assert!(apply_bulk(&mut sym, &rows(&[1, 2]), &bulk, Some(5.08)));
    assert_eq!(sym.pins[0].electrical, PinDirection::Unclassified);
    assert!(!sym.pins[0].hidden);
    for pin in &sym.pins[1..] {
        assert_eq!(pin.electrical, PinDirection::Input);
        assert_eq!(pin.part_number, 2);
        assert_eq!(pin.length, 5.08);
        assert!(pin.hidden);
        assert_eq!(pin.orientation, PinOrientation::Right, "kept");
    }
}

#[test]
fn a_part_that_is_not_a_whole_number_keeps_each_part() {
    let mut sym = opamp();
    let bulk = BulkEdit {
        part: "B".into(),
        ..BulkEdit::default()
    };
    apply_bulk(&mut sym, &rows(&[0]), &bulk, None);
    assert_eq!(sym.pins[0].part_number, 1);
}
