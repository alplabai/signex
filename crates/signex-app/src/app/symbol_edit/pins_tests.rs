use super::*;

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
fn a_table_pin_takes_the_next_number_below_the_lowest_pin() {
    let mut sym = opamp();
    let idx = add_table_pin(&mut sym, PartView::normal(2));
    let pin = &sym.pins[idx];
    assert_eq!(pin.number, "4");
    assert_eq!(pin.part_number, 2);
    assert_eq!(pin.position[0], 0.0);
    assert!((pin.position[1] + 7.62).abs() < 1e-9, "{:?}", pin.position);
}

#[test]
fn delete_selected_removes_exactly_the_ticked_pins() {
    let mut sym = opamp();
    assert!(remove_pins(&mut sym, &rows(&[0, 2])));
    let numbers: Vec<&str> = sym.pins.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers, ["2"]);
    assert!(!remove_pins(&mut sym, &rows(&[5])));
}

#[test]
fn a_pin_length_is_finite_and_at_least_the_minimum() {
    assert!(pin_length_ok(MIN_SYMBOL_LENGTH_MM));
    for refused in [0.09, 0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(!pin_length_ok(refused), "{refused}");
    }
}
