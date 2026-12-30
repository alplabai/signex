use super::*;

const SHEET: &str = "1\tOUTA\tO\tOutput channel A\n\
                     2\t\u{2013}INA\tI\tInverting input channel A\n\
                     \n\
                     4\tV\u{2013}\tP\tNegative supply\n";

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

#[test]
fn columns_split_on_a_tab_or_a_run_of_spaces() {
    assert_eq!(split_columns("1\tOUTA\tO"), ["1", "OUTA", "O"]);
    assert_eq!(
        split_columns("7  OUTB   O  Output channel B"),
        ["7", "OUTB", "O", "Output channel B"]
    );
    assert_eq!(split_columns("single spaced name"), ["single spaced name"]);
}

#[test]
fn type_words_map_to_electrical_types() {
    assert_eq!(type_of_word("I"), PinDirection::Input);
    assert_eq!(type_of_word(" out "), PinDirection::Output);
    assert_eq!(type_of_word("I/O"), PinDirection::Bidirectional);
    assert_eq!(type_of_word("PWR"), PinDirection::PowerInput);
    assert_eq!(type_of_word("\u{2014}"), PinDirection::PowerInput);
    assert_eq!(type_of_word("OC"), PinDirection::OpenDrainLow);
    assert_eq!(type_of_word("output"), PinDirection::Output);
    assert_eq!(type_of_word("NC"), PinDirection::Passive);
}

#[test]
fn pasted_names_get_the_minus_sign() {
    assert_eq!(typographic_minus("\u{2013}INA"), "\u{2212}INA");
    assert_eq!(typographic_minus("-INB"), "\u{2212}INB");
    assert_eq!(typographic_minus("V\u{2013}"), "V\u{2212}");
    assert_eq!(typographic_minus("A-B"), "A-B");
}

#[test]
fn the_map_offers_the_widest_line_and_at_least_four_columns() {
    assert_eq!(column_count(""), 4);
    assert_eq!(column_count("1\t2\t3\t4\t5\t6"), 6);
}

#[test]
fn the_preview_counts_updates_and_additions_by_mode() {
    let rows = read_mapped(SHEET, &DEFAULT_COLUMNS);
    let numbers = ["1", "2", "3"];
    assert_eq!(
        paste_preview(&rows, PasteMode::UpdateByNumber, &numbers),
        PastePreview {
            rows: 3,
            updated: 2,
            added: 1,
            replaced: 0
        }
    );
    assert_eq!(paste_preview(&rows, PasteMode::Append, &numbers).added, 3);
    assert_eq!(
        paste_preview(&rows, PasteMode::ReplaceAll, &numbers).replaced,
        3
    );
}

/// #2182: `.` is the only decimal separator (decision 2026-11-08); a
/// comma is refused with the reason, never read.
#[test]
fn a_number_parses_with_a_decimal_point_only() {
    assert_eq!(parse_mm(" 2,54 "), None);
    assert_eq!(
        signex_types::measure::parse_engineering_number(" 2,54 ")
            .unwrap_err()
            .to_string(),
        "Use '.' as the decimal separator."
    );
    assert_eq!(parse_mm(" 2.54 "), Some(2.54));
    assert_eq!(parse_mm("nan"), None);
    assert_eq!(parse_mm("x"), None);
}

/// #2182: a pasted table still splits on its tabs; only a length cell
/// typed with a comma is refused, and the row's other cells are read.
#[test]
fn a_pasted_table_splits_as_before_and_refuses_only_a_comma_length() {
    let fields = [PasteField::Number, PasteField::Name, PasteField::Length];
    let rows = read_rows("1\tVCC\t2,54\n2\tGND\t2.54\n", &fields);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].number.as_deref(), Some("1"));
    assert_eq!(rows[0].name.as_deref(), Some("VCC"));
    assert_eq!(rows[0].length, None, "a comma length is refused");
    assert_eq!(rows[1].length, Some(2.54));
}

/// #2182: only length cells refused for a comma are counted; another
/// unreadable length and a comma in another column are not.
#[test]
fn only_comma_lengths_are_counted() {
    let columns = [PasteField::Number, PasteField::Name, PasteField::Length];
    let text = "1\tA,B\t2,54\n2\tC\twide\n3\tD\t1,000\n4\tE\t2.54\n";
    assert_eq!(comma_lengths(text, &columns), 2);
    assert_eq!(comma_lengths(text, &[]), 0, "no length column by default");
}

fn pasted(number: &str, name: &str) -> PastedRow {
    PastedRow {
        number: Some(number.into()),
        name: Some(name.into()),
        electrical: Some(PinDirection::Output),
        ..PastedRow::default()
    }
}

#[test]
fn update_by_number_updates_a_matching_pin_and_adds_the_rest() {
    let mut sym = opamp();
    let rows = [pasted("2", "\u{2212}INA"), pasted("8", "V+")];
    assert!(apply_paste(
        &mut sym,
        &rows,
        PasteMode::UpdateByNumber,
        PartView::normal(1),
        |_| true
    ));
    assert_eq!(sym.pins.len(), 4);
    assert_eq!(sym.pins[1].name, "\u{2212}INA");
    assert_eq!(sym.pins[1].electrical, PinDirection::Output);
    let added = &sym.pins[3];
    assert_eq!(added.number, "8");
    assert_eq!(added.name, "V+");
    assert_eq!(added.orientation, PinOrientation::Left);
}

#[test]
fn append_adds_every_row_and_replace_all_drops_the_old_pins() {
    let mut sym = opamp();
    let rows = [pasted("1", "A")];
    apply_paste(
        &mut sym,
        &rows,
        PasteMode::Append,
        PartView::normal(1),
        |_| true,
    );
    assert_eq!(sym.pins.len(), 4);
    apply_paste(
        &mut sym,
        &rows,
        PasteMode::ReplaceAll,
        PartView::normal(1),
        |_| true,
    );
    assert_eq!(sym.pins.len(), 1);
    assert_eq!(sym.pins[0].name, "A");
}

#[test]
fn a_refused_pasted_length_keeps_the_pin_length() {
    let mut sym = opamp();
    let row = PastedRow {
        number: Some("1".into()),
        length: Some(-1.0),
        ..PastedRow::default()
    };
    apply_paste(
        &mut sym,
        &[row],
        PasteMode::UpdateByNumber,
        PartView::normal(1),
        |l| l > 0.0,
    );
    assert_eq!(sym.pins[0].length, 2.54);
}

#[test]
fn nothing_pasted_changes_nothing() {
    let mut sym = opamp();
    assert!(!apply_paste(
        &mut sym,
        &[],
        PasteMode::ReplaceAll,
        PartView::normal(1),
        |_| true
    ));
    assert_eq!(sym.pins.len(), 3);
}
